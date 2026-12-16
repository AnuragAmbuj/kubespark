//! Integration tests against a live Kubernetes cluster.
//!
//! These tests mutate nothing except a temporary ConfigMap they clean up, but
//! they still need a reachable cluster. Set `KUBESPARK_LIVE_TESTS=1` to run
//! them; otherwise the tests no-op so that `cargo test` works offline.

use anyhow::Result;
use kubespark::kubernetes::admin::{
    format_cpu, format_memory, split_command_line, split_yaml_documents,
};
use kubespark::kubernetes::{KubeClient, ResourceKind};

fn live_tests_enabled() -> bool {
    std::env::var("KUBESPARK_LIVE_TESTS")
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

fn skip() -> bool {
    if live_tests_enabled() {
        false
    } else {
        eprintln!("skipping live test: set KUBESPARK_LIVE_TESTS=1 to run it");
        true
    }
}

#[tokio::test]
async fn live_cluster_connection_and_overview() -> Result<()> {
    if skip() {
        return Ok(());
    }
    let client = KubeClient::new();
    client.connect().await?;

    let namespaces = client.list_namespaces().await?;
    assert!(!namespaces.is_empty(), "cluster should expose namespaces");

    let overview = client.get_cluster_overview().await?;
    assert!(overview.total_nodes > 0, "cluster should have a node");
    assert!(
        overview.namespace_count > 0,
        "cluster should have namespaces"
    );
    Ok(())
}

#[tokio::test]
async fn live_lists_every_supported_resource_kind() -> Result<()> {
    if skip() {
        return Ok(());
    }
    let client = KubeClient::new();
    client.connect().await?;

    for kind in ResourceKind::all() {
        let items = client
            .list_resources(kind.clone(), None)
            .await
            .map_err(|error| anyhow::anyhow!("listing {:?} failed: {error}", kind))?;
        println!("{:?}: {} items", kind, items.len());
        for item in items.iter().take(1) {
            assert!(!item.name.is_empty(), "{:?} returned an unnamed item", kind);
        }
    }
    Ok(())
}

#[tokio::test]
async fn live_pod_logs_and_metrics() -> Result<()> {
    if skip() {
        return Ok(());
    }
    let client = KubeClient::new();
    client.connect().await?;

    let pods = client.list_resources(ResourceKind::Pod, None).await?;
    if let Some(pod) = pods
        .iter()
        .find(|pod| pod.status == "Running" && pod.namespace.is_some())
    {
        let namespace = pod.namespace.clone().unwrap_or_default();
        let logs = client.get_pod_logs(&namespace, &pod.name, None).await?;
        println!("{namespace}/{}: {} bytes of logs", pod.name, logs.len());
    }

    // metrics-server is optional; the call must still succeed (possibly empty).
    let pod_metrics = client.top_pods(None).await.unwrap_or_default();
    let node_metrics = client.top_nodes().await.unwrap_or_default();
    for metric in pod_metrics.iter().take(3) {
        println!(
            "pod {}/{}: {} · {}",
            metric.namespace,
            metric.name,
            format_cpu(metric.cpu_millicores),
            format_memory(metric.memory_bytes)
        );
    }
    for metric in node_metrics.iter().take(3) {
        println!(
            "node {}: {} · {}",
            metric.name,
            format_cpu(metric.cpu_millicores),
            format_memory(metric.memory_bytes)
        );
    }
    Ok(())
}

#[tokio::test]
async fn live_apply_round_trips_a_manifest() -> Result<()> {
    if skip() {
        return Ok(());
    }
    let client = KubeClient::new();
    client.connect().await?;

    // Deliberately omit the namespace: the app's selected namespace is passed as
    // the default so that kubectl-style manifests still apply.
    let manifest = "apiVersion: v1\nkind: ConfigMap\nmetadata:\n  name: kubespark-live-test\ndata:\n  hello: world\n";
    let applied = client.apply_yaml(manifest, Some("default")).await?;
    assert_eq!(applied.len(), 1);
    assert_eq!(applied[0].summary.kind, "ConfigMap");
    assert_eq!(applied[0].summary.name, "kubespark-live-test");

    let config_maps = client
        .list_resources(ResourceKind::ConfigMap, Some("default"))
        .await?;
    let created = config_maps
        .iter()
        .find(|item| item.name == "kubespark-live-test")
        .expect("applied ConfigMap should be listable");
    let yaml = KubeClient::resource_yaml(created)?;
    assert!(yaml.contains("hello: world"));
    let editable = KubeClient::editable_yaml(created)?;
    assert!(editable.contains("apiVersion: v1"));
    assert!(editable.contains("kind: ConfigMap"));
    assert!(!editable.contains("managedFields"));
    assert!(!editable.contains("status:"));

    client
        .delete_resource(
            ResourceKind::ConfigMap,
            "kubespark-live-test",
            Some("default"),
        )
        .await?;
    Ok(())
}

#[tokio::test]
async fn live_service_port_forward_resolves_a_pod() -> Result<()> {
    if skip() {
        return Ok(());
    }
    let client = KubeClient::new();
    client.connect().await?;

    let services = client
        .list_resources(ResourceKind::Service, Some("kube-system"))
        .await?;
    // k3s names the cluster DNS service `kube-dns`; upstream clusters call it
    // `coredns`. Both select a running CoreDNS pod.
    let Some(service) = services
        .iter()
        .find(|service| matches!(service.name.as_str(), "kube-dns" | "coredns"))
    else {
        eprintln!("skipping port-forward check: cluster DNS service not found");
        return Ok(());
    };
    let ports = service
        .metadata
        .get("spec")
        .and_then(|spec| spec.get("ports"))
        .and_then(|ports| ports.as_array())
        .expect("cluster DNS exposes service ports");
    // Prefer the metrics port: it is TCP and always open on a healthy pod.
    let port = ports
        .iter()
        .find(|port| port.get("port").and_then(|value| value.as_u64()) == Some(9153))
        .or_else(|| {
            ports
                .iter()
                .find(|port| port.get("protocol").and_then(|value| value.as_str()) == Some("TCP"))
        })
        .or_else(|| ports.first())
        .and_then(|port| port.get("port"))
        .and_then(|port| port.as_u64())
        .expect("cluster DNS exposes a numeric service port") as u16;

    let session = client
        .start_service_port_forward("kube-system", &service.name, port)
        .await?;
    println!(
        "forwarding localhost:{} to kube-system/{}:{port}",
        session.local_port, service.name
    );
    assert!(session.local_port > 0);
    session.stop();
    Ok(())
}

#[tokio::test]
async fn live_manifest_delete_removes_the_named_object() -> Result<()> {
    if skip() {
        return Ok(());
    }
    let client = KubeClient::new();
    client.connect().await?;

    let manifest = "apiVersion: v1\nkind: ConfigMap\nmetadata:\n  name: kubespark-delete-test\ndata:\n  hello: world\n";
    client.apply_yaml(manifest, Some("default")).await?;
    let removed = client.delete_manifest(manifest, Some("default")).await?;
    assert_eq!(removed, "ConfigMap/kubespark-delete-test");

    let config_maps = client
        .list_resources(ResourceKind::ConfigMap, Some("default"))
        .await?;
    assert!(
        !config_maps
            .iter()
            .any(|item| item.name == "kubespark-delete-test"),
        "deleted ConfigMap should no longer be listed"
    );
    Ok(())
}

#[tokio::test]
async fn live_generic_catalog_reads_any_object() -> Result<()> {
    if skip() {
        return Ok(());
    }
    let client = KubeClient::new();
    client.connect().await?;

    let types = client.discover_api_types().await?;
    assert!(
        types
            .first()
            .is_some_and(|api_type| api_type.group.is_empty()),
        "core types should sort first"
    );
    assert!(
        types.iter().any(|api_type| api_type.kind == "Pod"),
        "discovery should expose Pod"
    );
    assert!(
        types
            .iter()
            .any(|api_type| api_type.kind == "PodDisruptionBudget"),
        "discovery should expose policy resources"
    );
    assert!(
        types
            .iter()
            .any(|api_type| api_type.kind == "CustomResourceDefinition"),
        "discovery should expose CRDs"
    );

    let pod_type = types
        .iter()
        .find(|api_type| api_type.kind == "Pod")
        .expect("Pod should be discoverable");
    let pods = client.list_api_type_objects(pod_type, None).await?;
    if let Some(pod) = pods.first() {
        let yaml = client
            .api_object_yaml(pod_type, pod.namespace.as_deref(), &pod.name)
            .await?;
        assert!(yaml.contains("kind: Pod"));
        assert!(yaml.contains("apiVersion: v1"));
    }
    Ok(())
}

#[tokio::test]
async fn live_yaml_and_command_helpers_stay_consistent() -> Result<()> {
    if skip() {
        return Ok(());
    }
    // Pure helpers are also exercised here so a single command verifies the
    // utilities the UI depends on.
    assert_eq!(split_yaml_documents("a: 1\n---\nb: 2").len(), 2);
    assert_eq!(
        split_command_line("sh -c 'echo hi'"),
        vec!["sh".to_string(), "-c".to_string(), "echo hi".to_string()]
    );
    Ok(())
}

//! Clean YAML rendering for copy/export in the inspector.
use crate::kubernetes::{KubeClient, ResourceItem, ResourceKind};
use serde_json::Value;

/// Render a manifest intended for copying or exporting: no status, no
/// server-managed metadata, no server-assigned Service addresses and no
/// last-apply annotation noise.
pub fn clean_resource_yaml(resource: &ResourceItem) -> Result<String, String> {
    let editable = KubeClient::editable_yaml(resource).map_err(|error| error.to_string())?;
    let mut value: Value = serde_yaml::from_str(&editable).map_err(|error| error.to_string())?;
    clean_value(&mut value, &resource.kind);
    let yaml = serde_yaml::to_string(&value).map_err(|error| error.to_string())?;
    Ok(yaml.trim_start_matches("---\n").trim_end().to_string() + "\n")
}

fn clean_value(value: &mut Value, kind: &ResourceKind) {
    let Some(object) = value.as_object_mut() else {
        return;
    };
    object.remove("status");
    if let Some(metadata) = object.get_mut("metadata").and_then(Value::as_object_mut) {
        clean_metadata(metadata);
    }
    if let Some(spec) = object.get_mut("spec").and_then(Value::as_object_mut) {
        if *kind == ResourceKind::Service {
            for field in [
                "clusterIP",
                "clusterIPs",
                "ipFamilies",
                "ipFamilyPolicy",
                "healthCheckNodePort",
            ] {
                spec.remove(field);
            }
        }
        if let Some(template_metadata) = spec
            .get_mut("template")
            .and_then(|template| template.get_mut("metadata"))
            .and_then(Value::as_object_mut)
        {
            template_metadata.remove("creationTimestamp");
        }
        if *kind == ResourceKind::CronJob {
            if let Some(template_metadata) = spec
                .get_mut("jobTemplate")
                .and_then(|job| job.get_mut("spec"))
                .and_then(|spec| spec.get_mut("template"))
                .and_then(|template| template.get_mut("metadata"))
                .and_then(Value::as_object_mut)
            {
                template_metadata.remove("creationTimestamp");
            }
        }
        if *kind == ResourceKind::PersistentVolumeClaim {
            spec.remove("volumeName");
        }
    }
}

fn clean_metadata(metadata: &mut serde_json::Map<String, Value>) {
    for field in [
        "managedFields",
        "resourceVersion",
        "uid",
        "creationTimestamp",
        "generation",
        "selfLink",
        "deletionTimestamp",
        "deletionGracePeriodSeconds",
    ] {
        metadata.remove(field);
    }
    if let Some(annotations) = metadata
        .get_mut("annotations")
        .and_then(Value::as_object_mut)
    {
        for key in [
            "kubectl.kubernetes.io/last-applied-configuration",
            "deployment.kubernetes.io/revision",
            "kubectl.kubernetes.io/restartedAt",
        ] {
            annotations.remove(key);
        }
        if annotations.is_empty() {
            metadata.remove("annotations");
        }
    }
    if metadata
        .get("labels")
        .and_then(Value::as_object)
        .is_some_and(|labels| labels.is_empty())
    {
        metadata.remove("labels");
    }
}

/// Suggested filename for an exported manifest.
pub fn export_filename(resource: &ResourceItem) -> String {
    let kind = match resource.kind {
        ResourceKind::CustomResourceDefinition => "crd".to_string(),
        _ => resource.kind.group_version_kind().2.to_lowercase(),
    };
    let clean = |value: &str| -> String {
        value
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '-'
                }
            })
            .collect()
    };
    match resource.namespace.as_deref().filter(|ns| !ns.is_empty()) {
        Some(namespace) => format!(
            "{}-{}-{}.yaml",
            kind,
            clean(&resource.name),
            clean(namespace)
        ),
        None => format!("{}-{}.yaml", kind, clean(&resource.name)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn strips_server_managed_fields_and_noise() {
        let resource = ResourceItem {
            kind: ResourceKind::Deployment,
            name: "web".into(),
            namespace: Some("prod".into()),
            status: "1/1".into(),
            age: "2d".into(),
            restart_count: None,
            node_name: None,
            pod_ip: None,
            metadata: json!({
                "apiVersion": "apps/v1",
                "kind": "Deployment",
                "metadata": {
                    "name": "web",
                    "namespace": "prod",
                    "uid": "abc",
                    "resourceVersion": "42",
                    "generation": 3,
                    "creationTimestamp": "2026-01-01T00:00:00Z",
                    "managedFields": [{"manager": "kubectl"}],
                    "annotations": {
                        "kubectl.kubernetes.io/last-applied-configuration": "{}",
                        "team": "payments"
                    },
                    "labels": {}
                },
                "spec": {
                    "replicas": 2,
                    "template": {
                        "metadata": {"creationTimestamp": null, "labels": {"app": "web"}},
                        "spec": {"containers": [{"name": "web", "image": "nginx:1.27"}]}
                    }
                },
                "status": {"readyReplicas": 2}
            }),
        };
        let yaml = clean_resource_yaml(&resource).unwrap();
        assert!(yaml.contains("kind: Deployment"));
        assert!(yaml.contains("replicas: 2"));
        assert!(yaml.contains("team: payments"));
        for forbidden in [
            "status:",
            "managedFields",
            "resourceVersion",
            "uid:",
            "creationTimestamp",
            "generation:",
            "last-applied",
            "labels: {}",
        ] {
            assert!(
                !yaml.contains(forbidden),
                "clean YAML still contains {forbidden}:\n{yaml}"
            );
        }
    }

    #[test]
    fn strips_service_cluster_ip() {
        let resource = ResourceItem {
            kind: ResourceKind::Service,
            name: "web".into(),
            namespace: Some("prod".into()),
            status: "ClusterIP".into(),
            age: "1h".into(),
            restart_count: None,
            node_name: None,
            pod_ip: None,
            metadata: json!({
                "apiVersion": "v1",
                "kind": "Service",
                "metadata": {"name": "web", "namespace": "prod"},
                "spec": {
                    "clusterIP": "10.0.0.1",
                    "clusterIPs": ["10.0.0.1"],
                    "ipFamilies": ["IPv4"],
                    "ipFamilyPolicy": "SingleStack",
                    "ports": [{"port": 80}]
                }
            }),
        };
        let yaml = clean_resource_yaml(&resource).unwrap();
        assert!(!yaml.contains("clusterIP"));
        assert!(yaml.contains("port: 80"));
    }

    #[test]
    fn export_filenames_include_kind_name_and_namespace() {
        let mut resource = ResourceItem {
            kind: ResourceKind::Deployment,
            name: "web".into(),
            namespace: Some("prod".into()),
            status: String::new(),
            age: String::new(),
            restart_count: None,
            node_name: None,
            pod_ip: None,
            metadata: Value::Null,
        };
        assert_eq!(export_filename(&resource), "deployment-web-prod.yaml");
        resource.namespace = None;
        assert_eq!(export_filename(&resource), "deployment-web.yaml");
    }
}

//! Resource reference extraction used by Cmd+Click navigation.
use crate::kubernetes::{ResourceItem, ResourceKind};
use serde_json::Value;
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ResourceRef {
    pub kind: ResourceKind,
    pub name: String,
    pub namespace: Option<String>,
}

impl ResourceRef {
    pub fn qualified_name(&self) -> String {
        match &self.namespace {
            Some(namespace) if !namespace.is_empty() => format!("{namespace}/{}", self.name),
            _ => self.name.clone(),
        }
    }
}

/// Map a Kubernetes kind string (singular or plural, any case) to a resource
/// kind KubeSpark can navigate to.
pub fn kind_from_k8s_name(raw: &str) -> Option<ResourceKind> {
    let normalized = raw.trim().to_lowercase().replace(['-', '_', ' '], "");
    let singular = if let Some(stem) = normalized.strip_suffix("ies") {
        format!("{stem}y")
    } else if let Some(stem) = normalized.strip_suffix("sses") {
        format!("{stem}ss")
    } else {
        normalized
            .strip_suffix('s')
            .unwrap_or(&normalized)
            .to_string()
    };
    let kind = match singular.as_str() {
        "namespace" => ResourceKind::Namespace,
        "pod" | "po" => ResourceKind::Pod,
        "deployment" | "deploy" => ResourceKind::Deployment,
        "statefulset" | "sts" => ResourceKind::StatefulSet,
        "daemonset" | "ds" => ResourceKind::DaemonSet,
        "replicaset" | "rs" => ResourceKind::ReplicaSet,
        "service" | "svc" => ResourceKind::Service,
        "job" => ResourceKind::Job,
        "cronjob" | "cj" => ResourceKind::CronJob,
        "configmap" | "cm" => ResourceKind::ConfigMap,
        "secret" => ResourceKind::Secret,
        "ingress" | "ing" => ResourceKind::Ingress,
        "persistentvolume" | "pv" => ResourceKind::PersistentVolume,
        "persistentvolumeclaim" | "pvc" => ResourceKind::PersistentVolumeClaim,
        "node" | "no" => ResourceKind::Node,
        "serviceaccount" | "sa" => ResourceKind::ServiceAccount,
        "role" => ResourceKind::Role,
        "rolebinding" => ResourceKind::RoleBinding,
        "clusterrole" => ResourceKind::ClusterRole,
        "clusterrolebinding" => ResourceKind::ClusterRoleBinding,
        "networkpolicy" | "netpol" => ResourceKind::NetworkPolicy,
        "storageclass" | "sc" => ResourceKind::StorageClass,
        "horizontalpodautoscaler" | "hpa" => ResourceKind::HorizontalPodAutoscaler,
        "poddisruptionbudget" | "pdb" => ResourceKind::PodDisruptionBudget,
        "event" | "ev" => ResourceKind::Event,
        "customresourcedefinition" | "crd" => ResourceKind::CustomResourceDefinition,
        _ => return None,
    };
    Some(kind)
}

/// Extract every Kubernetes object this resource references, across pod specs,
/// volumes, env vars, ingress backends, RBAC bindings, HPA targets, owner
/// references and events.
pub fn extract_references(resource: &ResourceItem) -> Vec<ResourceRef> {
    let mut refs = Vec::new();
    let mut seen = HashSet::new();
    let default_namespace = resource.namespace.clone();

    walk(
        &resource.metadata,
        default_namespace.as_deref(),
        &mut refs,
        &mut seen,
    );

    let self_key = (
        resource.kind.clone(),
        resource.name.clone(),
        default_namespace,
    );
    refs.retain(|reference| {
        let key = (
            reference.kind.clone(),
            reference.name.clone(),
            reference.namespace.clone(),
        );
        key != self_key && !reference.name.is_empty()
    });
    refs
}

fn push_ref(
    kind: ResourceKind,
    name: &str,
    namespace: Option<&str>,
    default_namespace: Option<&str>,
    refs: &mut Vec<ResourceRef>,
    seen: &mut HashSet<(ResourceKind, String, Option<String>)>,
) {
    let name = name.trim();
    if name.is_empty() {
        return;
    }
    let namespace = if kind.is_namespaced() {
        namespace
            .filter(|ns| !ns.is_empty())
            .map(str::to_string)
            .or_else(|| {
                default_namespace
                    .filter(|ns| !ns.is_empty())
                    .map(str::to_string)
            })
    } else {
        None
    };
    let key = (kind.clone(), name.to_string(), namespace.clone());
    if seen.insert(key) {
        refs.push(ResourceRef {
            kind,
            name: name.to_string(),
            namespace,
        });
    }
}

fn walk(
    value: &Value,
    default_namespace: Option<&str>,
    refs: &mut Vec<ResourceRef>,
    seen: &mut HashSet<(ResourceKind, String, Option<String>)>,
) {
    match value {
        Value::Array(items) => {
            for item in items {
                walk(item, default_namespace, refs, seen);
            }
        }
        Value::Object(map) => {
            if let Some(array) = map.get("ownerReferences").and_then(Value::as_array) {
                for owner in array {
                    if let (Some(kind), Some(name)) = (
                        owner.get("kind").and_then(Value::as_str),
                        owner.get("name").and_then(Value::as_str),
                    ) {
                        if let Some(kind) = kind_from_k8s_name(kind) {
                            push_ref(
                                kind,
                                name,
                                owner.get("namespace").and_then(Value::as_str),
                                default_namespace,
                                refs,
                                seen,
                            );
                        }
                    }
                }
            }
            if let Some(involved) = map.get("involvedObject") {
                if let (Some(kind), Some(name)) = (
                    involved.get("kind").and_then(Value::as_str),
                    involved.get("name").and_then(Value::as_str),
                ) {
                    if let Some(kind) = kind_from_k8s_name(kind) {
                        push_ref(
                            kind,
                            name,
                            involved.get("namespace").and_then(Value::as_str),
                            default_namespace,
                            refs,
                            seen,
                        );
                    }
                }
            }
            for key in ["scaleTargetRef", "roleRef"] {
                if let Some(target) = map.get(key) {
                    if let (Some(kind), Some(name)) = (
                        target.get("kind").and_then(Value::as_str),
                        target.get("name").and_then(Value::as_str),
                    ) {
                        if let Some(kind) = kind_from_k8s_name(kind) {
                            push_ref(kind, name, None, default_namespace, refs, seen);
                        }
                    }
                }
            }
            if let Some(subjects) = map.get("subjects").and_then(Value::as_array) {
                for subject in subjects {
                    let kind = subject
                        .get("kind")
                        .and_then(Value::as_str)
                        .and_then(kind_from_k8s_name);
                    if let (Some(kind), Some(name)) =
                        (kind, subject.get("name").and_then(Value::as_str))
                    {
                        push_ref(
                            kind,
                            name,
                            subject.get("namespace").and_then(Value::as_str),
                            default_namespace,
                            refs,
                            seen,
                        );
                    }
                }
            }

            // Workload-to-config and workload-to-storage references.
            for key in ["configMapRef", "configMapKeyRef"] {
                if let Some(name) = map
                    .get(key)
                    .and_then(|v| v.get("name"))
                    .and_then(Value::as_str)
                {
                    push_ref(
                        ResourceKind::ConfigMap,
                        name,
                        None,
                        default_namespace,
                        refs,
                        seen,
                    );
                }
            }
            for key in ["secretRef", "secretKeyRef"] {
                if let Some(name) = map
                    .get(key)
                    .and_then(|v| v.get("name"))
                    .and_then(Value::as_str)
                {
                    push_ref(
                        ResourceKind::Secret,
                        name,
                        None,
                        default_namespace,
                        refs,
                        seen,
                    );
                }
            }
            if let Some(config_map) = map.get("configMap") {
                if let Some(name) = config_map
                    .get("name")
                    .or_else(|| config_map.as_str().map(|_| config_map))
                    .and_then(Value::as_str)
                {
                    push_ref(
                        ResourceKind::ConfigMap,
                        name,
                        None,
                        default_namespace,
                        refs,
                        seen,
                    );
                }
            }
            if let Some(secret) = map.get("secret") {
                if let Some(name) = secret
                    .get("secretName")
                    .or_else(|| secret.get("name"))
                    .and_then(Value::as_str)
                {
                    push_ref(
                        ResourceKind::Secret,
                        name,
                        None,
                        default_namespace,
                        refs,
                        seen,
                    );
                }
            }
            if let Some(name) = map.get("secretName").and_then(Value::as_str) {
                push_ref(
                    ResourceKind::Secret,
                    name,
                    None,
                    default_namespace,
                    refs,
                    seen,
                );
            }
            if let Some(pvc) = map.get("persistentVolumeClaim") {
                if let Some(name) = pvc
                    .get("claimName")
                    .or_else(|| pvc.get("name"))
                    .and_then(Value::as_str)
                {
                    push_ref(
                        ResourceKind::PersistentVolumeClaim,
                        name,
                        None,
                        default_namespace,
                        refs,
                        seen,
                    );
                }
            }
            if let Some(claim) = map.get("claimRef") {
                if let Some(name) = claim.get("name").and_then(Value::as_str) {
                    push_ref(
                        ResourceKind::PersistentVolumeClaim,
                        name,
                        claim.get("namespace").and_then(Value::as_str),
                        default_namespace,
                        refs,
                        seen,
                    );
                }
            }
            if let Some(name) = map.get("serviceName").and_then(Value::as_str) {
                push_ref(
                    ResourceKind::Service,
                    name,
                    None,
                    default_namespace,
                    refs,
                    seen,
                );
            }
            for key in ["serviceAccountName", "serviceAccount"] {
                if let Some(name) = map.get(key).and_then(Value::as_str) {
                    push_ref(
                        ResourceKind::ServiceAccount,
                        name,
                        None,
                        default_namespace,
                        refs,
                        seen,
                    );
                }
            }
            if let Some(name) = map.get("nodeName").and_then(Value::as_str) {
                push_ref(
                    ResourceKind::Node,
                    name,
                    None,
                    default_namespace,
                    refs,
                    seen,
                );
            }
            if let Some(name) = map.get("storageClassName").and_then(Value::as_str) {
                push_ref(
                    ResourceKind::StorageClass,
                    name,
                    None,
                    default_namespace,
                    refs,
                    seen,
                );
            }
            if let Some(name) = map.get("volumeName").and_then(Value::as_str) {
                push_ref(
                    ResourceKind::PersistentVolume,
                    name,
                    None,
                    default_namespace,
                    refs,
                    seen,
                );
            }
            if let Some(secrets) = map.get("imagePullSecrets").and_then(Value::as_array) {
                for secret in secrets {
                    if let Some(name) = secret.get("name").and_then(Value::as_str) {
                        push_ref(
                            ResourceKind::Secret,
                            name,
                            None,
                            default_namespace,
                            refs,
                            seen,
                        );
                    }
                }
            }
            if let Some(secrets) = map.get("secrets").and_then(Value::as_array) {
                // ServiceAccount token/image pull secret references.
                for secret in secrets {
                    if let Some(name) = secret.get("name").and_then(Value::as_str) {
                        push_ref(
                            ResourceKind::Secret,
                            name,
                            None,
                            default_namespace,
                            refs,
                            seen,
                        );
                    }
                }
            }
            if let Some(backend) = map.get("backend") {
                if let Some(name) = backend
                    .get("service")
                    .and_then(|service| service.get("name"))
                    .and_then(Value::as_str)
                {
                    push_ref(
                        ResourceKind::Service,
                        name,
                        None,
                        default_namespace,
                        refs,
                        seen,
                    );
                }
            }
            if let Some(service) = map.get("service") {
                if let Some(name) = service.get("name").and_then(Value::as_str) {
                    push_ref(
                        ResourceKind::Service,
                        name,
                        None,
                        default_namespace,
                        refs,
                        seen,
                    );
                }
            }

            for (key, child) in map {
                if matches!(
                    key.as_str(),
                    "ownerReferences"
                        | "involvedObject"
                        | "scaleTargetRef"
                        | "roleRef"
                        | "subjects"
                        | "configMap"
                        | "secret"
                        | "configMapRef"
                        | "configMapKeyRef"
                        | "secretRef"
                        | "secretKeyRef"
                ) {
                    continue;
                }
                walk(child, default_namespace, refs, seen);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn resource(kind: ResourceKind, metadata: Value) -> ResourceItem {
        ResourceItem {
            kind,
            name: "web".into(),
            namespace: Some("prod".into()),
            status: "Running".into(),
            age: "1m".into(),
            restart_count: None,
            node_name: None,
            pod_ip: None,
            metadata,
        }
    }

    #[test]
    fn maps_kubernetes_kind_names() {
        assert_eq!(
            kind_from_k8s_name("Deployment"),
            Some(ResourceKind::Deployment)
        );
        assert_eq!(
            kind_from_k8s_name("configmaps"),
            Some(ResourceKind::ConfigMap)
        );
        assert_eq!(kind_from_k8s_name("svc"), Some(ResourceKind::Service));
        assert_eq!(kind_from_k8s_name("ingresses"), Some(ResourceKind::Ingress));
        assert_eq!(
            kind_from_k8s_name("networkpolicies"),
            Some(ResourceKind::NetworkPolicy)
        );
        assert_eq!(
            kind_from_k8s_name("storageclasses"),
            Some(ResourceKind::StorageClass)
        );
        assert_eq!(kind_from_k8s_name("UnknownKind"), None);
    }

    #[test]
    fn extracts_pod_config_secret_and_node_references() {
        let item = resource(
            ResourceKind::Pod,
            json!({
                "metadata": {"name": "web", "namespace": "prod"},
                "spec": {
                    "nodeName": "node-1",
                    "serviceAccountName": "web-sa",
                    "imagePullSecrets": [{"name": "regcred"}],
                    "volumes": [
                        {"name": "cfg", "configMap": {"name": "web-config"}},
                        {"name": "creds", "secret": {"secretName": "web-secret"}},
                        {"name": "data", "persistentVolumeClaim": {"claimName": "web-data"}}
                    ],
                    "containers": [{
                        "name": "app",
                        "envFrom": [{"configMapRef": {"name": "env-config"}}],
                        "env": [{"name": "TOKEN", "valueFrom": {"secretKeyRef": {"name": "api-token"}}}]
                    }]
                }
            }),
        );
        let refs = extract_references(&item);
        let names: Vec<(ResourceKind, String)> = refs
            .iter()
            .map(|r| (r.kind.clone(), r.name.clone()))
            .collect();
        assert!(names.contains(&(ResourceKind::Node, "node-1".into())));
        assert!(names.contains(&(ResourceKind::ServiceAccount, "web-sa".into())));
        assert!(names.contains(&(ResourceKind::Secret, "regcred".into())));
        assert!(names.contains(&(ResourceKind::ConfigMap, "web-config".into())));
        assert!(names.contains(&(ResourceKind::Secret, "web-secret".into())));
        assert!(names.contains(&(ResourceKind::PersistentVolumeClaim, "web-data".into())));
        assert!(names.contains(&(ResourceKind::ConfigMap, "env-config".into())));
        assert!(names.contains(&(ResourceKind::Secret, "api-token".into())));
        assert!(refs
            .iter()
            .all(|r| r.namespace.as_deref() == Some("prod") || r.kind == ResourceKind::Node));
    }

    #[test]
    fn extracts_owner_refs_ingress_and_event_targets() {
        let deploy = resource(
            ResourceKind::ReplicaSet,
            json!({
                "metadata": {
                    "name": "web-abc",
                    "namespace": "prod",
                    "ownerReferences": [{"kind": "Deployment", "name": "web"}]
                }
            }),
        );
        assert_eq!(
            extract_references(&deploy),
            vec![ResourceRef {
                kind: ResourceKind::Deployment,
                name: "web".into(),
                namespace: Some("prod".into())
            }]
        );

        let ingress = resource(
            ResourceKind::Ingress,
            json!({
                "metadata": {"name": "web", "namespace": "prod"},
                "spec": {
                    "tls": [{"secretName": "web-tls"}],
                    "rules": [{"http": {"paths": [{"backend": {"service": {"name": "web-svc"}}}]}}]
                }
            }),
        );
        let refs = extract_references(&ingress);
        assert!(refs
            .iter()
            .any(|r| r.kind == ResourceKind::Secret && r.name == "web-tls"));
        assert!(refs
            .iter()
            .any(|r| r.kind == ResourceKind::Service && r.name == "web-svc"));

        let event = resource(
            ResourceKind::Event,
            json!({
                "metadata": {"name": "ev"},
                "involvedObject": {"kind": "Pod", "name": "web", "namespace": "prod"}
            }),
        );
        assert_eq!(extract_references(&event)[0].kind, ResourceKind::Pod);
    }
}

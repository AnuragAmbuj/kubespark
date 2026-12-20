use crate::kubernetes::{ResourceItem, ResourceKind};
use serde_json::Value;

/// Returns a redacted copy of a resource item suitable for persistence.
/// Secrets are never returned. Noise fields that churn on every update and
/// literal container environment values are stripped so the content hash only
/// changes when meaningful state changes.
pub fn redact_resource_item(item: &ResourceItem) -> Option<ResourceItem> {
    if item.kind == ResourceKind::Secret {
        return None;
    }
    let mut item = item.clone();
    if !redact_resource_value(&mut item.metadata) {
        return None;
    }
    // Summary fields can mirror the resource; never leave an env value there.
    Some(item)
}

/// Redacts a raw Kubernetes resource JSON value in place. Returns false when
/// the value is a Secret (which must never be stored).
pub fn redact_resource_value(value: &mut Value) -> bool {
    if value
        .get("kind")
        .and_then(Value::as_str)
        .is_some_and(|kind| kind.eq_ignore_ascii_case("Secret"))
    {
        return false;
    }
    strip_noise(value);
    true
}

pub fn strip_noise(value: &mut Value) {
    if let Some(metadata) = value.get_mut("metadata").and_then(Value::as_object_mut) {
        metadata.remove("managedFields");
        metadata.remove("resourceVersion");
        metadata.remove("selfLink");
        if let Some(annotations) = metadata
            .get_mut("annotations")
            .and_then(Value::as_object_mut)
        {
            annotations.remove("kubectl.kubernetes.io/last-applied-configuration");
        }
    }

    if let Some(conditions) = value
        .pointer_mut("/status/conditions")
        .and_then(Value::as_array_mut)
    {
        for condition in conditions {
            if let Some(object) = condition.as_object_mut() {
                object.remove("lastHeartbeatTime");
            }
        }
    }

    // Strip container env literal values (keep names and valueFrom references)
    // across regular, init and ephemeral containers.
    for container_key in ["containers", "initContainers", "ephemeralContainers"] {
        if let Some(containers) = value
            .pointer_mut(&format!("/spec/{container_key}"))
            .and_then(Value::as_array_mut)
        {
            for container in containers {
                strip_container_env_values(container);
            }
        }
    }
    // Pod templates inside controllers.
    if let Some(template_spec) = value.pointer_mut("/spec/template/spec") {
        for container_key in ["containers", "initContainers", "ephemeralContainers"] {
            if let Some(containers) = template_spec
                .get_mut(container_key)
                .and_then(Value::as_array_mut)
            {
                for container in containers {
                    strip_container_env_values(container);
                }
            }
        }
    }
}

fn strip_container_env_values(container: &mut Value) {
    let Some(env) = container.get_mut("env").and_then(Value::as_array_mut) else {
        return;
    };
    for entry in env {
        if let Some(object) = entry.as_object_mut() {
            object.remove("value");
            if object.get("valueFrom").is_none() {
                // Keep only the key name; no literal value may survive.
                object.insert("valueFrom".to_string(), Value::Null);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kubernetes::ResourceKind;
    use serde_json::json;

    fn item(kind: ResourceKind, value: Value) -> ResourceItem {
        ResourceItem {
            kind,
            name: "p".into(),
            namespace: Some("default".into()),
            status: "Running".into(),
            age: "1m".into(),
            restart_count: None,
            node_name: None,
            pod_ip: None,
            metadata: value,
        }
    }

    #[test]
    fn secrets_are_never_returned() {
        let secret = item(
            ResourceKind::Secret,
            json!({"kind": "Secret", "metadata": {"name": "s"}, "data": {"password": "c2VjcmV0"}}),
        );
        assert!(redact_resource_item(&secret).is_none());
    }

    #[test]
    fn env_values_and_noise_are_stripped() {
        let pod = item(
            ResourceKind::Pod,
            json!({
                "kind": "Pod",
                "metadata": {"name": "p", "managedFields": [{"manager": "kubelet"}], "resourceVersion": "42"},
                "spec": {"containers": [{
                    "name": "app",
                    "env": [
                        {"name": "TOKEN", "value": "supersecret"},
                        {"name": "REF", "valueFrom": {"secretKeyRef": {"name": "s", "key": "k"}}}
                    ]
                }]},
                "status": {"conditions": [{"type": "Ready", "lastHeartbeatTime": "2026-01-01T00:00:00Z"}]}
            }),
        );
        let redacted = redact_resource_item(&pod).unwrap();
        let text = serde_json::to_string(&redacted.metadata).unwrap();
        assert!(!text.contains("supersecret"));
        assert!(!text.contains("managedFields"));
        assert!(!text.contains("resourceVersion"));
        assert!(!text.contains("lastHeartbeatTime"));
        assert!(text.contains("\"name\":\"TOKEN\""));
        assert!(text.contains("secretKeyRef"));
    }
}

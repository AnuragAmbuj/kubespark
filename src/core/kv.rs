//! ConfigMap/Secret key-value helpers and container image helpers.
use crate::kubernetes::{ResourceItem, ResourceKind};
use base64::Engine;
use serde_json::Value;
use std::collections::BTreeMap;

pub fn config_map_data(metadata: &Value) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    if let Some(data) = metadata.get("data").and_then(Value::as_object) {
        for (key, value) in data {
            let value = value
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| value.to_string());
            map.insert(key.clone(), value);
        }
    }
    if let Some(data) = metadata.get("binaryData").and_then(Value::as_object) {
        for (key, value) in data {
            if let Some(encoded) = value.as_str() {
                if let Ok(bytes) = decode_base64(encoded) {
                    if let Ok(text) = String::from_utf8(bytes) {
                        map.entry(key.clone()).or_insert(text);
                    }
                }
            }
        }
    }
    map
}

pub fn secret_data(metadata: &Value) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    if let Some(data) = metadata.get("data").and_then(Value::as_object) {
        for (key, value) in data {
            let decoded = value
                .as_str()
                .and_then(|encoded| decode_base64(encoded).ok())
                .and_then(|bytes| String::from_utf8(bytes).ok())
                .unwrap_or_else(|| value.as_str().unwrap_or_default().to_string());
            map.insert(key.clone(), decoded);
        }
    }
    if let Some(string_data) = metadata.get("stringData").and_then(Value::as_object) {
        for (key, value) in string_data {
            let value = value
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| value.to_string());
            map.insert(key.clone(), value);
        }
    }
    map
}

pub fn encode_secret_data(values: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    values
        .iter()
        .map(|(key, value)| {
            (
                key.clone(),
                base64::engine::general_purpose::STANDARD.encode(value.as_bytes()),
            )
        })
        .collect()
}

pub fn decode_base64(encoded: &str) -> Result<Vec<u8>, base64::DecodeError> {
    base64::engine::general_purpose::STANDARD.decode(encoded.trim())
}

pub fn data_for_resource(resource: &ResourceItem) -> BTreeMap<String, String> {
    match resource.kind {
        ResourceKind::ConfigMap => config_map_data(&resource.metadata),
        ResourceKind::Secret => secret_data(&resource.metadata),
        _ => BTreeMap::new(),
    }
}

/// The JSON pointer-style path (as segments) to the mutable container list.
pub fn container_list_path(kind: &ResourceKind) -> Option<Vec<&'static str>> {
    match kind {
        ResourceKind::Pod => Some(vec!["spec", "containers"]),
        ResourceKind::Deployment
        | ResourceKind::StatefulSet
        | ResourceKind::DaemonSet
        | ResourceKind::ReplicaSet => Some(vec!["spec", "template", "spec", "containers"]),
        ResourceKind::Job => Some(vec!["spec", "template", "spec", "containers"]),
        ResourceKind::CronJob => Some(vec![
            "spec",
            "jobTemplate",
            "spec",
            "template",
            "spec",
            "containers",
        ]),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContainerImage {
    pub name: String,
    pub image: String,
}

pub fn container_images(resource: &ResourceItem) -> Vec<ContainerImage> {
    let Some(path) = container_list_path(&resource.kind) else {
        return Vec::new();
    };
    let mut current = &resource.metadata;
    for segment in path {
        let Some(next) = current.get(segment) else {
            return Vec::new();
        };
        current = next;
    }
    let Some(containers) = current.as_array() else {
        return Vec::new();
    };
    containers
        .iter()
        .filter_map(|container| {
            Some(ContainerImage {
                name: container.get("name")?.as_str()?.to_string(),
                image: container
                    .get("image")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            })
        })
        .collect()
}

/// Build the strategic-merge patch body that updates a single container image.
pub fn image_patch_body(kind: &ResourceKind, container: &str, image: &str) -> Value {
    let containers = serde_json::json!([{ "name": container, "image": image }]);
    match kind {
        ResourceKind::Pod => serde_json::json!({ "spec": { "containers": containers } }),
        ResourceKind::Deployment
        | ResourceKind::StatefulSet
        | ResourceKind::DaemonSet
        | ResourceKind::ReplicaSet
        | ResourceKind::Job => {
            serde_json::json!({ "spec": { "template": { "spec": { "containers": containers } } } })
        }
        ResourceKind::CronJob => serde_json::json!({
            "spec": { "jobTemplate": { "spec": { "template": { "spec": { "containers": containers } } } } }
        }),
        _ => serde_json::json!({}),
    }
}

/// Build a merge patch that replaces ConfigMap/Secret data and deletes removed
/// keys explicitly (JSON merge patch only merges maps otherwise).
pub fn data_patch_body(
    is_secret: bool,
    values: &BTreeMap<String, String>,
    removed_keys: &[String],
) -> Value {
    let mut data = serde_json::Map::new();
    if is_secret {
        for (key, value) in encode_secret_data(values) {
            data.insert(key, Value::String(value));
        }
    } else {
        for (key, value) in values {
            data.insert(key.clone(), Value::String(value.clone()));
        }
    }
    for key in removed_keys {
        data.insert(key.clone(), Value::Null);
    }
    if is_secret {
        serde_json::json!({ "data": data, "stringData": null })
    } else {
        serde_json::json!({ "data": data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn decodes_and_encodes_secret_values() {
        let metadata = json!({
            "data": {
                "username": base64::engine::general_purpose::STANDARD.encode("admin"),
                "password": base64::engine::general_purpose::STANDARD.encode("s3cret"),
                "keep": "a2VlcA=="
            },
            "stringData": {"password": "override"}
        });
        let values = secret_data(&metadata);
        assert_eq!(values.get("username").map(String::as_str), Some("admin"));
        assert_eq!(values.get("password").map(String::as_str), Some("override"));
        assert_eq!(values.get("keep").map(String::as_str), Some("keep"));

        let encoded = encode_secret_data(&values);
        assert_eq!(
            decode_base64(encoded.get("username").unwrap()).unwrap(),
            b"admin"
        );
    }

    #[test]
    fn reads_config_map_data() {
        let values = config_map_data(&json!({"data": {"mode": "prod", "replicas": "3"}}));
        assert_eq!(values.get("mode").map(String::as_str), Some("prod"));
        assert_eq!(values.get("replicas").map(String::as_str), Some("3"));
    }

    #[test]
    fn reads_container_images_for_workloads() {
        let resource = ResourceItem {
            kind: ResourceKind::Deployment,
            name: "web".into(),
            namespace: Some("prod".into()),
            status: String::new(),
            age: String::new(),
            restart_count: None,
            node_name: None,
            pod_ip: None,
            metadata: json!({
                "spec": {"template": {"spec": {"containers": [
                    {"name": "app", "image": "nginx:1.27"},
                    {"name": "sidecar", "image": "envoy:1.30"}
                ]}}}
            }),
        };
        let images = container_images(&resource);
        assert_eq!(images.len(), 2);
        assert_eq!(
            images[0],
            ContainerImage {
                name: "app".into(),
                image: "nginx:1.27".into()
            }
        );
        let patch = image_patch_body(&resource.kind, "app", "nginx:1.28");
        assert_eq!(
            patch["spec"]["template"]["spec"]["containers"][0]["image"],
            "nginx:1.28"
        );
    }

    #[test]
    fn data_patch_deletes_removed_keys() {
        let mut values = BTreeMap::new();
        values.insert("a".to_string(), "b".to_string());
        let patch = data_patch_body(false, &values, &["old".to_string()]);
        assert_eq!(patch["data"]["a"], "b");
        assert!(patch["data"]["old"].is_null());

        let secret = data_patch_body(true, &values, &[]);
        assert_eq!(secret["data"]["a"], "Yg==");
        assert!(secret["stringData"].is_null());
    }
}

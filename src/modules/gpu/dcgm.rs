use crate::core::metrics_proxy::{parse_prometheus_text, MetricSample};
use k8s_openapi::api::core::v1::Pod;
use std::collections::BTreeMap;

pub const DCGM_EXPORTER_LABEL_NAME: &str = "app.kubernetes.io/name=dcgm-exporter";
pub const DCGM_EXPORTER_LABEL_APP: &str = "app=nvidia-dcgm-exporter";
pub const DEFAULT_DCGM_PORT: u16 = 9400;

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct DcgmGpuKey {
    pub node: String,
    pub gpu_id: String,
    pub gpu_i_id: Option<String>,
    pub gpu_i_profile: Option<String>,
    pub pod_namespace: Option<String>,
    pub pod_name: Option<String>,
    pub container: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DcgmGpuMetrics {
    pub key: DcgmGpuKey,
    pub gpu_util_pct: Option<f32>,
    pub fb_used_mib: Option<f32>,
    pub fb_free_mib: Option<f32>,
    pub temp_c: Option<f32>,
    pub power_w: Option<f32>,
    pub vram_pct: Option<f32>,
}

impl DcgmGpuMetrics {
    pub fn pod_key(&self) -> Option<(String, String)> {
        Some((
            self.key.pod_namespace.clone().unwrap_or_default(),
            self.key.pod_name.clone()?,
        ))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DcgmExporterTarget {
    pub namespace: String,
    pub pod: String,
    pub port: u16,
    pub path: String,
}

impl DcgmExporterTarget {
    pub fn metrics_path(&self) -> &str {
        if self.path.is_empty() {
            "metrics"
        } else {
            &self.path
        }
    }
}

fn label(labels: &BTreeMap<String, String>, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(value) = labels.get(*key) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn is_dcgm_exporter_pod(pod: &Pod) -> bool {
    let label_match = pod.metadata.labels.as_ref().is_some_and(|labels| {
        labels.get("app.kubernetes.io/name").map(String::as_str) == Some("dcgm-exporter")
            || labels.get("app").map(String::as_str) == Some("nvidia-dcgm-exporter")
    });
    if label_match {
        return true;
    }
    pod.spec.as_ref().is_some_and(|spec| {
        spec.containers.iter().any(|container| {
            container
                .image
                .as_deref()
                .is_some_and(|image| image.to_lowercase().contains("dcgm-exporter"))
        })
    })
}

fn dcgm_port_from_pod(pod: &Pod) -> u16 {
    pod.spec
        .as_ref()
        .and_then(|spec| {
            spec.containers.iter().find_map(|container| {
                container.ports.as_ref()?.iter().find_map(|port| {
                    if port.name.as_deref() == Some("metrics")
                        || port.container_port == i32::from(DEFAULT_DCGM_PORT)
                    {
                        (port.container_port > 0 && port.container_port <= i32::from(u16::MAX))
                            .then_some(port.container_port as u16)
                    } else {
                        None
                    }
                })
            })
        })
        .unwrap_or(DEFAULT_DCGM_PORT)
}

pub fn exporter_target_from_pod(pod: &Pod) -> Option<DcgmExporterTarget> {
    let phase = pod
        .status
        .as_ref()
        .and_then(|status| status.phase.as_deref());
    if phase != Some("Running") {
        return None;
    }
    if !is_dcgm_exporter_pod(pod) {
        return None;
    }
    Some(DcgmExporterTarget {
        namespace: pod
            .metadata
            .namespace
            .clone()
            .unwrap_or_else(|| "default".into()),
        pod: pod.metadata.name.clone()?,
        port: dcgm_port_from_pod(pod),
        path: "metrics".to_string(),
    })
}

pub fn discover_dcgm_targets(
    pods: &[Pod],
    fallback_namespace: Option<&str>,
) -> Vec<DcgmExporterTarget> {
    let mut targets: Vec<DcgmExporterTarget> = pods
        .iter()
        .filter(|pod| {
            fallback_namespace
                .is_none_or(|namespace| pod.metadata.namespace.as_deref() == Some(namespace))
                || pod.metadata.namespace.is_none()
        })
        .filter_map(exporter_target_from_pod)
        .collect();
    targets.sort_by(|a, b| a.namespace.cmp(&b.namespace).then(a.pod.cmp(&b.pod)));
    targets
}

fn sample_labels(sample: &MetricSample) -> BTreeMap<String, String> {
    sample
        .labels
        .iter()
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
}

fn join_key(
    labels: &BTreeMap<String, String>,
    exported_node: Option<&str>,
    exporter_node: Option<&str>,
) -> Option<DcgmGpuKey> {
    let node = label(labels, &["Hostname", "hostname"])
        .or_else(|| label(labels, &["node"]))
        .or_else(|| exporter_node.map(str::to_string))
        .or_else(|| exported_node.map(str::to_string))
        .unwrap_or_default();
    let gpu_id = label(labels, &["UUID", "gpu_id", "gpu"]).unwrap_or_default();
    if node.is_empty() && gpu_id.is_empty() {
        return None;
    }
    let gpu_i_id = label(labels, &["GPU_I_ID"]);
    let gpu_i_profile = label(labels, &["GPU_I_PROFILE"]);
    let pod_name = label(labels, &["exported_pod", "pod"]);
    let pod_namespace = label(labels, &["exported_namespace", "namespace"]);
    let container = label(labels, &["exported_container", "container"]);
    Some(DcgmGpuKey {
        node,
        gpu_id,
        gpu_i_id,
        gpu_i_profile,
        pod_namespace,
        pod_name,
        container,
    })
}

pub fn parse_dcgm_samples(text: &str, exporter_node: Option<&str>) -> Vec<DcgmGpuMetrics> {
    let samples = parse_prometheus_text(text);
    let mut groups: BTreeMap<DcgmGpuKey, DcgmGpuMetrics> = BTreeMap::new();
    for sample in &samples {
        let metric = match sample.name.as_str() {
            "DCGM_FI_DEV_GPU_UTIL"
            | "DCGM_FI_DEV_FB_USED"
            | "DCGM_FI_DEV_FB_FREE"
            | "DCGM_FI_DEV_GPU_TEMP"
            | "DCGM_FI_DEV_POWER_USAGE" => sample.name.as_str(),
            _ => continue,
        };
        if !sample.value.is_finite() {
            continue;
        }
        let labels = sample_labels(sample);
        let Some(key) = join_key(&labels, None, exporter_node) else {
            continue;
        };
        let entry = groups.entry(key.clone()).or_insert_with(|| DcgmGpuMetrics {
            key,
            ..Default::default()
        });
        let value = sample.value as f32;
        match metric {
            "DCGM_FI_DEV_GPU_UTIL" => entry.gpu_util_pct = Some(value),
            "DCGM_FI_DEV_FB_USED" => entry.fb_used_mib = Some(value),
            "DCGM_FI_DEV_FB_FREE" => entry.fb_free_mib = Some(value),
            "DCGM_FI_DEV_GPU_TEMP" => entry.temp_c = Some(value),
            "DCGM_FI_DEV_POWER_USAGE" => entry.power_w = Some(value),
            _ => {}
        }
    }
    for metrics in groups.values_mut() {
        metrics.vram_pct = match (metrics.fb_used_mib, metrics.fb_free_mib) {
            (Some(used), Some(free)) if used + free > 0.0 => Some(used / (used + free) * 100.0),
            _ => None,
        };
    }
    groups.into_values().collect()
}

pub fn join_dcgm_to_pod(metrics: &DcgmGpuMetrics) -> Option<(String, String)> {
    metrics.pod_key()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DCGM_FIXTURE: &str = r#"
# HELP DCGM_FI_DEV_GPU_UTIL GPU utilization
# TYPE DCGM_FI_DEV_GPU_UTIL gauge
DCGM_FI_DEV_GPU_UTIL{Hostname="node-a",UUID="GPU-111",exported_pod="vllm-0",exported_namespace="ml",exported_container="vllm"} 73
DCGM_FI_DEV_FB_USED{Hostname="node-a",UUID="GPU-111",exported_pod="vllm-0",exported_namespace="ml",exported_container="vllm"} 40960
DCGM_FI_DEV_FB_FREE{Hostname="node-a",UUID="GPU-111",exported_pod="vllm-0",exported_namespace="ml",exported_container="vllm"} 40960
DCGM_FI_DEV_GPU_TEMP{Hostname="node-a",UUID="GPU-111",exported_pod="vllm-0",exported_namespace="ml",exported_container="vllm"} 62
DCGM_FI_DEV_POWER_USAGE{Hostname="node-a",UUID="GPU-111",exported_pod="vllm-0",exported_namespace="ml",exported_container="vllm"} 310.5
DCGM_FI_DEV_GPU_UTIL{node="node-b",UUID="GPU-222",pod="",exported_pod="",namespace="ml",container="trainer"} 12
DCGM_FI_DEV_FB_USED{node="node-b",UUID="GPU-222",pod="",exported_pod="",namespace="ml",container="trainer"} 0
DCGM_FI_DEV_FB_FREE{node="node-b",UUID="GPU-222",pod="",exported_pod="",namespace="ml",container="trainer"} 0
DCGM_FI_DEV_GPU_UTIL{Hostname="node-c",UUID="GPU-333",pod="fallback-pod",namespace="ml",container="worker"} 5
"#;

    #[test]
    fn parses_dcgm_metrics_and_joins_pod_and_node_labels() {
        let metrics = parse_dcgm_samples(DCGM_FIXTURE, Some("dcgm-node"));
        assert_eq!(metrics.len(), 3);
        let first = metrics.iter().find(|m| m.key.gpu_id == "GPU-111").unwrap();
        assert_eq!(first.key.node, "node-a");
        assert_eq!(first.key.pod_name.as_deref(), Some("vllm-0"));
        assert_eq!(first.key.pod_namespace.as_deref(), Some("ml"));
        assert_eq!(first.key.container.as_deref(), Some("vllm"));
        assert_eq!(first.gpu_util_pct, Some(73.0));
        assert_eq!(first.vram_pct, Some(50.0));
        assert_eq!(first.temp_c, Some(62.0));
        assert_eq!(first.power_w, Some(310.5));

        // Empty exported_pod / pod labels are ignored, not treated as a pod.
        let second = metrics.iter().find(|m| m.key.gpu_id == "GPU-222").unwrap();
        assert_eq!(second.key.node, "node-b");
        assert_eq!(second.key.pod_name, None);
        assert_eq!(second.vram_pct, None);

        let third = metrics.iter().find(|m| m.key.gpu_id == "GPU-333").unwrap();
        assert_eq!(third.key.pod_name.as_deref(), Some("fallback-pod"));
    }

    #[test]
    fn node_falls_back_to_exporter_pod_node_name() {
        let metrics = parse_dcgm_samples(
            "DCGM_FI_DEV_GPU_UTIL{UUID=\"GPU-999\",pod=\"p\",namespace=\"ns\"} 8\n",
            Some("dcgm-daemonset-node"),
        );
        assert_eq!(metrics[0].key.node, "dcgm-daemonset-node");
        assert_eq!(metrics[0].gpu_util_pct, Some(8.0));
    }

    #[test]
    fn discovers_dcgm_exporter_pods_and_port() {
        let exporter: Pod = serde_json::from_value(serde_json::json!({
            "metadata": {
                "name": "dcgm-exporter-abc",
                "namespace": "monitoring",
                "labels": {"app.kubernetes.io/name": "dcgm-exporter"}
            },
            "spec": {
                "containers": [{
                    "name": "dcgm",
                    "image": "nvcr.io/nvidia/k8s/dcgm-exporter:3.3",
                    "ports": [{"name": "metrics", "containerPort": 9401}]
                }]
            },
            "status": {"phase": "Running"}
        }))
        .unwrap();
        let target = exporter_target_from_pod(&exporter).unwrap();
        assert_eq!(target.namespace, "monitoring");
        assert_eq!(target.pod, "dcgm-exporter-abc");
        assert_eq!(target.port, 9401);
        assert_eq!(target.metrics_path(), "metrics");
    }
}

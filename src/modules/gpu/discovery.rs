use k8s_openapi::api::core::v1::{Event, Node, Pod};
use k8s_openapi::apimachinery::pkg::api::resource::Quantity;
use serde_json::Value;
use std::collections::BTreeMap;

pub const NVIDIA_GPU: &str = "nvidia.com/gpu";
pub const NVIDIA_MIG_PREFIX: &str = "nvidia.com/mig-";
pub const AMD_GPU: &str = "amd.com/gpu";
pub const INTEL_I915: &str = "gpu.intel.com/i915";
pub const INTEL_XE: &str = "gpu.intel.com/xe";
pub const HABANA_GAUDI: &str = "habana.ai/gaudi";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AcceleratorVendor {
    Nvidia,
    Amd,
    Intel,
    Habana,
}

impl AcceleratorVendor {
    pub fn label(self) -> &'static str {
        match self {
            AcceleratorVendor::Nvidia => "NVIDIA",
            AcceleratorVendor::Amd => "AMD",
            AcceleratorVendor::Intel => "Intel",
            AcceleratorVendor::Habana => "Habana",
        }
    }
}

pub fn is_mig_resource(key: &str) -> bool {
    key.starts_with(NVIDIA_MIG_PREFIX)
}

pub fn classify_accelerator_resource(key: &str) -> Option<AcceleratorVendor> {
    match key {
        NVIDIA_GPU => Some(AcceleratorVendor::Nvidia),
        AMD_GPU => Some(AcceleratorVendor::Amd),
        INTEL_I915 | INTEL_XE => Some(AcceleratorVendor::Intel),
        HABANA_GAUDI => Some(AcceleratorVendor::Habana),
        _ if key.starts_with(NVIDIA_MIG_PREFIX) => Some(AcceleratorVendor::Nvidia),
        _ => None,
    }
}

pub fn parse_quantity_u64(value: &str) -> Option<u64> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(parsed) = trimmed.parse::<u64>() {
        return Some(parsed);
    }
    let suffixes: &[(&str, f64)] = &[
        ("Ki", 1024.0),
        ("Mi", 1024.0 * 1024.0),
        ("Gi", 1024.0 * 1024.0 * 1024.0),
        ("Ti", 1024.0_f64.powi(4)),
        ("k", 1e3),
        ("M", 1e6),
        ("G", 1e9),
        ("T", 1e12),
        ("m", 1e-3),
    ];
    for (suffix, multiplier) in suffixes {
        if let Some(prefix) = trimmed.strip_suffix(suffix) {
            if let Ok(base) = prefix.trim().parse::<f64>() {
                return Some((base * multiplier).round().max(0.0) as u64);
            }
        }
    }
    trimmed
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite() && *value >= 0.0)
        .map(|value| value.round() as u64)
}

fn sum_resources(resources: &BTreeMap<String, Quantity>) -> Vec<ExtendedResource> {
    resources
        .iter()
        .filter_map(|(key, quantity)| {
            let vendor = classify_accelerator_resource(key)?;
            let count = parse_quantity_u64(&quantity.0).unwrap_or(0);
            (count > 0).then_some(ExtendedResource {
                key: key.clone(),
                vendor,
                quantity: count,
            })
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtendedResource {
    pub key: String,
    pub vendor: AcceleratorVendor,
    pub quantity: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NodeGpuInfo {
    pub node_name: String,
    pub model: Option<String>,
    pub declared_count: Option<u32>,
    pub total_gpus: u64,
    pub vram_mib: Option<u64>,
    pub mig_strategy: Option<String>,
    pub time_slicing_replicas: Option<u32>,
    pub resources: Vec<ExtendedResource>,
    pub mig_profiles: Vec<String>,
}

impl NodeGpuInfo {
    pub fn has_time_slicing(&self) -> bool {
        self.time_slicing_replicas
            .is_some_and(|replicas| replicas > 1)
    }

    pub fn time_slicing_badge(&self) -> Option<String> {
        self.time_slicing_replicas
            .filter(|replicas| *replicas > 1)
            .map(|replicas| format!("Time-Sliced ({replicas}x)"))
    }
}

fn non_empty_label(labels: Option<&BTreeMap<String, String>>, keys: &[&str]) -> Option<String> {
    let labels = labels?;
    for key in keys {
        if let Some(value) = labels.get(*key).map(|value| value.trim()) {
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn parse_u32_label(labels: Option<&BTreeMap<String, String>>, key: &str) -> Option<u32> {
    labels?
        .get(key)
        .and_then(|value| value.trim().parse::<u32>().ok())
}

pub fn node_gpu_info(node: &Node) -> Option<NodeGpuInfo> {
    let labels = node.metadata.labels.as_ref();
    let capacity = node
        .status
        .as_ref()
        .and_then(|status| status.capacity.as_ref());
    let allocatable = node
        .status
        .as_ref()
        .and_then(|status| status.allocatable.as_ref());

    let mut resources = capacity.map(sum_resources).unwrap_or_default();
    if let Some(allocatable) = allocatable {
        for resource in sum_resources(allocatable) {
            if !resources
                .iter()
                .any(|existing| existing.key == resource.key)
            {
                resources.push(resource);
            }
        }
    }
    resources.sort_by(|a, b| a.key.cmp(&b.key));

    let declared_count = parse_u32_label(labels, "nvidia.com/gpu.count");
    let vram_mib = labels
        .and_then(|labels| labels.get("nvidia.com/gpu.memory"))
        .and_then(|value| parse_quantity_u64(value));
    let mig_strategy =
        non_empty_label(labels, &["nvidia.com/mig.strategy"]).map(|s| s.to_lowercase());
    let time_slicing_replicas =
        parse_u32_label(labels, "nvidia.com/gpu.replicas").filter(|replicas| *replicas > 1);
    let explicit_gpu_label = non_empty_label(
        labels,
        &[
            "nvidia.com/gpu.product",
            "accelerator",
            "cloud.google.com/gke-accelerator",
        ],
    );
    if resources.is_empty()
        && declared_count.is_none()
        && vram_mib.is_none()
        && mig_strategy.is_none()
        && explicit_gpu_label.is_none()
    {
        return None;
    }
    let model = non_empty_label(
        labels,
        &[
            "nvidia.com/gpu.product",
            "accelerator",
            "cloud.google.com/gke-accelerator",
            "node.kubernetes.io/instance-type",
        ],
    );

    let mig_profiles: Vec<String> = resources
        .iter()
        .filter(|resource| is_mig_resource(&resource.key))
        .map(|resource| resource.key.clone())
        .collect();
    let total_gpus: u64 = resources
        .iter()
        .filter(|resource| !is_mig_resource(&resource.key))
        .map(|resource| resource.quantity)
        .sum();
    let total_gpus = if total_gpus > 0 {
        total_gpus
    } else {
        declared_count.map(u64::from).unwrap_or(0)
    };

    Some(NodeGpuInfo {
        node_name: node.metadata.name.clone().unwrap_or_default(),
        model,
        declared_count,
        total_gpus,
        vram_mib,
        mig_strategy,
        time_slicing_replicas,
        resources,
        mig_profiles,
    })
}

pub fn discover_gpu_nodes(nodes: &[Node]) -> Vec<NodeGpuInfo> {
    nodes.iter().filter_map(node_gpu_info).collect()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PodGpuRequest {
    pub resources: BTreeMap<String, u64>,
    pub total_extended: u64,
    pub dra_claims: Vec<String>,
    pub node_name: Option<String>,
}

impl PodGpuRequest {
    pub fn requested_gpus(&self) -> u64 {
        self.total_extended.max(self.dra_claims.len() as u64)
    }

    pub fn has_gpu(&self) -> bool {
        self.requested_gpus() >= 1
    }

    pub fn gpu_count_for(&self, key: &str) -> u64 {
        self.resources.get(key).copied().unwrap_or(0)
    }
}

fn resource_quantity_for_container(
    container: &k8s_openapi::api::core::v1::Container,
    key: &str,
) -> u64 {
    let Some(resources) = container.resources.as_ref() else {
        return 0;
    };
    let requested = resources
        .requests
        .as_ref()
        .and_then(|map| map.get(key))
        .and_then(|q| parse_quantity_u64(&q.0));
    let limit = resources
        .limits
        .as_ref()
        .and_then(|map| map.get(key))
        .and_then(|q| parse_quantity_u64(&q.0));
    requested.or(limit).unwrap_or(0)
}

pub fn pod_gpu_request(pod: &Pod) -> PodGpuRequest {
    let mut request = PodGpuRequest::default();
    if let Some(spec) = pod.spec.as_ref() {
        for container in &spec.containers {
            let Some(resources) = container.resources.as_ref() else {
                continue;
            };
            let mut keys: Vec<String> = resources
                .requests
                .iter()
                .flat_map(|map| map.keys().cloned())
                .chain(resources.limits.iter().flat_map(|map| map.keys().cloned()))
                .filter(|key| classify_accelerator_resource(key).is_some())
                .collect();
            keys.sort();
            keys.dedup();
            for key in keys {
                let count = resource_quantity_for_container(container, &key);
                if count > 0 {
                    *request.resources.entry(key).or_default() += count;
                }
            }
        }
    }
    request.total_extended = request.resources.values().sum();
    request.node_name = pod.spec.as_ref().and_then(|spec| spec.node_name.clone());
    if request.dra_claims.is_empty() {
        request.dra_claims = pod_dra_claim_names(pod);
    }
    request
}

// ---------------------------------------------------------------------------
// Dynamic Resource Allocation (DRA)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DraVersion {
    V1,
    V1Beta2,
    V1Beta1,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraDeviceRef {
    pub driver: String,
    pub pool: String,
    pub device: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraAllocation {
    pub devices: Vec<DraDeviceRef>,
    pub config: Option<Value>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraResourceClaim {
    pub namespace: String,
    pub name: String,
    pub allocation: Option<DraAllocation>,
    pub reserved_for: Vec<String>,
    pub raw: Value,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraResourceSlice {
    pub name: String,
    pub driver: String,
    pub pool_name: String,
    pub node_name: Option<String>,
    pub devices: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraDeviceClass {
    pub name: String,
    pub driver: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedDraAllocation {
    pub claim_name: String,
    pub driver: String,
    pub pool: String,
    pub device: String,
    pub node_name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingDraDiagnosis {
    pub pod_name: String,
    pub namespace: String,
    pub claim_name: String,
    pub reserved_for: Vec<String>,
    pub events: Vec<String>,
}

fn string_field(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn parse_dra_allocation(value: &Value) -> Option<DraAllocation> {
    let allocation = value.get("status")?.get("allocation")?;
    if allocation.is_null() {
        return None;
    }
    let devices_value = allocation.get("devices")?.get("results")?.as_array()?;
    let devices: Vec<DraDeviceRef> = devices_value
        .iter()
        .filter_map(|result| {
            Some(DraDeviceRef {
                driver: string_field(result, "driver")?,
                pool: string_field(result, "pool")?,
                device: string_field(result, "device")?,
            })
        })
        .collect();
    Some(DraAllocation {
        devices,
        config: allocation
            .get("devices")
            .and_then(|devices| devices.get("config"))
            .cloned(),
    })
}

pub fn parse_dra_resource_claim(value: &Value) -> Option<DraResourceClaim> {
    let metadata = value.get("metadata")?;
    let name = string_field(metadata, "name")?;
    let namespace = string_field(metadata, "namespace").unwrap_or_else(|| "default".to_string());
    let allocation = parse_dra_allocation(value);
    let reserved_for = value
        .pointer("/status/reservedFor")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let resource =
                        string_field(item, "resource").unwrap_or_else(|| "resource".into());
                    let name = string_field(item, "name")?;
                    Some(format!("{resource}/{name}"))
                })
                .collect()
        })
        .unwrap_or_default();
    Some(DraResourceClaim {
        namespace,
        name,
        allocation,
        reserved_for,
        raw: value.clone(),
    })
}

pub fn parse_dra_resource_slice(value: &Value) -> Option<DraResourceSlice> {
    let metadata = value.get("metadata")?;
    let name = string_field(metadata, "name")?;
    let spec = value.get("spec")?;
    let driver = string_field(spec, "driver")?;
    let pool_name = spec
        .get("pool")
        .and_then(|pool| string_field(pool, "name"))
        .or_else(|| string_field(spec, "poolName"))
        .unwrap_or_default();
    let node_name = string_field(spec, "nodeName");
    let devices = spec
        .get("devices")
        .and_then(Value::as_array)
        .map(|devices| {
            devices
                .iter()
                .filter_map(|device| string_field(device, "name"))
                .collect()
        })
        .unwrap_or_default();
    Some(DraResourceSlice {
        name,
        driver,
        pool_name,
        node_name,
        devices,
    })
}

pub fn parse_dra_device_class(value: &Value) -> Option<DraDeviceClass> {
    let metadata = value.get("metadata")?;
    let name = string_field(metadata, "name")?;
    let spec = value.get("spec");
    let driver = spec.and_then(|spec| {
        string_field(spec, "driverName").or_else(|| {
            spec.get("selectors")
                .and_then(Value::as_array)
                .and_then(|selectors| selectors.first())
                .and_then(|selector| {
                    selector
                        .get("cel")
                        .and_then(|cel| cel.get("expression"))
                        .and_then(Value::as_str)
                        .and_then(|expr| {
                            expr.split("driver == \"")
                                .nth(1)
                                .and_then(|rest| rest.split('"').next())
                                .map(str::to_string)
                        })
                })
        })
    });
    Some(DraDeviceClass { name, driver })
}

fn pod_json(pod: &Pod) -> Option<Value> {
    serde_json::to_value(pod).ok()
}

pub fn pod_dra_claim_names(pod: &Pod) -> Vec<String> {
    let Some(value) = pod_json(pod) else {
        return Vec::new();
    };
    pod_dra_claim_names_from_value(&value)
}

pub fn pod_dra_claim_names_from_value(value: &Value) -> Vec<String> {
    let status_names: BTreeMap<String, String> = value
        .pointer("/status/resourceClaimStatuses")
        .and_then(Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .filter_map(|entry| {
                    let name = string_field(entry, "name")?;
                    let claim = string_field(entry, "resourceClaimName")?;
                    Some((name, claim))
                })
                .collect()
        })
        .unwrap_or_default();

    let mut names = Vec::new();
    if let Some(claims) = value
        .pointer("/spec/resourceClaims")
        .and_then(Value::as_array)
    {
        for claim in claims {
            let request_name = string_field(claim, "name");
            let resolved = request_name
                .as_ref()
                .and_then(|name| status_names.get(name).cloned())
                .or_else(|| string_field(claim, "resourceClaimName"));
            if let Some(resolved) = resolved {
                if !names.contains(&resolved) {
                    names.push(resolved);
                }
            }
        }
    }
    for claim in status_names.values() {
        if !names.contains(claim) {
            names.push(claim.clone());
        }
    }
    names
}

pub fn resolve_dra_allocations(
    pod: &Pod,
    claims: &[DraResourceClaim],
    slices: &[DraResourceSlice],
) -> Vec<ResolvedDraAllocation> {
    let namespace = pod.metadata.namespace.clone().unwrap_or_default();
    let mut resolved = Vec::new();
    for claim_name in pod_dra_claim_names(pod) {
        let Some(claim) = claims
            .iter()
            .find(|claim| claim.name == claim_name && claim.namespace == namespace)
        else {
            continue;
        };
        let Some(allocation) = &claim.allocation else {
            continue;
        };
        for device in &allocation.devices {
            let node_name = slices
                .iter()
                .find(|slice| slice.driver == device.driver && slice.pool_name == device.pool)
                .and_then(|slice| slice.node_name.clone());
            resolved.push(ResolvedDraAllocation {
                claim_name: claim_name.clone(),
                driver: device.driver.clone(),
                pool: device.pool.clone(),
                device: device.device.clone(),
                node_name,
            });
        }
    }
    resolved
}

pub fn diagnose_pending_dra(
    pod: &Pod,
    claims: &[DraResourceClaim],
    events: &[Event],
) -> Vec<PendingDraDiagnosis> {
    let phase = pod
        .status
        .as_ref()
        .and_then(|status| status.phase.as_deref());
    if phase != Some("Pending") {
        return Vec::new();
    }
    let pod_name = pod.metadata.name.clone().unwrap_or_default();
    let namespace = pod.metadata.namespace.clone().unwrap_or_default();
    let mut diagnoses = Vec::new();
    for claim_name in pod_dra_claim_names(pod) {
        let Some(claim) = claims.iter().find(|claim| claim.name == claim_name) else {
            continue;
        };
        if claim.allocation.is_some() {
            continue;
        }
        let claim_events: Vec<String> = events
            .iter()
            .filter(|event| {
                let involved = &event.involved_object;
                involved.kind.as_deref() == Some("ResourceClaim")
                    && involved.name.as_deref() == Some(claim.name.as_str())
                    && involved.namespace.as_deref() == Some(claim.namespace.as_str())
            })
            .map(|event| {
                let reason = event.reason.clone().unwrap_or_default();
                let message = event.message.clone().unwrap_or_default();
                if reason.is_empty() {
                    message
                } else {
                    format!("{reason}: {message}")
                }
            })
            .collect();
        diagnoses.push(PendingDraDiagnosis {
            pod_name: pod_name.clone(),
            namespace: namespace.clone(),
            claim_name,
            reserved_for: claim.reserved_for.clone(),
            events: claim_events,
        });
    }
    diagnoses
}

#[cfg(test)]
mod tests {
    use super::*;
    use k8s_openapi::api::core::v1::Node;

    fn node(json: Value) -> Node {
        serde_json::from_value(json).unwrap()
    }

    fn pod(json: Value) -> Pod {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn recognizes_extended_accelerator_resources() {
        assert_eq!(
            classify_accelerator_resource("nvidia.com/gpu"),
            Some(AcceleratorVendor::Nvidia)
        );
        assert_eq!(
            classify_accelerator_resource("nvidia.com/mig-1g.10gb"),
            Some(AcceleratorVendor::Nvidia)
        );
        assert_eq!(
            classify_accelerator_resource("amd.com/gpu"),
            Some(AcceleratorVendor::Amd)
        );
        assert_eq!(
            classify_accelerator_resource("gpu.intel.com/xe"),
            Some(AcceleratorVendor::Intel)
        );
        assert_eq!(
            classify_accelerator_resource("habana.ai/gaudi"),
            Some(AcceleratorVendor::Habana)
        );
        assert_eq!(classify_accelerator_resource("cpu"), None);
    }

    #[test]
    fn node_gpu_info_reads_labels_capacity_and_time_slicing() {
        let n = node(serde_json::json!({
            "metadata": {
                "name": "gpu-a",
                "labels": {
                    "nvidia.com/gpu.product": "NVIDIA-H100-80GB-HBM3",
                    "nvidia.com/gpu.count": "4",
                    "nvidia.com/gpu.memory": "81559",
                    "nvidia.com/mig.strategy": "mixed",
                    "nvidia.com/gpu.replicas": "2"
                }
            },
            "status": {
                "capacity": {
                    "nvidia.com/gpu": "4",
                    "nvidia.com/mig-1g.10gb": "8",
                    "cpu": "64"
                }
            }
        }));
        let info = node_gpu_info(&n).unwrap();
        assert_eq!(info.node_name, "gpu-a");
        assert_eq!(info.model.as_deref(), Some("NVIDIA-H100-80GB-HBM3"));
        assert_eq!(info.declared_count, Some(4));
        assert_eq!(info.total_gpus, 4);
        assert_eq!(info.vram_mib, Some(81559));
        assert_eq!(info.mig_strategy.as_deref(), Some("mixed"));
        assert_eq!(
            info.time_slicing_badge().as_deref(),
            Some("Time-Sliced (2x)")
        );
        assert_eq!(info.mig_profiles, vec!["nvidia.com/mig-1g.10gb"]);
    }

    #[test]
    fn cpu_only_node_has_no_gpu_info() {
        let n = node(serde_json::json!({
            "metadata": {"name": "cpu-a", "labels": {"node.kubernetes.io/instance-type": "m5.large"}},
            "status": {"capacity": {"cpu": "2"}}
        }));
        assert!(node_gpu_info(&n).is_none());
    }

    #[test]
    fn pod_gpu_request_sums_containers_and_respects_dra_claims() {
        let p = pod(serde_json::json!({
            "metadata": {"name": "trainer", "namespace": "ml"},
            "spec": {
                "nodeName": "gpu-a",
                "containers": [
                    {"name": "c1", "image": "img", "resources": {"limits": {"nvidia.com/gpu": "2"}}},
                    {"name": "c2", "image": "img", "resources": {"requests": {"nvidia.com/gpu": "1"}}}
                ],
                "resourceClaims": [
                    {"name": "gpu", "resourceClaimName": "claim-a"},
                    {"name": "template", "resourceClaimTemplateName": "tmpl"}
                ]
            },
            "status": {
                "resourceClaimStatuses": [
                    {"name": "template", "resourceClaimName": "claim-b"}
                ]
            }
        }));
        let request = pod_gpu_request(&p);
        assert_eq!(request.resources.get("nvidia.com/gpu"), Some(&3));
        assert_eq!(request.total_extended, 3);
        assert_eq!(request.dra_claims, vec!["claim-a", "claim-b"]);
        assert_eq!(request.requested_gpus(), 3);
    }

    #[test]
    fn dra_join_resolves_claim_to_slice_and_node_for_v1_and_v1beta1() {
        for version in ["v1", "v1beta1"] {
            let claim_json = serde_json::json!({
                "metadata": {"name": "claim-a", "namespace": "ml"},
                "status": {
                    "allocation": {
                        "devices": {
                            "results": [
                                {"driver": "gpu.nvidia.com", "pool": "gpu-a", "device": "gpu-0"}
                            ]
                        }
                    }
                }
            });
            let slice_json = serde_json::json!({
                "metadata": {"name": "slice-a"},
                "spec": {
                    "driver": "gpu.nvidia.com",
                    "pool": {"name": "gpu-a", "resourceSliceCount": 1},
                    "nodeName": "node-a",
                    "devices": [{"name": "gpu-0"}]
                }
            });
            let p = pod(serde_json::json!({
                "metadata": {"name": "work", "namespace": "ml"},
                "spec": {"containers": [{"name": "c", "image": "img"}]},
                "status": {"phase": "Pending"}
            }));
            let mut p_value = serde_json::to_value(&p).unwrap();
            p_value["spec"]["resourceClaims"] = serde_json::json!([
                {"name": "gpu", "resourceClaimName": "claim-a"}
            ]);
            let p = pod(p_value);
            let claim = parse_dra_resource_claim(&claim_json).unwrap();
            let slice = parse_dra_resource_slice(&slice_json).unwrap();
            assert_eq!(
                claim.allocation.as_ref().unwrap().devices.len(),
                1,
                "{version}"
            );
            let resolved = resolve_dra_allocations(&p, std::slice::from_ref(&claim), &[slice]);
            assert_eq!(resolved.len(), 1);
            assert_eq!(resolved[0].node_name.as_deref(), Some("node-a"));
            assert_eq!(resolved[0].device, "gpu-0");
        }
    }

    #[test]
    fn pending_dra_diagnosis_surfaces_reserved_for_and_events() {
        let claim_value = serde_json::json!({
            "metadata": {"name": "claim-a", "namespace": "ml"},
            "status": {
                "allocation": null,
                "reservedFor": [{"resource": "pods", "name": "work"}]
            }
        });
        let claim = parse_dra_resource_claim(&claim_value).unwrap();
        let p = pod(serde_json::json!({
            "metadata": {"name": "work", "namespace": "ml"},
            "spec": {
                "containers": [{"name": "c", "image": "img"}],
                "resourceClaims": [{"name": "gpu", "resourceClaimName": "claim-a"}]
            },
            "status": {"phase": "Pending"}
        }));
        let event: Event = serde_json::from_value(serde_json::json!({
            "metadata": {"name": "evt"},
            "involvedObject": {"kind": "ResourceClaim", "name": "claim-a", "namespace": "ml"},
            "reason": "FailedAllocation",
            "message": "no devices available"
        }))
        .unwrap();
        let diagnoses = diagnose_pending_dra(&p, &[claim], &[event]);
        assert_eq!(diagnoses.len(), 1);
        assert_eq!(diagnoses[0].claim_name, "claim-a");
        assert_eq!(diagnoses[0].reserved_for, vec!["pods/work"]);
        assert_eq!(
            diagnoses[0].events,
            vec!["FailedAllocation: no devices available"]
        );
    }
}

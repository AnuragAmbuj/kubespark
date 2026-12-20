use serde_json::Value;
use std::collections::BTreeMap;

fn parse_quantity_f64(value: &Value) -> Option<f64> {
    if let Some(number) = value.as_f64() {
        return number.is_finite().then_some(number);
    }
    let text = value.as_str()?.trim();
    if text.is_empty() {
        return None;
    }
    if let Ok(value) = text.parse::<f64>() {
        return value.is_finite().then_some(value);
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
        if let Some(prefix) = text.strip_suffix(suffix) {
            if let Ok(base) = prefix.trim().parse::<f64>() {
                return Some(base * multiplier);
            }
        }
    }
    None
}

fn field_string(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn resource_totals(value: Option<&Value>) -> BTreeMap<String, f64> {
    let mut totals = BTreeMap::new();
    let Some(entries) = value.and_then(Value::as_array) else {
        return totals;
    };
    for flavor in entries {
        let Some(resources) = flavor.get("resources").and_then(Value::as_array) else {
            continue;
        };
        for resource in resources {
            let Some(name) = field_string(resource, "name") else {
                continue;
            };
            let amount = resource
                .get("total")
                .or_else(|| resource.get("used"))
                .and_then(parse_quantity_f64)
                .unwrap_or(0.0);
            *totals.entry(name).or_insert(0.0) += amount;
        }
    }
    totals
}

fn parse_resource_map(value: Option<&Value>) -> BTreeMap<String, f64> {
    let mut map = BTreeMap::new();
    let Some(object) = value.and_then(Value::as_object) else {
        return map;
    };
    for (resource, raw) in object {
        if let Some(amount) = parse_quantity_f64(raw) {
            map.insert(resource.clone(), amount);
        } else if let Some(nested) = raw.as_object() {
            if let Some(amount) = nested
                .get("total")
                .or_else(|| nested.get("quantity"))
                .and_then(parse_quantity_f64)
            {
                map.insert(resource.clone(), amount);
            }
        }
    }
    map
}

#[derive(Clone, Debug, PartialEq)]
pub struct QuotaResource {
    pub name: String,
    pub nominal: f64,
    pub borrowing_limit: Option<f64>,
    pub reserved: f64,
    pub used: f64,
}

impl QuotaResource {
    pub fn borrowed(&self) -> f64 {
        (self.used - self.nominal).max(0.0)
    }

    pub fn available(&self) -> f64 {
        (self.nominal - self.reserved).max(0.0)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClusterQueueQuota {
    pub name: String,
    pub resources: Vec<QuotaResource>,
    pub pending_workloads: u64,
    pub conditions: Vec<WorkloadCondition>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkloadCondition {
    pub condition_type: String,
    pub status: String,
    pub reason: String,
    pub message: String,
}

fn parse_conditions(value: &Value) -> Vec<WorkloadCondition> {
    value
        .get("status")
        .and_then(|status| status.get("conditions"))
        .and_then(Value::as_array)
        .map(|conditions| {
            conditions
                .iter()
                .filter_map(|condition| {
                    let condition_type = field_string(condition, "type")?;
                    let status = field_string(condition, "status").unwrap_or_default();
                    let reason = field_string(condition, "reason").unwrap_or_default();
                    let message = field_string(condition, "message").unwrap_or_default();
                    Some(WorkloadCondition {
                        condition_type,
                        status,
                        reason,
                        message,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_kueue_cluster_queue(value: &Value) -> Option<ClusterQueueQuota> {
    let metadata = value.get("metadata")?;
    let name = field_string(metadata, "name")?;
    let spec = value.get("spec");
    let mut nominal: BTreeMap<String, f64> = BTreeMap::new();
    let mut borrowing: BTreeMap<String, f64> = BTreeMap::new();
    let mut has_borrowing: BTreeMap<String, bool> = BTreeMap::new();
    if let Some(groups) = spec
        .and_then(|spec| spec.get("resourceGroups"))
        .and_then(Value::as_array)
    {
        for group in groups {
            let Some(flavors) = group.get("flavors").and_then(Value::as_array) else {
                continue;
            };
            for flavor in flavors {
                let Some(resources) = flavor.get("resources").and_then(Value::as_array) else {
                    continue;
                };
                for resource in resources {
                    let Some(resource_name) = field_string(resource, "name") else {
                        continue;
                    };
                    if let Some(quota) = resource.get("nominalQuota").and_then(parse_quantity_f64) {
                        *nominal.entry(resource_name.clone()).or_insert(0.0) += quota;
                    }
                    if let Some(limit) = resource.get("borrowingLimit").and_then(parse_quantity_f64)
                    {
                        *borrowing.entry(resource_name.clone()).or_insert(0.0) += limit;
                        has_borrowing.insert(resource_name, true);
                    }
                }
            }
        }
    }
    let reserved = resource_totals(value.pointer("/status/flavorsReservation"));
    let used = resource_totals(value.pointer("/status/flavorsUsage"));
    let mut names: Vec<String> = nominal
        .keys()
        .chain(reserved.keys())
        .chain(used.keys())
        .cloned()
        .collect();
    names.sort();
    names.dedup();
    let resources = names
        .into_iter()
        .map(|resource| QuotaResource {
            nominal: nominal.get(&resource).copied().unwrap_or(0.0),
            borrowing_limit: has_borrowing
                .get(&resource)
                .copied()
                .unwrap_or(false)
                .then(|| borrowing.get(&resource).copied().unwrap_or(0.0)),
            reserved: reserved.get(&resource).copied().unwrap_or(0.0),
            used: used.get(&resource).copied().unwrap_or(0.0),
            name: resource,
        })
        .collect();
    let pending_workloads = value
        .pointer("/status/pendingWorkloads")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    Some(ClusterQueueQuota {
        name,
        resources,
        pending_workloads,
        conditions: parse_conditions(value),
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdmissionCheckInfo {
    pub name: String,
    pub state: String,
    pub message: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KueueWorkload {
    pub name: String,
    pub namespace: String,
    pub priority: Option<i64>,
    pub queue_name: Option<String>,
    pub admitted: bool,
    pub pending: bool,
    pub quota_reason: Option<String>,
    pub quota_message: Option<String>,
    pub admission_checks: Vec<AdmissionCheckInfo>,
    pub conditions: Vec<WorkloadCondition>,
}

pub fn parse_kueue_workload(value: &Value) -> Option<KueueWorkload> {
    let metadata = value.get("metadata")?;
    let name = field_string(metadata, "name")?;
    let namespace = field_string(metadata, "namespace").unwrap_or_else(|| "default".into());
    let conditions = parse_conditions(value);
    let admitted_condition = conditions
        .iter()
        .find(|condition| condition.condition_type == "Admitted");
    let admitted = admitted_condition.is_some_and(|condition| condition.status == "True");
    let pending = admitted_condition.is_some_and(|condition| condition.status != "True");
    let quota_condition = conditions
        .iter()
        .find(|condition| condition.condition_type == "QuotaReserved");
    let quota_reason = quota_condition
        .map(|condition| condition.reason.clone())
        .filter(|reason| !reason.is_empty());
    let quota_message = quota_condition
        .map(|condition| condition.message.clone())
        .filter(|message| !message.is_empty());
    let priority = value.pointer("/spec/priority").and_then(Value::as_i64);
    let queue_name = value
        .pointer("/spec/queueName")
        .and_then(Value::as_str)
        .map(str::to_string);
    let admission_checks = value
        .pointer("/status/admissionChecks")
        .and_then(Value::as_array)
        .map(|checks| {
            checks
                .iter()
                .filter_map(|check| {
                    let name = field_string(check, "name")?;
                    let state = field_string(check, "state").unwrap_or_default();
                    let message = field_string(check, "message");
                    Some(AdmissionCheckInfo {
                        name,
                        state,
                        message,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(KueueWorkload {
        name,
        namespace,
        priority,
        queue_name,
        admitted,
        pending,
        quota_reason,
        quota_message,
        admission_checks,
        conditions,
    })
}

pub fn pending_kueue_workloads(workloads: &[KueueWorkload]) -> Vec<&KueueWorkload> {
    let mut pending: Vec<&KueueWorkload> = workloads
        .iter()
        .filter(|workload| workload.pending)
        .collect();
    pending.sort_by(|a, b| {
        b.priority
            .unwrap_or_default()
            .cmp(&a.priority.unwrap_or_default())
            .then_with(|| a.namespace.cmp(&b.namespace))
            .then_with(|| a.name.cmp(&b.name))
    });
    pending
}

#[derive(Clone, Debug, PartialEq)]
pub struct VolcanoQueue {
    pub name: String,
    pub weight: Option<f64>,
    pub capability: BTreeMap<String, f64>,
    pub allocated: BTreeMap<String, f64>,
    pub pending: BTreeMap<String, f64>,
    pub running: BTreeMap<String, f64>,
}

pub fn parse_volcano_queue(value: &Value) -> Option<VolcanoQueue> {
    let metadata = value.get("metadata")?;
    let name = field_string(metadata, "name")?;
    Some(VolcanoQueue {
        name,
        weight: value.pointer("/spec/weight").and_then(parse_quantity_f64),
        capability: parse_resource_map(value.pointer("/spec/capability")),
        allocated: parse_resource_map(value.pointer("/status/allocated")),
        pending: parse_resource_map(value.pointer("/status/pending")),
        running: parse_resource_map(value.pointer("/status/running")),
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VolcanoPodGroup {
    pub name: String,
    pub namespace: String,
    pub phase: Option<String>,
    pub min_member: u32,
    pub conditions: Vec<WorkloadCondition>,
}

pub fn parse_volcano_pod_group(value: &Value) -> Option<VolcanoPodGroup> {
    let metadata = value.get("metadata")?;
    let name = field_string(metadata, "name")?;
    let namespace = field_string(metadata, "namespace").unwrap_or_else(|| "default".into());
    let phase = value
        .pointer("/status/phase")
        .and_then(Value::as_str)
        .map(str::to_string);
    let min_member = value
        .pointer("/spec/minMember")
        .and_then(|value| {
            value
                .as_u64()
                .or_else(|| value.as_str().and_then(|text| text.parse::<u64>().ok()))
        })
        .unwrap_or(0) as u32;
    Some(VolcanoPodGroup {
        name,
        namespace,
        phase,
        min_member,
        conditions: parse_conditions(value),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_kueue_cluster_queue_quota_and_usage() {
        let value = serde_json::json!({
            "metadata": {"name": "gpu-queue"},
            "spec": {
                "resourceGroups": [{
                    "coveredResources": ["cpu", "memory", "nvidia.com/gpu"],
                    "flavors": [{
                        "name": "h100",
                        "resources": [
                            {"name": "cpu", "nominalQuota": "100", "borrowingLimit": "50"},
                            {"name": "memory", "nominalQuota": "200Gi"},
                            {"name": "nvidia.com/gpu", "nominalQuota": "8"}
                        ]
                    }]
                }]
            },
            "status": {
                "pendingWorkloads": 2,
                "flavorsReservation": [{
                    "name": "h100",
                    "resources": [
                        {"name": "cpu", "total": "40"},
                        {"name": "nvidia.com/gpu", "total": "4"}
                    ]
                }],
                "flavorsUsage": [{
                    "name": "h100",
                    "resources": [
                        {"name": "cpu", "total": "60"},
                        {"name": "nvidia.com/gpu", "total": "8"}
                    ]
                }]
            }
        });
        let queue = parse_kueue_cluster_queue(&value).unwrap();
        assert_eq!(queue.name, "gpu-queue");
        assert_eq!(queue.pending_workloads, 2);
        let cpu = queue.resources.iter().find(|r| r.name == "cpu").unwrap();
        assert_eq!(cpu.nominal, 100.0);
        assert_eq!(cpu.borrowing_limit, Some(50.0));
        assert_eq!(cpu.reserved, 40.0);
        assert_eq!(cpu.used, 60.0);
        assert_eq!(cpu.borrowed(), 0.0);
        let memory = queue.resources.iter().find(|r| r.name == "memory").unwrap();
        assert!((memory.nominal - 200.0 * 1024.0 * 1024.0 * 1024.0).abs() < 1.0);
    }

    #[test]
    fn pending_kueue_workloads_keep_quota_reserved_reason_verbatim() {
        let value = serde_json::json!({
            "metadata": {"name": "job-1", "namespace": "ml"},
            "spec": {"priority": 100, "queueName": "user-queue"},
            "status": {
                "conditions": [
                    {"type": "Admitted", "status": "False", "reason": "Pending", "message": "not admitted"},
                    {"type": "QuotaReserved", "status": "False", "reason": "InsufficientQuota", "message": "Queue gpu-queue has insufficient quota for nvidia.com/gpu: requested 8, available 4"}
                ],
                "admissionChecks": [
                    {"name": "check-a", "state": "Pending", "message": "waiting for check-a"}
                ]
            }
        });
        let workload = parse_kueue_workload(&value).unwrap();
        assert!(workload.pending);
        assert!(!workload.admitted);
        assert_eq!(workload.priority, Some(100));
        assert_eq!(workload.queue_name.as_deref(), Some("user-queue"));
        assert_eq!(workload.quota_reason.as_deref(), Some("InsufficientQuota"));
        assert_eq!(
            workload.quota_message.as_deref(),
            Some("Queue gpu-queue has insufficient quota for nvidia.com/gpu: requested 8, available 4")
        );
        assert_eq!(workload.admission_checks.len(), 1);
        assert_eq!(workload.admission_checks[0].state, "Pending");
        assert_eq!(pending_kueue_workloads(&[workload]).len(), 1);
    }

    #[test]
    fn parses_volcano_queue_and_pod_group() {
        let queue_value = serde_json::json!({
            "metadata": {"name": "default"},
            "spec": {
                "weight": 5,
                "capability": {"nvidia.com/gpu": "8", "cpu": "32"}
            },
            "status": {
                "allocated": {"nvidia.com/gpu": "6"},
                "pending": {"nvidia.com/gpu": "2"},
                "running": {"nvidia.com/gpu": "6"}
            }
        });
        let queue = parse_volcano_queue(&queue_value).unwrap();
        assert_eq!(queue.weight, Some(5.0));
        assert_eq!(queue.capability.get("nvidia.com/gpu"), Some(&8.0));
        assert_eq!(queue.allocated.get("nvidia.com/gpu"), Some(&6.0));
        assert_eq!(queue.pending.get("cpu"), None);

        let pod_group_value = serde_json::json!({
            "metadata": {"name": "pg-1", "namespace": "ml"},
            "spec": {"minMember": 4},
            "status": {
                "phase": "Pending",
                "conditions": [{"type": "Unschedulable", "status": "True", "reason": "InsufficientResources", "message": "not enough GPUs"}]
            }
        });
        let group = parse_volcano_pod_group(&pod_group_value).unwrap();
        assert_eq!(group.min_member, 4);
        assert_eq!(group.phase.as_deref(), Some("Pending"));
        assert_eq!(group.conditions[0].reason, "InsufficientResources");
    }
}

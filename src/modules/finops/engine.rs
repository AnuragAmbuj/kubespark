use super::pricing::{
    mig_slice_weight, resolve_node_rate, NodeRate, PricingCatalog, PricingSource, Provider,
    RegionConfidence, GIB, HOURS_PER_MONTH,
};
use crate::kubernetes::admin::{parse_memory, PodMetric, PodResources};
use crate::modules::gpu::dcgm::DcgmGpuMetrics;
use crate::modules::gpu::discovery::pod_gpu_request;
use crate::modules::gpu::waste::IdleGpuPod;
use crate::settings::FinOpsSettings;
use k8s_openapi::api::core::v1::{Node, PersistentVolumeClaim, Pod};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Debug, Default)]
pub struct PodUsageSample {
    pub cpu_cores: f64,
    pub ram_gib: f64,
    pub gpu_util_pct: Option<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct NodeUsageSample {
    pub cpu_cores: f64,
    pub ram_gib: f64,
    pub gpu_util_pct: Option<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct FinOpsMetrics {
    pub pods: HashMap<String, PodUsageSample>,
    pub nodes: HashMap<String, NodeUsageSample>,
    pub idle_gpu_pods: HashSet<String>,
}

pub fn pod_key(namespace: Option<&str>, name: &str) -> String {
    match namespace.filter(|namespace| !namespace.is_empty()) {
        Some(namespace) => format!("{namespace}/{name}"),
        None => name.to_string(),
    }
}

impl FinOpsMetrics {
    pub fn from_live(
        pod_metrics: &[PodMetric],
        node_metrics: &[crate::kubernetes::admin::NodeMetric],
        dcgm: &[DcgmGpuMetrics],
        idle_gpu_pods: &[IdleGpuPod],
    ) -> Self {
        let mut metrics = Self::default();
        for metric in pod_metrics {
            let key = metric.key();
            let gpu_util = dcgm
                .iter()
                .filter(|row| {
                    row.key.pod_namespace.as_deref() == Some(metric.namespace.as_str())
                        && row.key.pod_name.as_deref() == Some(metric.name.as_str())
                })
                .filter_map(|row| row.gpu_util_pct)
                .max_by(|a, b| a.total_cmp(b))
                .map(f64::from);
            metrics.pods.insert(
                key,
                PodUsageSample {
                    cpu_cores: metric.cpu_millicores as f64 / 1000.0,
                    ram_gib: metric.memory_bytes as f64 / GIB,
                    gpu_util_pct: gpu_util,
                },
            );
        }
        for metric in node_metrics {
            let gpu_util = dcgm
                .iter()
                .filter(|row| row.key.node == metric.name)
                .filter_map(|row| row.gpu_util_pct)
                .max_by(|a, b| a.total_cmp(b))
                .map(f64::from);
            metrics.nodes.insert(
                metric.name.clone(),
                NodeUsageSample {
                    cpu_cores: metric.cpu_millicores as f64 / 1000.0,
                    ram_gib: metric.memory_bytes as f64 / GIB,
                    gpu_util_pct: gpu_util,
                },
            );
        }
        for idle in idle_gpu_pods {
            metrics
                .idle_gpu_pods
                .insert(format!("{}/{}", idle.namespace, idle.pod));
        }
        metrics
    }
}

#[derive(Clone, Debug)]
pub struct PodCost {
    pub namespace: String,
    pub name: String,
    pub uid: String,
    pub node_name: Option<String>,
    pub workload: String,
    pub running: bool,
    pub req_cpu_cores: f64,
    pub req_ram_gib: f64,
    pub req_gpu_units: f64,
    pub actual_cpu_cores: Option<f64>,
    pub actual_ram_gib: Option<f64>,
    pub gpu_util_pct: Option<f64>,
    pub idle_gpu: bool,
    pub reserved_hr: f64,
    pub active_hr: Option<f64>,
    pub waste_hr: Option<f64>,
    pub idle_gpu_waste_hr: f64,
    pub cpu_reserved_hr: f64,
    pub ram_reserved_hr: f64,
    pub gpu_reserved_hr: f64,
    pub pvc_reserved_hr: f64,
    pub monthly_reserved_usd: f64,
    pub monthly_waste_usd: Option<f64>,
    pub efficiency_pct: Option<f32>,
    pub unpriced: bool,
    pub pricing_source: PricingSource,
}

impl PodCost {
    pub fn key(&self) -> String {
        format!("{}/{}", self.namespace, self.name)
    }
}

#[derive(Clone, Debug)]
pub struct NodeCost {
    pub node_name: String,
    pub provider: Provider,
    pub region: String,
    pub region_confidence: RegionConfidence,
    pub instance_type: Option<String>,
    pub pricing_tier: String,
    pub pricing_source: PricingSource,
    pub unpriced: bool,
    pub gross_rate_hr: f64,
    pub net_rate_hr: f64,
    pub reserved_pods_hr: f64,
    pub slack_hr: f64,
    pub active_pods_hr: Option<f64>,
    pub efficiency_pct: Option<f32>,
    pub alloc_cpu_cores: f64,
    pub alloc_ram_gib: f64,
    pub alloc_gpu_units: f64,
    pub gpu_model: Option<String>,
    pub gpu_util_pct: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct NamespaceCost {
    pub namespace: String,
    pub reserved_hr: f64,
    pub active_hr: Option<f64>,
    pub waste_hr: Option<f64>,
    pub monthly_reserved_usd: f64,
    pub monthly_waste_usd: Option<f64>,
    pub pod_count: usize,
}

#[derive(Clone, Debug)]
pub struct WorkloadCost {
    pub namespace: String,
    pub workload: String,
    pub reserved_hr: f64,
    pub active_hr: Option<f64>,
    pub waste_hr: Option<f64>,
    pub monthly_reserved_usd: f64,
    pub monthly_waste_usd: Option<f64>,
    pub idle_gpu_waste_hr: f64,
    pub pod_names: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OrphanedPvc {
    pub namespace: String,
    pub name: String,
    pub storage_gib: f64,
    pub monthly_usd: f64,
}

#[derive(Clone, Debug, Default)]
pub struct ClusterCostSummary {
    pub total_node_hourly_usd: f64,
    pub total_gross_hourly_usd: f64,
    pub total_reserved_hourly_usd: f64,
    pub total_active_hourly_usd: f64,
    pub total_waste_hourly_usd: Option<f64>,
    pub total_idle_gpu_waste_hourly_usd: f64,
    pub unscheduled_slack_hourly_usd: f64,
    pub monthly_usd: f64,
    pub estimated_waste_monthly_usd: Option<f64>,
    pub waste_pct: Option<f32>,
    pub active_metrics_complete: bool,
    pub unpriced_nodes: usize,
    pub priced_nodes: usize,
    pub total_pods: usize,
    pub running_pods: usize,
}

impl ClusterCostSummary {
    pub fn all_unpriced(&self) -> bool {
        self.priced_nodes == 0 && self.unpriced_nodes > 0
    }
}

#[derive(Clone, Debug, Default)]
pub struct FinOpsSnapshot {
    pub catalog_updated: String,
    pub discount_pct: f32,
    pub nodes: Vec<NodeCost>,
    pub pods: Vec<PodCost>,
    pub cluster: ClusterCostSummary,
    pub namespaces: Vec<NamespaceCost>,
    pub workloads: Vec<WorkloadCost>,
    pub orphaned_pvcs: Vec<OrphanedPvc>,
}

impl FinOpsSnapshot {
    pub fn pod_cost(&self, namespace: &str, name: &str) -> Option<&PodCost> {
        self.pods
            .iter()
            .find(|pod| pod.namespace == namespace && pod.name == name)
    }

    pub fn node_cost(&self, node_name: &str) -> Option<&NodeCost> {
        self.nodes.iter().find(|node| node.node_name == node_name)
    }

    pub fn top_namespaces(&self, limit: usize) -> Vec<&NamespaceCost> {
        self.namespaces.iter().take(limit).collect()
    }

    pub fn top_waste_workloads(&self, limit: usize) -> Vec<&WorkloadCost> {
        let mut workloads: Vec<&WorkloadCost> = self.workloads.iter().collect();
        workloads.sort_by(|a, b| {
            b.monthly_waste_usd
                .unwrap_or(0.0)
                .total_cmp(&a.monthly_waste_usd.unwrap_or(0.0))
                .then_with(|| b.monthly_reserved_usd.total_cmp(&a.monthly_reserved_usd))
        });
        workloads.truncate(limit);
        workloads
    }
}

pub struct FinOpsEngine {
    pub catalog: PricingCatalog,
    pub settings: FinOpsSettings,
}

impl Default for FinOpsEngine {
    fn default() -> Self {
        Self {
            catalog: PricingCatalog::load_embedded(),
            settings: FinOpsSettings::default(),
        }
    }
}

impl FinOpsEngine {
    pub fn new(catalog: PricingCatalog, settings: FinOpsSettings) -> Self {
        Self { catalog, settings }
    }

    pub fn compute(
        &self,
        nodes: &[Node],
        pods: &[Pod],
        pvcs: &[PersistentVolumeClaim],
        metrics: Option<&FinOpsMetrics>,
    ) -> FinOpsSnapshot {
        let mut snapshot = FinOpsSnapshot {
            catalog_updated: self.catalog.updated.clone(),
            discount_pct: self.settings.discount_pct,
            ..Default::default()
        };

        let mut rates: BTreeMap<String, NodeRate> = BTreeMap::new();
        for node in nodes {
            let rate = resolve_node_rate(node, &self.catalog, &self.settings);
            if let Some(name) = node.metadata.name.clone() {
                rates.insert(name, rate);
            }
        }

        let pvcs_by_key: HashMap<(String, String), f64> = pvcs
            .iter()
            .filter_map(|pvc| {
                let namespace = pvc.metadata.namespace.clone().unwrap_or_default();
                let name = pvc.metadata.name.clone()?;
                let storage_gib = pvc
                    .status
                    .as_ref()
                    .and_then(|status| status.capacity.as_ref())
                    .and_then(|capacity| capacity.get("storage"))
                    .map(|quantity| parse_memory(&quantity.0) as f64 / GIB)
                    .unwrap_or_else(|| {
                        pvc.spec
                            .as_ref()
                            .and_then(|spec| spec.resources.as_ref())
                            .and_then(|resources| resources.requests.as_ref())
                            .and_then(|requests| requests.get("storage"))
                            .map(|quantity| parse_memory(&quantity.0) as f64 / GIB)
                            .unwrap_or(0.0)
                    });
                Some(((namespace, name), storage_gib))
            })
            .collect();

        let mut mounted_claims: HashSet<(String, String)> = HashSet::new();
        let mut pod_costs: Vec<PodCost> = Vec::new();
        let mut node_pod_reserved: HashMap<String, f64> = HashMap::new();
        let mut node_pod_active: HashMap<String, f64> = HashMap::new();
        let mut node_pods_with_missing_metrics: HashSet<String> = HashSet::new();
        let mut missing_active = false;

        for pod in pods {
            let namespace = pod.metadata.namespace.clone().unwrap_or_default();
            let name = pod.metadata.name.clone().unwrap_or_default();
            let uid = pod.metadata.uid.clone().unwrap_or_default();
            let node_name = pod.spec.as_ref().and_then(|spec| spec.node_name.clone());
            let phase = pod
                .status
                .as_ref()
                .and_then(|status| status.phase.as_deref())
                .unwrap_or("Unknown");
            let running = phase == "Running";

            let pvc_storage_gib = pod_pvc_storage_gib(pod, &pvcs_by_key, &mut mounted_claims);
            let pvc_reserved_hr =
                pvc_storage_gib * self.settings.storage_rate_per_gib_mo / HOURS_PER_MONTH;

            let resources = PodResources::from_pod(pod);
            let mut req_cpu_cores = resources.cpu_request_millicores.unwrap_or(0) as f64 / 1000.0;
            let mut req_ram_gib = resources.memory_request_bytes.unwrap_or(0) as f64 / GIB;
            let gpu_request = pod_gpu_request(pod);
            let req_gpu_units = effective_gpu_units(&gpu_request.resources);
            let key = format!("{namespace}/{name}");
            let usage = metrics.and_then(|metrics| metrics.pods.get(&key));
            let actual_cpu_cores = usage.map(|usage| usage.cpu_cores);
            let actual_ram_gib = usage.map(|usage| usage.ram_gib);
            let gpu_util_pct = usage.and_then(|usage| usage.gpu_util_pct);
            let idle_gpu = metrics.is_some_and(|metrics| metrics.idle_gpu_pods.contains(&key));

            if req_cpu_cores <= 0.0 {
                req_cpu_cores = actual_cpu_cores.unwrap_or(0.0);
            }
            if req_ram_gib <= 0.0 {
                req_ram_gib = actual_ram_gib.unwrap_or(0.0);
            }

            let rate = node_name.as_ref().and_then(|node| rates.get(node));
            let (
                p_cpu,
                p_ram,
                p_gpu,
                unpriced,
                pricing_source,
                cpu_reserved_hr,
                ram_reserved_hr,
                gpu_reserved_hr,
            ) = match rate {
                Some(rate) if running => (
                    rate.p_cpu_per_core_hr,
                    rate.p_ram_per_gib_hr,
                    rate.p_gpu_per_unit_hr,
                    rate.unpriced(),
                    rate.pricing_source,
                    req_cpu_cores * rate.p_cpu_per_core_hr,
                    req_ram_gib * rate.p_ram_per_gib_hr,
                    req_gpu_units * rate.p_gpu_per_unit_hr,
                ),
                Some(rate) => (
                    rate.p_cpu_per_core_hr,
                    rate.p_ram_per_gib_hr,
                    rate.p_gpu_per_unit_hr,
                    rate.unpriced(),
                    rate.pricing_source,
                    0.0,
                    0.0,
                    0.0,
                ),
                None => (0.0, 0.0, 0.0, true, PricingSource::Unpriced, 0.0, 0.0, 0.0),
            };
            let reserved_hr = cpu_reserved_hr + ram_reserved_hr + gpu_reserved_hr + pvc_reserved_hr;

            let active_hr = if !running || rate.is_none() || unpriced {
                if running && rate.is_some() && !unpriced {
                    None
                } else if !running {
                    Some(0.0)
                } else {
                    None
                }
            } else if actual_cpu_cores.is_some()
                && actual_ram_gib.is_some()
                && (req_gpu_units <= 0.0 || gpu_util_pct.is_some())
            {
                let actual_cpu = actual_cpu_cores.unwrap_or(0.0);
                let actual_ram = actual_ram_gib.unwrap_or(0.0);
                let gpu_active = if req_gpu_units > 0.0 {
                    req_gpu_units * (gpu_util_pct.unwrap_or(0.0) / 100.0) * p_gpu
                } else {
                    0.0
                };
                Some(actual_cpu * p_cpu + actual_ram * p_ram + gpu_active + pvc_reserved_hr)
            } else {
                None
            };
            let idle_gpu_waste_hr = if idle_gpu { gpu_reserved_hr } else { 0.0 };
            let waste_hr =
                active_hr.map(|active| (reserved_hr - active).max(0.0).max(idle_gpu_waste_hr));
            if running && rate.is_some() && !unpriced && active_hr.is_none() {
                missing_active = true;
                if let Some(node) = &node_name {
                    node_pods_with_missing_metrics.insert(node.clone());
                }
            }

            if let Some(node) = &node_name {
                *node_pod_reserved.entry(node.clone()).or_default() += reserved_hr;
                if let Some(active) = active_hr {
                    *node_pod_active.entry(node.clone()).or_default() += active;
                }
            }

            let efficiency_pct = match (active_hr, reserved_hr) {
                (Some(active), reserved) if reserved > 0.0 => {
                    Some(((active / reserved) * 100.0).clamp(0.0, 100.0) as f32)
                }
                _ => None,
            };
            let monthly_reserved_usd = reserved_hr * HOURS_PER_MONTH;
            let monthly_waste_usd = waste_hr.map(|waste| waste * HOURS_PER_MONTH);
            pod_costs.push(PodCost {
                namespace,
                name,
                uid,
                node_name,
                workload: workload_name(pod),
                running,
                req_cpu_cores,
                req_ram_gib,
                req_gpu_units,
                actual_cpu_cores,
                actual_ram_gib,
                gpu_util_pct,
                idle_gpu,
                reserved_hr,
                active_hr,
                waste_hr,
                idle_gpu_waste_hr,
                cpu_reserved_hr,
                ram_reserved_hr,
                gpu_reserved_hr,
                pvc_reserved_hr,
                monthly_reserved_usd,
                monthly_waste_usd,
                efficiency_pct,
                unpriced,
                pricing_source,
            });
        }

        let mut node_costs = Vec::new();
        let mut total_node_hourly = 0.0;
        let mut total_gross_hourly = 0.0;
        let mut total_reserved = 0.0;
        let mut total_active = 0.0;
        let mut total_idle_gpu_waste = 0.0;
        let mut total_slack = 0.0;
        let mut unpriced_nodes = 0;
        let mut priced_nodes = 0;

        for (node_name, rate) in &rates {
            let reserved_pods_hr = node_pod_reserved.get(node_name).copied().unwrap_or(0.0);
            let active_pods =
                if node_pods_with_missing_metrics.contains(node_name) || rate.unpriced() {
                    None
                } else {
                    Some(node_pod_active.get(node_name).copied().unwrap_or(0.0))
                };
            let slack_hr = (rate.net_hourly_usd - reserved_pods_hr).max(0.0);
            let efficiency_pct = active_pods.and_then(|active| {
                (rate.net_hourly_usd > 0.0)
                    .then(|| ((active / rate.net_hourly_usd) * 100.0).clamp(0.0, 100.0) as f32)
            });
            if rate.unpriced() {
                unpriced_nodes += 1;
            } else {
                priced_nodes += 1;
            }
            total_node_hourly += rate.net_hourly_usd;
            total_gross_hourly += rate.gross_hourly_usd;
            total_reserved += reserved_pods_hr;
            total_active += active_pods.unwrap_or(0.0);
            total_slack += slack_hr;
            node_costs.push(NodeCost {
                node_name: node_name.clone(),
                provider: rate.provider,
                region: rate.region.clone(),
                region_confidence: rate.region_confidence,
                instance_type: rate.instance_type.clone(),
                pricing_tier: rate.pricing_tier_label().to_string(),
                pricing_source: rate.pricing_source,
                unpriced: rate.unpriced(),
                gross_rate_hr: rate.gross_hourly_usd,
                net_rate_hr: rate.net_hourly_usd,
                reserved_pods_hr,
                slack_hr,
                active_pods_hr: active_pods,
                efficiency_pct,
                alloc_cpu_cores: rate.alloc_cpu_cores,
                alloc_ram_gib: rate.alloc_ram_gib,
                alloc_gpu_units: rate.alloc_gpu_units,
                gpu_model: rate.gpu_model.clone(),
                gpu_util_pct: metrics
                    .and_then(|metrics| metrics.nodes.get(node_name))
                    .and_then(|node| node.gpu_util_pct),
            });
        }
        node_costs.sort_by(|a, b| b.net_rate_hr.total_cmp(&a.net_rate_hr));

        for pod in &pod_costs {
            total_idle_gpu_waste += pod.idle_gpu_waste_hr;
        }
        let total_waste = if missing_active {
            None
        } else {
            Some(pod_costs.iter().filter_map(|pod| pod.waste_hr).sum::<f64>())
        };
        let monthly_usd = total_node_hourly * HOURS_PER_MONTH;
        let estimated_waste_monthly_usd = total_waste.map(|waste| waste * HOURS_PER_MONTH);
        let waste_pct = total_waste.and_then(|waste| {
            (total_node_hourly > 0.0)
                .then(|| ((waste / total_node_hourly) * 100.0).clamp(0.0, 100.0) as f32)
        });
        snapshot.cluster = ClusterCostSummary {
            total_node_hourly_usd: total_node_hourly,
            total_gross_hourly_usd: total_gross_hourly,
            total_reserved_hourly_usd: total_reserved,
            total_active_hourly_usd: total_active,
            total_waste_hourly_usd: total_waste,
            total_idle_gpu_waste_hourly_usd: total_idle_gpu_waste,
            unscheduled_slack_hourly_usd: total_slack,
            monthly_usd,
            estimated_waste_monthly_usd,
            waste_pct,
            active_metrics_complete: !missing_active,
            unpriced_nodes,
            priced_nodes,
            total_pods: pod_costs.len(),
            running_pods: pod_costs.iter().filter(|pod| pod.running).count(),
        };

        let mut namespace_map: BTreeMap<String, NamespaceCost> = BTreeMap::new();
        for pod in &pod_costs {
            let entry = namespace_map
                .entry(pod.namespace.clone())
                .or_insert_with(|| NamespaceCost {
                    namespace: pod.namespace.clone(),
                    reserved_hr: 0.0,
                    active_hr: Some(0.0),
                    waste_hr: Some(0.0),
                    monthly_reserved_usd: 0.0,
                    monthly_waste_usd: Some(0.0),
                    pod_count: 0,
                });
            entry.pod_count += 1;
            entry.reserved_hr += pod.reserved_hr;
            entry.monthly_reserved_usd += pod.monthly_reserved_usd;
            match (entry.active_hr, pod.active_hr) {
                (Some(active), Some(value)) => entry.active_hr = Some(active + value),
                _ => entry.active_hr = None,
            }
            match (entry.waste_hr, pod.waste_hr) {
                (Some(waste), Some(value)) => entry.waste_hr = Some(waste + value),
                _ => entry.waste_hr = None,
            }
        }
        for namespace in namespace_map.values_mut() {
            namespace.monthly_waste_usd = namespace.waste_hr.map(|waste| waste * HOURS_PER_MONTH);
        }
        let mut namespaces: Vec<NamespaceCost> = namespace_map.into_values().collect();
        namespaces.sort_by(|a, b| b.reserved_hr.total_cmp(&a.reserved_hr));

        let mut workload_map: BTreeMap<(String, String), WorkloadCost> = BTreeMap::new();
        for pod in &pod_costs {
            let entry = workload_map
                .entry((pod.namespace.clone(), pod.workload.clone()))
                .or_insert_with(|| WorkloadCost {
                    namespace: pod.namespace.clone(),
                    workload: pod.workload.clone(),
                    reserved_hr: 0.0,
                    active_hr: Some(0.0),
                    waste_hr: Some(0.0),
                    monthly_reserved_usd: 0.0,
                    monthly_waste_usd: Some(0.0),
                    idle_gpu_waste_hr: 0.0,
                    pod_names: Vec::new(),
                });
            entry.pod_names.push(pod.name.clone());
            entry.reserved_hr += pod.reserved_hr;
            entry.monthly_reserved_usd += pod.monthly_reserved_usd;
            entry.idle_gpu_waste_hr += pod.idle_gpu_waste_hr;
            match (entry.active_hr, pod.active_hr) {
                (Some(active), Some(value)) => entry.active_hr = Some(active + value),
                _ => entry.active_hr = None,
            }
            match (entry.waste_hr, pod.waste_hr) {
                (Some(waste), Some(value)) => entry.waste_hr = Some(waste + value),
                _ => entry.waste_hr = None,
            }
        }
        let mut workloads: Vec<WorkloadCost> = workload_map.into_values().collect();
        for workload in &mut workloads {
            workload.monthly_waste_usd = workload.waste_hr.map(|waste| waste * HOURS_PER_MONTH);
        }
        workloads.sort_by(|a, b| b.reserved_hr.total_cmp(&a.reserved_hr));

        let orphaned_pvcs = pvcs
            .iter()
            .filter_map(|pvc| {
                let namespace = pvc.metadata.namespace.clone().unwrap_or_default();
                let name = pvc.metadata.name.clone()?;
                let phase = pvc
                    .status
                    .as_ref()
                    .and_then(|status| status.phase.as_deref())
                    .unwrap_or("");
                if phase != "Bound" {
                    return None;
                }
                if mounted_claims.contains(&(namespace.clone(), name.clone())) {
                    return None;
                }
                let storage_gib = pvcs_by_key
                    .get(&(namespace.clone(), name.clone()))
                    .copied()
                    .unwrap_or(0.0);
                let monthly_usd = storage_gib * self.settings.storage_rate_per_gib_mo;
                Some(OrphanedPvc {
                    namespace,
                    name,
                    storage_gib,
                    monthly_usd,
                })
            })
            .collect();

        snapshot.nodes = node_costs;
        snapshot.pods = pod_costs;
        snapshot.namespaces = namespaces;
        snapshot.workloads = workloads;
        snapshot.orphaned_pvcs = orphaned_pvcs;
        snapshot
    }
}

fn pod_pvc_storage_gib(
    pod: &Pod,
    pvcs: &HashMap<(String, String), f64>,
    mounted: &mut HashSet<(String, String)>,
) -> f64 {
    let Some(spec) = pod.spec.as_ref() else {
        return 0.0;
    };
    let namespace = pod.metadata.namespace.clone().unwrap_or_default();
    let Some(volumes) = spec.volumes.as_ref() else {
        return 0.0;
    };
    let mut total = 0.0;
    for volume in volumes {
        let Some(claim) = volume
            .persistent_volume_claim
            .as_ref()
            .map(|claim| claim.claim_name.clone())
        else {
            continue;
        };
        mounted.insert((namespace.clone(), claim.clone()));
        total += pvcs
            .get(&(namespace.clone(), claim))
            .copied()
            .unwrap_or(0.0);
    }
    total
}

fn effective_gpu_units(resources: &BTreeMap<String, u64>) -> f64 {
    resources
        .iter()
        .map(|(key, count)| {
            let weight = if key.starts_with("nvidia.com/mig-") {
                mig_slice_weight(key).unwrap_or(0.0)
            } else {
                1.0
            };
            *count as f64 * weight
        })
        .sum()
}

fn workload_name(pod: &Pod) -> String {
    if let Some(labels) = pod.metadata.labels.as_ref() {
        for key in ["app.kubernetes.io/name", "app", "k8s-app"] {
            if let Some(value) = labels.get(key).filter(|value| !value.is_empty()) {
                return value.clone();
            }
        }
    }
    if let Some(owner) = pod
        .metadata
        .owner_references
        .as_ref()
        .and_then(|owners| owners.first())
    {
        if !owner.name.is_empty() {
            return owner.name.clone();
        }
    }
    pod.metadata
        .name
        .clone()
        .unwrap_or_else(|| "unknown".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::finops::pricing::PricingCatalog;
    use crate::settings::FinOpsSettings;
    use k8s_openapi::api::core::v1::{Node, PersistentVolumeClaim, Pod};
    use serde_json::json;

    fn engine(settings: FinOpsSettings) -> FinOpsEngine {
        FinOpsEngine::new(PricingCatalog::load_embedded(), settings)
    }

    fn node(json: serde_json::Value) -> Node {
        serde_json::from_value(json).unwrap()
    }

    fn pod(json: serde_json::Value) -> Pod {
        serde_json::from_value(json).unwrap()
    }

    fn pvc(json: serde_json::Value) -> PersistentVolumeClaim {
        serde_json::from_value(json).unwrap()
    }

    fn cpu_node() -> Node {
        node(json!({
            "metadata": {"name": "node-a", "uid": "node-uid-a", "labels": {
                "node.kubernetes.io/instance-type": "m5.large"
            }},
            "spec": {"providerID": "aws:///us-east-1/i-123"},
            "status": {"allocatable": {"cpu": "2", "memory": "8Gi"}}
        }))
    }

    fn gpu_node() -> Node {
        node(json!({
            "metadata": {"name": "gpu-a", "uid": "gpu-uid-a", "labels": {
                "node.kubernetes.io/instance-type": "p5.48xlarge",
                "node.kubernetes.io/region": "us-east-1",
                "topology.kubernetes.io/region": "us-east-1"
            }},
            "spec": {"providerID": "aws:///us-east-1/i-456"},
            "status": {"allocatable": {
                "cpu": "192", "memory": "2048Gi", "nvidia.com/gpu": "8"
            }}
        }))
    }

    #[test]
    fn computes_reserved_active_waste_and_monthly_projection() {
        let pod = pod(json!({
            "metadata": {"name": "web-0", "namespace": "prod", "uid": "pod-uid-1", "labels": {"app": "web"}},
            "spec": {
                "nodeName": "node-a",
                "containers": [{
                    "name": "web",
                    "image": "img",
                    "resources": {"requests": {"cpu": "1", "memory": "4Gi"}}
                }]
            },
            "status": {"phase": "Running"}
        }));
        let mut metrics = FinOpsMetrics::default();
        metrics.pods.insert(
            "prod/web-0".into(),
            PodUsageSample {
                cpu_cores: 0.2,
                ram_gib: 1.0,
                gpu_util_pct: None,
            },
        );
        let snapshot =
            engine(FinOpsSettings::default()).compute(&[cpu_node()], &[pod], &[], Some(&metrics));
        let cost = &snapshot.pods[0];
        // 1 vCPU + 4 GiB on a 2 vCPU / 8 GiB node = half of node cost.
        assert!((cost.reserved_hr - 0.048).abs() < 1e-9);
        let p_cpu = 0.096 * 0.65 / 2.0;
        let p_ram = 0.096 * 0.35 / 8.0;
        assert!((cost.active_hr.unwrap() - (0.2 * p_cpu + p_ram)).abs() < 1e-9);
        assert!(cost.waste_hr.unwrap() > 0.0);
        assert!((cost.monthly_reserved_usd - 0.048 * 730.0).abs() < 1e-9);
        assert!(cost.monthly_waste_usd.unwrap() > 0.0);
        assert!((snapshot.cluster.unscheduled_slack_hourly_usd - 0.048).abs() < 1e-9);
    }

    #[test]
    fn no_requests_fallback_uses_live_usage() {
        let pod = pod(json!({
            "metadata": {"name": "unrequested", "namespace": "prod", "uid": "u2"},
            "spec": {"nodeName": "node-a", "containers": [{"name": "c", "image": "img"}]},
            "status": {"phase": "Running"}
        }));
        let mut metrics = FinOpsMetrics::default();
        metrics.pods.insert(
            "prod/unrequested".into(),
            PodUsageSample {
                cpu_cores: 1.0,
                ram_gib: 4.0,
                gpu_util_pct: None,
            },
        );
        let snapshot =
            engine(FinOpsSettings::default()).compute(&[cpu_node()], &[pod], &[], Some(&metrics));
        let cost = &snapshot.pods[0];
        assert_eq!(cost.req_cpu_cores, 1.0);
        assert_eq!(cost.req_ram_gib, 4.0);
        assert!((cost.reserved_hr - 0.048).abs() < 1e-9);
    }

    #[test]
    fn missing_metrics_still_reports_reserved_and_none_waste() {
        let pod = pod(json!({
            "metadata": {"name": "web-0", "namespace": "prod", "uid": "u3"},
            "spec": {
                "nodeName": "node-a",
                "containers": [{"name": "c", "image": "img", "resources": {"requests": {"cpu": "1", "memory": "4Gi"}}}]
            },
            "status": {"phase": "Running"}
        }));
        let snapshot = engine(FinOpsSettings::default()).compute(&[cpu_node()], &[pod], &[], None);
        let cost = &snapshot.pods[0];
        assert!(cost.reserved_hr > 0.0);
        assert!(cost.active_hr.is_none());
        assert!(cost.waste_hr.is_none());
        assert!(snapshot.cluster.total_waste_hourly_usd.is_none());
        assert!(!snapshot.cluster.active_metrics_complete);
    }

    #[test]
    fn gpu_idle_waste_counts_full_gpu_reservation() {
        let pod = pod(json!({
            "metadata": {"name": "llm-0", "namespace": "ml", "uid": "g1", "labels": {"app": "llm"}},
            "spec": {
                "nodeName": "gpu-a",
                "containers": [{
                    "name": "vllm",
                    "image": "img",
                    "resources": {"requests": {
                        "cpu": "4", "memory": "16Gi", "nvidia.com/gpu": "1"
                    }}
                }]
            },
            "status": {"phase": "Running"}
        }));
        let mut metrics = FinOpsMetrics::default();
        metrics.pods.insert(
            "ml/llm-0".into(),
            PodUsageSample {
                cpu_cores: 0.1,
                ram_gib: 2.0,
                gpu_util_pct: Some(1.0),
            },
        );
        metrics.idle_gpu_pods.insert("ml/llm-0".into());
        let snapshot =
            engine(FinOpsSettings::default()).compute(&[gpu_node()], &[pod], &[], Some(&metrics));
        let cost = &snapshot.pods[0];
        let node_cost = &snapshot.nodes[0];
        let p_gpu = 98.32 * 0.8 / 8.0;
        assert!((cost.gpu_reserved_hr - p_gpu).abs() < 1e-9);
        assert!((cost.idle_gpu_waste_hr - p_gpu).abs() < 1e-9);
        assert!(cost.idle_gpu);
        assert!(node_cost.efficiency_pct.is_some());
        assert!(
            (snapshot.cluster.unscheduled_slack_hourly_usd - (98.32 - cost.reserved_hr)).abs()
                < 1e-9
        );
    }

    #[test]
    fn orphaned_bound_pvc_is_detected_and_pod_pvc_cost_attributed() {
        let pod = pod(json!({
            "metadata": {"name": "db-0", "namespace": "db", "uid": "p1"},
            "spec": {
                "nodeName": "node-a",
                "containers": [{"name": "db", "image": "img", "resources": {"requests": {"cpu": "1", "memory": "2Gi"}}}],
                "volumes": [{"name": "data", "persistentVolumeClaim": {"claimName": "db-data"}}]
            },
            "status": {"phase": "Running"}
        }));
        let mounted_pvc = pvc(json!({
            "metadata": {"name": "db-data", "namespace": "db"},
            "spec": {"resources": {"requests": {"storage": "100Gi"}}},
            "status": {"phase": "Bound", "capacity": {"storage": "100Gi"}}
        }));
        let orphaned = pvc(json!({
            "metadata": {"name": "old-data", "namespace": "db"},
            "spec": {"resources": {"requests": {"storage": "50Gi"}}},
            "status": {"phase": "Bound", "capacity": {"storage": "50Gi"}}
        }));
        let settings = FinOpsSettings {
            storage_rate_per_gib_mo: 0.08,
            ..Default::default()
        };
        let snapshot =
            engine(settings).compute(&[cpu_node()], &[pod], &[mounted_pvc, orphaned], None);
        let expected_pvc_hr = 100.0 * 0.08 / 730.0;
        assert!((snapshot.pods[0].pvc_reserved_hr - expected_pvc_hr).abs() < 1e-9);
        assert_eq!(snapshot.orphaned_pvcs.len(), 1);
        assert_eq!(snapshot.orphaned_pvcs[0].name, "old-data");
        assert!((snapshot.orphaned_pvcs[0].monthly_usd - 50.0 * 0.08).abs() < 1e-9);
    }

    #[test]
    fn namespace_and_workload_aggregations_rank_cost_and_waste() {
        let nodes = vec![cpu_node()];
        let pods = vec![
            pod(json!({
                "metadata": {"name": "a-0", "namespace": "alpha", "uid": "a", "labels": {"app": "a"}},
                "spec": {"nodeName": "node-a", "containers": [{"name": "c", "image": "img", "resources": {"requests": {"cpu": "1", "memory": "4Gi"}}}]},
                "status": {"phase": "Running"}
            })),
            pod(json!({
                "metadata": {"name": "b-0", "namespace": "beta", "uid": "b", "labels": {"app": "b"}},
                "spec": {"nodeName": "node-a", "containers": [{"name": "c", "image": "img", "resources": {"requests": {"cpu": "0.5", "memory": "2Gi"}}}]},
                "status": {"phase": "Running"}
            })),
        ];
        let snapshot = engine(FinOpsSettings::default()).compute(&nodes, &pods, &[], None);
        assert_eq!(snapshot.namespaces[0].namespace, "alpha");
        assert_eq!(snapshot.workloads[0].workload, "a");
        let top_waste = snapshot.top_waste_workloads(2);
        assert_eq!(top_waste.len(), 2);
        assert!(snapshot.cluster.total_reserved_hourly_usd > 0.0);
    }

    #[test]
    fn thousand_pod_cost_recompute_is_fast() {
        let nodes: Vec<Node> = (0..50)
            .map(|index| {
                node(json!({
                    "metadata": {"name": format!("node-{index}"), "uid": format!("n{index}"), "labels": {
                        "node.kubernetes.io/instance-type": "m5.2xlarge"
                    }},
                    "spec": {"providerID": "aws:///us-east-1/i-1"},
                    "status": {"allocatable": {"cpu": "8", "memory": "32Gi"}}
                }))
            })
            .collect();
        let pods: Vec<Pod> = (0..1000)
            .map(|index| {
                pod(json!({
                    "metadata": {"name": format!("p-{index}"), "namespace": format!("ns-{}", index % 20), "uid": format!("u{index}")},
                    "spec": {"nodeName": format!("node-{}", index % 50), "containers": [{"name": "c", "image": "img", "resources": {"requests": {"cpu": "250m", "memory": "512Mi"}}}]},
                    "status": {"phase": "Running"}
                }))
            })
            .collect();
        let engine = engine(FinOpsSettings::default());
        let start = std::time::Instant::now();
        let snapshot = engine.compute(&nodes, &pods, &[], None);
        let elapsed = start.elapsed();
        assert_eq!(snapshot.pods.len(), 1000);
        assert_eq!(snapshot.nodes.len(), 50);
        assert!(
            elapsed.as_millis() < 250,
            "1000-pod recompute took {:?}",
            elapsed
        );
    }
}

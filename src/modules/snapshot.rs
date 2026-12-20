use crate::core::capabilities::CapabilityRegistry;
use crate::core::metrics_proxy::{MetricsError, MetricsProxy};
use crate::modules::extensions::databases::{
    attach_latest_backup, detect_valkey_redis_pod, group_cnpg_pods, parse_cnpg_backup,
    parse_cnpg_cluster, parse_strimzi_kafka, parse_strimzi_topic, strimzi_pod_roles,
    valkey_redis_role, CnpgBackupInfo, CnpgClusterInfo, StrimziKafkaInfo, StrimziTopicInfo,
};
use crate::modules::extensions::kubevirt::{join_vms_with_vmis, VirtualMachineInfo};
use crate::modules::gpu::dcgm::{discover_dcgm_targets, parse_dcgm_samples, DcgmGpuMetrics};
use crate::modules::gpu::discovery::{
    diagnose_pending_dra, discover_gpu_nodes, parse_dra_device_class, parse_dra_resource_claim,
    parse_dra_resource_slice, pod_dra_claim_names, pod_gpu_request, DraDeviceClass,
    DraResourceClaim, DraResourceSlice, NodeGpuInfo, PendingDraDiagnosis, PodGpuRequest,
};
use crate::modules::gpu::waste::{GpuPodSample, IdleGpuDetector, IdleGpuPod, WasteConfig};
use crate::modules::inference::detector::{
    detect_pods, parse_inference_crd, InferenceCrdWorkload, InferenceWorkload,
};
use crate::modules::inference::startup::{analyze_pod_startup, StartupTracker};
use crate::modules::inference::telemetry::{
    update_inference_metrics, InferenceMetrics, InferenceTelemetryState,
};
use crate::modules::training::grouping::{group_training_pods, TrainingJobGroup};
use crate::modules::training::queues::{
    parse_kueue_cluster_queue, parse_kueue_workload, parse_volcano_pod_group, parse_volcano_queue,
    pending_kueue_workloads, ClusterQueueQuota, KueueWorkload, VolcanoPodGroup, VolcanoQueue,
};
use anyhow::{Context, Result};
use chrono::Utc;
use k8s_openapi::api::core::v1::{Event, Node, PersistentVolumeClaim, Pod};
use kube::api::{ApiResource, DynamicObject, ListParams};
use kube::{Api, Client};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtensionViewKind {
    Accelerators,
    Inference,
    Training,
    Data,
    VirtualMachines,
}

impl ExtensionViewKind {
    pub fn key(self) -> &'static str {
        match self {
            ExtensionViewKind::Accelerators => "accelerators",
            ExtensionViewKind::Inference => "inference",
            ExtensionViewKind::Training => "training",
            ExtensionViewKind::Data => "data",
            ExtensionViewKind::VirtualMachines => "virtual-machines",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ExtensionViewKind::Accelerators => "Accelerators",
            ExtensionViewKind::Inference => "Inference",
            ExtensionViewKind::Training => "Training",
            ExtensionViewKind::Data => "Data & Streaming",
            ExtensionViewKind::VirtualMachines => "Virtual Machines",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GpuPodInfo {
    pub namespace: String,
    pub pod: String,
    pub node_name: Option<String>,
    pub request: PodGpuRequest,
}

impl GpuPodInfo {
    pub fn key(&self) -> String {
        format!("{}/{}", self.namespace, self.pod)
    }
}

#[derive(Clone, Debug, Default)]
pub struct AcceleratorSnapshot {
    pub gpu_nodes: Vec<NodeGpuInfo>,
    pub gpu_pods: Vec<GpuPodInfo>,
    pub dcgm: Vec<DcgmGpuMetrics>,
    pub idle: Vec<IdleGpuPod>,
    pub dcgm_denied: bool,
    pub dcgm_errors: Vec<String>,
    pub dra_classes: Vec<DraDeviceClass>,
    pub dra_slices: Vec<DraResourceSlice>,
    pub dra_claims: Vec<DraResourceClaim>,
    pub dra_pending: Vec<PendingDraDiagnosis>,
}

impl AcceleratorSnapshot {
    pub fn node(&self, node_name: &str) -> Option<&NodeGpuInfo> {
        self.gpu_nodes
            .iter()
            .find(|node| node.node_name == node_name)
    }

    pub fn dcgm_for_node<'a>(&'a self, node_name: &str) -> Vec<&'a DcgmGpuMetrics> {
        self.dcgm
            .iter()
            .filter(|metrics| metrics.key.node == node_name)
            .collect()
    }

    pub fn pod_gpu(&self, namespace: &str, pod: &str) -> Option<&GpuPodInfo> {
        self.gpu_pods
            .iter()
            .find(|row| row.namespace == namespace && row.pod == pod)
    }

    pub fn max_util_for_pod(&self, namespace: &str, pod: &str) -> Option<f32> {
        self.dcgm
            .iter()
            .filter(|metrics| {
                metrics.key.pod_namespace.as_deref() == Some(namespace)
                    && metrics.key.pod_name.as_deref() == Some(pod)
            })
            .filter_map(|metrics| metrics.gpu_util_pct)
            .max_by(|a, b| a.total_cmp(b))
    }
}

#[derive(Clone, Debug)]
pub struct InferenceRow {
    pub workload: InferenceWorkload,
    pub metrics: InferenceMetrics,
    pub startup: Option<StartupTracker>,
}

#[derive(Clone, Debug, Default)]
pub struct InferenceSnapshot {
    pub workloads: Vec<InferenceRow>,
    pub crd_workloads: Vec<InferenceCrdWorkload>,
    pub proxy_denied: bool,
    pub errors: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct TrainingSnapshot {
    pub groups: Vec<TrainingJobGroup>,
    pub cluster_queues: Vec<ClusterQueueQuota>,
    pub pending_workloads: Vec<KueueWorkload>,
    pub volcano_queues: Vec<VolcanoQueue>,
    pub pod_groups: Vec<VolcanoPodGroup>,
    pub errors: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct DataSnapshot {
    pub cnpg_clusters: Vec<CnpgClusterInfo>,
    pub cnpg_backups: Vec<CnpgBackupInfo>,
    pub kafkas: Vec<StrimziKafkaInfo>,
    pub kafka_topics: Vec<StrimziTopicInfo>,
    pub database_pods: Vec<DatabasePodRow>,
    pub errors: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DatabasePodRow {
    pub namespace: String,
    pub name: String,
    pub cluster: Option<String>,
    pub engine: String,
    pub role: Option<String>,
    pub ready: bool,
}

/// Build a best-effort historical extension snapshot from DVR-recorded
/// Pods and Nodes. Live-only telemetry (DCGM/Prometheus/CRDs) is intentionally
/// empty while scrubbing in Time-Travel Mode.
pub fn replay_extension_snapshot(
    kind: Option<ExtensionViewKind>,
    resources: &[crate::kubernetes::ResourceItem],
    namespace: Option<&str>,
) -> ExtensionSnapshot {
    let nodes: Vec<Node> = resources
        .iter()
        .filter(|resource| resource.kind == crate::kubernetes::ResourceKind::Node)
        .filter_map(|resource| serde_json::from_value(resource.metadata.clone()).ok())
        .collect();
    let pods: Vec<Pod> = resources
        .iter()
        .filter(|resource| resource.kind == crate::kubernetes::ResourceKind::Pod)
        .filter_map(|resource| serde_json::from_value(resource.metadata.clone()).ok())
        .filter(|pod: &Pod| match namespace.filter(|ns| !ns.is_empty()) {
            Some(namespace) => pod.metadata.namespace.as_deref() == Some(namespace),
            None => true,
        })
        .collect();
    let mut snapshot = ExtensionSnapshot {
        kind,
        ..Default::default()
    };
    snapshot.accelerator.gpu_nodes = discover_gpu_nodes(&nodes);
    snapshot.accelerator.gpu_pods = pods
        .iter()
        .filter_map(|pod| {
            let request = pod_gpu_request(pod);
            request.has_gpu().then(|| GpuPodInfo {
                namespace: pod.metadata.namespace.clone().unwrap_or_default(),
                pod: pod.metadata.name.clone().unwrap_or_default(),
                node_name: pod.spec.as_ref().and_then(|spec| spec.node_name.clone()),
                request,
            })
        })
        .collect();
    snapshot.inference.workloads = detect_pods(&pods)
        .into_iter()
        .map(|workload| InferenceRow {
            workload,
            metrics: InferenceMetrics::default(),
            startup: None,
        })
        .collect();
    snapshot
}

#[derive(Clone, Debug, Default)]
pub struct ExtensionSnapshot {
    pub kind: Option<ExtensionViewKind>,
    pub accelerator: AcceleratorSnapshot,
    pub inference: InferenceSnapshot,
    pub training: TrainingSnapshot,
    pub data: DataSnapshot,
    pub virtual_machines: Vec<VirtualMachineInfo>,
    pub errors: Vec<String>,
    pub rbac_notes: Vec<String>,
}

fn dynamic_api(
    client: Client,
    gvk: &crate::core::capabilities::ResolvedGvk,
    cluster_scoped: bool,
    namespace: Option<&str>,
) -> Api<DynamicObject> {
    let resource = ApiResource {
        group: gvk.group.clone(),
        version: gvk.version.clone(),
        api_version: gvk.api_version(),
        kind: gvk.kind.clone(),
        plural: gvk.plural.clone(),
    };
    if cluster_scoped {
        Api::all_with(client, &resource)
    } else if let Some(namespace) = namespace {
        Api::namespaced_with(client, namespace, &resource)
    } else {
        Api::all_with(client, &resource)
    }
}

async fn list_dynamic_values(
    client: &Client,
    gvk: &crate::core::capabilities::ResolvedGvk,
    cluster_scoped: bool,
    namespace: Option<&str>,
) -> Result<Vec<Value>> {
    let api = dynamic_api(client.clone(), gvk, cluster_scoped, namespace);
    let list = api
        .list(&ListParams::default())
        .await
        .with_context(|| format!("Unable to list {}", gvk.kind))?;
    let mut values = Vec::with_capacity(list.items.len());
    for item in list.items {
        values.push(serde_json::to_value(&item)?);
    }
    Ok(values)
}

async fn list_typed_pods(
    client: &Client,
    namespace: Option<&str>,
    selector: Option<&str>,
) -> Result<Vec<Pod>> {
    let mut params = ListParams::default();
    if let Some(selector) = selector {
        params = params.labels(selector);
    }
    let api: Api<Pod> = match namespace {
        Some(namespace) => Api::namespaced(client.clone(), namespace),
        None => Api::all(client.clone()),
    };
    Ok(api.list(&params).await?.items)
}

async fn list_nodes(client: &Client) -> Result<Vec<Node>> {
    let api: Api<Node> = Api::all(client.clone());
    Ok(api.list(&ListParams::default()).await?.items)
}

async fn list_events(client: &Client, namespace: Option<&str>) -> Result<Vec<Event>> {
    let api: Api<Event> = match namespace {
        Some(namespace) => Api::namespaced(client.clone(), namespace),
        None => Api::all(client.clone()),
    };
    Ok(api.list(&ListParams::default().limit(500)).await?.items)
}

/// Owns cross-poll state for one extension view watcher.
pub struct ExtensionCollector {
    pub client: Client,
    pub proxy: MetricsProxy,
    pub registry: CapabilityRegistry,
    pub namespace: Option<String>,
    pub idle_detector: IdleGpuDetector,
    inference_state: HashMap<String, (InferenceTelemetryState, InferenceMetrics)>,
}

impl ExtensionCollector {
    pub fn new(
        client: Client,
        registry: CapabilityRegistry,
        namespace: Option<String>,
        waste_config: WasteConfig,
    ) -> Self {
        let proxy = MetricsProxy::new(client.clone());
        Self {
            client,
            proxy,
            registry,
            namespace,
            idle_detector: IdleGpuDetector::new(waste_config),
            inference_state: HashMap::new(),
        }
    }

    pub async fn collect(&mut self, kind: ExtensionViewKind) -> ExtensionSnapshot {
        let mut snapshot = ExtensionSnapshot {
            kind: Some(kind),
            rbac_notes: self.registry.rbac_denied.clone(),
            ..Default::default()
        };
        match kind {
            ExtensionViewKind::Accelerators => {
                self.collect_accelerators(&mut snapshot).await;
            }
            ExtensionViewKind::Inference => {
                self.collect_inference(&mut snapshot).await;
            }
            ExtensionViewKind::Training => {
                self.collect_training(&mut snapshot).await;
            }
            ExtensionViewKind::Data => {
                self.collect_data(&mut snapshot).await;
            }
            ExtensionViewKind::VirtualMachines => {
                self.collect_virtual_machines(&mut snapshot).await;
            }
        }
        snapshot
    }

    async fn collect_accelerators(&mut self, snapshot: &mut ExtensionSnapshot) {
        let namespace = self.namespace.as_deref();
        let nodes = match list_nodes(&self.client).await {
            Ok(nodes) => nodes,
            Err(error) => {
                snapshot.errors.push(format!("Nodes: {error}"));
                Vec::new()
            }
        };
        snapshot.accelerator.gpu_nodes = discover_gpu_nodes(&nodes);

        let pods = match list_typed_pods(&self.client, namespace, None).await {
            Ok(pods) => pods,
            Err(error) => {
                snapshot.errors.push(format!("Pods: {error}"));
                Vec::new()
            }
        };
        let mut gpu_pods = Vec::new();
        for pod in &pods {
            let request = pod_gpu_request(pod);
            if request.has_gpu() {
                gpu_pods.push(GpuPodInfo {
                    namespace: pod.metadata.namespace.clone().unwrap_or_default(),
                    pod: pod.metadata.name.clone().unwrap_or_default(),
                    node_name: pod.spec.as_ref().and_then(|spec| spec.node_name.clone()),
                    request,
                });
            }
        }
        snapshot.accelerator.gpu_pods = gpu_pods;

        if self
            .registry
            .has(crate::core::capabilities::ClusterCapabilities::DCGM_EXPORTER)
        {
            let exporter_pods = match list_exporter_pods(&self.client, namespace).await {
                Ok(pods) => pods,
                Err(error) => {
                    snapshot.errors.push(format!("DCGM discovery: {error}"));
                    Vec::new()
                }
            };
            let targets = discover_dcgm_targets(&exporter_pods, namespace);
            let node_for_target: HashMap<String, Option<String>> = exporter_pods
                .iter()
                .filter_map(|pod| {
                    Some((
                        pod.metadata.name.clone()?,
                        pod.spec.as_ref().and_then(|spec| spec.node_name.clone()),
                    ))
                })
                .collect();
            let mut metrics = Vec::new();
            for target in targets {
                match self
                    .proxy
                    .scrape_pod(
                        &target.namespace,
                        &target.pod,
                        "http",
                        target.port,
                        target.metrics_path(),
                    )
                    .await
                {
                    Ok(samples) => {
                        // Re-render parsed samples through the DCGM join logic.
                        let text = samples
                            .iter()
                            .map(|sample| {
                                let labels = if sample.labels.is_empty() {
                                    String::new()
                                } else {
                                    format!(
                                        "{{{}}}",
                                        sample
                                            .labels
                                            .iter()
                                            .map(|(key, value)| {
                                                format!(
                                                    "{key}=\"{}\"",
                                                    value
                                                        .replace('\\', "\\\\")
                                                        .replace('"', "\\\"")
                                                )
                                            })
                                            .collect::<Vec<_>>()
                                            .join(",")
                                    )
                                };
                                format!("{}{labels} {}\n", sample.name, sample.value)
                            })
                            .collect::<String>();
                        let node = node_for_target.get(&target.pod).cloned().flatten();
                        metrics.extend(parse_dcgm_samples(&text, node.as_deref()));
                    }
                    Err(MetricsError::RbacDenied) => {
                        snapshot.accelerator.dcgm_denied = true;
                        break;
                    }
                    Err(error) => {
                        snapshot
                            .accelerator
                            .dcgm_errors
                            .push(format!("{}: {error}", target.pod));
                    }
                }
            }
            snapshot.accelerator.dcgm = metrics;

            let now = Instant::now();
            let samples: Vec<GpuPodSample> = snapshot
                .accelerator
                .gpu_pods
                .iter()
                .map(|row| {
                    let max_util = snapshot
                        .accelerator
                        .max_util_for_pod(&row.namespace, &row.pod);
                    GpuPodSample {
                        namespace: row.namespace.clone(),
                        pod: row.pod.clone(),
                        gpu_count: row.request.requested_gpus(),
                        max_util_pct: max_util,
                    }
                })
                .collect();
            snapshot.accelerator.idle = self.idle_detector.observe(&samples, now);
        }

        if self.registry.capabilities.any_dra() {
            if let (Some(claim_gvk), Some(slice_gvk), Some(class_gvk)) = (
                self.registry.gvk("resource_claim").cloned(),
                self.registry.gvk("resource_slice").cloned(),
                self.registry.gvk("device_class").cloned(),
            ) {
                if let Ok(values) = list_dynamic_values(&self.client, &class_gvk, true, None).await
                {
                    snapshot.accelerator.dra_classes =
                        values.iter().filter_map(parse_dra_device_class).collect();
                }
                if let Ok(values) = list_dynamic_values(&self.client, &slice_gvk, true, None).await
                {
                    snapshot.accelerator.dra_slices =
                        values.iter().filter_map(parse_dra_resource_slice).collect();
                }
                if let Ok(values) =
                    list_dynamic_values(&self.client, &claim_gvk, false, namespace).await
                {
                    snapshot.accelerator.dra_claims =
                        values.iter().filter_map(parse_dra_resource_claim).collect();
                }
                let pending_pods: Vec<&Pod> = pods
                    .iter()
                    .filter(|pod| {
                        pod.metadata.name.as_ref().is_some_and(|name| {
                            !pod_dra_claim_names(pod).is_empty() && name.as_str() != ""
                        })
                    })
                    .collect();
                if !pending_pods.is_empty() {
                    if let Ok(events) = list_events(&self.client, namespace).await {
                        for pod in pending_pods {
                            snapshot
                                .accelerator
                                .dra_pending
                                .extend(diagnose_pending_dra(
                                    pod,
                                    &snapshot.accelerator.dra_claims,
                                    &events,
                                ));
                        }
                    }
                }
            }
        }
    }

    async fn collect_inference(&mut self, snapshot: &mut ExtensionSnapshot) {
        let namespace = self.namespace.as_deref();
        let pods = match list_typed_pods(&self.client, namespace, None).await {
            Ok(pods) => pods,
            Err(error) => {
                snapshot.errors.push(format!("Pods: {error}"));
                return;
            }
        };
        let workloads = detect_pods(&pods);
        let pod_by_key: HashMap<(String, String), Pod> = pods
            .iter()
            .filter_map(|pod| {
                Some((
                    (
                        pod.metadata.namespace.clone().unwrap_or_default(),
                        pod.metadata.name.clone()?,
                    ),
                    pod.clone(),
                ))
            })
            .collect();

        let pvcs: Vec<PersistentVolumeClaim> = match match namespace {
            Some(namespace) => {
                Api::<PersistentVolumeClaim>::namespaced(self.client.clone(), namespace)
                    .list(&ListParams::default())
                    .await
            }
            None => {
                Api::<PersistentVolumeClaim>::all(self.client.clone())
                    .list(&ListParams::default())
                    .await
            }
        } {
            Ok(list) => list.items,
            Err(_) => Vec::new(),
        };
        let events = list_events(&self.client, namespace)
            .await
            .unwrap_or_default();
        let now = Instant::now();
        let now_utc = Utc::now();

        let mut rows = Vec::new();
        for workload in workloads {
            let key = format!("{}/{}", workload.namespace, workload.pod);
            let state = self.inference_state.entry(key).or_insert_with(|| {
                (
                    InferenceTelemetryState::default(),
                    InferenceMetrics::default(),
                )
            });
            if workload.engine.has_prometheus_metrics() {
                let path = workload.metrics_path.trim_start_matches('/');
                match self
                    .proxy
                    .scrape_pod(
                        &workload.namespace,
                        &workload.pod,
                        "http",
                        workload.metrics_port,
                        path,
                    )
                    .await
                {
                    Ok(samples) => {
                        update_inference_metrics(
                            workload.engine,
                            &samples,
                            now,
                            &mut state.0,
                            &mut state.1,
                        );
                    }
                    Err(MetricsError::RbacDenied) => {
                        snapshot.inference.proxy_denied = true;
                    }
                    Err(error) => {
                        if snapshot.inference.errors.len() < 8 {
                            snapshot
                                .inference
                                .errors
                                .push(format!("{}: {error}", workload.pod));
                        }
                    }
                }
            }
            let startup = if let Some(pod) =
                pod_by_key.get(&(workload.namespace.clone(), workload.pod.clone()))
            {
                let mut init_lines = Vec::new();
                let init_running = pod
                    .status
                    .as_ref()
                    .and_then(|status| status.init_container_statuses.as_ref())
                    .and_then(|statuses| {
                        statuses.iter().find_map(|container| {
                            container
                                .state
                                .as_ref()
                                .and_then(|state| state.running.as_ref())
                                .map(|_| container.name.clone())
                        })
                    });
                if let Some(container) = init_running {
                    let api: Api<Pod> = Api::namespaced(self.client.clone(), &workload.namespace);
                    if let Ok(logs) = api
                        .logs(
                            &workload.pod,
                            &kube::api::LogParams {
                                container: Some(container),
                                tail_lines: Some(20),
                                ..Default::default()
                            },
                        )
                        .await
                    {
                        init_lines = logs.lines().map(str::to_string).collect();
                    }
                }
                analyze_pod_startup(pod, &pvcs, &events, &init_lines, now_utc)
            } else {
                None
            };
            rows.push(InferenceRow {
                workload,
                metrics: state.1.clone(),
                startup,
            });
        }
        snapshot.inference.workloads = rows;

        if let Ok(applications) = self
            .collect_crd_values(&[
                "inference_service",
                "ray_service",
                "inference_pool",
                "inference_model",
                "inference_objective",
                "leader_worker_set",
            ])
            .await
        {
            snapshot.inference.crd_workloads = applications
                .iter()
                .filter_map(parse_inference_crd)
                .collect();
        }
    }

    async fn collect_crd_values(&self, keys: &[&str]) -> Result<Vec<Value>> {
        let mut values = Vec::new();
        for key in keys {
            let Some(gvk) = self.registry.gvk(key).cloned() else {
                continue;
            };
            if let Ok(mut list) =
                list_dynamic_values(&self.client, &gvk, false, self.namespace.as_deref()).await
            {
                values.append(&mut list);
            }
        }
        Ok(values)
    }

    async fn collect_training(&mut self, snapshot: &mut ExtensionSnapshot) {
        let namespace = self.namespace.as_deref();
        let pods = match list_typed_pods(&self.client, namespace, None).await {
            Ok(pods) => pods,
            Err(error) => {
                snapshot.errors.push(format!("Pods: {error}"));
                return;
            }
        };
        snapshot.training.groups = group_training_pods(&pods, Utc::now());

        if self
            .registry
            .has(crate::core::capabilities::ClusterCapabilities::KUEUE)
        {
            if let Some(gvk) = self.registry.gvk("cluster_queue").cloned() {
                if let Ok(values) = list_dynamic_values(&self.client, &gvk, true, None).await {
                    snapshot.training.cluster_queues = values
                        .iter()
                        .filter_map(parse_kueue_cluster_queue)
                        .collect();
                }
            }
            if let Some(gvk) = self.registry.gvk("workload").cloned() {
                if let Ok(values) = list_dynamic_values(&self.client, &gvk, false, namespace).await
                {
                    let workloads: Vec<KueueWorkload> =
                        values.iter().filter_map(parse_kueue_workload).collect();
                    snapshot.training.pending_workloads = pending_kueue_workloads(&workloads)
                        .into_iter()
                        .cloned()
                        .collect();
                }
            }
        }

        if self
            .registry
            .has(crate::core::capabilities::ClusterCapabilities::VOLCANO)
        {
            if let Some(gvk) = self.registry.gvk("queue").cloned() {
                if let Ok(values) = list_dynamic_values(&self.client, &gvk, true, None).await {
                    snapshot.training.volcano_queues =
                        values.iter().filter_map(parse_volcano_queue).collect();
                }
            }
            if let Some(gvk) = self.registry.gvk("pod_group").cloned() {
                if let Ok(values) = list_dynamic_values(&self.client, &gvk, false, namespace).await
                {
                    snapshot.training.pod_groups =
                        values.iter().filter_map(parse_volcano_pod_group).collect();
                }
            }
        }
    }

    async fn collect_data(&mut self, snapshot: &mut ExtensionSnapshot) {
        let namespace = self.namespace.as_deref();
        let pods = match list_typed_pods(&self.client, namespace, None).await {
            Ok(pods) => pods,
            Err(error) => {
                snapshot.errors.push(format!("Pods: {error}"));
                Vec::new()
            }
        };
        let mut rows = Vec::new();
        if self
            .registry
            .has(crate::core::capabilities::ClusterCapabilities::CNPG)
        {
            let cnpg_grouped = group_cnpg_pods(&pods);
            for (cluster, members) in cnpg_grouped {
                for member in members {
                    rows.push(DatabasePodRow {
                        namespace: member.namespace,
                        name: member.name,
                        cluster: Some(cluster.clone()),
                        engine: "PostgreSQL".into(),
                        role: member.role.map(|role| role.label().to_string()),
                        ready: member.ready,
                    });
                }
            }
            if let Some(gvk) = self.registry.gvk("cnpg_cluster").cloned() {
                if let Ok(values) = list_dynamic_values(&self.client, &gvk, false, namespace).await
                {
                    snapshot.data.cnpg_clusters =
                        values.iter().filter_map(parse_cnpg_cluster).collect();
                }
            }
            if let Some(gvk) = self.registry.gvk("cnpg_backup").cloned() {
                if let Ok(values) = list_dynamic_values(&self.client, &gvk, false, namespace).await
                {
                    snapshot.data.cnpg_backups =
                        values.iter().filter_map(parse_cnpg_backup).collect();
                }
            }
            for cluster in &mut snapshot.data.cnpg_clusters {
                attach_latest_backup(cluster, &snapshot.data.cnpg_backups);
            }
        }
        if self
            .registry
            .has(crate::core::capabilities::ClusterCapabilities::STRIMZI)
        {
            for pod in &pods {
                let labels = pod.metadata.labels.as_ref();
                let Some(cluster) = labels
                    .and_then(|labels| labels.get("strimzi.io/cluster"))
                    .cloned()
                else {
                    continue;
                };
                let (controller, broker) = strimzi_pod_roles(labels);
                let role = match (controller, broker) {
                    (true, true) => Some("Controller + Broker".to_string()),
                    (true, false) => Some("Controller".to_string()),
                    (false, true) => Some("Broker".to_string()),
                    (false, false) => None,
                };
                let ready = pod
                    .status
                    .as_ref()
                    .and_then(|status| status.conditions.as_ref())
                    .is_some_and(|conditions| {
                        conditions.iter().any(|condition| {
                            condition.type_ == "Ready" && condition.status == "True"
                        })
                    });
                rows.push(DatabasePodRow {
                    namespace: pod.metadata.namespace.clone().unwrap_or_default(),
                    name: pod.metadata.name.clone().unwrap_or_default(),
                    cluster: Some(cluster),
                    engine: "Kafka".into(),
                    role,
                    ready,
                });
            }
            if let Some(gvk) = self.registry.gvk("kafka").cloned() {
                if let Ok(values) = list_dynamic_values(&self.client, &gvk, false, namespace).await
                {
                    snapshot.data.kafkas = values.iter().filter_map(parse_strimzi_kafka).collect();
                }
            }
            if let Some(gvk) = self.registry.gvk("kafka_topic").cloned() {
                if let Ok(values) = list_dynamic_values(&self.client, &gvk, false, namespace).await
                {
                    snapshot.data.kafka_topics =
                        values.iter().filter_map(parse_strimzi_topic).collect();
                }
            }
        }
        for pod in &pods {
            let labels = pod.metadata.labels.as_ref();
            if detect_valkey_redis_pod(labels) {
                rows.push(DatabasePodRow {
                    namespace: pod.metadata.namespace.clone().unwrap_or_default(),
                    name: pod.metadata.name.clone().unwrap_or_default(),
                    cluster: None,
                    engine: "Valkey / Redis".into(),
                    role: valkey_redis_role(labels).map(|role| role.label().to_string()),
                    ready: pod
                        .status
                        .as_ref()
                        .and_then(|status| status.phase.as_deref())
                        == Some("Running"),
                });
            }
        }
        snapshot.data.database_pods = rows;
    }

    async fn collect_virtual_machines(&mut self, snapshot: &mut ExtensionSnapshot) {
        if !self
            .registry
            .has(crate::core::capabilities::ClusterCapabilities::KUBEVIRT)
        {
            return;
        }
        let namespace = self.namespace.as_deref();
        let mut vms = Vec::new();
        if let Some(gvk) = self.registry.gvk("virtual_machine").cloned() {
            if let Ok(mut values) = list_dynamic_values(&self.client, &gvk, false, namespace).await
            {
                vms.append(&mut values);
            }
        }
        let mut vmis = Vec::new();
        if let Some(gvk) = self.registry.gvk("virtual_machine_instance").cloned() {
            if let Ok(mut values) = list_dynamic_values(&self.client, &gvk, false, namespace).await
            {
                vmis.append(&mut values);
            }
        }
        snapshot.virtual_machines = join_vms_with_vmis(&vms, &vmis);
    }
}

async fn list_exporter_pods(client: &Client, fallback_namespace: Option<&str>) -> Result<Vec<Pod>> {
    for selector in [
        "app.kubernetes.io/name=dcgm-exporter",
        "app=nvidia-dcgm-exporter",
    ] {
        let api: Api<Pod> = Api::all(client.clone());
        match api.list(&ListParams::default().labels(selector)).await {
            Ok(list) if !list.items.is_empty() => return Ok(list.items),
            Ok(_) => {}
            Err(_) => {
                if let Some(namespace) = fallback_namespace {
                    let namespaced: Api<Pod> = Api::namespaced(client.clone(), namespace);
                    if let Ok(list) = namespaced
                        .list(&ListParams::default().labels(selector))
                        .await
                    {
                        if !list.items.is_empty() {
                            return Ok(list.items);
                        }
                    }
                }
            }
        }
    }
    list_typed_pods(client, fallback_namespace, None).await
}

pub async fn fetch_gitops_index(
    client: &Client,
    registry: &CapabilityRegistry,
) -> crate::modules::extensions::gitops::GitOpsIndex {
    let mut applications = Vec::new();
    let mut flux = Vec::new();
    if let Some(gvk) = registry.gvk("argocd_application") {
        if let Ok(mut values) = list_dynamic_values(client, gvk, false, None).await {
            applications.append(&mut values);
        }
    }
    for key in ["flux_kustomization", "flux_helm_release"] {
        if let Some(gvk) = registry.gvk(key) {
            if let Ok(mut values) = list_dynamic_values(client, gvk, false, None).await {
                flux.append(&mut values);
            }
        }
    }
    crate::modules::extensions::gitops::GitOpsIndex::from_objects(&applications, &flux)
}

#[derive(Clone, Debug, Default)]
pub struct NodeGpuTableRow {
    pub info: NodeGpuInfo,
    pub allocated: u64,
}

#[derive(Clone, Debug, Default)]
pub struct PodGpuTableRow {
    pub request: PodGpuRequest,
    pub util_pct: Option<f32>,
    pub vram_pct: Option<f32>,
    pub temp_c: Option<f32>,
    pub power_w: Option<f32>,
}

#[derive(Clone, Debug, Default)]
pub struct GpuTableSnapshot {
    pub nodes: HashMap<String, NodeGpuTableRow>,
    pub pods: HashMap<String, PodGpuTableRow>,
    pub dcgm: Vec<DcgmGpuMetrics>,
}

impl GpuTableSnapshot {
    pub fn pod_row(&self, namespace: Option<&str>, name: &str) -> Option<&PodGpuTableRow> {
        let key = match namespace.filter(|ns| !ns.is_empty()) {
            Some(namespace) => format!("{namespace}/{name}"),
            None => name.to_string(),
        };
        self.pods.get(&key)
    }

    pub fn node_util(&self, node_name: &str) -> Option<f32> {
        self.dcgm
            .iter()
            .filter(|metrics| metrics.key.node == node_name)
            .filter_map(|metrics| metrics.gpu_util_pct)
            .max_by(|a, b| a.total_cmp(b))
    }
}

/// Collect static GPU allocation and live DCGM telemetry for the shared
/// Nodes/Pods resource tables.
pub async fn collect_gpu_table_snapshot(client: &Client) -> GpuTableSnapshot {
    let mut snapshot = GpuTableSnapshot::default();
    if let Ok(nodes) = list_nodes(client).await {
        for info in discover_gpu_nodes(&nodes) {
            snapshot.nodes.insert(
                info.node_name.clone(),
                NodeGpuTableRow { info, allocated: 0 },
            );
        }
    }
    let pods = list_typed_pods(client, None, None)
        .await
        .unwrap_or_default();
    for pod in &pods {
        let request = pod_gpu_request(pod);
        if !request.has_gpu() {
            continue;
        }
        if let Some(node_name) = pod.spec.as_ref().and_then(|spec| spec.node_name.clone()) {
            if let Some(node) = snapshot.nodes.get_mut(&node_name) {
                node.allocated += request.requested_gpus();
            }
        }
        let namespace = pod.metadata.namespace.clone().unwrap_or_default();
        let name = pod.metadata.name.clone().unwrap_or_default();
        snapshot.pods.insert(
            format!("{namespace}/{name}"),
            PodGpuTableRow {
                request,
                ..Default::default()
            },
        );
    }
    if let Ok(exporters) = list_exporter_pods(client, None).await {
        let targets = discover_dcgm_targets(&exporters, None);
        let proxy = MetricsProxy::new(client.clone());
        let mut metrics = Vec::new();
        for target in targets {
            if let Ok(samples) = proxy
                .scrape_pod(
                    &target.namespace,
                    &target.pod,
                    "http",
                    target.port,
                    target.metrics_path(),
                )
                .await
            {
                let text = render_samples_as_prometheus(&samples);
                metrics.extend(parse_dcgm_samples(&text, None));
            }
        }
        snapshot.dcgm = metrics;
    }
    // Join DCGM metrics onto pod rows.
    let dcgm = snapshot.dcgm.clone();
    for (key, row) in snapshot.pods.iter_mut() {
        let (namespace, name) = key.split_once('/').unwrap_or(("", key.as_str()));
        let matching: Vec<&DcgmGpuMetrics> = dcgm
            .iter()
            .filter(|metrics| {
                metrics.key.pod_namespace.as_deref() == Some(namespace)
                    && metrics.key.pod_name.as_deref() == Some(name)
            })
            .collect();
        row.util_pct = matching
            .iter()
            .filter_map(|metrics| metrics.gpu_util_pct)
            .max_by(|a, b| a.total_cmp(b));
        row.vram_pct = matching
            .iter()
            .filter_map(|metrics| metrics.vram_pct)
            .max_by(|a, b| a.total_cmp(b));
        row.temp_c = matching
            .iter()
            .filter_map(|metrics| metrics.temp_c)
            .max_by(|a, b| a.total_cmp(b));
        let power_values: Vec<f32> = matching
            .iter()
            .filter_map(|metrics| metrics.power_w)
            .collect();
        row.power_w = (!power_values.is_empty()).then(|| power_values.iter().sum());
    }
    snapshot
}

fn render_samples_as_prometheus(samples: &[crate::core::metrics_proxy::MetricSample]) -> String {
    samples
        .iter()
        .map(|sample| {
            let labels = if sample.labels.is_empty() {
                String::new()
            } else {
                format!(
                    "{{{}}}",
                    sample
                        .labels
                        .iter()
                        .map(|(key, value)| {
                            format!(
                                "{key}=\"{}\"",
                                value.replace('\\', "\\\\").replace('"', "\\\"")
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(",")
                )
            };
            format!("{}{labels} {}\n", sample.name, sample.value)
        })
        .collect()
}

pub fn gpu_snapshot_map(snapshot: &AcceleratorSnapshot) -> BTreeMap<String, GpuPodInfo> {
    snapshot
        .gpu_pods
        .iter()
        .map(|row| (row.key(), row.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn extension_view_labels_and_keys_are_stable() {
        assert_eq!(ExtensionViewKind::Accelerators.label(), "Accelerators");
        assert_eq!(ExtensionViewKind::VirtualMachines.key(), "virtual-machines");
    }

    #[test]
    fn accelerator_snapshot_helpers_join_node_pod_and_dcgm() {
        let snapshot = AcceleratorSnapshot {
            dcgm: vec![DcgmGpuMetrics {
                key: crate::modules::gpu::dcgm::DcgmGpuKey {
                    node: "node-a".into(),
                    gpu_id: "GPU-1".into(),
                    pod_namespace: Some("ml".into()),
                    pod_name: Some("trainer-0".into()),
                    ..Default::default()
                },
                gpu_util_pct: Some(12.0),
                ..Default::default()
            }],
            gpu_pods: vec![GpuPodInfo {
                namespace: "ml".into(),
                pod: "trainer-0".into(),
                node_name: Some("node-a".into()),
                request: PodGpuRequest {
                    total_extended: 1,
                    ..Default::default()
                },
            }],
            ..Default::default()
        };
        assert_eq!(
            snapshot
                .pod_gpu("ml", "trainer-0")
                .unwrap()
                .request
                .requested_gpus(),
            1
        );
        assert_eq!(snapshot.max_util_for_pod("ml", "trainer-0"), Some(12.0));
        assert_eq!(snapshot.dcgm_for_node("node-a").len(), 1);
        assert!(snapshot.dcgm_for_node("node-b").is_empty());
    }

    #[test]
    fn extension_snapshot_default_is_empty() {
        let snapshot = ExtensionSnapshot::default();
        assert!(snapshot.errors.is_empty());
        assert!(snapshot.training.groups.is_empty());
        let _ = Instant::now();
    }
}

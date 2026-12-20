use super::engine::{FinOpsEngine, FinOpsMetrics, FinOpsSnapshot};
use crate::kubernetes::KubeClient;
use crate::modules::gpu::discovery::pod_gpu_request;
use crate::modules::gpu::waste::{GpuPodSample, IdleGpuDetector};
use k8s_openapi::api::core::v1::{Node, PersistentVolumeClaim, Pod};
use kube::api::ListParams;
use kube::Api;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Collect live cluster inputs (nodes, pods, PVCs, metrics-server + DCGM) and
/// recompute the complete FinOps snapshot. Runs entirely on the Tokio runtime.
pub async fn collect_finops_snapshot(
    kube_client: &KubeClient,
    engine: &FinOpsEngine,
    idle_detector: Arc<Mutex<IdleGpuDetector>>,
) -> Result<FinOpsSnapshot, String> {
    let client = kube_client
        .get_client()
        .await
        .map_err(|error| format!("{error:#}"))?;
    let node_api: Api<Node> = Api::all(client.clone());
    let pod_api: Api<Pod> = Api::all(client.clone());
    let pvc_api: Api<PersistentVolumeClaim> = Api::all(client.clone());
    let nodes = node_api
        .list(&ListParams::default())
        .await
        .map_err(|error| format!("Failed to list nodes: {error}"))?
        .items;
    let pods = pod_api
        .list(&ListParams::default())
        .await
        .map_err(|error| format!("Failed to list pods: {error}"))?
        .items;
    let pvcs = pvc_api
        .list(&ListParams::default())
        .await
        .map_err(|error| format!("Failed to list PVCs: {error}"))?
        .items;

    let pod_metrics = kube_client.top_pods(None).await.unwrap_or_default();
    let node_metrics = kube_client.top_nodes().await.unwrap_or_default();
    let gpu_snapshot = crate::modules::snapshot::collect_gpu_table_snapshot(&client).await;
    let dcgm = gpu_snapshot.dcgm;

    let mut gpu_samples = Vec::new();
    for pod in &pods {
        let request = pod_gpu_request(pod);
        if !request.has_gpu() {
            continue;
        }
        let namespace = pod.metadata.namespace.clone().unwrap_or_default();
        let name = pod.metadata.name.clone().unwrap_or_default();
        let max_util = dcgm
            .iter()
            .filter(|row| {
                row.key.pod_namespace.as_deref() == Some(namespace.as_str())
                    && row.key.pod_name.as_deref() == Some(name.as_str())
            })
            .filter_map(|row| row.gpu_util_pct)
            .max_by(|a, b| a.total_cmp(b));
        gpu_samples.push(GpuPodSample {
            namespace,
            pod: name,
            gpu_count: request.requested_gpus(),
            max_util_pct: max_util,
        });
    }
    let idle_gpu_pods = idle_detector
        .lock()
        .map(|mut detector| detector.observe(&gpu_samples, Instant::now()))
        .unwrap_or_default();
    let metrics = FinOpsMetrics::from_live(&pod_metrics, &node_metrics, &dcgm, &idle_gpu_pods);
    Ok(engine.compute(&nodes, &pods, &pvcs, Some(&metrics)))
}

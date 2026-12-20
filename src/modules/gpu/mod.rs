pub mod dcgm;
pub mod discovery;
pub mod waste;

pub use dcgm::{
    discover_dcgm_targets, exporter_target_from_pod, parse_dcgm_samples, DcgmExporterTarget,
    DcgmGpuKey, DcgmGpuMetrics,
};
pub use discovery::{
    classify_accelerator_resource, diagnose_pending_dra, discover_gpu_nodes, node_gpu_info,
    parse_dra_device_class, parse_dra_resource_claim, parse_dra_resource_slice, parse_quantity_u64,
    pod_dra_claim_names, pod_gpu_request, resolve_dra_allocations, AcceleratorVendor,
    DraAllocation, DraDeviceClass, DraDeviceRef, DraResourceClaim, DraResourceSlice, DraVersion,
    ExtendedResource, NodeGpuInfo, PendingDraDiagnosis, PodGpuRequest,
};
pub use waste::{GpuPodSample, IdleGpuDetector, IdleGpuPod, WasteConfig};

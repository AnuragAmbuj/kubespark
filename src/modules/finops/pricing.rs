use crate::kubernetes::admin::{parse_cpu, parse_memory};
use crate::modules::gpu::discovery::{classify_accelerator_resource, is_mig_resource};
use crate::settings::FinOpsSettings;
use anyhow::{Context, Result};
use k8s_openapi::api::core::v1::Node;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

pub const HOURS_PER_MONTH: f64 = 730.0;
pub const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
pub const SPOT_FALLBACK_FACTOR: f64 = 0.35;

const EMBEDDED_CATALOG_ZST: &[u8] = include_bytes!("../../../assets/pricing_catalog.json.zst");

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct PricingCatalog {
    pub version: String,
    pub updated: String,
    #[serde(default)]
    pub entries: Vec<PricingEntry>,
    #[serde(default)]
    pub gpu_skus: Vec<GpuSkuRate>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PricingEntry {
    pub provider: String,
    pub region: String,
    pub instance_type: String,
    #[serde(default = "default_on_demand")]
    pub capacity_type: String,
    pub hourly_usd: f64,
}

fn default_on_demand() -> String {
    "on-demand".to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GpuSkuRate {
    pub provider: String,
    pub region: String,
    pub sku: String,
    pub hourly_usd: f64,
}

impl PricingCatalog {
    pub fn load_embedded() -> Self {
        static CATALOG: OnceLock<PricingCatalog> = OnceLock::new();
        CATALOG
            .get_or_init(|| {
                let decoded = zstd::decode_all(EMBEDDED_CATALOG_ZST)
                    .context("Failed to decompress embedded pricing catalog");
                match decoded {
                    Ok(bytes) => serde_json::from_slice(&bytes)
                        .context("Invalid embedded pricing catalog JSON")
                        .unwrap_or_else(|error| {
                            log::error!("{error:#}");
                            Self::fallback_minimal()
                        }),
                    Err(error) => {
                        log::error!("{error:#}");
                        Self::fallback_minimal()
                    }
                }
            })
            .clone()
    }

    fn fallback_minimal() -> Self {
        Self {
            version: "fallback".into(),
            updated: String::new(),
            entries: Vec::new(),
            gpu_skus: Vec::new(),
        }
    }

    pub fn from_json_slice(bytes: &[u8]) -> Result<Self> {
        let bytes = if bytes.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
            zstd::decode_all(bytes)?
        } else {
            bytes.to_vec()
        };
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub fn entry_rate(
        &self,
        provider: &str,
        region: &str,
        instance_type: &str,
        capacity_type: &str,
    ) -> Option<f64> {
        let provider = provider.to_lowercase();
        let region = region.to_lowercase();
        let instance_type = instance_type.to_lowercase();
        let capacity_type = capacity_type.to_lowercase();
        self.entries.iter().find_map(|entry| {
            (entry.provider.to_lowercase() == provider
                && (entry.region.to_lowercase() == region || entry.region == "global")
                && entry.instance_type.to_lowercase() == instance_type
                && entry.capacity_type.to_lowercase() == capacity_type)
                .then_some(entry.hourly_usd)
        })
    }

    pub fn gpu_sku_rate(&self, provider: &str, region: &str, sku: &str) -> Option<f64> {
        let provider = provider.to_lowercase();
        let region = region.to_lowercase();
        let sku = sku.to_lowercase();
        self.gpu_skus
            .iter()
            .find(|rate| {
                rate.provider.to_lowercase() == provider
                    && (rate.region.to_lowercase() == region || rate.region == "global")
                    && rate.sku.to_lowercase() == sku
            })
            .map(|rate| rate.hourly_usd)
    }

    pub fn hourly_rate(
        &self,
        provider: Provider,
        region: &str,
        instance_type: &str,
        is_spot: bool,
    ) -> Option<(f64, PricingSource)> {
        let provider_key = provider.catalog_key();
        let capacity = if is_spot { "spot" } else { "on-demand" };
        if let Some(rate) = self.entry_rate(provider_key, region, instance_type, capacity) {
            return Some((
                rate,
                if is_spot {
                    PricingSource::CatalogSpot
                } else {
                    PricingSource::Catalog
                },
            ));
        }
        if is_spot {
            if let Some(on_demand) =
                self.entry_rate(provider_key, region, instance_type, "on-demand")
            {
                return Some((
                    on_demand * SPOT_FALLBACK_FACTOR,
                    PricingSource::CatalogSpotEstimated,
                ));
            }
        }
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Provider {
    Aws,
    Gcp,
    Azure,
    CoreWeave,
    Lambda,
    Nebius,
    RunPod,
    Local,
}

impl Provider {
    pub fn catalog_key(self) -> &'static str {
        match self {
            Provider::Aws => "aws",
            Provider::Gcp => "gcp",
            Provider::Azure => "azure",
            Provider::CoreWeave => "coreweave",
            Provider::Lambda => "lambda",
            Provider::Nebius => "nebius",
            Provider::RunPod => "runpod",
            Provider::Local => "local",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Provider::Aws => "AWS",
            Provider::Gcp => "GCP",
            Provider::Azure => "Azure",
            Provider::CoreWeave => "CoreWeave",
            Provider::Lambda => "Lambda",
            Provider::Nebius => "Nebius",
            Provider::RunPod => "RunPod",
            Provider::Local => "Local/On-Prem",
        }
    }

    fn default_region(self) -> &'static str {
        match self {
            Provider::Aws => "us-east-1",
            Provider::Gcp => "us-central1",
            Provider::Azure => "eastus",
            _ => "global",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapacityType {
    OnDemand,
    Spot,
}

impl CapacityType {
    pub fn label(self) -> &'static str {
        match self {
            CapacityType::OnDemand => "On-Demand",
            CapacityType::Spot => "Spot",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegionConfidence {
    Exact,
    EstimatedRegion,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PricingSource {
    Catalog,
    CatalogSpot,
    CatalogSpotEstimated,
    GcpAttachedGpu,
    FallbackUnitRates,
    Unpriced,
}

impl PricingSource {
    pub fn label(self) -> &'static str {
        match self {
            PricingSource::Catalog => "Catalog",
            PricingSource::CatalogSpot | PricingSource::CatalogSpotEstimated => "Spot",
            PricingSource::GcpAttachedGpu => "Catalog + attached GPU",
            PricingSource::FallbackUnitRates => "Custom",
            PricingSource::Unpriced => "Unpriced",
        }
    }
}

#[derive(Clone, Debug)]
pub struct NodeRate {
    pub node_name: String,
    pub provider: Provider,
    pub region: String,
    pub region_confidence: RegionConfidence,
    pub instance_type: Option<String>,
    pub capacity_type: CapacityType,
    pub pricing_source: PricingSource,
    pub gross_hourly_usd: f64,
    pub net_hourly_usd: f64,
    pub alloc_cpu_cores: f64,
    pub alloc_ram_gib: f64,
    pub alloc_gpu_units: f64,
    pub p_cpu_per_core_hr: f64,
    pub p_ram_per_gib_hr: f64,
    pub p_gpu_per_unit_hr: f64,
    pub gpu_model: Option<String>,
    pub time_slicing_replicas: u32,
}

impl NodeRate {
    pub fn unpriced(&self) -> bool {
        self.pricing_source == PricingSource::Unpriced
    }

    pub fn pricing_tier_label(&self) -> &'static str {
        if self.unpriced() {
            "Unpriced"
        } else if self.pricing_source == PricingSource::FallbackUnitRates {
            "Custom"
        } else {
            self.capacity_type.label()
        }
    }
}

fn label<'a>(node: &'a Node, key: &str) -> Option<&'a str> {
    node.metadata
        .labels
        .as_ref()
        .and_then(|labels| labels.get(key))
        .map(String::as_str)
        .filter(|value| !value.is_empty())
}

fn detect_provider(node: &Node) -> Provider {
    let provider_id = node
        .spec
        .as_ref()
        .and_then(|spec| spec.provider_id.as_deref())
        .unwrap_or("")
        .to_lowercase();
    if provider_id.starts_with("aws://") {
        Provider::Aws
    } else if provider_id.starts_with("gce://") || provider_id.starts_with("gcp://") {
        Provider::Gcp
    } else if provider_id.starts_with("azure://") {
        Provider::Azure
    } else if provider_id.starts_with("coreweave://") {
        Provider::CoreWeave
    } else if provider_id.starts_with("lambda://") {
        Provider::Lambda
    } else if provider_id.starts_with("nebius://") {
        Provider::Nebius
    } else if provider_id.starts_with("runpod://") {
        Provider::RunPod
    } else if let Some(cloud) =
        label(node, "kubespark.io/provider").or_else(|| label(node, "cloud"))
    {
        match cloud.to_lowercase().as_str() {
            "aws" | "eks" => Provider::Aws,
            "gcp" | "gke" => Provider::Gcp,
            "azure" | "aks" => Provider::Azure,
            "coreweave" => Provider::CoreWeave,
            "lambda" => Provider::Lambda,
            "nebius" => Provider::Nebius,
            "runpod" => Provider::RunPod,
            _ => Provider::Local,
        }
    } else {
        Provider::Local
    }
}

fn detect_instance_type(node: &Node) -> Option<String> {
    label(node, "node.kubernetes.io/instance-type")
        .or_else(|| label(node, "beta.kubernetes.io/instance-type"))
        .map(str::to_string)
}

fn detect_region(node: &Node, provider: Provider) -> (String, RegionConfidence) {
    if let Some(region) = label(node, "topology.kubernetes.io/region")
        .or_else(|| label(node, "failure-domain.beta.kubernetes.io/region"))
    {
        return (region.to_string(), RegionConfidence::Exact);
    }
    (
        provider.default_region().to_string(),
        RegionConfidence::EstimatedRegion,
    )
}

fn detect_spot(node: &Node) -> bool {
    label(node, "karpenter.sh/capacity-type") == Some("spot")
        || label(node, "eks.amazonaws.com/capacityType") == Some("SPOT")
        || label(node, "cloud.google.com/gke-spot") == Some("true")
        || label(node, "cloud.google.com/gke-preemptible") == Some("true")
        || label(node, "kubernetes.azure.com/scalesetpriority") == Some("spot")
}

pub fn mig_slice_weight(resource_key: &str) -> Option<f64> {
    let suffix = resource_key.strip_prefix("nvidia.com/mig-")?;
    let compute = suffix.split('g').next()?.parse::<f64>().ok()?;
    if compute <= 0.0 {
        None
    } else {
        Some((compute / 7.0).clamp(1.0 / 7.0, 1.0))
    }
}

fn node_allocatable(node: &Node) -> (f64, f64, f64, Vec<(String, u64)>) {
    let Some(allocatable) = node
        .status
        .as_ref()
        .and_then(|status| status.allocatable.as_ref())
    else {
        return (0.0, 0.0, 0.0, Vec::new());
    };
    let cpu_cores = allocatable
        .get("cpu")
        .map(|q| parse_cpu(&q.0) as f64 / 1000.0)
        .unwrap_or(0.0);
    let ram_gib = allocatable
        .get("memory")
        .map(|q| parse_memory(&q.0) as f64 / GIB)
        .unwrap_or(0.0);
    let mut gpu_resources = Vec::new();
    let mut mig_units = 0.0;
    let mut physical_units = 0.0;
    let mut has_mig = false;
    for (key, quantity) in allocatable {
        if classify_accelerator_resource(key).is_none() {
            continue;
        }
        let count = parse_quantity_u64(&quantity.0).unwrap_or(0);
        if count == 0 {
            continue;
        }
        gpu_resources.push((key.clone(), count));
        if is_mig_resource(key) {
            has_mig = true;
            mig_units += count as f64 * mig_slice_weight(key).unwrap_or(0.0);
        } else {
            physical_units += count as f64;
        }
    }
    let replicas = label(node, "nvidia.com/gpu.replicas")
        .and_then(|value| value.parse::<u32>().ok())
        .filter(|value| *value > 1)
        .unwrap_or(1);
    let gpu_units = if has_mig {
        mig_units * f64::from(replicas)
    } else {
        physical_units * f64::from(replicas)
    };
    (cpu_cores, ram_gib, gpu_units, gpu_resources)
}

fn parse_quantity_u64(value: &str) -> Option<u64> {
    crate::modules::gpu::discovery::parse_quantity_u64(value)
}

fn node_gpu_model(node: &Node, gpu_resources: &[(String, u64)]) -> Option<String> {
    label(node, "nvidia.com/gpu.product")
        .or_else(|| label(node, "accelerator"))
        .or_else(|| label(node, "cloud.google.com/gke-accelerator"))
        .map(str::to_string)
        .or_else(|| {
            gpu_resources
                .iter()
                .find(|(key, _)| !is_mig_resource(key) && key.contains("nvidia"))
                .map(|_| "NVIDIA GPU".to_string())
        })
}

pub fn resolve_node_rate(
    node: &Node,
    catalog: &PricingCatalog,
    settings: &FinOpsSettings,
) -> NodeRate {
    let provider = detect_provider(node);
    let instance_type = detect_instance_type(node);
    let (region, region_confidence) = detect_region(node, provider);
    let is_spot = detect_spot(node);
    let (alloc_cpu_cores, alloc_ram_gib, alloc_gpu_units, gpu_resources) = node_allocatable(node);
    let gpu_model = node_gpu_model(node, &gpu_resources);
    let time_slicing_replicas = label(node, "nvidia.com/gpu.replicas")
        .and_then(|value| value.parse::<u32>().ok())
        .filter(|value| *value > 1)
        .unwrap_or(1);

    let mut gross_hourly = 0.0;
    let mut source = PricingSource::Unpriced;
    if let Some(instance_type) = &instance_type {
        if let Some((rate, mut rate_source)) =
            catalog.hourly_rate(provider, &region, instance_type, is_spot)
        {
            gross_hourly = rate;
            if provider == Provider::Gcp && !is_gcp_gpu_base_vm(instance_type) {
                if let (Some(sku), Some(gpu_count)) = (
                    label(node, "cloud.google.com/gke-accelerator"),
                    gpu_resources
                        .iter()
                        .find(|(key, _)| key == "nvidia.com/gpu")
                        .map(|(_, count)| *count),
                ) {
                    if gpu_count > 0 {
                        if let Some(sku_rate) = catalog.gpu_sku_rate("gcp", &region, sku) {
                            gross_hourly += sku_rate * gpu_count as f64;
                            rate_source = PricingSource::GcpAttachedGpu;
                        }
                    }
                }
            }
            source = rate_source;
        }
    }

    if source == PricingSource::Unpriced {
        let fallback_gpu = gpu_model
            .as_ref()
            .and_then(|model| settings.fallback_gpu_model_rates.get(model))
            .copied()
            .unwrap_or(settings.fallback_gpu_hr);
        let fallback_total = alloc_cpu_cores.max(0.0) * settings.fallback_vcpu_hr
            + alloc_ram_gib.max(0.0) * settings.fallback_gib_hr
            + alloc_gpu_units.max(0.0) * fallback_gpu;
        if fallback_total > 0.0 {
            gross_hourly = fallback_total;
            source = PricingSource::FallbackUnitRates;
        } else {
            gross_hourly = 0.0;
            source = PricingSource::Unpriced;
        }
    }

    let discount = f64::from(settings.discount_pct.clamp(0.0, 100.0)) / 100.0;
    let net_hourly = gross_hourly * (1.0 - discount);
    let (w_cpu, w_ram, w_gpu) = if alloc_gpu_units > 0.0 {
        (0.14, 0.06, 0.80)
    } else {
        (0.65, 0.35, 0.0)
    };
    let p_cpu = if alloc_cpu_cores > 0.0 {
        net_hourly * w_cpu / alloc_cpu_cores
    } else {
        0.0
    };
    let p_ram = if alloc_ram_gib > 0.0 {
        net_hourly * w_ram / alloc_ram_gib
    } else {
        0.0
    };
    let p_gpu = if alloc_gpu_units > 0.0 {
        net_hourly * w_gpu / alloc_gpu_units
    } else {
        0.0
    };

    NodeRate {
        node_name: node.metadata.name.clone().unwrap_or_default(),
        provider,
        region,
        region_confidence,
        instance_type,
        capacity_type: if is_spot {
            CapacityType::Spot
        } else {
            CapacityType::OnDemand
        },
        pricing_source: source,
        gross_hourly_usd: gross_hourly,
        net_hourly_usd: net_hourly,
        alloc_cpu_cores,
        alloc_ram_gib,
        alloc_gpu_units,
        p_cpu_per_core_hr: p_cpu,
        p_ram_per_gib_hr: p_ram,
        p_gpu_per_unit_hr: p_gpu,
        gpu_model,
        time_slicing_replicas,
    }
}

fn is_gcp_gpu_base_vm(instance_type: &str) -> bool {
    let lower = instance_type.to_lowercase();
    lower.starts_with("a2-") || lower.starts_with("a3-") || lower.starts_with("g2-")
}

pub async fn refresh_catalog_from_manager(
    url: &str,
    timeout: std::time::Duration,
) -> Result<PricingCatalog> {
    let response = reqwest::Client::builder()
        .timeout(timeout)
        .build()?
        .get(url)
        .send()
        .await?;
    if !response.status().is_success() {
        anyhow::bail!(
            "pricing catalog refresh returned HTTP {}",
            response.status()
        );
    }
    let bytes = response.bytes().await?;
    PricingCatalog::from_json_slice(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use k8s_openapi::api::core::v1::Node;
    use serde_json::json;

    fn node(json: serde_json::Value) -> Node {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn embedded_catalog_loads_and_resolves_cloud_rates() {
        let catalog = PricingCatalog::load_embedded();
        assert!(catalog.entries.len() > 10);
        assert_eq!(
            catalog.hourly_rate(Provider::Aws, "us-east-1", "m5.large", false),
            Some((0.096, PricingSource::Catalog))
        );
        assert_eq!(
            catalog.hourly_rate(Provider::Gcp, "us-central1", "n2-standard-8", false),
            Some((0.388, PricingSource::Catalog))
        );
        assert_eq!(
            catalog.hourly_rate(Provider::Azure, "eastus", "Standard_D4s_v5", false),
            Some((0.192, PricingSource::Catalog))
        );
        assert_eq!(
            catalog.hourly_rate(Provider::Aws, "us-east-1", "m5.2xlarge", true),
            Some((0.1344, PricingSource::CatalogSpot))
        );
        // Missing spot price falls back to 35% of on-demand.
        let estimated = catalog
            .hourly_rate(Provider::Aws, "us-east-1", "m5.xlarge", true)
            .unwrap();
        assert_eq!(estimated.1, PricingSource::CatalogSpotEstimated);
        assert!((estimated.0 - 0.192 * SPOT_FALLBACK_FACTOR).abs() < 1e-9);
        let unknown_spot = catalog
            .hourly_rate(Provider::Aws, "us-east-1", "c5.4xlarge", true)
            .unwrap();
        assert_eq!(unknown_spot.1, PricingSource::CatalogSpotEstimated);
        assert!((unknown_spot.0 - 0.68 * SPOT_FALLBACK_FACTOR).abs() < 1e-9);
    }

    #[test]
    fn resolves_aws_node_rate_and_component_split() {
        let catalog = PricingCatalog::load_embedded();
        let settings = FinOpsSettings::default();
        let n = node(json!({
            "metadata": {"name": "aws-node", "labels": {
                "node.kubernetes.io/instance-type": "m5.large",
                "topology.kubernetes.io/region": "us-east-1"
            }},
            "spec": {"providerID": "aws:///us-east-1/i-123"},
            "status": {"allocatable": {"cpu": "2", "memory": "8Gi"}}
        }));
        let rate = resolve_node_rate(&n, &catalog, &settings);
        assert_eq!(rate.provider, Provider::Aws);
        assert_eq!(rate.region, "us-east-1");
        assert_eq!(rate.region_confidence, RegionConfidence::Exact);
        assert_eq!(rate.pricing_source, PricingSource::Catalog);
        assert!((rate.net_hourly_usd - 0.096).abs() < 1e-9);
        let cpu_share = rate.p_cpu_per_core_hr * rate.alloc_cpu_cores;
        let ram_share = rate.p_ram_per_gib_hr * rate.alloc_ram_gib;
        assert!((cpu_share - 0.096 * 0.65).abs() < 1e-9);
        assert!((ram_share - 0.096 * 0.35).abs() < 1e-9);
        assert_eq!(rate.p_gpu_per_unit_hr, 0.0);
    }

    #[test]
    fn applies_cluster_discount() {
        let catalog = PricingCatalog::load_embedded();
        let settings = FinOpsSettings {
            discount_pct: 25.0,
            ..Default::default()
        };
        let n = node(json!({
            "metadata": {"name": "aws-node", "labels": {
                "node.kubernetes.io/instance-type": "p5.48xlarge",
                "topology.kubernetes.io/region": "us-east-1"
            }},
            "spec": {"providerID": "aws:///us-east-1/i-123"},
            "status": {"allocatable": {"cpu": "192", "memory": "2048Gi", "nvidia.com/gpu": "8"}}
        }));
        let rate = resolve_node_rate(&n, &catalog, &settings);
        assert!((rate.gross_hourly_usd - 98.32).abs() < 1e-9);
        assert!((rate.net_hourly_usd - 98.32 * 0.75).abs() < 1e-9);
        assert_eq!(rate.alloc_gpu_units, 8.0);
        let gpu_share = rate.p_gpu_per_unit_hr * 8.0;
        assert!((gpu_share - rate.net_hourly_usd * 0.80).abs() < 1e-9);
    }

    #[test]
    fn gcp_attached_gpu_rule_adds_accelerator_hourly_rate() {
        let catalog = PricingCatalog::load_embedded();
        let settings = FinOpsSettings::default();
        let n = node(json!({
            "metadata": {"name": "gcp-node", "labels": {
                "node.kubernetes.io/instance-type": "n1-standard-8",
                "topology.kubernetes.io/region": "us-central1",
                "cloud.google.com/gke-accelerator": "nvidia-tesla-t4"
            }},
            "spec": {"providerID": "gce://proj/us-central1/instance"},
            "status": {"allocatable": {"cpu": "8", "memory": "30Gi", "nvidia.com/gpu": "2"}}
        }));
        let rate = resolve_node_rate(&n, &catalog, &settings);
        assert_eq!(rate.pricing_source, PricingSource::GcpAttachedGpu);
        assert!((rate.net_hourly_usd - (0.38 + 2.0 * 0.35)).abs() < 1e-9);
    }

    #[test]
    fn mig_slice_weights_and_time_slicing_are_applied() {
        assert!((mig_slice_weight("nvidia.com/mig-1g.10gb").unwrap() - 1.0 / 7.0).abs() < 1e-9);
        assert!((mig_slice_weight("nvidia.com/mig-3g.40gb").unwrap() - 3.0 / 7.0).abs() < 1e-9);
        assert!((mig_slice_weight("nvidia.com/mig-7g.80gb").unwrap() - 1.0).abs() < 1e-9);

        let catalog = PricingCatalog::load_embedded();
        let settings = FinOpsSettings::default();
        let mig_node = node(json!({
            "metadata": {"name": "mig-node", "labels": {
                "node.kubernetes.io/instance-type": "a2-highgpu-1g",
                "topology.kubernetes.io/region": "us-central1"
            }},
            "spec": {"providerID": "gce://proj/us-central1/instance"},
            "status": {"allocatable": {
                "cpu": "12", "memory": "85Gi",
                "nvidia.com/mig-1g.10gb": "2",
                "nvidia.com/mig-3g.40gb": "1"
            }}
        }));
        let rate = resolve_node_rate(&mig_node, &catalog, &settings);
        let expected_units = 2.0 / 7.0 + 3.0 / 7.0;
        assert!((rate.alloc_gpu_units - expected_units).abs() < 1e-9);
        let gpu_share = rate.p_gpu_per_unit_hr * rate.alloc_gpu_units;
        assert!((gpu_share - rate.net_hourly_usd * 0.80).abs() < 1e-9);

        let ts_node = node(json!({
            "metadata": {"name": "ts-node", "labels": {
                "node.kubernetes.io/instance-type": "p5.48xlarge",
                "topology.kubernetes.io/region": "us-east-1",
                "nvidia.com/gpu.replicas": "4"
            }},
            "spec": {"providerID": "aws:///us-east-1/i-123"},
            "status": {"allocatable": {"cpu": "192", "memory": "2048Gi", "nvidia.com/gpu": "8"}}
        }));
        let rate = resolve_node_rate(&ts_node, &catalog, &settings);
        assert_eq!(rate.alloc_gpu_units, 32.0);
    }

    #[test]
    fn unknown_and_bare_metal_nodes_are_unpriced_without_fallback() {
        let catalog = PricingCatalog::load_embedded();
        let settings = FinOpsSettings::default();
        let n = node(json!({
            "metadata": {"name": "kind-control-plane", "labels": {"node.kubernetes.io/instance-type": "kind"}},
            "status": {"allocatable": {"cpu": "8", "memory": "32Gi"}}
        }));
        let rate = resolve_node_rate(&n, &catalog, &settings);
        assert_eq!(rate.provider, Provider::Local);
        assert!(rate.unpriced());
        assert_eq!(rate.net_hourly_usd, 0.0);
    }

    #[test]
    fn fallback_unit_rates_price_unknown_nodes() {
        let catalog = PricingCatalog::load_embedded();
        let settings = FinOpsSettings {
            fallback_vcpu_hr: 0.03,
            fallback_gib_hr: 0.004,
            fallback_gpu_hr: 2.5,
            ..Default::default()
        };
        let n = node(json!({
            "metadata": {"name": "on-prem", "labels": {"node.kubernetes.io/instance-type": "baremetal"}},
            "status": {"allocatable": {"cpu": "16", "memory": "64Gi", "nvidia.com/gpu": "2"}}
        }));
        let rate = resolve_node_rate(&n, &catalog, &settings);
        assert_eq!(rate.pricing_source, PricingSource::FallbackUnitRates);
        let expected = 16.0 * 0.03 + 64.0 * 0.004 + 2.0 * 2.5;
        assert!((rate.net_hourly_usd - expected).abs() < 1e-9);
    }
}

use bitflags::bitflags;
use k8s_openapi::api::core::v1::{Pod, Service};
use k8s_openapi::apimachinery::pkg::apis::meta::v1::{APIGroup, APIResource};
use kube::{Api, Client};
use std::collections::HashMap;

use super::metrics_proxy::{MetricsError, MetricsProxy};

bitflags! {
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub struct ClusterCapabilities: u64 {
        const DRA_V1            = 1 << 0;
        const DRA_V1BETA2       = 1 << 1;
        const DRA_V1BETA1       = 1 << 2;
        const DCGM_EXPORTER     = 1 << 3;
        const LWS               = 1 << 4;
        const INFERENCE_EXT     = 1 << 5;
        const KSERVE            = 1 << 6;
        const KUBERAY           = 1 << 7;
        const KUEUE             = 1 << 8;
        const VOLCANO           = 1 << 9;
        const KUBEFLOW_TRAINING = 1 << 10;
        const JOBSET            = 1 << 11;
        const CNPG              = 1 << 12;
        const STRIMZI           = 1 << 13;
        const ARGOCD            = 1 << 14;
        const FLUX              = 1 << 15;
        const KUBEVIRT          = 1 << 16;
        const CILIUM_HUBBLE     = 1 << 17;
        const CILIUM_EBPF       = 1 << 18;
    }
}

impl ClusterCapabilities {
    pub fn any_dra(self) -> bool {
        self.intersects(
            ClusterCapabilities::DRA_V1
                | ClusterCapabilities::DRA_V1BETA2
                | ClusterCapabilities::DRA_V1BETA1,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedGvk {
    pub group: String,
    pub version: String,
    pub kind: String,
    pub plural: String,
}

impl ResolvedGvk {
    pub fn api_version(&self) -> String {
        if self.group.is_empty() {
            self.version.clone()
        } else {
            format!("{}/{}", self.group, self.version)
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct CapabilityRegistry {
    pub capabilities: ClusterCapabilities,
    pub gvks: HashMap<&'static str, ResolvedGvk>,
    /// Resource kinds/groups that returned 403; modules render a subtle lock
    /// indicator instead of retrying or showing toasts.
    pub rbac_denied: Vec<String>,
    pub last_error: Option<String>,
}

impl CapabilityRegistry {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn has(&self, capability: ClusterCapabilities) -> bool {
        self.capabilities.contains(capability)
    }

    pub fn gvk(&self, logical_key: &str) -> Option<&ResolvedGvk> {
        self.gvks.get(logical_key)
    }

    pub fn is_rbac_denied(&self, needle: &str) -> bool {
        self.rbac_denied
            .iter()
            .any(|entry| entry.to_lowercase().contains(&needle.to_lowercase()))
    }

    /// Discover API groups, CRDs and label-discovered components for the
    /// connected cluster. 403/404 responses degrade to missing capabilities
    /// and are never retried.
    pub async fn discover(client: &Client, fallback_namespace: Option<&str>) -> Self {
        let mut registry = Self::empty();
        let groups = match client.list_api_groups().await {
            Ok(list) => list,
            Err(error) => {
                registry.last_error = Some(error.to_string());
                if is_forbidden(&error) {
                    registry
                        .rbac_denied
                        .push("Insufficient RBAC to discover API groups".to_string());
                }
                return registry;
            }
        };

        let discovered = discover_groups(client, &groups.groups, &mut registry).await;
        let dcgm = discover_dcgm_exporter(client, fallback_namespace, &mut registry).await;
        let hubble_relay = discover_hubble_relay(client, fallback_namespace, &mut registry).await;
        registry.apply_discovered(discovered, dcgm, hubble_relay);
        registry
    }

    #[allow(clippy::type_complexity)]
    pub(super) fn apply_discovered(
        &mut self,
        mut groups: HashMap<String, DiscoveredGroup>,
        dcgm_exporter: bool,
        mut hubble_relay: bool,
    ) {
        let cilium_installed = groups.contains_key("cilium.io");
        if !cilium_installed {
            hubble_relay = false;
        } else {
            self.capabilities.insert(ClusterCapabilities::CILIUM_EBPF);
        }
        if hubble_relay {
            self.capabilities.insert(ClusterCapabilities::CILIUM_HUBBLE);
        }
        if dcgm_exporter {
            self.capabilities.insert(ClusterCapabilities::DCGM_EXPORTER);
        }

        // DRA: record which versions exist and pick v1 > v1beta2 > v1beta1.
        if let Some(group) = groups.get("resource.k8s.io") {
            let versions = group.versions.clone();
            if versions.iter().any(|v| v == "v1") {
                self.capabilities.insert(ClusterCapabilities::DRA_V1);
            }
            if versions.iter().any(|v| v == "v1beta2") {
                self.capabilities.insert(ClusterCapabilities::DRA_V1BETA2);
            }
            if versions.iter().any(|v| v == "v1beta1") {
                self.capabilities.insert(ClusterCapabilities::DRA_V1BETA1);
            }
            let chosen = pick_version(group, &["v1", "v1beta2", "v1beta1"]);
            if let Some(version) = chosen {
                self.resolve_resources(
                    "resource.k8s.io",
                    &version,
                    group.resources.as_deref(),
                    &[
                        ("device_class", "DeviceClass", "deviceclasses"),
                        ("resource_slice", "ResourceSlice", "resourceslices"),
                        ("resource_claim", "ResourceClaim", "resourceclaims"),
                    ],
                );
            }
        }

        let single_group_rules: &[(&str, ClusterCapabilities, &[(&str, &str, &str)])] = &[
            (
                "leaderworkerset.x-k8s.io",
                ClusterCapabilities::LWS,
                &[("leader_worker_set", "LeaderWorkerSet", "leaderworkersets")],
            ),
            (
                "serving.kserve.io",
                ClusterCapabilities::KSERVE,
                &[("inference_service", "InferenceService", "inferenceservices")],
            ),
            (
                "ray.io",
                ClusterCapabilities::KUBERAY,
                &[
                    ("ray_service", "RayService", "rayservices"),
                    ("ray_job", "RayJob", "rayjobs"),
                    ("ray_cluster", "RayCluster", "rayclusters"),
                ],
            ),
            (
                "kueue.x-k8s.io",
                ClusterCapabilities::KUEUE,
                &[
                    ("cluster_queue", "ClusterQueue", "clusterqueues"),
                    ("local_queue", "LocalQueue", "localqueues"),
                    ("workload", "Workload", "workloads"),
                ],
            ),
            (
                "scheduling.volcano.sh",
                ClusterCapabilities::VOLCANO,
                &[
                    ("queue", "Queue", "queues"),
                    ("pod_group", "PodGroup", "podgroups"),
                ],
            ),
            (
                "kubeflow.org",
                ClusterCapabilities::KUBEFLOW_TRAINING,
                &[("pytorch_job", "PyTorchJob", "pytorchjobs")],
            ),
            (
                "trainer.kubeflow.org",
                ClusterCapabilities::KUBEFLOW_TRAINING,
                &[("train_job", "TrainJob", "trainjobs")],
            ),
            (
                "jobset.x-k8s.io",
                ClusterCapabilities::JOBSET,
                &[("job_set", "JobSet", "jobsets")],
            ),
            (
                "postgresql.cnpg.io",
                ClusterCapabilities::CNPG,
                &[
                    ("cnpg_cluster", "Cluster", "clusters"),
                    ("cnpg_backup", "Backup", "backups"),
                ],
            ),
            (
                "kafka.strimzi.io",
                ClusterCapabilities::STRIMZI,
                &[
                    ("kafka", "Kafka", "kafkas"),
                    ("kafka_node_pool", "KafkaNodePool", "kafkanodepools"),
                    ("kafka_topic", "KafkaTopic", "kafkatopics"),
                ],
            ),
            (
                "argoproj.io",
                ClusterCapabilities::ARGOCD,
                &[("argocd_application", "Application", "applications")],
            ),
            (
                "kustomize.toolkit.fluxcd.io",
                ClusterCapabilities::FLUX,
                &[("flux_kustomization", "Kustomization", "kustomizations")],
            ),
            (
                "helm.toolkit.fluxcd.io",
                ClusterCapabilities::FLUX,
                &[("flux_helm_release", "HelmRelease", "helmreleases")],
            ),
            (
                "kubevirt.io",
                ClusterCapabilities::KUBEVIRT,
                &[
                    ("virtual_machine", "VirtualMachine", "virtualmachines"),
                    (
                        "virtual_machine_instance",
                        "VirtualMachineInstance",
                        "virtualmachineinstances",
                    ),
                    (
                        "virtual_machine_instance_migration",
                        "VirtualMachineInstanceMigration",
                        "virtualmachineinstancemigrations",
                    ),
                ],
            ),
            (
                "cilium.io",
                ClusterCapabilities::CILIUM_HUBBLE,
                &[(
                    "cilium_network_policy",
                    "CiliumNetworkPolicy",
                    "ciliumnetworkpolicies",
                )],
            ),
        ];

        for (group_name, capability, resources) in single_group_rules {
            let Some(group) = groups.remove(*group_name) else {
                continue;
            };
            let Some(version) = group
                .preferred_version
                .clone()
                .or_else(|| group.versions.first().cloned())
            else {
                continue;
            };
            if *capability == ClusterCapabilities::CILIUM_HUBBLE {
                self.resolve_resources(group_name, &version, group.resources.as_deref(), resources);
                continue;
            }
            let mut found_any = false;
            for (key, kind, plural) in *resources {
                if let Some(gvk) = find_resource(
                    group_name,
                    &version,
                    group.resources.as_deref(),
                    kind,
                    plural,
                ) {
                    self.gvks.insert(*key, gvk);
                    found_any = true;
                }
            }
            if found_any {
                self.capabilities.insert(*capability);
            }
        }

        // Inference API groups: either the modern or legacy group activates the module.
        for group_name in [
            "inference.networking.k8s.io",
            "inference.networking.x-k8s.io",
        ] {
            let Some(group) = groups.remove(group_name) else {
                continue;
            };
            let Some(version) = group
                .preferred_version
                .clone()
                .or_else(|| group.versions.first().cloned())
            else {
                continue;
            };
            let resources = [
                ("inference_pool", "InferencePool", "inferencepools"),
                ("inference_model", "InferenceModel", "inferencemodels"),
                (
                    "inference_objective",
                    "InferenceObjective",
                    "inferenceobjectives",
                ),
            ];
            let mut found_any = false;
            for (key, kind, plural) in resources {
                if let Some(gvk) = find_resource(
                    group_name,
                    &version,
                    group.resources.as_deref(),
                    kind,
                    plural,
                ) {
                    self.gvks.insert(key, gvk);
                    found_any = true;
                }
            }
            if found_any {
                self.capabilities.insert(ClusterCapabilities::INFERENCE_EXT);
            }
        }
    }

    fn resolve_resources(
        &mut self,
        group: &str,
        version: &str,
        resources: Option<&[APIResource]>,
        wanted: &[(&'static str, &'static str, &'static str)],
    ) {
        for (key, kind, plural) in wanted {
            if let Some(gvk) = find_resource(group, version, resources, kind, plural) {
                self.gvks.insert(key, gvk);
            }
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct DiscoveredGroup {
    pub versions: Vec<String>,
    pub preferred_version: Option<String>,
    pub resources: Option<Vec<APIResource>>,
}

fn pick_version(group: &DiscoveredGroup, priority: &[&str]) -> Option<String> {
    if let Some(preferred) = &group.preferred_version {
        if priority.contains(&preferred.as_str()) {
            return Some(preferred.clone());
        }
    }
    for version in priority {
        if group.versions.iter().any(|v| v == version) {
            return Some((*version).to_string());
        }
    }
    group
        .preferred_version
        .clone()
        .or_else(|| group.versions.first().cloned())
}

fn find_resource(
    group: &str,
    version: &str,
    resources: Option<&[APIResource]>,
    kind: &str,
    plural: &str,
) -> Option<ResolvedGvk> {
    let resources = resources?;
    resources
        .iter()
        .find(|resource| {
            !resource.name.contains('/') && (resource.name == plural || resource.kind == kind)
        })
        .map(|resource| ResolvedGvk {
            group: group.to_string(),
            version: version.to_string(),
            kind: resource.kind.clone(),
            plural: resource.name.clone(),
        })
}

async fn discover_groups(
    client: &Client,
    groups: &[APIGroup],
    registry: &mut CapabilityRegistry,
) -> HashMap<String, DiscoveredGroup> {
    let wanted = [
        "resource.k8s.io",
        "leaderworkerset.x-k8s.io",
        "inference.networking.k8s.io",
        "inference.networking.x-k8s.io",
        "serving.kserve.io",
        "ray.io",
        "kueue.x-k8s.io",
        "scheduling.volcano.sh",
        "kubeflow.org",
        "trainer.kubeflow.org",
        "jobset.x-k8s.io",
        "postgresql.cnpg.io",
        "kafka.strimzi.io",
        "argoproj.io",
        "kustomize.toolkit.fluxcd.io",
        "helm.toolkit.fluxcd.io",
        "kubevirt.io",
        "cilium.io",
    ];
    let mut discovered = HashMap::new();
    let mut tasks = Vec::new();
    for name in wanted {
        let Some(group) = groups.iter().find(|group| group.name == name) else {
            continue;
        };
        let versions: Vec<String> = group
            .versions
            .iter()
            .map(|version| version.version.clone())
            .collect();
        if versions.is_empty() {
            continue;
        }
        let preferred = group
            .preferred_version
            .as_ref()
            .map(|version| version.version.clone())
            .filter(|version| versions.contains(version))
            .or_else(|| versions.first().cloned());
        tasks.push((name.to_string(), versions, preferred));
    }

    let client = client.clone();
    let results =
        futures::future::join_all(tasks.into_iter().map(|(name, versions, preferred)| {
            let client = client.clone();
            async move {
                let Some(version) = preferred.clone() else {
                    return (name, versions, preferred, None, None);
                };
                let api_version = format!("{name}/{version}");
                match client.list_api_group_resources(&api_version).await {
                    Ok(list) => (name, versions, preferred, Some(list.resources), None),
                    Err(error) => {
                        let denied = if is_forbidden(&error) {
                            Some(format!("Insufficient RBAC to list {name} resources"))
                        } else {
                            None
                        };
                        (name, versions, preferred, None, denied)
                    }
                }
            }
        }))
        .await;

    for (name, versions, preferred_version, resources, denied) in results {
        if let Some(message) = denied {
            if !registry.rbac_denied.contains(&message) {
                registry.rbac_denied.push(message);
            }
        }
        discovered.insert(
            name,
            DiscoveredGroup {
                versions,
                preferred_version,
                resources,
            },
        );
    }
    discovered
}

fn is_forbidden(error: &kube::Error) -> bool {
    matches!(error, kube::Error::Api(resp) if resp.code == 403)
}

fn pod_looks_like_dcgm_exporter(pod: &Pod) -> bool {
    let labels = pod.metadata.labels.as_ref();
    let label_match = labels.is_some_and(|labels| {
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

async fn list_pods_with_labels(
    client: &Client,
    selector: &str,
    fallback_namespace: Option<&str>,
) -> Result<Vec<Pod>, kube::Error> {
    let params = kube::api::ListParams::default().labels(selector);
    let all: Api<Pod> = Api::all(client.clone());
    match all.list(&params).await {
        Ok(list) => Ok(list.items),
        Err(error) if is_forbidden(&error) || is_forbidden_not_found(&error) => {
            let Some(namespace) = fallback_namespace else {
                return Err(error);
            };
            let namespaced: Api<Pod> = Api::namespaced(client.clone(), namespace);
            namespaced.list(&params).await.map(|list| list.items)
        }
        Err(error) => Err(error),
    }
}

fn is_forbidden_not_found(error: &kube::Error) -> bool {
    matches!(error, kube::Error::Api(resp) if resp.code == 404)
}

async fn discover_dcgm_exporter(
    client: &Client,
    fallback_namespace: Option<&str>,
    registry: &mut CapabilityRegistry,
) -> bool {
    for selector in [
        "app.kubernetes.io/name=dcgm-exporter",
        "app=nvidia-dcgm-exporter",
    ] {
        match list_pods_with_labels(client, selector, fallback_namespace).await {
            Ok(pods) => {
                if pods.iter().any(pod_looks_like_dcgm_exporter) {
                    return true;
                }
            }
            Err(error) if is_forbidden(&error) => {
                let message = "Insufficient RBAC to list pods for DCGM discovery".to_string();
                if !registry.rbac_denied.contains(&message) {
                    registry.rbac_denied.push(message);
                }
                return false;
            }
            Err(_) => {}
        }
    }
    // Last chance for image-based discovery without labels; bounded by the active
    // namespace when cluster-wide list is denied.
    let pods: Result<Vec<Pod>, kube::Error> = match Api::<Pod>::all(client.clone())
        .list(&kube::api::ListParams::default())
        .await
    {
        Ok(list) => Ok(list.items),
        Err(error) if is_forbidden(&error) => {
            if let Some(namespace) = fallback_namespace {
                Api::<Pod>::namespaced(client.clone(), namespace)
                    .list(&kube::api::ListParams::default())
                    .await
                    .map(|list| list.items)
            } else {
                Err(error)
            }
        }
        Err(error) => Err(error),
    };
    pods.map(|pods| pods.iter().any(pod_looks_like_dcgm_exporter))
        .unwrap_or(false)
}

async fn discover_hubble_relay(
    client: &Client,
    fallback_namespace: Option<&str>,
    registry: &mut CapabilityRegistry,
) -> bool {
    let params = kube::api::ListParams::default().labels("k8s-app=hubble-relay");
    let services: Result<Vec<Service>, kube::Error> =
        match Api::<Service>::all(client.clone()).list(&params).await {
            Ok(list) => Ok(list.items),
            Err(error) if is_forbidden(&error) => {
                if let Some(namespace) = fallback_namespace {
                    Api::<Service>::namespaced(client.clone(), namespace)
                        .list(&params)
                        .await
                        .map(|list| list.items)
                } else {
                    Err(error)
                }
            }
            Err(error) => Err(error),
        };
    match services {
        Ok(services) => services.iter().any(|service| {
            service.metadata.name.as_deref() == Some("hubble-relay")
                || service
                    .metadata
                    .labels
                    .as_ref()
                    .and_then(|labels| labels.get("k8s-app"))
                    .map(String::as_str)
                    == Some("hubble-relay")
        }),
        Err(error) if is_forbidden(&error) => {
            let message = "Insufficient RBAC to list services for Hubble discovery".to_string();
            if !registry.rbac_denied.contains(&message) {
                registry.rbac_denied.push(message);
            }
            false
        }
        Err(_) => false,
    }
}

/// Probe the pod metrics proxy once and record a cluster-level ProxyDenied
/// state for the session if the API server rejects the request with 403.
pub async fn probe_proxy_access(
    proxy: &MetricsProxy,
    namespace: &str,
    pod: &str,
    port: u16,
) -> bool {
    match proxy
        .scrape_pod(namespace, pod, "http", port, "metrics")
        .await
    {
        Ok(_) => true,
        Err(MetricsError::RbacDenied) => false,
        Err(_) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resource(name: &str, kind: &str) -> APIResource {
        APIResource {
            name: name.to_string(),
            singular_name: String::new(),
            namespaced: true,
            group: None,
            version: None,
            kind: kind.to_string(),
            verbs: Vec::new(),
            short_names: None,
            categories: None,
            storage_version_hash: None,
        }
    }

    #[test]
    fn dra_prefers_v1_and_keeps_version_flags() {
        let mut registry = CapabilityRegistry::empty();
        let mut groups = HashMap::new();
        groups.insert(
            "resource.k8s.io".to_string(),
            DiscoveredGroup {
                versions: vec!["v1beta1".into(), "v1beta2".into(), "v1".into()],
                preferred_version: Some("v1".into()),
                resources: Some(vec![
                    resource("resourceclaims", "ResourceClaim"),
                    resource("resourceslices", "ResourceSlice"),
                    resource("deviceclasses", "DeviceClass"),
                ]),
            },
        );
        registry.apply_discovered(groups, false, false);
        assert!(registry.has(ClusterCapabilities::DRA_V1));
        assert!(registry.has(ClusterCapabilities::DRA_V1BETA2));
        assert!(registry.has(ClusterCapabilities::DRA_V1BETA1));
        let gvk = registry.gvk("resource_claim").unwrap();
        assert_eq!(gvk.version, "v1");
        assert_eq!(gvk.plural, "resourceclaims");
    }

    #[test]
    fn dra_falls_back_to_v1beta1_fixture() {
        let mut registry = CapabilityRegistry::empty();
        let mut groups = HashMap::new();
        groups.insert(
            "resource.k8s.io".to_string(),
            DiscoveredGroup {
                versions: vec!["v1beta1".into()],
                preferred_version: Some("v1beta1".into()),
                resources: Some(vec![resource("resourceclaims", "ResourceClaim")]),
            },
        );
        registry.apply_discovered(groups, false, false);
        assert!(registry.has(ClusterCapabilities::DRA_V1BETA1));
        assert!(!registry.has(ClusterCapabilities::DRA_V1));
        assert_eq!(registry.gvk("resource_claim").unwrap().version, "v1beta1");
    }

    #[test]
    fn forbidden_resource_list_records_denial_without_capability() {
        let mut registry = CapabilityRegistry::empty();
        registry
            .rbac_denied
            .push("Insufficient RBAC to list kueue.x-k8s.io resources".to_string());
        let mut groups = HashMap::new();
        groups.insert(
            "kueue.x-k8s.io".to_string(),
            DiscoveredGroup {
                versions: vec!["v1beta1".into()],
                preferred_version: Some("v1beta1".into()),
                resources: None,
            },
        );
        registry.apply_discovered(groups, false, false);
        assert!(!registry.has(ClusterCapabilities::KUEUE));
        assert!(registry.is_rbac_denied("kueue"));
    }

    #[test]
    fn optional_groups_enable_only_when_resources_exist() {
        let mut registry = CapabilityRegistry::empty();
        let mut groups = HashMap::new();
        groups.insert(
            "argoproj.io".to_string(),
            DiscoveredGroup {
                versions: vec!["v1alpha1".into()],
                preferred_version: Some("v1alpha1".into()),
                resources: Some(vec![resource("applications", "Application")]),
            },
        );
        groups.insert(
            "kustomize.toolkit.fluxcd.io".to_string(),
            DiscoveredGroup {
                versions: vec!["v1".into()],
                preferred_version: Some("v1".into()),
                resources: Some(vec![resource("kustomizations", "Kustomization")]),
            },
        );
        groups.insert(
            "helm.toolkit.fluxcd.io".to_string(),
            DiscoveredGroup {
                versions: vec!["v2".into()],
                preferred_version: Some("v2".into()),
                resources: Some(vec![resource("helmreleases", "HelmRelease")]),
            },
        );
        groups.insert(
            "cilium.io".to_string(),
            DiscoveredGroup {
                versions: vec!["v2".into()],
                preferred_version: Some("v2".into()),
                resources: None,
            },
        );
        registry.apply_discovered(groups, true, false);
        assert!(registry.has(ClusterCapabilities::ARGOCD));
        assert!(registry.has(ClusterCapabilities::FLUX));
        assert!(registry.has(ClusterCapabilities::DCGM_EXPORTER));
        assert!(!registry.has(ClusterCapabilities::CILIUM_HUBBLE));
        assert_eq!(
            registry.gvk("argocd_application").unwrap().api_version(),
            "argoproj.io/v1alpha1"
        );
        assert_eq!(registry.gvk("flux_helm_release").unwrap().version, "v2");
    }

    #[test]
    fn hubble_requires_cilium_group_and_relay() {
        let mut registry = CapabilityRegistry::empty();
        let mut groups = HashMap::new();
        groups.insert(
            "cilium.io".to_string(),
            DiscoveredGroup {
                versions: vec!["v2".into()],
                preferred_version: Some("v2".into()),
                resources: Some(vec![resource(
                    "ciliumnetworkpolicies",
                    "CiliumNetworkPolicy",
                )]),
            },
        );
        registry.apply_discovered(groups, false, true);
        assert!(registry.has(ClusterCapabilities::CILIUM_HUBBLE));
        assert!(registry.has(ClusterCapabilities::CILIUM_EBPF));
    }
}

use anyhow::{anyhow, bail, Context, Result};
use k8s_openapi::api::{
    apps::v1::{Deployment, ReplicaSet, StatefulSet},
    core::v1::{Namespace, Node, Pod, Service, ServiceAccount},
};
use k8s_openapi::apimachinery::pkg::util::intstr::IntOrString;
use kube::{
    api::{
        ApiResource, AttachParams, DeleteParams, DynamicObject, EvictParams, ListParams, Patch,
        PatchParams,
    },
    discovery::{Discovery, Scope},
    Api, Client,
};
use serde::{Deserialize, Serialize};
use tokio::io::AsyncReadExt;

use super::client::KubeClient;
use super::{ResourceItem, ResourceKind};

/// A manifest that was parsed from YAML, before or after it was sent to the API server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestSummary {
    pub api_version: String,
    pub kind: String,
    pub name: String,
    pub namespace: Option<String>,
}

/// Result of a server-side apply for a single manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppliedResource {
    pub summary: ManifestSummary,
    pub created: bool,
}

/// Output of a non-interactive command run inside a pod.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExecOutput {
    pub stdout: String,
    pub stderr: String,
    pub success: bool,
}

/// Utilization at or above this fraction of a memory limit is treated as
/// imminent OOMKill risk and highlighted in Pod rows.
pub const MEMORY_PRESSURE_THRESHOLD: f32 = 0.90;

/// A point-in-time CPU/memory sample for one pod, joined with its requests and
/// limits from the Pod spec when available.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PodMetric {
    pub name: String,
    pub namespace: String,
    pub cpu_millicores: u64,
    pub memory_bytes: u64,
    #[serde(default)]
    pub cpu_request_millicores: Option<u64>,
    #[serde(default)]
    pub cpu_limit_millicores: Option<u64>,
    #[serde(default)]
    pub memory_request_bytes: Option<u64>,
    #[serde(default)]
    pub memory_limit_bytes: Option<u64>,
    #[serde(default)]
    pub missing_cpu_request: bool,
    #[serde(default)]
    pub missing_memory_request: bool,
}

impl PodMetric {
    /// Stable lookup key used to join metrics and Sparkline history to Pod rows.
    pub fn key(&self) -> String {
        if self.namespace.is_empty() {
            self.name.clone()
        } else {
            format!("{}/{}", self.namespace, self.name)
        }
    }

    pub fn memory_utilization(&self) -> Option<f32> {
        let limit = self.memory_limit_bytes?;
        (limit > 0).then(|| self.memory_bytes as f32 / limit as f32)
    }

    /// True once memory usage reaches 90% of the configured limit.
    pub fn memory_pressure(&self) -> bool {
        self.memory_utilization()
            .is_some_and(|utilization| utilization >= MEMORY_PRESSURE_THRESHOLD)
    }

    pub fn missing_any_request(&self) -> bool {
        self.missing_cpu_request || self.missing_memory_request
    }
}

/// Aggregated container requests and limits parsed from a Pod spec.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PodResources {
    pub cpu_request_millicores: Option<u64>,
    pub cpu_limit_millicores: Option<u64>,
    pub memory_request_bytes: Option<u64>,
    pub memory_limit_bytes: Option<u64>,
}

impl PodResources {
    /// Parse a Pod from its full JSON manifest and extract resource requirements.
    pub fn from_metadata(value: &serde_json::Value) -> Option<Self> {
        let pod: Pod = serde_json::from_value(value.clone()).ok()?;
        Some(Self::from_pod(&pod))
    }

    /// Sum regular container requests and limits; a missing or zero entry is
    /// reported as `None` so rows can flag workloads without resource requests.
    pub fn from_pod(pod: &Pod) -> Self {
        let Some(spec) = pod.spec.as_ref() else {
            return Self::default();
        };
        let mut resources = Self::default();
        let mut cpu_request = (false, 0u64);
        let mut cpu_limit = (false, 0u64);
        let mut memory_request = (false, 0u64);
        let mut memory_limit = (false, 0u64);
        for container in &spec.containers {
            let Some(requirements) = container.resources.as_ref() else {
                continue;
            };
            if let Some(requests) = requirements.requests.as_ref() {
                if let Some(value) = requests.get("cpu").map(|q| parse_cpu(&q.0)) {
                    cpu_request = (true, cpu_request.1 + value);
                }
                if let Some(value) = requests.get("memory").map(|q| parse_memory(&q.0)) {
                    memory_request = (true, memory_request.1 + value);
                }
            }
            if let Some(limits) = requirements.limits.as_ref() {
                if let Some(value) = limits.get("cpu").map(|q| parse_cpu(&q.0)) {
                    cpu_limit = (true, cpu_limit.1 + value);
                }
                if let Some(value) = limits.get("memory").map(|q| parse_memory(&q.0)) {
                    memory_limit = (true, memory_limit.1 + value);
                }
            }
        }
        resources.cpu_request_millicores =
            (cpu_request.0 && cpu_request.1 > 0).then_some(cpu_request.1);
        resources.cpu_limit_millicores = (cpu_limit.0 && cpu_limit.1 > 0).then_some(cpu_limit.1);
        resources.memory_request_bytes =
            (memory_request.0 && memory_request.1 > 0).then_some(memory_request.1);
        resources.memory_limit_bytes =
            (memory_limit.0 && memory_limit.1 > 0).then_some(memory_limit.1);
        resources
    }

    pub fn missing_cpu_request(&self) -> bool {
        self.cpu_request_millicores.is_none()
    }

    pub fn missing_memory_request(&self) -> bool {
        self.memory_request_bytes.is_none()
    }
}

/// A point-in-time CPU/memory sample for one node.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NodeMetric {
    pub name: String,
    pub cpu_millicores: u64,
    pub memory_bytes: u64,
    pub cpu_capacity_millicores: u64,
    pub memory_capacity_bytes: u64,
}

/// Result of draining a node.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DrainReport {
    pub evicted: usize,
    pub skipped: Vec<String>,
    pub failures: Vec<String>,
}

/// A running local port-forward.
pub struct PortForwardSession {
    pub namespace: String,
    pub pod: String,
    pub local_port: u16,
    pub remote_port: u16,
    task: tokio::task::JoinHandle<()>,
}

impl PortForwardSession {
    pub fn stop(&self) {
        self.task.abort();
    }
}

impl std::fmt::Debug for PortForwardSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PortForwardSession")
            .field("namespace", &self.namespace)
            .field("pod", &self.pod)
            .field("local_port", &self.local_port)
            .field("remote_port", &self.remote_port)
            .finish()
    }
}

impl KubeClient {
    /// Build an `ApiResource` for any kind we can address dynamically.
    pub(crate) fn api_resource(kind: &ResourceKind) -> ApiResource {
        let (group, version, api_kind) = kind.group_version_kind();
        ApiResource {
            group: group.to_string(),
            version: version.to_string(),
            api_version: if group.is_empty() {
                version.to_string()
            } else {
                format!("{group}/{version}")
            },
            kind: api_kind.to_string(),
            plural: kind.plural().to_string(),
        }
    }

    pub(crate) fn dynamic_api(
        client: Client,
        kind: &ResourceKind,
        namespace: Option<&str>,
    ) -> Api<DynamicObject> {
        let ar = Self::api_resource(kind);
        if kind.is_namespaced() {
            match namespace {
                Some(ns) => Api::namespaced_with(client, ns, &ar),
                None => Api::all_with(client, &ar),
            }
        } else {
            Api::all_with(client, &ar)
        }
    }

    /// List a resource through the dynamic API. This covers every kind we know about,
    /// including resources that do not have a typed client in this build.
    pub async fn list_dynamic_resources(
        &self,
        kind: ResourceKind,
        namespace: Option<&str>,
    ) -> Result<Vec<ResourceItem>> {
        let client = self.get_client().await?;
        let api = Self::dynamic_api(client, &kind, namespace);
        let list = api.list(&ListParams::default()).await?;
        let mut items = list
            .items
            .into_iter()
            .filter_map(|obj| {
                let value = serde_json::to_value(&obj).ok()?;
                dynamic_item(&kind, value)
            })
            .collect::<Vec<_>>();
        if kind == ResourceKind::Event {
            super::sort_event_items(&mut items);
        }
        Ok(items)
    }

    /// Delete a resource through the dynamic API.
    pub async fn delete_dynamic_resource(
        &self,
        kind: ResourceKind,
        name: &str,
        namespace: Option<&str>,
    ) -> Result<()> {
        let client = self.get_client().await?;
        let api = Self::dynamic_api(client, &kind, namespace);
        api.delete(name, &DeleteParams::default()).await?;
        Ok(())
    }

    /// Apply one or more YAML documents using server-side apply (the same semantics
    /// as `kubectl apply`). Supports every kind discovered by the API server,
    /// including custom resources.
    pub async fn apply_yaml(
        &self,
        yaml: &str,
        default_namespace: Option<&str>,
    ) -> Result<Vec<AppliedResource>> {
        let client = self.get_client().await?;
        let discovery = Discovery::new(client.clone())
            .run()
            .await
            .context("Unable to discover API resources")?;
        let mut applied = Vec::new();

        for document in split_yaml_documents(yaml) {
            let value: serde_json::Value = serde_yaml::from_str(&document)
                .with_context(|| format!("Invalid YAML in manifest: {}", first_line(&document)))?;

            if value.get("kind").and_then(|k| k.as_str()) == Some("List") {
                let items = value
                    .get("items")
                    .and_then(|i| i.as_array())
                    .cloned()
                    .unwrap_or_default();
                for item in items {
                    applied.push(
                        self.apply_value(&client, &discovery, item, default_namespace)
                            .await
                            .with_context(|| "Failed to apply item from List")?,
                    );
                }
                continue;
            }

            applied.push(
                self.apply_value(&client, &discovery, value, default_namespace)
                    .await?,
            );
        }

        if applied.is_empty() {
            return Err(anyhow!(
                "No Kubernetes resources found in the provided YAML"
            ));
        }

        Ok(applied)
    }

    async fn apply_value(
        &self,
        client: &Client,
        discovery: &Discovery,
        value: serde_json::Value,
        default_namespace: Option<&str>,
    ) -> Result<AppliedResource> {
        let summary = manifest_summary_from_value(&value)?;
        let type_meta = kube::core::TypeMeta {
            api_version: summary.api_version.clone(),
            kind: summary.kind.clone(),
        };
        let gvk = kube::core::GroupVersionKind::try_from(&type_meta).map_err(|_| {
            anyhow!(
                "Invalid apiVersion/kind: {}/{}",
                summary.api_version,
                summary.kind
            )
        })?;

        let (api_resource, capabilities) = discovery
            .resolve_gvk(&gvk)
            .ok_or_else(|| anyhow!("The API server does not expose {}/{}", gvk.group, gvk.kind))?;

        let namespace = summary.namespace.as_deref().or(default_namespace);
        let api: Api<DynamicObject> = if capabilities.scope == Scope::Namespaced {
            match namespace {
                Some(ns) => Api::namespaced_with(client.clone(), ns, &api_resource),
                None => {
                    return Err(anyhow!(
                        "{} is namespaced; set metadata.namespace in the manifest",
                        summary.kind
                    ))
                }
            }
        } else {
            Api::all_with(client.clone(), &api_resource)
        };

        let existed = api.get_opt(&summary.name).await?.is_some();
        let params = PatchParams::apply("kubespark").force();
        api.patch(&summary.name, &params, &Patch::Apply(&value))
            .await
            .with_context(|| format!("Failed to apply {} {}", summary.kind, summary.name))?;

        Ok(AppliedResource {
            summary,
            created: !existed,
        })
    }

    /// Delete an object described by a manifest. The manifest only needs to
    /// identify the object (`apiVersion`, `kind`, `metadata.name`, and a
    /// namespace for namespaced kinds); the rest is resolved through discovery.
    pub async fn delete_manifest(
        &self,
        yaml: &str,
        default_namespace: Option<&str>,
    ) -> Result<String> {
        let document = split_yaml_documents(yaml)
            .into_iter()
            .next()
            .ok_or_else(|| anyhow!("No Kubernetes resource found in the provided YAML"))?;
        let value: serde_json::Value =
            serde_yaml::from_str(&document).context("Invalid YAML in manifest")?;
        let summary = manifest_summary_from_value(&value)?;
        let type_meta = kube::core::TypeMeta {
            api_version: summary.api_version.clone(),
            kind: summary.kind.clone(),
        };
        let gvk = kube::core::GroupVersionKind::try_from(&type_meta).map_err(|_| {
            anyhow!(
                "Invalid apiVersion/kind: {}/{}",
                summary.api_version,
                summary.kind
            )
        })?;
        let client = self.get_client().await?;
        let discovery = Discovery::new(client.clone())
            .run()
            .await
            .context("Unable to discover API resources")?;
        let (api_resource, capabilities) = discovery
            .resolve_gvk(&gvk)
            .ok_or_else(|| anyhow!("The API server does not expose {}/{}", gvk.group, gvk.kind))?;
        let api: Api<DynamicObject> = if capabilities.scope == Scope::Namespaced {
            let namespace = summary
                .namespace
                .as_deref()
                .or(default_namespace)
                .ok_or_else(|| {
                    anyhow!(
                        "{} is namespaced; metadata.namespace is required",
                        summary.kind
                    )
                })?;
            Api::namespaced_with(client, namespace, &api_resource)
        } else {
            Api::all_with(client, &api_resource)
        };
        api.delete(&summary.name, &DeleteParams::default())
            .await
            .with_context(|| format!("Failed to delete {} {}", summary.kind, summary.name))?;
        Ok(format!("{}/{}", summary.kind, summary.name))
    }

    /// Render a resource as YAML. The identifying `apiVersion` and `kind` are
    /// injected when the API response omitted them (list responses often do), so
    /// the result can be edited and applied without further work.
    pub fn resource_yaml(resource: &ResourceItem) -> Result<String> {
        let value = manifest_value(resource);
        serde_yaml::to_string(&value)
            .context("Failed to serialize resource as YAML")
            .map(|yaml| normalize_yaml(&yaml))
    }

    /// Render a manifest that is safe to edit and re-apply: identity fields are
    /// filled in and server-managed fields (status, managedFields, uid, …) are
    /// removed so that a round-trip cannot overwrite live state accidentally.
    pub fn editable_yaml(resource: &ResourceItem) -> Result<String> {
        let mut value = manifest_value(resource);
        if let Some(object) = value.as_object_mut() {
            object.remove("status");
            if let Some(metadata) = object
                .get_mut("metadata")
                .and_then(|value| value.as_object_mut())
            {
                for field in [
                    "managedFields",
                    "resourceVersion",
                    "uid",
                    "creationTimestamp",
                    "generation",
                    "selfLink",
                ] {
                    metadata.remove(field);
                }
            }
        }
        serde_yaml::to_string(&value)
            .context("Failed to serialize resource as YAML")
            .map(|yaml| normalize_yaml(&yaml))
    }

    /// Set the replica count for a scalable workload.
    pub async fn scale_workload(
        &self,
        kind: ResourceKind,
        name: &str,
        namespace: Option<&str>,
        replicas: i32,
    ) -> Result<()> {
        let client = self.get_client().await?;
        let ns = namespace.unwrap_or("default");
        let patch = serde_json::json!({ "spec": { "replicas": replicas } });

        match kind {
            ResourceKind::Deployment => {
                Api::<Deployment>::namespaced(client, ns)
                    .patch(name, &PatchParams::default(), &Patch::Merge(&patch))
                    .await?;
            }
            ResourceKind::StatefulSet => {
                Api::<StatefulSet>::namespaced(client, ns)
                    .patch(name, &PatchParams::default(), &Patch::Merge(&patch))
                    .await?;
            }
            ResourceKind::ReplicaSet => {
                Api::<ReplicaSet>::namespaced(client, ns)
                    .patch(name, &PatchParams::default(), &Patch::Merge(&patch))
                    .await?;
            }
            _ => {
                return Err(anyhow!(
                    "Scaling is not supported for {}",
                    kind.display_name()
                ))
            }
        }

        Ok(())
    }

    /// Cordon or uncordon a node.
    pub async fn set_node_schedulable(&self, name: &str, schedulable: bool) -> Result<()> {
        let client = self.get_client().await?;
        let patch = serde_json::json!({
            "spec": { "unschedulable": !schedulable }
        });
        Api::<Node>::all(client)
            .patch(name, &PatchParams::default(), &Patch::Merge(&patch))
            .await?;
        Ok(())
    }

    /// Cordon a node and evict its workload pods, mirroring `kubectl drain`.
    /// DaemonSet pods, mirror pods and pods that are already terminating are skipped.
    pub async fn drain_node(&self, name: &str) -> Result<DrainReport> {
        let client = self.get_client().await?;
        self.set_node_schedulable(name, false).await?;

        let pods: Api<Pod> = Api::all(client.clone());
        let list = pods
            .list(&ListParams::default().fields(&format!("spec.nodeName={name}")))
            .await?;

        let mut report = DrainReport::default();
        for pod in list.items {
            let Some(pod_name) = pod.metadata.name.clone() else {
                continue;
            };
            let namespace = pod.metadata.namespace.clone().unwrap_or_default();

            let owned_by_daemonset = pod
                .metadata
                .owner_references
                .as_ref()
                .map(|refs| refs.iter().any(|r| r.kind == "DaemonSet"))
                .unwrap_or(false);
            let is_mirror = pod
                .metadata
                .annotations
                .as_ref()
                .map(|a| a.contains_key("kubernetes.io/config.mirror"))
                .unwrap_or(false);
            let terminating = pod.metadata.deletion_timestamp.is_some();

            if owned_by_daemonset || is_mirror || terminating {
                report.skipped.push(format!("{namespace}/{pod_name}"));
                continue;
            }

            let evict: Api<Pod> = Api::namespaced(client.clone(), &namespace);
            match evict.evict(&pod_name, &EvictParams::default()).await {
                Ok(_) => report.evicted += 1,
                Err(error) => report
                    .failures
                    .push(format!("{namespace}/{pod_name}: {error}")),
            }
        }

        Ok(report)
    }

    /// Roll a Deployment back to its previous revision (`kubectl rollout undo`).
    pub async fn rollout_undo(
        &self,
        kind: ResourceKind,
        name: &str,
        namespace: Option<&str>,
    ) -> Result<()> {
        let client = self.get_client().await?;
        let ns = namespace.unwrap_or("default");

        match kind {
            ResourceKind::Deployment => {
                let deployments: Api<Deployment> = Api::namespaced(client.clone(), ns);
                let deployment = deployments.get(name).await?;
                let uid = deployment
                    .metadata
                    .uid
                    .clone()
                    .ok_or_else(|| anyhow!("Deployment has no UID"))?;
                let current_revision = deployment
                    .metadata
                    .annotations
                    .as_ref()
                    .and_then(|a| a.get("deployment.kubernetes.io/revision"))
                    .and_then(|r| r.parse::<i64>().ok())
                    .unwrap_or(1);

                let replica_sets: Api<ReplicaSet> = Api::namespaced(client, ns);
                let list = replica_sets.list(&ListParams::default()).await?;
                let previous = list
                    .items
                    .into_iter()
                    .filter(|rs| {
                        rs.metadata
                            .owner_references
                            .as_ref()
                            .map(|refs| refs.iter().any(|r| r.uid == uid))
                            .unwrap_or(false)
                    })
                    .filter_map(|rs| {
                        let revision = rs
                            .metadata
                            .annotations
                            .as_ref()
                            .and_then(|a| a.get("deployment.kubernetes.io/revision"))
                            .and_then(|r| r.parse::<i64>().ok())?;
                        if revision < current_revision {
                            rs.spec
                                .as_ref()
                                .and_then(|spec| spec.template.clone())
                                .map(|template| (revision, template))
                        } else {
                            None
                        }
                    })
                    .max_by_key(|(revision, _)| *revision);

                let Some((_, template)) = previous else {
                    return Err(anyhow!(
                        "No previous revision found for deployment {}",
                        name
                    ));
                };

                let patch = serde_json::json!({ "spec": { "template": template } });
                deployments
                    .patch(name, &PatchParams::default(), &Patch::Merge(&patch))
                    .await?;
            }
            _ => {
                return Err(anyhow!(
                    "Rollout undo is currently supported for Deployments only"
                ))
            }
        }

        Ok(())
    }

    /// Run a non-interactive command inside a pod (`kubectl exec -- ...`).
    pub async fn exec_command(
        &self,
        namespace: &str,
        pod: &str,
        container: Option<&str>,
        command: &[String],
    ) -> Result<ExecOutput> {
        if command.is_empty() {
            return Err(anyhow!("No command provided"));
        }
        let client = self.get_client().await?;
        let api: Api<Pod> = Api::namespaced(client, namespace);
        let mut params = AttachParams::default()
            .stdin(false)
            .stdout(true)
            .stderr(true);
        if let Some(container) = container {
            params = params.container(container);
        }

        let mut process = api.exec(pod, command.iter().cloned(), &params).await?;
        let mut stdout = String::new();
        let mut stderr = String::new();
        let mut stdout_reader = process.stdout();
        let mut stderr_reader = process.stderr();

        match (&mut stdout_reader, &mut stderr_reader) {
            (Some(out), Some(err)) => {
                let (out_result, err_result) = tokio::join!(
                    out.read_to_string(&mut stdout),
                    err.read_to_string(&mut stderr)
                );
                out_result?;
                err_result?;
            }
            (Some(out), None) => {
                out.read_to_string(&mut stdout).await?;
            }
            (None, Some(err)) => {
                err.read_to_string(&mut stderr).await?;
            }
            (None, None) => {}
        }

        let success = process.join().await.is_ok();
        Ok(ExecOutput {
            stdout,
            stderr,
            success,
        })
    }

    /// Start a local port-forward to a pod. Returns once the listener is bound.
    /// Forward a local port to whichever running pod currently backs a Service.
    /// Kubernetes has no Service-level port-forward: kubectl resolves the
    /// selector to a pod first, and so do we. The requested port is the Service
    /// port; it is mapped to the pod's target port (which may be a named port).
    pub async fn start_service_port_forward(
        &self,
        namespace: &str,
        service: &str,
        service_port: u16,
    ) -> Result<PortForwardSession> {
        let client = self.get_client().await?;
        let services: Api<Service> = Api::namespaced(client.clone(), namespace);
        let service_object = services
            .get(service)
            .await
            .with_context(|| format!("Failed to read Service {namespace}/{service}"))?;
        let selector = service_object
            .spec
            .as_ref()
            .and_then(|spec| spec.selector.clone())
            .unwrap_or_default();
        if selector.is_empty() {
            bail!("Service {service} has no pod selector, so no pod can be reached");
        }
        let label_selector = selector
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join(",");
        let pods: Api<Pod> = Api::namespaced(client, namespace);
        let list = pods
            .list(&ListParams::default().labels(&label_selector))
            .await
            .with_context(|| format!("Failed to list pods for Service {service}"))?;
        let pod_object = list
            .items
            .iter()
            .find(|pod| {
                pod.status
                    .as_ref()
                    .and_then(|status| status.phase.as_ref())
                    .is_some_and(|phase| phase == "Running")
            })
            .ok_or_else(|| anyhow!("No running pod currently backs Service {service}"))?;
        let pod = pod_object
            .metadata
            .name
            .clone()
            .ok_or_else(|| anyhow!("Service {service} resolved to an unnamed pod"))?;

        let port_spec = service_object
            .spec
            .as_ref()
            .and_then(|spec| spec.ports.as_ref())
            .and_then(|ports| {
                ports
                    .iter()
                    .find(|port| port.port == i32::from(service_port))
            })
            .ok_or_else(|| anyhow!("Service {service} does not expose port {service_port}"))?;

        let remote_port = match port_spec.target_port.as_ref() {
            Some(IntOrString::Int(target)) if *target > 0 && *target <= i32::from(u16::MAX) => {
                *target as u16
            }
            Some(IntOrString::String(name)) => pod_object
                .spec
                .as_ref()
                .and_then(|spec| spec.containers.iter().find_map(|container| {
                    container
                        .ports
                        .as_ref()?
                        .iter()
                        .find(|port| port.name.as_deref() == Some(name.as_str()))
                        .map(|port| port.container_port as u16)
                }))
                .ok_or_else(|| {
                    anyhow!(
                        "Service {service} targets named port '{name}', but no running pod exposes it"
                    )
                })?,
            _ => service_port,
        };

        self.start_port_forward(namespace, &pod, remote_port).await
    }

    pub async fn start_port_forward(
        &self,
        namespace: &str,
        pod: &str,
        remote_port: u16,
    ) -> Result<PortForwardSession> {
        let client = self.get_client().await?;
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .context("Unable to bind a local port for port-forward")?;
        let local_port = listener.local_addr()?.port();

        // Verify that the pod can be reached before reporting success.
        {
            let api: Api<Pod> = Api::namespaced(client.clone(), namespace);
            let mut forwarder = api.portforward(pod, &[remote_port]).await?;
            if forwarder.take_stream(remote_port).is_none() {
                return Err(anyhow!("Pod did not accept the requested port"));
            }
        }

        let ns = namespace.to_string();
        let pod_name = pod.to_string();
        let task = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _peer)) = listener.accept().await else {
                    continue;
                };
                let client = client.clone();
                let ns = ns.clone();
                let pod_name = pod_name.clone();
                tokio::spawn(async move {
                    let api: Api<Pod> = Api::namespaced(client, &ns);
                    let Ok(mut forwarder) = api.portforward(&pod_name, &[remote_port]).await else {
                        return;
                    };
                    let Some(mut stream) = forwarder.take_stream(remote_port) else {
                        return;
                    };
                    let _ = tokio::io::copy_bidirectional(&mut socket, &mut stream).await;
                });
            }
        });

        Ok(PortForwardSession {
            namespace: namespace.to_string(),
            pod: pod.to_string(),
            local_port,
            remote_port,
            task,
        })
    }

    fn resource_metrics_api(client: Client, plural: &str) -> Api<DynamicObject> {
        let ar = ApiResource {
            group: "metrics.k8s.io".to_string(),
            version: "v1beta1".to_string(),
            api_version: "metrics.k8s.io/v1beta1".to_string(),
            kind: if plural == "nodes" {
                "NodeMetrics".to_string()
            } else {
                "PodMetrics".to_string()
            },
            plural: plural.to_string(),
        };
        Api::all_with(client, &ar)
    }

    /// CPU and memory usage for pods (kubectl top pods). Requires metrics-server.
    pub async fn top_pods(&self, namespace: Option<&str>) -> Result<Vec<PodMetric>> {
        let client = self.get_client().await?;
        let metrics_client = client.clone();
        let namespace_owned = namespace.map(str::to_string);
        let metrics_future = async {
            if let Some(ns) = namespace_owned.as_deref() {
                let ar = Self::api_resource_for_metrics("pods", "PodMetrics");
                Api::<DynamicObject>::namespaced_with(metrics_client, ns, &ar)
                    .list(&ListParams::default())
                    .await
            } else {
                Self::resource_metrics_api(metrics_client, "pods")
                    .list(&ListParams::default())
                    .await
            }
        };
        let pods_future = async {
            match namespace_owned.as_deref() {
                Some(ns) => {
                    Api::<Pod>::namespaced(client, ns)
                        .list(&ListParams::default())
                        .await
                }
                None => Api::<Pod>::all(client).list(&ListParams::default()).await,
            }
        };
        let (list, pods) = tokio::join!(metrics_future, pods_future);
        let list = list?;
        let resources: std::collections::HashMap<(String, String), PodResources> = pods
            .map(|pods| {
                pods.items
                    .iter()
                    .filter_map(|pod| {
                        let name = pod.metadata.name.clone()?;
                        let namespace = pod.metadata.namespace.clone().unwrap_or_default();
                        Some(((namespace, name), PodResources::from_pod(pod)))
                    })
                    .collect()
            })
            .unwrap_or_default();

        let mut metrics = Vec::new();
        for item in list.items {
            let name = item.metadata.name.clone().unwrap_or_default();
            let namespace = item.metadata.namespace.clone().unwrap_or_default();
            let (cpu, memory) = sum_container_usage(&item.data);
            let requirements = resources
                .get(&(namespace.clone(), name.clone()))
                .copied()
                .unwrap_or_default();
            metrics.push(PodMetric {
                name,
                namespace,
                cpu_millicores: cpu,
                memory_bytes: memory,
                cpu_request_millicores: requirements.cpu_request_millicores,
                cpu_limit_millicores: requirements.cpu_limit_millicores,
                memory_request_bytes: requirements.memory_request_bytes,
                memory_limit_bytes: requirements.memory_limit_bytes,
                missing_cpu_request: requirements.missing_cpu_request(),
                missing_memory_request: requirements.missing_memory_request(),
            });
        }
        metrics.sort_by_key(|metric| std::cmp::Reverse(metric.cpu_millicores));
        Ok(metrics)
    }

    /// CPU and memory usage for nodes (kubectl top nodes). Requires metrics-server.
    pub async fn top_nodes(&self) -> Result<Vec<NodeMetric>> {
        let client = self.get_client().await?;
        let metrics_api = Self::resource_metrics_api(client.clone(), "nodes");
        let nodes_api: Api<Node> = Api::all(client);
        let list_params = ListParams::default();
        let (list, nodes) =
            tokio::join!(metrics_api.list(&list_params), nodes_api.list(&list_params),);
        let list = list?;
        let capacities: std::collections::HashMap<String, (u64, u64)> = nodes
            .map(|nodes| {
                nodes
                    .items
                    .into_iter()
                    .filter_map(|node| {
                        let name = node.metadata.name?;
                        let allocatable = node
                            .status
                            .as_ref()
                            .and_then(|status| status.allocatable.as_ref())?;
                        let cpu = allocatable
                            .get("cpu")
                            .map(|quantity| parse_cpu(&quantity.0))
                            .unwrap_or(0);
                        let memory = allocatable
                            .get("memory")
                            .map(|quantity| parse_memory(&quantity.0))
                            .unwrap_or(0);
                        Some((name, (cpu, memory)))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut metrics = Vec::new();
        for item in list.items {
            let name = item.metadata.name.clone().unwrap_or_default();
            let (cpu, memory) = sum_usage(&item.data);
            let (cpu_capacity_millicores, memory_capacity_bytes) =
                capacities.get(&name).copied().unwrap_or_default();
            metrics.push(NodeMetric {
                name,
                cpu_millicores: cpu,
                memory_bytes: memory,
                cpu_capacity_millicores,
                memory_capacity_bytes,
            });
        }
        metrics.sort_by_key(|metric| std::cmp::Reverse(metric.cpu_millicores));
        Ok(metrics)
    }

    fn api_resource_for_metrics(plural: &str, kind: &str) -> ApiResource {
        ApiResource {
            group: "metrics.k8s.io".to_string(),
            version: "v1beta1".to_string(),
            api_version: "metrics.k8s.io/v1beta1".to_string(),
            kind: kind.to_string(),
            plural: plural.to_string(),
        }
    }

    /// Create a namespace if it does not already exist.
    pub async fn ensure_namespace(&self, name: &str) -> Result<()> {
        let client = self.get_client().await?;
        let api: Api<Namespace> = Api::all(client);
        if api.get_opt(name).await?.is_some() {
            return Ok(());
        }
        let manifest = serde_json::json!({
            "apiVersion": "v1",
            "kind": "Namespace",
            "metadata": { "name": name }
        });
        let namespace: Namespace = serde_json::from_value(manifest)?;
        api.create(&kube::api::PostParams::default(), &namespace)
            .await?;
        Ok(())
    }

    /// Count the service accounts in a namespace (used by the dashboard).
    pub async fn count_service_accounts(&self, namespace: &str) -> Result<usize> {
        let client = self.get_client().await?;
        let api: Api<ServiceAccount> = Api::namespaced(client, namespace);
        Ok(api.list(&ListParams::default()).await?.items.len())
    }
}

/// Clone a resource's JSON and make sure it carries the apiVersion/kind needed
/// to address it through the dynamic API.
fn manifest_value(resource: &ResourceItem) -> serde_json::Value {
    let mut value = resource.metadata.clone();
    let (group, version, kind) = resource.kind.group_version_kind();
    let api_version = if group.is_empty() {
        version.to_string()
    } else {
        format!("{group}/{version}")
    };
    if let Some(object) = value.as_object_mut() {
        object
            .entry("apiVersion")
            .or_insert_with(|| serde_json::Value::String(api_version));
        object
            .entry("kind")
            .or_insert_with(|| serde_json::Value::String(kind.to_string()));
    }
    value
}

/// A resource type exposed by the API server's discovery document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiType {
    pub group: String,
    pub version: String,
    pub kind: String,
    pub plural: String,
    pub namespaced: bool,
}

impl ApiType {
    pub fn api_version(&self) -> String {
        if self.group.is_empty() {
            self.version.clone()
        } else {
            format!("{}/{}", self.group, self.version)
        }
    }

    /// Human-readable identifier, e.g. `apps/v1 · Deployment`.
    pub fn label(&self) -> String {
        if self.group.is_empty() {
            format!("core/{} · {}", self.version, self.kind)
        } else {
            format!("{}/{} · {}", self.group, self.version, self.kind)
        }
    }

    fn api_resource(&self) -> ApiResource {
        ApiResource {
            group: self.group.clone(),
            version: self.version.clone(),
            api_version: self.api_version(),
            kind: self.kind.clone(),
            plural: self.plural.clone(),
        }
    }

    fn api(&self, client: Client, namespace: Option<&str>) -> Api<DynamicObject> {
        let api_resource = self.api_resource();
        if self.namespaced {
            match namespace {
                Some(namespace) => Api::namespaced_with(client, namespace, &api_resource),
                None => Api::all_with(client, &api_resource),
            }
        } else {
            Api::all_with(client, &api_resource)
        }
    }
}

/// A single object inside an arbitrary API type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DynamicSummary {
    pub name: String,
    pub namespace: Option<String>,
}

impl DynamicSummary {
    pub fn qualified_name(&self) -> String {
        match &self.namespace {
            Some(namespace) => format!("{namespace}/{}", self.name),
            None => self.name.clone(),
        }
    }
}

impl KubeClient {
    /// List every resource type the API server advertises, including custom
    /// resources. Subresources (such as `pods/status`) are not addressable as
    /// objects and are filtered out.
    pub async fn discover_api_types(&self) -> Result<Vec<ApiType>> {
        let client = self.get_client().await?;
        let discovery = Discovery::new(client)
            .run()
            .await
            .context("Unable to discover API resources")?;
        let mut types = Vec::new();
        for group in discovery.groups() {
            for (api_resource, capabilities) in group.recommended_resources() {
                if api_resource.plural.contains('/') {
                    continue;
                }
                types.push(ApiType {
                    group: api_resource.group.clone(),
                    version: api_resource.version.clone(),
                    kind: api_resource.kind.clone(),
                    plural: api_resource.plural.clone(),
                    namespaced: capabilities.scope == Scope::Namespaced,
                });
            }
        }
        types.sort_by(|left, right| {
            left.group
                .is_empty()
                .cmp(&right.group.is_empty())
                .reverse()
                .then_with(|| left.group.cmp(&right.group))
                .then_with(|| left.kind.cmp(&right.kind))
        });
        types.dedup_by(|left, right| {
            left.group == right.group && left.version == right.version && left.kind == right.kind
        });
        Ok(types)
    }

    /// List the objects of an arbitrary API type, optionally scoped to a namespace.
    pub async fn list_api_type_objects(
        &self,
        api_type: &ApiType,
        namespace: Option<&str>,
    ) -> Result<Vec<DynamicSummary>> {
        let client = self.get_client().await?;
        let api = api_type.api(client, namespace);
        let list = api.list(&ListParams::default()).await.with_context(|| {
            format!(
                "Failed to list {}{}",
                api_type.kind,
                namespace
                    .map(|namespace| format!(" in {namespace}"))
                    .unwrap_or_default()
            )
        })?;
        let mut objects: Vec<DynamicSummary> = list
            .items
            .iter()
            .map(|object| DynamicSummary {
                name: object.metadata.name.clone().unwrap_or_default(),
                namespace: object.metadata.namespace.clone(),
            })
            .collect();
        objects.sort_by(|left, right| {
            left.namespace
                .cmp(&right.namespace)
                .then_with(|| left.name.cmp(&right.name))
        });
        Ok(objects)
    }

    /// Fetch one arbitrary object as editable YAML.
    pub async fn api_object_yaml(
        &self,
        api_type: &ApiType,
        namespace: Option<&str>,
        name: &str,
    ) -> Result<String> {
        let client = self.get_client().await?;
        let api = api_type.api(client, namespace);
        let object = api
            .get(name)
            .await
            .with_context(|| format!("Failed to read {} {}", api_type.kind, name))?;
        let mut value = serde_json::to_value(&object)
            .context("Failed to serialize the object returned by the API server")?;
        if let Some(map) = value.as_object_mut() {
            map.entry("apiVersion")
                .or_insert_with(|| serde_json::Value::String(api_type.api_version()));
            map.entry("kind")
                .or_insert_with(|| serde_json::Value::String(api_type.kind.clone()));
            map.remove("status");
            if let Some(metadata) = map
                .get_mut("metadata")
                .and_then(|metadata| metadata.as_object_mut())
            {
                for field in [
                    "managedFields",
                    "resourceVersion",
                    "uid",
                    "creationTimestamp",
                    "generation",
                    "selfLink",
                ] {
                    metadata.remove(field);
                }
            }
        }
        serde_yaml::to_string(&value)
            .context("Failed to serialize object as YAML")
            .map(|yaml| normalize_yaml(&yaml))
    }
}
/// Build a `ResourceItem` from a dynamic object value.
pub(crate) fn dynamic_item(kind: &ResourceKind, value: serde_json::Value) -> Option<ResourceItem> {
    let name = value.get("metadata")?.get("name")?.as_str()?.to_string();
    let namespace = value
        .get("metadata")
        .and_then(|m| m.get("namespace"))
        .and_then(|n| n.as_str())
        .map(|s| s.to_string());
    let age = if *kind == ResourceKind::Event {
        super::event_age_ms(super::event_timestamp_ms(&value))
    } else {
        value
            .get("metadata")
            .and_then(|m| m.get("creationTimestamp"))
            .and_then(|t| t.as_str())
            .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
            .map(|t| super::client::format_age(&t.with_timezone(&chrono::Utc)))
            .unwrap_or_else(|| "Unknown".to_string())
    };

    Some(ResourceItem {
        kind: kind.clone(),
        name,
        namespace,
        status: generic_status(kind, &value),
        age,
        restart_count: None,
        node_name: None,
        pod_ip: None,
        metadata: value,
    })
}

fn generic_status(kind: &ResourceKind, value: &serde_json::Value) -> String {
    let phase = value
        .get("status")
        .and_then(|s| s.get("phase"))
        .and_then(|p| p.as_str())
        .map(|s| s.to_string());

    match kind {
        ResourceKind::Event => value
            .get("reason")
            .and_then(|r| r.as_str())
            .unwrap_or("Normal")
            .to_string(),
        ResourceKind::HorizontalPodAutoscaler => {
            let current = value
                .get("status")
                .and_then(|s| s.get("currentReplicas"))
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            let desired = value
                .get("status")
                .and_then(|s| s.get("desiredReplicas"))
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            format!("{current}/{desired}")
        }
        ResourceKind::PodDisruptionBudget => {
            let healthy = value
                .get("status")
                .and_then(|s| s.get("currentHealthy"))
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            let desired = value
                .get("status")
                .and_then(|s| s.get("desiredHealthy"))
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            format!("{healthy}/{desired}")
        }
        ResourceKind::StorageClass => value
            .get("provisioner")
            .and_then(|p| p.as_str())
            .unwrap_or("Active")
            .to_string(),
        ResourceKind::CustomResourceDefinition => value
            .get("status")
            .and_then(|s| s.get("conditions"))
            .and_then(|c| c.as_array())
            .and_then(|conditions| {
                conditions.iter().find(|condition| {
                    condition.get("type").and_then(|t| t.as_str()) == Some("Established")
                })
            })
            .and_then(|condition| condition.get("status"))
            .and_then(|s| s.as_str())
            .map(|s| {
                if s == "True" {
                    "Established".to_string()
                } else {
                    "Pending".to_string()
                }
            })
            .unwrap_or_else(|| "Pending".to_string()),
        _ => phase.unwrap_or_else(|| "Active".to_string()),
    }
}

/// Node metrics report a single top-level `usage` object instead of per-container usage.
fn sum_usage(data: &serde_json::Value) -> (u64, u64) {
    let usage = data.get("usage").cloned().unwrap_or_default();
    let cpu = usage
        .get("cpu")
        .and_then(|value| value.as_str())
        .map(parse_cpu)
        .unwrap_or(0);
    let memory = usage
        .get("memory")
        .and_then(|value| value.as_str())
        .map(parse_memory)
        .unwrap_or(0);
    (cpu, memory)
}

fn sum_container_usage(data: &serde_json::Value) -> (u64, u64) {
    let containers = data
        .get("containers")
        .and_then(|c| c.as_array())
        .cloned()
        .unwrap_or_default();
    let mut cpu = 0u64;
    let mut memory = 0u64;
    for container in containers {
        let usage = container.get("usage").cloned().unwrap_or_default();
        cpu += usage
            .get("cpu")
            .and_then(|v| v.as_str())
            .map(parse_cpu)
            .unwrap_or(0);
        memory += usage
            .get("memory")
            .and_then(|v| v.as_str())
            .map(parse_memory)
            .unwrap_or(0);
    }
    (cpu, memory)
}

/// Parse a Kubernetes CPU quantity into millicores.
pub fn parse_cpu(quantity: &str) -> u64 {
    let quantity = quantity.trim();
    let (number, suffix) = split_quantity(quantity);
    let value = number.parse::<f64>().unwrap_or(0.0);
    let millicores = match suffix {
        "n" => value / 1_000_000.0,
        "u" => value / 1_000.0,
        "m" => value,
        "" => value * 1_000.0,
        "k" => value * 1_000_000.0,
        "M" => value * 1_000_000_000.0,
        "G" => value * 1_000_000_000_000.0,
        _ => value,
    };
    millicores.max(0.0).round() as u64
}

/// Parse a Kubernetes memory quantity into bytes.
pub fn parse_memory(quantity: &str) -> u64 {
    let quantity = quantity.trim();
    let (number, suffix) = split_quantity(quantity);
    let value = number.parse::<f64>().unwrap_or(0.0);
    let multiplier: f64 = match suffix {
        "Ki" => 1024.0,
        "Mi" => 1024.0 * 1024.0,
        "Gi" => 1024.0 * 1024.0 * 1024.0,
        "Ti" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        "Pi" => 1024.0 * 1024.0 * 1024.0 * 1024.0 * 1024.0,
        "K" | "k" => 1_000.0,
        "M" => 1_000_000.0,
        "G" => 1_000_000_000.0,
        "T" => 1_000_000_000_000.0,
        _ => 1.0,
    };
    (value * multiplier).max(0.0).round() as u64
}

fn split_quantity(quantity: &str) -> (&str, &str) {
    let split_index = quantity
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+'))
        .unwrap_or(quantity.len());
    (&quantity[..split_index], &quantity[split_index..])
}

/// Human-readable CPU value, e.g. `250m` or `1.50 cores`.
pub fn format_cpu(millicores: u64) -> String {
    if millicores >= 1_000 {
        format!("{:.2} cores", millicores as f64 / 1_000.0)
    } else {
        format!("{millicores}m")
    }
}

/// Human-readable memory value, e.g. `512 MiB`.
pub fn format_memory(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    let bytes = bytes as f64;
    if bytes >= GIB {
        format!("{:.1} GiB", bytes / GIB)
    } else if bytes >= MIB {
        format!("{:.0} MiB", bytes / MIB)
    } else if bytes >= KIB {
        format!("{:.0} KiB", bytes / KIB)
    } else {
        format!("{:.0} B", bytes)
    }
}

/// Split a command line into arguments, honouring single and double quotes the
/// way a shell would. Backslash escapes the next character outside single quotes.
pub fn split_command_line(input: &str) -> Vec<String> {
    let mut arguments = Vec::new();
    let mut current = String::new();
    let mut has_argument = false;
    let mut quote: Option<char> = None;
    let mut characters = input.chars();

    while let Some(character) = characters.next() {
        match quote {
            Some(active) if character == active => {
                quote = None;
            }
            Some('"') if character == '\\' => {
                if let Some(escaped) = characters.next() {
                    current.push(escaped);
                }
            }
            Some(_) => current.push(character),
            None => match character {
                '\'' | '"' => {
                    quote = Some(character);
                    has_argument = true;
                }
                '\\' => {
                    if let Some(escaped) = characters.next() {
                        current.push(escaped);
                        has_argument = true;
                    }
                }
                c if c.is_whitespace() => {
                    if has_argument {
                        arguments.push(std::mem::take(&mut current));
                        has_argument = false;
                    }
                }
                other => {
                    current.push(other);
                    has_argument = true;
                }
            },
        }
    }

    if has_argument {
        arguments.push(current);
    }

    arguments
}

/// Split a multi-document YAML file, ignoring blank and comment-only documents.
pub fn split_yaml_documents(yaml: &str) -> Vec<String> {
    let mut documents = Vec::new();
    let mut current = Vec::new();
    for line in yaml.lines() {
        if line.trim() == "---" {
            push_document(&mut documents, &mut current);
            continue;
        }
        current.push(line);
    }
    push_document(&mut documents, &mut current);
    documents
}

fn push_document(documents: &mut Vec<String>, current: &mut Vec<&str>) {
    let document = current.join("\n");
    if !is_blank_document(&document) {
        documents.push(document);
    }
    current.clear();
}

fn is_blank_document(document: &str) -> bool {
    document
        .lines()
        .all(|line| line.trim().is_empty() || line.trim_start().starts_with('#'))
}

fn first_line(document: &str) -> String {
    document
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(80)
        .collect()
}

/// Parse the identifying fields of a manifest without contacting the API server.
pub fn manifest_summary(yaml: &str) -> Result<ManifestSummary> {
    let value: serde_json::Value =
        serde_yaml::from_str(yaml).context("Manifest is not valid YAML")?;
    manifest_summary_from_value(&value)
}

pub fn manifest_summary_from_value(value: &serde_json::Value) -> Result<ManifestSummary> {
    let api_version = value
        .get("apiVersion")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Manifest is missing apiVersion"))?
        .to_string();
    let kind = value
        .get("kind")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Manifest is missing kind"))?
        .to_string();
    let name = value
        .get("metadata")
        .and_then(|m| m.get("name"))
        .and_then(|n| n.as_str())
        .ok_or_else(|| anyhow!("Manifest is missing metadata.name"))?
        .to_string();
    let namespace = value
        .get("metadata")
        .and_then(|m| m.get("namespace"))
        .and_then(|n| n.as_str())
        .map(|s| s.to_string());

    Ok(ManifestSummary {
        api_version,
        kind,
        name,
        namespace,
    })
}

/// Remove the leading `---` that serde_yaml adds when serializing a single document.
fn normalize_yaml(yaml: &str) -> String {
    yaml.trim_start_matches("---\n").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_multi_document_yaml() {
        let yaml = "apiVersion: v1\nkind: ConfigMap\nmetadata:\n  name: one\n---\n# comment\n---\napiVersion: v1\nkind: Secret\nmetadata:\n  name: two\n";
        let documents = split_yaml_documents(yaml);
        assert_eq!(documents.len(), 2);
        assert!(documents[0].contains("one"));
        assert!(documents[1].contains("two"));
    }

    #[test]
    fn parses_manifest_identity() {
        let summary = manifest_summary(
            "apiVersion: apps/v1\nkind: Deployment\nmetadata:\n  name: web\n  namespace: prod\n",
        )
        .unwrap();
        assert_eq!(summary.api_version, "apps/v1");
        assert_eq!(summary.kind, "Deployment");
        assert_eq!(summary.name, "web");
        assert_eq!(summary.namespace.as_deref(), Some("prod"));
    }

    #[test]
    fn rejects_manifest_without_name() {
        let error =
            manifest_summary("apiVersion: v1\nkind: Namespace\nmetadata: {}\n").unwrap_err();
        assert!(error.to_string().contains("metadata.name"));
    }

    #[test]
    fn parses_cpu_quantities() {
        assert_eq!(parse_cpu("250m"), 250);
        assert_eq!(parse_cpu("1"), 1000);
        assert_eq!(parse_cpu("0.5"), 500);
        assert_eq!(parse_cpu("1000000n"), 1);
    }

    #[test]
    fn parses_memory_quantities() {
        assert_eq!(parse_memory("512Mi"), 512 * 1024 * 1024);
        assert_eq!(parse_memory("1Gi"), 1024 * 1024 * 1024);
        assert_eq!(parse_memory("1000000"), 1_000_000);
        assert_eq!(parse_memory("128974848Ki"), 128974848 * 1024);
    }

    #[test]
    fn api_types_render_their_identity() {
        let deployment = ApiType {
            group: "apps".to_string(),
            version: "v1".to_string(),
            kind: "Deployment".to_string(),
            plural: "deployments".to_string(),
            namespaced: true,
        };
        assert_eq!(deployment.api_version(), "apps/v1");
        assert_eq!(deployment.label(), "apps/v1 · Deployment");

        let node = ApiType {
            group: String::new(),
            version: "v1".to_string(),
            kind: "Node".to_string(),
            plural: "nodes".to_string(),
            namespaced: false,
        };
        assert_eq!(node.api_version(), "v1");
        assert_eq!(node.label(), "core/v1 · Node");
    }

    #[test]
    fn splits_command_lines_into_arguments() {
        assert_eq!(
            split_command_line("ls -la /tmp"),
            vec!["ls".to_string(), "-la".to_string(), "/tmp".to_string()]
        );
        assert_eq!(
            split_command_line("sh -c \"echo hello world\""),
            vec![
                "sh".to_string(),
                "-c".to_string(),
                "echo hello world".to_string()
            ]
        );
        assert_eq!(
            split_command_line("echo 'a b'"),
            vec!["echo".to_string(), "a b".to_string()]
        );
        assert!(split_command_line("   ").is_empty());
    }

    #[test]
    fn formats_quantities_for_display() {
        assert_eq!(format_cpu(250), "250m");
        assert_eq!(format_cpu(1500), "1.50 cores");
        assert_eq!(format_memory(512 * 1024 * 1024), "512 MiB");
    }

    fn pod_from_json(value: serde_json::Value) -> Pod {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn derives_pod_requests_and_limits_from_containers() {
        let pod = pod_from_json(serde_json::json!({
            "apiVersion": "v1",
            "kind": "Pod",
            "metadata": {"name": "api", "namespace": "prod"},
            "spec": {
                "containers": [
                    {
                        "name": "app",
                        "image": "nginx",
                        "resources": {
                            "requests": {"cpu": "250m", "memory": "128Mi"},
                            "limits": {"cpu": "1", "memory": "512Mi"}
                        }
                    },
                    {
                        "name": "sidecar",
                        "image": "envoy",
                        "resources": {
                            "requests": {"cpu": "100m", "memory": "64Mi"},
                            "limits": {"cpu": "500m", "memory": "256Mi"}
                        }
                    }
                ]
            }
        }));
        let resources = PodResources::from_pod(&pod);
        assert_eq!(resources.cpu_request_millicores, Some(350));
        assert_eq!(resources.cpu_limit_millicores, Some(1500));
        assert_eq!(resources.memory_request_bytes, Some(192 * 1024 * 1024));
        assert_eq!(resources.memory_limit_bytes, Some(768 * 1024 * 1024));
        assert!(!resources.missing_cpu_request());
        assert!(!resources.missing_memory_request());
    }

    #[test]
    fn flags_pods_without_requests_and_high_memory_use() {
        let pod = pod_from_json(serde_json::json!({
            "apiVersion": "v1",
            "kind": "Pod",
            "metadata": {"name": "bare", "namespace": "default"},
            "spec": {
                "containers": [{"name": "app", "image": "nginx"}]
            }
        }));
        let resources = PodResources::from_pod(&pod);
        assert!(resources.missing_cpu_request());
        assert!(resources.missing_memory_request());

        let mut metric = PodMetric {
            name: "api".into(),
            namespace: "prod".into(),
            cpu_millicores: 420,
            memory_bytes: 490 * 1024 * 1024,
            cpu_request_millicores: Some(250),
            cpu_limit_millicores: Some(1000),
            memory_request_bytes: Some(256 * 1024 * 1024),
            memory_limit_bytes: Some(512 * 1024 * 1024),
            missing_cpu_request: false,
            missing_memory_request: false,
        };
        assert_eq!(metric.key(), "prod/api");
        assert!(metric.memory_pressure());
        assert!(!metric.missing_any_request());
        metric.memory_bytes = 256 * 1024 * 1024;
        assert!(!metric.memory_pressure());
        metric.memory_limit_bytes = None;
        assert!(!metric.memory_pressure());
    }
}

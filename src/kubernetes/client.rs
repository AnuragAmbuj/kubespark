#![allow(dead_code)]

use anyhow::{anyhow, Context, Result};

use futures::Stream;
use k8s_openapi::api::{
    apps::v1::{DaemonSet, Deployment, ReplicaSet, StatefulSet},
    batch::v1::{CronJob, Job},
    core::v1::{
        ConfigMap, Event, Namespace, Node, PersistentVolume, PersistentVolumeClaim, Pod, Secret,
        Service,
    },
    networking::v1::Ingress,
};
use kube::{
    api::{DeleteParams, DynamicObject, ListParams, LogParams, Patch, PatchParams},
    config::{KubeConfigOptions, Kubeconfig},
    runtime::watcher::{self, Config as WatcherConfig, Event as WatchEventKube},
    Api, Client, Config,
};
use log::{error, info};
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use tokio::sync::RwLock;

use super::admin::{parse_cpu, parse_memory};
use super::provider::{build_context_infos, ContextInfo};
use super::{ClusterOverview, ResourceItem, ResourceKind, WatchEvent};

/// Expand a user-supplied kubeconfig path (`~`, `~/...` or an absolute/relative path).
pub fn resolve_kubeconfig_path(path: &str) -> PathBuf {
    let trimmed = path.trim();
    if trimmed == "~" {
        if let Some(home) = dirs::home_dir() {
            return home;
        }
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(trimmed)
}

/// Read a kubeconfig from an explicit path, or use KUBECONFIG/default lookup.
pub(crate) fn read_kubeconfig(kubeconfig_path: Option<&str>) -> Result<Kubeconfig> {
    let explicit = kubeconfig_path
        .map(str::trim)
        .filter(|path| !path.is_empty());
    match explicit {
        Some(path) => {
            let resolved = resolve_kubeconfig_path(path);
            Kubeconfig::read_from(&resolved)
                .with_context(|| format!("Failed to read kubeconfig {}", resolved.display()))
        }
        None => Kubeconfig::read()
            .context("Failed to read kubeconfig. Check KUBECONFIG or ~/.kube/config."),
    }
}

#[derive(Clone)]
pub struct KubeClient {
    client: Arc<RwLock<Option<Client>>>,
}

impl Default for KubeClient {
    fn default() -> Self {
        Self::new()
    }
}

impl KubeClient {
    pub fn new() -> Self {
        Self {
            client: Arc::new(RwLock::new(None)),
        }
    }

    pub async fn connect(&self) -> Result<()> {
        self.connect_with_path(None).await.context(
            "Failed to create Kubernetes client. Make sure kubeconfig is properly configured.",
        )
    }

    /// Connect using an explicit kubeconfig file (empty = KUBECONFIG/default).
    pub async fn connect_with_path(&self, kubeconfig_path: Option<&str>) -> Result<()> {
        self.connect_client(kubeconfig_path, None).await
    }

    pub async fn list_contexts() -> Result<Vec<String>> {
        Ok(Self::list_context_infos(None)
            .await?
            .into_iter()
            .map(|context| context.name)
            .collect())
    }

    /// List contexts together with cluster provider metadata.
    pub async fn list_context_infos(kubeconfig_path: Option<&str>) -> Result<Vec<ContextInfo>> {
        info!("Listing contexts from Kubeconfig");
        let kubeconfig = read_kubeconfig(kubeconfig_path).map_err(|e| {
            error!("Failed to read kubeconfig: {}", e);
            e
        })?;
        Ok(build_context_infos(&kubeconfig))
    }

    pub async fn get_current_context() -> Result<String> {
        Self::get_current_context_with_path(None).await
    }

    pub async fn get_current_context_with_path(kubeconfig_path: Option<&str>) -> Result<String> {
        info!("Getting current context from Kubeconfig");
        let kubeconfig = read_kubeconfig(kubeconfig_path).map_err(|e| {
            error!("Failed to read kubeconfig: {}", e);
            e
        })?;
        kubeconfig.current_context.ok_or_else(|| {
            let e = anyhow!("No current context set");
            error!("{}", e);
            e
        })
    }

    pub async fn connect_with_context(&self, context_name: &str) -> Result<()> {
        self.connect_with_context_and_path(context_name, None).await
    }

    /// Connect to a specific context from an optional custom kubeconfig file.
    pub async fn connect_with_context_and_path(
        &self,
        context_name: &str,
        kubeconfig_path: Option<&str>,
    ) -> Result<()> {
        self.connect_client(kubeconfig_path, Some(context_name))
            .await
    }

    async fn connect_client(
        &self,
        kubeconfig_path: Option<&str>,
        context: Option<&str>,
    ) -> Result<()> {
        let config = read_kubeconfig(kubeconfig_path)?;
        let options = KubeConfigOptions {
            context: context
                .map(str::trim)
                .filter(|context| !context.is_empty())
                .map(str::to_owned),
            ..Default::default()
        };
        let client_config = Config::from_custom_kubeconfig(config, &options).await?;
        let client = Client::try_from(client_config)?;
        *self.client.write().await = Some(client);
        Ok(())
    }

    pub async fn is_connected(&self) -> bool {
        self.client.read().await.is_some()
    }

    pub(crate) async fn get_client(&self) -> Result<Client> {
        self.client
            .read()
            .await
            .clone()
            .context("Not connected to Kubernetes cluster")
    }

    pub async fn list_namespaces(&self) -> Result<Vec<String>> {
        let client = self.get_client().await?;
        let api: Api<Namespace> = Api::all(client);
        let namespaces = api.list(&ListParams::default()).await?;

        Ok(namespaces
            .items
            .iter()
            .filter_map(|ns| ns.metadata.name.clone())
            .collect())
    }

    pub async fn get_cluster_overview(&self) -> Result<ClusterOverview> {
        let client = self.get_client().await?;
        let nodes_api: Api<Node> = Api::all(client.clone());
        let pods_api: Api<Pod> = Api::all(client.clone());
        let namespaces_api: Api<Namespace> = Api::all(client.clone());
        let events_api: Api<Event> = Api::all(client);

        let list_params = ListParams::default();
        let (nodes, pods, namespaces, events) = tokio::join!(
            nodes_api.list(&list_params),
            pods_api.list(&list_params),
            namespaces_api.list(&list_params),
            events_api.list(&list_params),
        );

        let nodes = nodes?;
        let pods = pods?;
        let namespaces = namespaces?;
        let ready_nodes = nodes
            .items
            .iter()
            .filter(|node| {
                node.status
                    .as_ref()
                    .and_then(|status| status.conditions.as_ref())
                    .is_some_and(|conditions| {
                        conditions.iter().any(|condition| {
                            condition.type_ == "Ready" && condition.status == "True"
                        })
                    })
            })
            .count();
        let running_pods = pods
            .items
            .iter()
            .filter(|pod| {
                pod.status
                    .as_ref()
                    .and_then(|status| status.phase.as_deref())
                    == Some("Running")
            })
            .count();
        let mut ready_pods = 0usize;
        let mut total_containers = 0usize;
        let mut ready_containers = 0usize;
        let mut restarting_pods = 0usize;
        let mut restart_count = 0u64;
        for pod in &pods.items {
            let status = pod.status.as_ref();
            let is_ready = status
                .and_then(|status| status.conditions.as_ref())
                .is_some_and(|conditions| {
                    conditions
                        .iter()
                        .any(|condition| condition.type_ == "Ready" && condition.status == "True")
                });
            if is_ready {
                ready_pods += 1;
            }
            let spec_containers = pod.spec.as_ref().map_or(0, |spec| spec.containers.len());
            let container_statuses = status.and_then(|status| status.container_statuses.as_ref());
            total_containers += spec_containers
                .max(container_statuses.map_or(0, |container_statuses| container_statuses.len()));
            let mut pod_restarts = 0u64;
            if let Some(container_statuses) = container_statuses {
                for container in container_statuses {
                    if container.ready {
                        ready_containers += 1;
                    }
                    pod_restarts += container.restart_count.max(0) as u64;
                }
            }
            if pod_restarts > 0 {
                restarting_pods += 1;
            }
            restart_count += pod_restarts;
        }
        let (cpu_capacity_millicores, memory_capacity_bytes) =
            nodes
                .items
                .iter()
                .fold((0u64, 0u64), |(cpu, memory), node| {
                    let allocatable = node.status.as_ref().and_then(|s| s.allocatable.as_ref());
                    let node_cpu = allocatable
                        .and_then(|values| values.get("cpu"))
                        .map(|quantity| parse_cpu(&quantity.0))
                        .unwrap_or(0);
                    let node_memory = allocatable
                        .and_then(|values| values.get("memory"))
                        .map(|quantity| parse_memory(&quantity.0))
                        .unwrap_or(0);
                    (cpu + node_cpu, memory + node_memory)
                });

        let (recent_events, events_error) = match events {
            Ok(events) => {
                let mut recent = events
                    .items
                    .into_iter()
                    .filter_map(|event| {
                        let value = serde_json::to_value(&event).ok()?;
                        let mut item = super::cluster_event_from_value(&value)?;
                        item.age = if item.last_timestamp_ms > 0 {
                            super::event_age_ms(item.last_timestamp_ms)
                        } else {
                            "Unknown".to_string()
                        };
                        Some(item)
                    })
                    .collect::<Vec<_>>();
                recent.sort_by(|a, b| {
                    b.last_timestamp_ms
                        .cmp(&a.last_timestamp_ms)
                        .then_with(|| a.reason.cmp(&b.reason))
                        .then_with(|| a.object_name.cmp(&b.object_name))
                });
                (recent.into_iter().take(8).collect(), None)
            }
            Err(error) => (Vec::new(), Some(error.to_string())),
        };

        Ok(ClusterOverview {
            total_nodes: nodes.items.len(),
            ready_nodes,
            total_pods: pods.items.len(),
            running_pods,
            ready_pods,
            total_containers,
            ready_containers,
            restart_count,
            restarting_pods,
            namespace_count: namespaces.items.len(),
            cpu_capacity_millicores,
            memory_capacity_bytes,
            recent_events,
            events_error,
        })
    }

    pub async fn list_resources(
        &self,
        kind: ResourceKind,
        namespace: Option<&str>,
    ) -> Result<Vec<ResourceItem>> {
        let client = self.get_client().await?;

        match kind {
            ResourceKind::Namespace => self.list_namespaces_as_items().await,
            ResourceKind::Pod => self.list_pods(&client, namespace).await,
            ResourceKind::Deployment => self.list_deployments(&client, namespace).await,
            ResourceKind::StatefulSet => self.list_statefulsets(&client, namespace).await,
            ResourceKind::DaemonSet => self.list_daemonsets(&client, namespace).await,
            ResourceKind::ReplicaSet => self.list_replicasets(&client, namespace).await,
            ResourceKind::Service => self.list_services(&client, namespace).await,
            ResourceKind::Job => self.list_jobs(&client, namespace).await,
            ResourceKind::CronJob => self.list_cronjobs(&client, namespace).await,
            ResourceKind::ConfigMap => self.list_configmaps(&client, namespace).await,
            ResourceKind::Secret => self.list_secrets(&client, namespace).await,
            ResourceKind::Ingress => self.list_ingresses(&client, namespace).await,
            ResourceKind::PersistentVolume => self.list_persistent_volumes(&client).await,
            ResourceKind::PersistentVolumeClaim => {
                self.list_persistent_volume_claims(&client, namespace).await
            }
            ResourceKind::Node => self.list_nodes(&client).await,
            kind @ (ResourceKind::ServiceAccount
            | ResourceKind::Role
            | ResourceKind::RoleBinding
            | ResourceKind::ClusterRole
            | ResourceKind::ClusterRoleBinding
            | ResourceKind::NetworkPolicy
            | ResourceKind::StorageClass
            | ResourceKind::HorizontalPodAutoscaler
            | ResourceKind::PodDisruptionBudget
            | ResourceKind::Event
            | ResourceKind::CustomResourceDefinition) => {
                self.list_dynamic_resources(kind, namespace).await
            }
        }
    }

    async fn list_namespaces_as_items(&self) -> Result<Vec<ResourceItem>> {
        let client = self.get_client().await?;
        let api: Api<Namespace> = Api::all(client);
        let namespaces = api.list(&ListParams::default()).await?;

        Ok(namespaces
            .items
            .iter()
            .filter_map(|ns| {
                let name = ns.metadata.name.clone()?;
                let status = ns
                    .status
                    .as_ref()
                    .and_then(|s| s.phase.clone())
                    .unwrap_or_else(|| "Unknown".to_string());
                let age = ns
                    .metadata
                    .creation_timestamp
                    .as_ref()
                    .map(|ts| format_age(&ts.0))
                    .unwrap_or_else(|| "Unknown".to_string());

                Some(ResourceItem {
                    kind: ResourceKind::Namespace,
                    name,
                    namespace: None,
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: serde_json::to_value(ns).ok()?,
                })
            })
            .collect())
    }

    async fn list_pods(
        &self,
        client: &Client,
        namespace: Option<&str>,
    ) -> Result<Vec<ResourceItem>> {
        let api: Api<Pod> = if let Some(ns) = namespace {
            Api::namespaced(client.clone(), ns)
        } else {
            Api::all(client.clone())
        };

        let pods = api.list(&ListParams::default()).await?;

        Ok(pods
            .items
            .iter()
            .filter_map(|pod| {
                let name = pod.metadata.name.clone()?;
                let namespace = pod.metadata.namespace.clone();
                let status = pod
                    .status
                    .as_ref()
                    .and_then(|s| s.phase.clone())
                    .unwrap_or_else(|| "Unknown".to_string());
                let age = pod
                    .metadata
                    .creation_timestamp
                    .as_ref()
                    .map(|ts| format_age(&ts.0))
                    .unwrap_or_else(|| "Unknown".to_string());

                let restart_count = pod
                    .status
                    .as_ref()
                    .and_then(|s| s.container_statuses.as_ref())
                    .map(|statuses| statuses.iter().map(|s| s.restart_count).sum());

                let node_name = pod.spec.as_ref().and_then(|s| s.node_name.clone());
                let pod_ip = pod.status.as_ref().and_then(|s| s.pod_ip.clone());

                Some(ResourceItem {
                    kind: ResourceKind::Pod,
                    name,
                    namespace,
                    status,
                    age,
                    restart_count,
                    node_name,
                    pod_ip,
                    metadata: serde_json::to_value(pod).ok()?,
                })
            })
            .collect())
    }

    async fn list_deployments(
        &self,
        client: &Client,
        namespace: Option<&str>,
    ) -> Result<Vec<ResourceItem>> {
        let api: Api<Deployment> = if let Some(ns) = namespace {
            Api::namespaced(client.clone(), ns)
        } else {
            Api::all(client.clone())
        };

        let deployments = api.list(&ListParams::default()).await?;

        Ok(deployments
            .items
            .iter()
            .filter_map(|deploy| {
                let name = deploy.metadata.name.clone()?;
                let namespace = deploy.metadata.namespace.clone();
                let status = deploy
                    .status
                    .as_ref()
                    .map(|s| {
                        format!(
                            "{}/{}",
                            s.ready_replicas.unwrap_or(0),
                            s.replicas.unwrap_or(0)
                        )
                    })
                    .unwrap_or_else(|| "Unknown".to_string());
                let age = deploy
                    .metadata
                    .creation_timestamp
                    .as_ref()
                    .map(|ts| format_age(&ts.0))
                    .unwrap_or_else(|| "Unknown".to_string());

                Some(ResourceItem {
                    kind: ResourceKind::Deployment,
                    name,
                    namespace,
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: serde_json::to_value(deploy).ok()?,
                })
            })
            .collect())
    }

    async fn list_statefulsets(
        &self,
        client: &Client,
        namespace: Option<&str>,
    ) -> Result<Vec<ResourceItem>> {
        let api: Api<StatefulSet> = if let Some(ns) = namespace {
            Api::namespaced(client.clone(), ns)
        } else {
            Api::all(client.clone())
        };

        let statefulsets = api.list(&ListParams::default()).await?;

        Ok(statefulsets
            .items
            .iter()
            .filter_map(|ss| {
                let name = ss.metadata.name.clone()?;
                let namespace = ss.metadata.namespace.clone();
                let status = ss
                    .status
                    .as_ref()
                    .map(|s| format!("{}/{}", s.ready_replicas.unwrap_or(0), s.replicas))
                    .unwrap_or_else(|| "Unknown".to_string());
                let age = ss
                    .metadata
                    .creation_timestamp
                    .as_ref()
                    .map(|ts| format_age(&ts.0))
                    .unwrap_or_else(|| "Unknown".to_string());

                Some(ResourceItem {
                    kind: ResourceKind::StatefulSet,
                    name,
                    namespace,
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: serde_json::to_value(ss).ok()?,
                })
            })
            .collect())
    }

    async fn list_daemonsets(
        &self,
        client: &Client,
        namespace: Option<&str>,
    ) -> Result<Vec<ResourceItem>> {
        let api: Api<DaemonSet> = if let Some(ns) = namespace {
            Api::namespaced(client.clone(), ns)
        } else {
            Api::all(client.clone())
        };

        let daemonsets = api.list(&ListParams::default()).await?;

        Ok(daemonsets
            .items
            .iter()
            .filter_map(|ds| {
                let name = ds.metadata.name.clone()?;
                let namespace = ds.metadata.namespace.clone();
                let status = ds
                    .status
                    .as_ref()
                    .map(|s| format!("{}/{}", s.number_ready, s.desired_number_scheduled))
                    .unwrap_or_else(|| "Unknown".to_string());
                let age = ds
                    .metadata
                    .creation_timestamp
                    .as_ref()
                    .map(|ts| format_age(&ts.0))
                    .unwrap_or_else(|| "Unknown".to_string());

                Some(ResourceItem {
                    kind: ResourceKind::DaemonSet,
                    name,
                    namespace,
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: serde_json::to_value(ds).ok()?,
                })
            })
            .collect())
    }

    async fn list_replicasets(
        &self,
        client: &Client,
        namespace: Option<&str>,
    ) -> Result<Vec<ResourceItem>> {
        let api: Api<ReplicaSet> = if let Some(ns) = namespace {
            Api::namespaced(client.clone(), ns)
        } else {
            Api::all(client.clone())
        };

        let replicasets = api.list(&ListParams::default()).await?;

        Ok(replicasets
            .items
            .iter()
            .filter_map(|rs| {
                let name = rs.metadata.name.clone()?;
                let namespace = rs.metadata.namespace.clone();
                let status = rs
                    .status
                    .as_ref()
                    .map(|s| format!("{}/{}", s.ready_replicas.unwrap_or(0), s.replicas))
                    .unwrap_or_else(|| "Unknown".to_string());
                let age = rs
                    .metadata
                    .creation_timestamp
                    .as_ref()
                    .map(|ts| format_age(&ts.0))
                    .unwrap_or_else(|| "Unknown".to_string());

                Some(ResourceItem {
                    kind: ResourceKind::ReplicaSet,
                    name,
                    namespace,
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: serde_json::to_value(rs).ok()?,
                })
            })
            .collect())
    }

    async fn list_services(
        &self,
        client: &Client,
        namespace: Option<&str>,
    ) -> Result<Vec<ResourceItem>> {
        let api: Api<Service> = if let Some(ns) = namespace {
            Api::namespaced(client.clone(), ns)
        } else {
            Api::all(client.clone())
        };

        let services = api.list(&ListParams::default()).await?;

        Ok(services
            .items
            .iter()
            .filter_map(|svc| {
                let name = svc.metadata.name.clone()?;
                let namespace = svc.metadata.namespace.clone();
                let status = svc
                    .spec
                    .as_ref()
                    .and_then(|s| s.type_.clone())
                    .unwrap_or_else(|| "Unknown".to_string());
                let age = svc
                    .metadata
                    .creation_timestamp
                    .as_ref()
                    .map(|ts| format_age(&ts.0))
                    .unwrap_or_else(|| "Unknown".to_string());

                Some(ResourceItem {
                    kind: ResourceKind::Service,
                    name,
                    namespace,
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: serde_json::to_value(svc).ok()?,
                })
            })
            .collect())
    }

    async fn list_jobs(
        &self,
        client: &Client,
        namespace: Option<&str>,
    ) -> Result<Vec<ResourceItem>> {
        let api: Api<Job> = if let Some(ns) = namespace {
            Api::namespaced(client.clone(), ns)
        } else {
            Api::all(client.clone())
        };

        let jobs = api.list(&ListParams::default()).await?;

        Ok(jobs
            .items
            .iter()
            .filter_map(|job| {
                let name = job.metadata.name.clone()?;
                let namespace = job.metadata.namespace.clone();
                let status = job
                    .status
                    .as_ref()
                    .map(|s| format!("{}/{}", s.succeeded.unwrap_or(0), s.active.unwrap_or(0)))
                    .unwrap_or_else(|| "Unknown".to_string());
                let age = job
                    .metadata
                    .creation_timestamp
                    .as_ref()
                    .map(|ts| format_age(&ts.0))
                    .unwrap_or_else(|| "Unknown".to_string());

                Some(ResourceItem {
                    kind: ResourceKind::Job,
                    name,
                    namespace,
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: serde_json::to_value(job).ok()?,
                })
            })
            .collect())
    }

    async fn list_cronjobs(
        &self,
        client: &Client,
        namespace: Option<&str>,
    ) -> Result<Vec<ResourceItem>> {
        let api: Api<CronJob> = if let Some(ns) = namespace {
            Api::namespaced(client.clone(), ns)
        } else {
            Api::all(client.clone())
        };

        let cronjobs = api.list(&ListParams::default()).await?;

        Ok(cronjobs
            .items
            .iter()
            .filter_map(|cj| {
                let name = cj.metadata.name.clone()?;
                let namespace = cj.metadata.namespace.clone();
                let status = cj
                    .spec
                    .as_ref()
                    .map(|s| s.schedule.clone())
                    .unwrap_or_else(|| "Unknown".to_string());
                let age = cj
                    .metadata
                    .creation_timestamp
                    .as_ref()
                    .map(|ts| format_age(&ts.0))
                    .unwrap_or_else(|| "Unknown".to_string());

                Some(ResourceItem {
                    kind: ResourceKind::CronJob,
                    name,
                    namespace,
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: serde_json::to_value(cj).ok()?,
                })
            })
            .collect())
    }

    async fn list_configmaps(
        &self,
        client: &Client,
        namespace: Option<&str>,
    ) -> Result<Vec<ResourceItem>> {
        let api: Api<ConfigMap> = if let Some(ns) = namespace {
            Api::namespaced(client.clone(), ns)
        } else {
            Api::all(client.clone())
        };

        let configmaps = api.list(&ListParams::default()).await?;

        Ok(configmaps
            .items
            .iter()
            .filter_map(|cm| {
                let name = cm.metadata.name.clone()?;
                let namespace = cm.metadata.namespace.clone();
                let status = cm
                    .data
                    .as_ref()
                    .map(|d| format!("{} keys", d.len()))
                    .unwrap_or_else(|| "0 keys".to_string());
                let age = cm
                    .metadata
                    .creation_timestamp
                    .as_ref()
                    .map(|ts| format_age(&ts.0))
                    .unwrap_or_else(|| "Unknown".to_string());

                Some(ResourceItem {
                    kind: ResourceKind::ConfigMap,
                    name,
                    namespace,
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: serde_json::to_value(cm).ok()?,
                })
            })
            .collect())
    }

    async fn list_secrets(
        &self,
        client: &Client,
        namespace: Option<&str>,
    ) -> Result<Vec<ResourceItem>> {
        let api: Api<Secret> = if let Some(ns) = namespace {
            Api::namespaced(client.clone(), ns)
        } else {
            Api::all(client.clone())
        };

        let secrets = api.list(&ListParams::default()).await?;

        Ok(secrets
            .items
            .iter()
            .filter_map(|secret| {
                let name = secret.metadata.name.clone()?;
                let namespace = secret.metadata.namespace.clone();
                let status = secret.type_.clone().unwrap_or_else(|| "Opaque".to_string());
                let age = secret
                    .metadata
                    .creation_timestamp
                    .as_ref()
                    .map(|ts| format_age(&ts.0))
                    .unwrap_or_else(|| "Unknown".to_string());

                Some(ResourceItem {
                    kind: ResourceKind::Secret,
                    name,
                    namespace,
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: serde_json::to_value(secret).ok()?,
                })
            })
            .collect())
    }

    async fn list_ingresses(
        &self,
        client: &Client,
        namespace: Option<&str>,
    ) -> Result<Vec<ResourceItem>> {
        let api: Api<Ingress> = if let Some(ns) = namespace {
            Api::namespaced(client.clone(), ns)
        } else {
            Api::all(client.clone())
        };

        let ingresses = api.list(&ListParams::default()).await?;

        Ok(ingresses
            .items
            .iter()
            .filter_map(|ing| {
                let name = ing.metadata.name.clone()?;
                let namespace = ing.metadata.namespace.clone();
                let status = ing
                    .spec
                    .as_ref()
                    .and_then(|s| s.ingress_class_name.clone())
                    .unwrap_or_else(|| "default".to_string());
                let age = ing
                    .metadata
                    .creation_timestamp
                    .as_ref()
                    .map(|ts| format_age(&ts.0))
                    .unwrap_or_else(|| "Unknown".to_string());

                Some(ResourceItem {
                    kind: ResourceKind::Ingress,
                    name,
                    namespace,
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: serde_json::to_value(ing).ok()?,
                })
            })
            .collect())
    }

    async fn list_persistent_volumes(&self, client: &Client) -> Result<Vec<ResourceItem>> {
        let api: Api<PersistentVolume> = Api::all(client.clone());
        let volumes = api.list(&ListParams::default()).await?;

        Ok(volumes
            .items
            .iter()
            .filter_map(|volume| {
                let name = volume.metadata.name.clone()?;
                let status = volume
                    .status
                    .as_ref()
                    .and_then(|status| status.phase.clone())
                    .unwrap_or_else(|| "Unknown".to_string());
                let age = volume
                    .metadata
                    .creation_timestamp
                    .as_ref()
                    .map(|timestamp| format_age(&timestamp.0))
                    .unwrap_or_else(|| "Unknown".to_string());

                Some(ResourceItem {
                    kind: ResourceKind::PersistentVolume,
                    name,
                    namespace: None,
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: serde_json::to_value(volume).ok()?,
                })
            })
            .collect())
    }

    async fn list_persistent_volume_claims(
        &self,
        client: &Client,
        namespace: Option<&str>,
    ) -> Result<Vec<ResourceItem>> {
        let api: Api<PersistentVolumeClaim> = if let Some(namespace) = namespace {
            Api::namespaced(client.clone(), namespace)
        } else {
            Api::all(client.clone())
        };
        let claims = api.list(&ListParams::default()).await?;

        Ok(claims
            .items
            .iter()
            .filter_map(|claim| {
                let name = claim.metadata.name.clone()?;
                let status = claim
                    .status
                    .as_ref()
                    .and_then(|status| status.phase.clone())
                    .unwrap_or_else(|| "Unknown".to_string());
                let age = claim
                    .metadata
                    .creation_timestamp
                    .as_ref()
                    .map(|timestamp| format_age(&timestamp.0))
                    .unwrap_or_else(|| "Unknown".to_string());

                Some(ResourceItem {
                    kind: ResourceKind::PersistentVolumeClaim,
                    name,
                    namespace: claim.metadata.namespace.clone(),
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: serde_json::to_value(claim).ok()?,
                })
            })
            .collect())
    }

    async fn list_nodes(&self, client: &Client) -> Result<Vec<ResourceItem>> {
        let api: Api<Node> = Api::all(client.clone());
        let nodes = api.list(&ListParams::default()).await?;

        Ok(nodes
            .items
            .iter()
            .filter_map(|node| {
                let name = node.metadata.name.clone()?;
                let status = node
                    .status
                    .as_ref()
                    .and_then(|s| s.conditions.as_ref())
                    .and_then(|conds| {
                        conds.iter().find(|c| c.type_ == "Ready").map(|c| {
                            if c.status == "True" {
                                "Ready".to_string()
                            } else {
                                "NotReady".to_string()
                            }
                        })
                    })
                    .unwrap_or_else(|| "Unknown".to_string());
                let age = node
                    .metadata
                    .creation_timestamp
                    .as_ref()
                    .map(|ts| format_age(&ts.0))
                    .unwrap_or_else(|| "Unknown".to_string());

                Some(ResourceItem {
                    kind: ResourceKind::Node,
                    name,
                    namespace: None,
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: serde_json::to_value(node).ok()?,
                })
            })
            .collect())
    }

    /// Get pod logs (snapshot)
    pub async fn get_pod_logs(
        &self,
        namespace: &str,
        pod_name: &str,
        container: Option<&str>,
    ) -> Result<String> {
        self.get_pod_logs_internal(namespace, pod_name, container, false, false, false)
            .await
    }

    /// Get pod logs with previous-container and timestamp options.
    pub async fn get_pod_logs_with_options(
        &self,
        namespace: &str,
        pod_name: &str,
        container: Option<&str>,
        previous: bool,
        timestamps: bool,
    ) -> Result<String> {
        self.get_pod_logs_internal(namespace, pod_name, container, false, previous, timestamps)
            .await
    }

    /// Stream pod logs (follow mode)
    pub async fn follow_pod_logs(
        &self,
        namespace: &str,
        pod_name: &str,
        container: Option<&str>,
    ) -> Result<impl Stream<Item = Result<String>> + Send + 'static> {
        self.get_pod_logs_stream(namespace, pod_name, container, true, false, false)
            .await
    }

    /// Stream pod logs with previous-container and timestamp options.
    pub async fn follow_pod_logs_with_options(
        &self,
        namespace: &str,
        pod_name: &str,
        container: Option<&str>,
        previous: bool,
        timestamps: bool,
    ) -> Result<impl Stream<Item = Result<String>> + Send + 'static> {
        self.get_pod_logs_stream(namespace, pod_name, container, true, previous, timestamps)
            .await
    }

    async fn get_pod_logs_internal(
        &self,
        namespace: &str,
        pod_name: &str,
        container: Option<&str>,
        follow: bool,
        previous: bool,
        timestamps: bool,
    ) -> Result<String> {
        let client = self.get_client().await?;
        let api: Api<Pod> = Api::namespaced(client, namespace);

        let mut log_params = LogParams {
            follow,
            previous,
            timestamps,
            ..Default::default()
        };
        if let Some(container_name) = container {
            log_params.container = Some(container_name.to_string());
        }
        // Bound snapshots to the viewer's line buffer.
        if !follow {
            log_params.tail_lines = Some(10_000);
        }

        let logs = api.logs(pod_name, &log_params).await?;
        Ok(logs)
    }

    async fn get_pod_logs_stream(
        &self,
        namespace: &str,
        pod_name: &str,
        container: Option<&str>,
        follow: bool,
        previous: bool,
        timestamps: bool,
    ) -> Result<impl Stream<Item = Result<String>> + Send + 'static> {
        let client = self.get_client().await?;
        let api: Api<Pod> = Api::namespaced(client, namespace);

        let mut log_params = LogParams {
            follow,
            previous,
            timestamps,
            ..Default::default()
        };
        if let Some(container_name) = container {
            log_params.container = Some(container_name.to_string());
        }

        let log_stream = api.log_stream(pod_name, &log_params).await?;

        use futures::{io::AsyncBufReadExt, StreamExt};
        let lines_stream = log_stream
            .lines()
            .map(|line| line.map_err(anyhow::Error::from))
            .boxed();

        Ok(lines_stream)
    }

    pub async fn delete_resource(
        &self,
        kind: ResourceKind,
        name: &str,
        namespace: Option<&str>,
    ) -> Result<()> {
        self.delete_resource_with_force(kind, name, namespace, false)
            .await
    }

    /// Delete a resource, optionally forcing immediate deletion with a zero
    /// grace period (same semantics as kubectl delete --force --grace-period=0).
    pub async fn delete_resource_with_force(
        &self,
        kind: ResourceKind,
        name: &str,
        namespace: Option<&str>,
        force: bool,
    ) -> Result<()> {
        let client = self.get_client().await?;
        let dp = DeleteParams {
            grace_period_seconds: force.then_some(0),
            ..Default::default()
        };
        let ns = namespace.unwrap_or("default");

        match kind {
            ResourceKind::Pod => {
                Api::<Pod>::namespaced(client, ns).delete(name, &dp).await?;
            }
            ResourceKind::Deployment => {
                Api::<Deployment>::namespaced(client, ns)
                    .delete(name, &dp)
                    .await?;
            }
            ResourceKind::StatefulSet => {
                Api::<StatefulSet>::namespaced(client, ns)
                    .delete(name, &dp)
                    .await?;
            }
            ResourceKind::DaemonSet => {
                Api::<DaemonSet>::namespaced(client, ns)
                    .delete(name, &dp)
                    .await?;
            }
            ResourceKind::ReplicaSet => {
                Api::<ReplicaSet>::namespaced(client, ns)
                    .delete(name, &dp)
                    .await?;
            }
            ResourceKind::Job => {
                Api::<Job>::namespaced(client, ns).delete(name, &dp).await?;
            }
            ResourceKind::CronJob => {
                Api::<CronJob>::namespaced(client, ns)
                    .delete(name, &dp)
                    .await?;
            }
            ResourceKind::Service => {
                Api::<Service>::namespaced(client, ns)
                    .delete(name, &dp)
                    .await?;
            }
            ResourceKind::Ingress => {
                Api::<Ingress>::namespaced(client, ns)
                    .delete(name, &dp)
                    .await?;
            }
            ResourceKind::ConfigMap => {
                Api::<ConfigMap>::namespaced(client, ns)
                    .delete(name, &dp)
                    .await?;
            }
            ResourceKind::Secret => {
                Api::<Secret>::namespaced(client, ns)
                    .delete(name, &dp)
                    .await?;
            }
            ResourceKind::PersistentVolume => {
                Api::<PersistentVolume>::all(client)
                    .delete(name, &dp)
                    .await?;
            }
            ResourceKind::PersistentVolumeClaim => {
                Api::<PersistentVolumeClaim>::namespaced(client, ns)
                    .delete(name, &dp)
                    .await?;
            }
            ResourceKind::Node => {
                Api::<Node>::all(client).delete(name, &dp).await?;
            }
            ResourceKind::Namespace => {
                Api::<Namespace>::all(client).delete(name, &dp).await?;
            }
            kind @ (ResourceKind::ServiceAccount
            | ResourceKind::Role
            | ResourceKind::RoleBinding
            | ResourceKind::ClusterRole
            | ResourceKind::ClusterRoleBinding
            | ResourceKind::NetworkPolicy
            | ResourceKind::StorageClass
            | ResourceKind::HorizontalPodAutoscaler
            | ResourceKind::PodDisruptionBudget
            | ResourceKind::Event
            | ResourceKind::CustomResourceDefinition) => {
                self.delete_dynamic_resource(kind, name, namespace).await?;
            }
        }
        Ok(())
    }

    pub async fn restart_workload(
        &self,
        kind: ResourceKind,
        name: &str,
        namespace: Option<&str>,
    ) -> Result<()> {
        self.restart_workload_with_options(kind, name, namespace, false)
            .await
    }

    /// Restart a workload rollout, optionally as a server-side dry-run.
    pub async fn restart_workload_with_options(
        &self,
        kind: ResourceKind,
        name: &str,
        namespace: Option<&str>,
        dry_run: bool,
    ) -> Result<()> {
        let client = self.get_client().await?;
        let ns = namespace.unwrap_or("default");
        let now = chrono::Utc::now().to_rfc3339();
        let patch = serde_json::json!({
            "spec": {
                "template": {
                    "metadata": {
                        "annotations": {
                            "kubectl.kubernetes.io/restartedAt": now
                        }
                    }
                }
            }
        });
        let pp = if dry_run {
            PatchParams::apply("kubespark").dry_run()
        } else {
            PatchParams::apply("kubespark")
        };

        match kind {
            ResourceKind::Deployment => {
                Api::<Deployment>::namespaced(client, ns)
                    .patch(name, &pp, &Patch::Merge(&patch))
                    .await?;
            }
            ResourceKind::StatefulSet => {
                Api::<StatefulSet>::namespaced(client, ns)
                    .patch(name, &pp, &Patch::Merge(&patch))
                    .await?;
            }
            ResourceKind::DaemonSet => {
                Api::<DaemonSet>::namespaced(client, ns)
                    .patch(name, &pp, &Patch::Merge(&patch))
                    .await?;
            }
            _ => {
                return Err(anyhow!("Rollout restart is not supported for {:?}", kind));
            }
        }
        Ok(())
    }

    /// Watch resources of a given kind, optionally in a specific namespace.
    /// Returns a stream of WatchEvent (Added, Modified, Deleted) with the ResourceItem.
    /// Uses kube::runtime::watcher with automatic reconnection and backoff.
    pub fn watch(
        &self,
        kind: ResourceKind,
        namespace: Option<&str>,
    ) -> Pin<Box<dyn Stream<Item = Result<WatchEvent>> + Send>> {
        let client = self.client.clone();
        let kind = kind.clone();
        let namespace = namespace.map(|s| s.to_string());

        let stream = async_stream::stream! {
            let client = {
                let guard = client.read().await;
                match guard.clone() {
                    Some(c) => c,
                    None => {
                        yield Err(anyhow::anyhow!("Not connected to Kubernetes cluster"));
                        return;
                    }
                }
            };

            // Create the watcher config with timeout
            let wc = WatcherConfig::default().timeout(60);

            // Use a loop to handle different resource kinds
            match kind {
                ResourceKind::Pod => {
                    let api: Api<Pod> = if let Some(ns) = &namespace {
                        Api::namespaced(client, ns)
                    } else {
                        Api::all(client)
                    };
                    let watcher = Box::pin(watcher::watcher(api, wc));
                    let mut watcher = watcher;
                    while let Some(event) = futures::StreamExt::next(&mut watcher).await {
                        match event {
                            Ok(watch_event) => {
                                if let Some(converted) = Self::convert_watch_event(&kind, watch_event) {
                                    yield Ok(converted);
                                }
                            }
                            Err(e) => {
                                error!("Watch error for {:?}: {}", kind, e);
                                yield Err(anyhow::anyhow!(e));
                            }
                        }
                    }
                }
                ResourceKind::Deployment => {
                    let api: Api<Deployment> = if let Some(ns) = &namespace {
                        Api::namespaced(client, ns)
                    } else {
                        Api::all(client)
                    };
                    let watcher = Box::pin(watcher::watcher(api, wc));
                    let mut watcher = watcher;
                    while let Some(event) = futures::StreamExt::next(&mut watcher).await {
                        match event {
                            Ok(watch_event) => {
                                if let Some(converted) = Self::convert_watch_event(&kind, watch_event) {
                                    yield Ok(converted);
                                }
                            }
                            Err(e) => {
                                error!("Watch error for {:?}: {}", kind, e);
                                yield Err(anyhow::anyhow!(e));
                            }
                        }
                    }
                }
                ResourceKind::StatefulSet => {
                    let api: Api<StatefulSet> = if let Some(ns) = &namespace {
                        Api::namespaced(client, ns)
                    } else {
                        Api::all(client)
                    };
                    let watcher = Box::pin(watcher::watcher(api, wc));
                    let mut watcher = watcher;
                    while let Some(event) = futures::StreamExt::next(&mut watcher).await {
                        match event {
                            Ok(watch_event) => {
                                if let Some(converted) = Self::convert_watch_event(&kind, watch_event) {
                                    yield Ok(converted);
                                }
                            }
                            Err(e) => {
                                error!("Watch error for {:?}: {}", kind, e);
                                yield Err(anyhow::anyhow!(e));
                            }
                        }
                    }
                }
                ResourceKind::DaemonSet => {
                    let api: Api<DaemonSet> = if let Some(ns) = &namespace {
                        Api::namespaced(client, ns)
                    } else {
                        Api::all(client)
                    };
                    let watcher = Box::pin(watcher::watcher(api, wc));
                    let mut watcher = watcher;
                    while let Some(event) = futures::StreamExt::next(&mut watcher).await {
                        match event {
                            Ok(watch_event) => {
                                if let Some(converted) = Self::convert_watch_event(&kind, watch_event) {
                                    yield Ok(converted);
                                }
                            }
                            Err(e) => {
                                error!("Watch error for {:?}: {}", kind, e);
                                yield Err(anyhow::anyhow!(e));
                            }
                        }
                    }
                }
                ResourceKind::ReplicaSet => {
                    let api: Api<ReplicaSet> = if let Some(ns) = &namespace {
                        Api::namespaced(client, ns)
                    } else {
                        Api::all(client)
                    };
                    let watcher = Box::pin(watcher::watcher(api, wc));
                    let mut watcher = watcher;
                    while let Some(event) = futures::StreamExt::next(&mut watcher).await {
                        match event {
                            Ok(watch_event) => {
                                if let Some(converted) = Self::convert_watch_event(&kind, watch_event) {
                                    yield Ok(converted);
                                }
                            }
                            Err(e) => {
                                error!("Watch error for {:?}: {}", kind, e);
                                yield Err(anyhow::anyhow!(e));
                            }
                        }
                    }
                }
                ResourceKind::Service => {
                    let api: Api<Service> = if let Some(ns) = &namespace {
                        Api::namespaced(client, ns)
                    } else {
                        Api::all(client)
                    };
                    let watcher = Box::pin(watcher::watcher(api, wc));
                    let mut watcher = watcher;
                    while let Some(event) = futures::StreamExt::next(&mut watcher).await {
                        match event {
                            Ok(watch_event) => {
                                if let Some(converted) = Self::convert_watch_event(&kind, watch_event) {
                                    yield Ok(converted);
                                }
                            }
                            Err(e) => {
                                error!("Watch error for {:?}: {}", kind, e);
                                yield Err(anyhow::anyhow!(e));
                            }
                        }
                    }
                }
                ResourceKind::Job => {
                    let api: Api<Job> = if let Some(ns) = &namespace {
                        Api::namespaced(client, ns)
                    } else {
                        Api::all(client)
                    };
                    let watcher = Box::pin(watcher::watcher(api, wc));
                    let mut watcher = watcher;
                    while let Some(event) = futures::StreamExt::next(&mut watcher).await {
                        match event {
                            Ok(watch_event) => {
                                if let Some(converted) = Self::convert_watch_event(&kind, watch_event) {
                                    yield Ok(converted);
                                }
                            }
                            Err(e) => {
                                error!("Watch error for {:?}: {}", kind, e);
                                yield Err(anyhow::anyhow!(e));
                            }
                        }
                    }
                }
                ResourceKind::CronJob => {
                    let api: Api<CronJob> = if let Some(ns) = &namespace {
                        Api::namespaced(client, ns)
                    } else {
                        Api::all(client)
                    };
                    let watcher = Box::pin(watcher::watcher(api, wc));
                    let mut watcher = watcher;
                    while let Some(event) = futures::StreamExt::next(&mut watcher).await {
                        match event {
                            Ok(watch_event) => {
                                if let Some(converted) = Self::convert_watch_event(&kind, watch_event) {
                                    yield Ok(converted);
                                }
                            }
                            Err(e) => {
                                error!("Watch error for {:?}: {}", kind, e);
                                yield Err(anyhow::anyhow!(e));
                            }
                        }
                    }
                }
                ResourceKind::ConfigMap => {
                    let api: Api<ConfigMap> = if let Some(ns) = &namespace {
                        Api::namespaced(client, ns)
                    } else {
                        Api::all(client)
                    };
                    let watcher = Box::pin(watcher::watcher(api, wc));
                    let mut watcher = watcher;
                    while let Some(event) = futures::StreamExt::next(&mut watcher).await {
                        match event {
                            Ok(watch_event) => {
                                if let Some(converted) = Self::convert_watch_event(&kind, watch_event) {
                                    yield Ok(converted);
                                }
                            }
                            Err(e) => {
                                error!("Watch error for {:?}: {}", kind, e);
                                yield Err(anyhow::anyhow!(e));
                            }
                        }
                    }
                }
                ResourceKind::Secret => {
                    let api: Api<Secret> = if let Some(ns) = &namespace {
                        Api::namespaced(client, ns)
                    } else {
                        Api::all(client)
                    };
                    let watcher = Box::pin(watcher::watcher(api, wc));
                    let mut watcher = watcher;
                    while let Some(event) = futures::StreamExt::next(&mut watcher).await {
                        match event {
                            Ok(watch_event) => {
                                if let Some(converted) = Self::convert_watch_event(&kind, watch_event) {
                                    yield Ok(converted);
                                }
                            }
                            Err(e) => {
                                error!("Watch error for {:?}: {}", kind, e);
                                yield Err(anyhow::anyhow!(e));
                            }
                        }
                    }
                }
                ResourceKind::Ingress => {
                    let api: Api<Ingress> = if let Some(ns) = &namespace {
                        Api::namespaced(client, ns)
                    } else {
                        Api::all(client)
                    };
                    let watcher = Box::pin(watcher::watcher(api, wc));
                    let mut watcher = watcher;
                    while let Some(event) = futures::StreamExt::next(&mut watcher).await {
                        match event {
                            Ok(watch_event) => {
                                if let Some(converted) = Self::convert_watch_event(&kind, watch_event) {
                                    yield Ok(converted);
                                }
                            }
                            Err(e) => {
                                error!("Watch error for {:?}: {}", kind, e);
                                yield Err(anyhow::anyhow!(e));
                            }
                        }
                    }
                }
                ResourceKind::PersistentVolume => {
                    let api: Api<PersistentVolume> = Api::all(client);
                    let watcher = Box::pin(watcher::watcher(api, wc));
                    let mut watcher = watcher;
                    while let Some(event) = futures::StreamExt::next(&mut watcher).await {
                        match event {
                            Ok(watch_event) => {
                                if let Some(converted) = Self::convert_watch_event(&kind, watch_event) {
                                    yield Ok(converted);
                                }
                            }
                            Err(e) => {
                                error!("Watch error for {:?}: {}", kind, e);
                                yield Err(anyhow::anyhow!(e));
                            }
                        }
                    }
                }
                ResourceKind::PersistentVolumeClaim => {
                    let api: Api<PersistentVolumeClaim> = if let Some(ns) = &namespace {
                        Api::namespaced(client, ns)
                    } else {
                        Api::all(client)
                    };
                    let watcher = Box::pin(watcher::watcher(api, wc));
                    let mut watcher = watcher;
                    while let Some(event) = futures::StreamExt::next(&mut watcher).await {
                        match event {
                            Ok(watch_event) => {
                                if let Some(converted) = Self::convert_watch_event(&kind, watch_event) {
                                    yield Ok(converted);
                                }
                            }
                            Err(e) => {
                                error!("Watch error for {:?}: {}", kind, e);
                                yield Err(anyhow::anyhow!(e));
                            }
                        }
                    }
                }
                ResourceKind::Node => {
                    let api: Api<Node> = Api::all(client);
                    let watcher = Box::pin(watcher::watcher(api, wc));
                    let mut watcher = watcher;
                    while let Some(event) = futures::StreamExt::next(&mut watcher).await {
                        match event {
                            Ok(watch_event) => {
                                if let Some(converted) = Self::convert_watch_event(&kind, watch_event) {
                                    yield Ok(converted);
                                }
                            }
                            Err(e) => {
                                error!("Watch error for {:?}: {}", kind, e);
                                yield Err(anyhow::anyhow!(e));
                            }
                        }
                    }
                }
                ResourceKind::Namespace => {
                    let api: Api<Namespace> = Api::all(client);
                    let watcher = Box::pin(watcher::watcher(api, wc));
                    let mut watcher = watcher;
                    while let Some(event) = futures::StreamExt::next(&mut watcher).await {
                        match event {
                            Ok(watch_event) => {
                                if let Some(converted) = Self::convert_watch_event(&kind, watch_event) {
                                    yield Ok(converted);
                                }
                            }
                            Err(e) => {
                                error!("Watch error for {:?}: {}", kind, e);
                                yield Err(anyhow::anyhow!(e));
                            }
                        }
                    }
                }
                kind @ (ResourceKind::ServiceAccount
                | ResourceKind::Role
                | ResourceKind::RoleBinding
                | ResourceKind::ClusterRole
                | ResourceKind::ClusterRoleBinding
                | ResourceKind::NetworkPolicy
                | ResourceKind::StorageClass
                | ResourceKind::HorizontalPodAutoscaler
                | ResourceKind::PodDisruptionBudget
                | ResourceKind::Event
                | ResourceKind::CustomResourceDefinition) => {
                    let api_resource = Self::api_resource(&kind);
                    let api: Api<DynamicObject> = if kind.is_namespaced() {
                        match &namespace {
                            Some(ns) => Api::namespaced_with(client, ns, &api_resource),
                            None => Api::all_with(client, &api_resource),
                        }
                    } else {
                        Api::all_with(client, &api_resource)
                    };
                    let watcher = Box::pin(watcher::watcher(api, wc));
                    let mut watcher = watcher;
                    while let Some(event) = futures::StreamExt::next(&mut watcher).await {
                        match event {
                            Ok(watch_event) => {
                                if let Some(converted) = Self::convert_watch_event(&kind, watch_event) {
                                    yield Ok(converted);
                                }
                            }
                            Err(e) => {
                                error!("Watch error for {:?}: {}", kind, e);
                                yield Err(anyhow::anyhow!(e));
                            }
                        }
                    }
                }
            }
        };

        Box::pin(stream)
    }

    /// Watch resources of a given kind, optionally in a specific namespace.
    /// Returns a stream of WatchEvent (Added, Modified, Deleted) with the ResourceItem.
    pub async fn watch_resources(
        &self,
        kind: ResourceKind,
        namespace: Option<&str>,
    ) -> Result<Pin<Box<dyn Stream<Item = Result<WatchEvent>> + Send + 'static>>> {
        Ok(self.watch(kind, namespace))
    }

    /// Convert a kube watcher event to our WatchEvent type
    fn convert_watch_event<K>(kind: &ResourceKind, event: WatchEventKube<K>) -> Option<WatchEvent>
    where
        K: kube::Resource + Clone + Send + Sync + 'static + serde::Serialize,
    {
        match event {
            WatchEventKube::Apply(resource) => {
                // Apply covers both Added and Modified
                let metadata_value = serde_json::to_value(&resource).ok()?;
                let metadata = resource.meta();
                let name = metadata.name.clone()?;
                let namespace = metadata.namespace.clone();
                let item = Self::resource_to_item(kind, metadata_value, name, namespace)?;
                Some(WatchEvent::Modified(item))
            }
            WatchEventKube::Delete(resource) => {
                let metadata_value = serde_json::to_value(&resource).ok()?;
                let metadata = resource.meta();
                let name = metadata.name.clone()?;
                let namespace = metadata.namespace.clone();
                let item = Self::resource_to_item(kind, metadata_value, name, namespace)?;
                Some(WatchEvent::Deleted(item))
            }
            WatchEventKube::Init => {
                // Initialization started, no resource to yield
                None
            }
            WatchEventKube::InitApply(resource) => {
                // Object during initialization - treat as Added
                let metadata_value = serde_json::to_value(&resource).ok()?;
                let metadata = resource.meta();
                let name = metadata.name.clone()?;
                let namespace = metadata.namespace.clone();
                let item = Self::resource_to_item(kind, metadata_value, name, namespace)?;
                Some(WatchEvent::Added(item))
            }
            WatchEventKube::InitDone => {
                // Initialization complete
                None
            }
        }
    }

    /// Convert a kube resource to our ResourceItem
    fn resource_to_item(
        kind: &ResourceKind,
        metadata_value: serde_json::Value,
        name: String,
        namespace: Option<String>,
    ) -> Option<ResourceItem> {
        let metadata = metadata_value
            .get("metadata")
            .and_then(|value| serde_json::from_value::<kube::core::ObjectMeta>(value.clone()).ok())
            .unwrap_or_default();
        let age = metadata
            .creation_timestamp
            .as_ref()
            .map(|ts| format_age(&ts.0))
            .unwrap_or_else(|| "Unknown".to_string());

        // Deserialize based on kind to get status and other fields
        match kind {
            ResourceKind::Pod => {
                let pod: Pod = serde_json::from_value(metadata_value.clone()).ok()?;
                let status = pod
                    .status
                    .as_ref()
                    .and_then(|s| s.phase.clone())
                    .unwrap_or_else(|| "Unknown".to_string());
                let restart_count = pod
                    .status
                    .as_ref()
                    .and_then(|s| s.container_statuses.as_ref())
                    .map(|statuses| statuses.iter().map(|s| s.restart_count).sum());
                let node_name = pod.spec.as_ref().and_then(|s| s.node_name.clone());
                let pod_ip = pod.status.as_ref().and_then(|s| s.pod_ip.clone());

                Some(ResourceItem {
                    kind: kind.clone(),
                    name,
                    namespace,
                    status,
                    age,
                    restart_count,
                    node_name,
                    pod_ip,
                    metadata: metadata_value,
                })
            }
            ResourceKind::Deployment => {
                let deploy: Deployment = serde_json::from_value(metadata_value.clone()).ok()?;
                let status = deploy
                    .status
                    .as_ref()
                    .map(|s| {
                        format!(
                            "{}/{}",
                            s.ready_replicas.unwrap_or(0),
                            s.replicas.unwrap_or(0)
                        )
                    })
                    .unwrap_or_else(|| "Unknown".to_string());

                Some(ResourceItem {
                    kind: kind.clone(),
                    name,
                    namespace,
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: metadata_value,
                })
            }
            ResourceKind::StatefulSet => {
                let ss: StatefulSet = serde_json::from_value(metadata_value.clone()).ok()?;
                let status = ss
                    .status
                    .as_ref()
                    .map(|s| format!("{}/{}", s.ready_replicas.unwrap_or(0), s.replicas))
                    .unwrap_or_else(|| "Unknown".to_string());

                Some(ResourceItem {
                    kind: kind.clone(),
                    name,
                    namespace,
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: metadata_value,
                })
            }
            ResourceKind::DaemonSet => {
                let ds: DaemonSet = serde_json::from_value(metadata_value.clone()).ok()?;
                let status = ds
                    .status
                    .as_ref()
                    .map(|s| format!("{}/{}", s.number_ready, s.desired_number_scheduled))
                    .unwrap_or_else(|| "Unknown".to_string());

                Some(ResourceItem {
                    kind: kind.clone(),
                    name,
                    namespace,
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: metadata_value,
                })
            }
            ResourceKind::ReplicaSet => {
                let rs: ReplicaSet = serde_json::from_value(metadata_value.clone()).ok()?;
                let status = rs
                    .status
                    .as_ref()
                    .map(|s| format!("{}/{}", s.ready_replicas.unwrap_or(0), s.replicas))
                    .unwrap_or_else(|| "Unknown".to_string());

                Some(ResourceItem {
                    kind: kind.clone(),
                    name,
                    namespace,
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: metadata_value,
                })
            }
            ResourceKind::Service => {
                let svc: Service = serde_json::from_value(metadata_value.clone()).ok()?;
                let status = svc
                    .spec
                    .as_ref()
                    .and_then(|s| s.type_.clone())
                    .unwrap_or_else(|| "Unknown".to_string());

                Some(ResourceItem {
                    kind: kind.clone(),
                    name,
                    namespace,
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: metadata_value,
                })
            }
            ResourceKind::Job => {
                let job: Job = serde_json::from_value(metadata_value.clone()).ok()?;
                let status = job
                    .status
                    .as_ref()
                    .map(|s| format!("{}/{}", s.succeeded.unwrap_or(0), s.active.unwrap_or(0)))
                    .unwrap_or_else(|| "Unknown".to_string());

                Some(ResourceItem {
                    kind: kind.clone(),
                    name,
                    namespace,
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: metadata_value,
                })
            }
            ResourceKind::CronJob => {
                let cj: CronJob = serde_json::from_value(metadata_value.clone()).ok()?;
                let status = cj
                    .spec
                    .as_ref()
                    .map(|s| s.schedule.clone())
                    .unwrap_or_else(|| "Unknown".to_string());

                Some(ResourceItem {
                    kind: kind.clone(),
                    name,
                    namespace,
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: metadata_value,
                })
            }
            ResourceKind::ConfigMap => {
                let cm: ConfigMap = serde_json::from_value(metadata_value.clone()).ok()?;
                let status = cm
                    .data
                    .as_ref()
                    .map(|d| format!("{} keys", d.len()))
                    .unwrap_or_else(|| "0 keys".to_string());

                Some(ResourceItem {
                    kind: kind.clone(),
                    name,
                    namespace,
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: metadata_value,
                })
            }
            ResourceKind::Secret => {
                let secret: Secret = serde_json::from_value(metadata_value.clone()).ok()?;
                let status = secret.type_.clone().unwrap_or_else(|| "Opaque".to_string());

                Some(ResourceItem {
                    kind: kind.clone(),
                    name,
                    namespace,
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: metadata_value,
                })
            }
            ResourceKind::Ingress => {
                let ing: Ingress = serde_json::from_value(metadata_value.clone()).ok()?;
                let status = ing
                    .spec
                    .as_ref()
                    .and_then(|s| s.ingress_class_name.clone())
                    .unwrap_or_else(|| "default".to_string());

                Some(ResourceItem {
                    kind: kind.clone(),
                    name,
                    namespace,
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: metadata_value,
                })
            }
            ResourceKind::PersistentVolume => {
                let pv: PersistentVolume = serde_json::from_value(metadata_value.clone()).ok()?;
                let status = pv
                    .status
                    .as_ref()
                    .and_then(|status| status.phase.clone())
                    .unwrap_or_else(|| "Unknown".to_string());

                Some(ResourceItem {
                    kind: kind.clone(),
                    name,
                    namespace: None,
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: metadata_value,
                })
            }
            ResourceKind::PersistentVolumeClaim => {
                let pvc: PersistentVolumeClaim =
                    serde_json::from_value(metadata_value.clone()).ok()?;
                let status = pvc
                    .status
                    .as_ref()
                    .and_then(|status| status.phase.clone())
                    .unwrap_or_else(|| "Unknown".to_string());

                Some(ResourceItem {
                    kind: kind.clone(),
                    name,
                    namespace: pvc.metadata.namespace.clone(),
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: metadata_value,
                })
            }
            ResourceKind::Node => {
                let node: Node = serde_json::from_value(metadata_value.clone()).ok()?;
                let status = node
                    .status
                    .as_ref()
                    .and_then(|s| s.conditions.as_ref())
                    .and_then(|conds| {
                        conds.iter().find(|c| c.type_ == "Ready").map(|c| {
                            if c.status == "True" {
                                "Ready".to_string()
                            } else {
                                "NotReady".to_string()
                            }
                        })
                    })
                    .unwrap_or_else(|| "Unknown".to_string());

                Some(ResourceItem {
                    kind: kind.clone(),
                    name,
                    namespace: None,
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: metadata_value,
                })
            }
            ResourceKind::Namespace => {
                let ns: Namespace = serde_json::from_value(metadata_value.clone()).ok()?;
                let status = ns
                    .status
                    .as_ref()
                    .and_then(|s| s.phase.clone())
                    .unwrap_or_else(|| "Unknown".to_string());

                Some(ResourceItem {
                    kind: kind.clone(),
                    name,
                    namespace: None,
                    status,
                    age,
                    restart_count: None,
                    node_name: None,
                    pod_ip: None,
                    metadata: metadata_value,
                })
            }
            kind @ (ResourceKind::ServiceAccount
            | ResourceKind::Role
            | ResourceKind::RoleBinding
            | ResourceKind::ClusterRole
            | ResourceKind::ClusterRoleBinding
            | ResourceKind::NetworkPolicy
            | ResourceKind::StorageClass
            | ResourceKind::HorizontalPodAutoscaler
            | ResourceKind::PodDisruptionBudget
            | ResourceKind::Event
            | ResourceKind::CustomResourceDefinition) => {
                super::admin::dynamic_item(kind, metadata_value)
            }
        }
    }
}

pub(crate) fn format_age(timestamp: &chrono::DateTime<chrono::Utc>) -> String {
    let now = chrono::Utc::now();
    let duration = now.signed_duration_since(*timestamp);

    if duration.num_days() > 0 {
        format!("{}d", duration.num_days())
    } else if duration.num_hours() > 0 {
        format!("{}h", duration.num_hours())
    } else if duration.num_minutes() > 0 {
        format!("{}m", duration.num_minutes())
    } else {
        format!("{}s", duration.num_seconds())
    }
}

impl KubeClient {
    /// Fetch a single resource through the dynamic API and convert it to a
    /// ResourceItem suitable for navigation and inspection.
    pub async fn get_resource(
        &self,
        kind: &ResourceKind,
        name: &str,
        namespace: Option<&str>,
    ) -> Result<ResourceItem> {
        let client = self.get_client().await?;
        let api = Self::dynamic_api(client, kind, namespace);
        let object = api.get(name).await?;
        let mut value = serde_json::to_value(&object).context("Failed to serialize resource")?;
        let (group, version, api_kind) = kind.group_version_kind();
        if let Some(map) = value.as_object_mut() {
            map.entry("apiVersion").or_insert_with(|| {
                serde_json::Value::String(if group.is_empty() {
                    version.to_string()
                } else {
                    format!("{group}/{version}")
                })
            });
            map.entry("kind")
                .or_insert_with(|| serde_json::Value::String(api_kind.to_string()));
        }
        Self::resource_to_item(kind, value, name.to_string(), namespace.map(str::to_string))
            .ok_or_else(|| anyhow!("Unable to decode {} {}", kind.display_name(), name))
    }

    /// Update one container image using a strategic merge patch so sibling
    /// containers and fields are preserved. Supports server-side dry-run.
    pub async fn patch_container_image(
        &self,
        kind: &ResourceKind,
        name: &str,
        namespace: Option<&str>,
        container: &str,
        image: &str,
        dry_run: bool,
    ) -> Result<()> {
        let client = self.get_client().await?;
        let ns = namespace.unwrap_or("default");
        let body = crate::core::kv::image_patch_body(kind, container, image);
        let params = if dry_run {
            PatchParams::default().dry_run()
        } else {
            PatchParams::default()
        };
        let patch = Patch::Strategic(&body);
        match kind {
            ResourceKind::Pod => {
                Api::<Pod>::namespaced(client, ns)
                    .patch(name, &params, &patch)
                    .await?;
            }
            ResourceKind::Deployment => {
                Api::<Deployment>::namespaced(client, ns)
                    .patch(name, &params, &patch)
                    .await?;
            }
            ResourceKind::StatefulSet => {
                Api::<StatefulSet>::namespaced(client, ns)
                    .patch(name, &params, &patch)
                    .await?;
            }
            ResourceKind::DaemonSet => {
                Api::<DaemonSet>::namespaced(client, ns)
                    .patch(name, &params, &patch)
                    .await?;
            }
            ResourceKind::ReplicaSet => {
                Api::<ReplicaSet>::namespaced(client, ns)
                    .patch(name, &params, &patch)
                    .await?;
            }
            ResourceKind::Job => {
                Api::<Job>::namespaced(client, ns)
                    .patch(name, &params, &patch)
                    .await?;
            }
            ResourceKind::CronJob => {
                Api::<CronJob>::namespaced(client, ns)
                    .patch(name, &params, &patch)
                    .await?;
            }
            _ => {
                return Err(anyhow!(
                    "Image updates are not supported for {}",
                    kind.display_name()
                ))
            }
        }
        Ok(())
    }

    /// Replace ConfigMap/Secret data keys with a JSON merge patch. Supports
    /// server-side dry-run.
    #[allow(clippy::too_many_arguments)]
    pub async fn patch_config_data(
        &self,
        kind: &ResourceKind,
        name: &str,
        namespace: Option<&str>,
        is_secret: bool,
        values: &std::collections::BTreeMap<String, String>,
        removed_keys: &[String],
        dry_run: bool,
    ) -> Result<()> {
        let client = self.get_client().await?;
        let ns = namespace.unwrap_or("default");
        let body = crate::core::kv::data_patch_body(is_secret, values, removed_keys);
        let params = if dry_run {
            PatchParams::default().dry_run()
        } else {
            PatchParams::default()
        };
        match (kind, is_secret) {
            (ResourceKind::Secret, true) => {
                Api::<Secret>::namespaced(client, ns)
                    .patch(name, &params, &Patch::Merge(&body))
                    .await?;
            }
            (ResourceKind::ConfigMap, false) => {
                Api::<ConfigMap>::namespaced(client, ns)
                    .patch(name, &params, &Patch::Merge(&body))
                    .await?;
            }
            _ => {
                return Err(anyhow!(
                    "Key-value editing is only supported for ConfigMaps and Secrets"
                ))
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::format_age;
    use chrono::{Duration, Utc};

    #[test]
    fn age_uses_largest_useful_unit() {
        let now = Utc::now();
        assert_eq!(format_age(&(now - Duration::days(3))), "3d");
        assert_eq!(format_age(&(now - Duration::hours(4))), "4h");
        assert_eq!(format_age(&(now - Duration::minutes(5))), "5m");
    }
}

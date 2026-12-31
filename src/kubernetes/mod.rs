pub mod admin;
pub mod client;
pub mod cloud;
pub mod provider;
pub mod resources;
pub mod ssh_bastion;

pub use client::KubeClient;
pub use provider::{ClusterProvider, ContextInfo};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ResourceKind {
    Namespace,
    Pod,
    Deployment,
    StatefulSet,
    DaemonSet,
    ReplicaSet,
    Service,
    Job,
    CronJob,
    ConfigMap,
    Secret,
    Ingress,
    PersistentVolume,
    PersistentVolumeClaim,
    Node,
    ServiceAccount,
    Role,
    RoleBinding,
    ClusterRole,
    ClusterRoleBinding,
    NetworkPolicy,
    StorageClass,
    HorizontalPodAutoscaler,
    PodDisruptionBudget,
    Event,
    CustomResourceDefinition,
}

impl ResourceKind {
    pub fn all() -> Vec<Self> {
        vec![
            Self::Namespace,
            Self::Pod,
            Self::Deployment,
            Self::StatefulSet,
            Self::DaemonSet,
            Self::ReplicaSet,
            Self::Service,
            Self::Job,
            Self::CronJob,
            Self::ConfigMap,
            Self::Secret,
            Self::Ingress,
            Self::PersistentVolume,
            Self::PersistentVolumeClaim,
            Self::Node,
            Self::ServiceAccount,
            Self::Role,
            Self::RoleBinding,
            Self::ClusterRole,
            Self::ClusterRoleBinding,
            Self::NetworkPolicy,
            Self::StorageClass,
            Self::HorizontalPodAutoscaler,
            Self::PodDisruptionBudget,
            Self::Event,
            Self::CustomResourceDefinition,
        ]
    }

    pub fn display_name(&self) -> &str {
        match self {
            Self::Namespace => "Namespaces",
            Self::Pod => "Pods",
            Self::Deployment => "Deployments",
            Self::StatefulSet => "StatefulSets",
            Self::DaemonSet => "DaemonSets",
            Self::ReplicaSet => "ReplicaSets",
            Self::Service => "Services",
            Self::Job => "Jobs",
            Self::CronJob => "CronJobs",
            Self::ConfigMap => "ConfigMaps",
            Self::Secret => "Secrets",
            Self::Ingress => "Ingresses",
            Self::PersistentVolume => "PersistentVolumes",
            Self::PersistentVolumeClaim => "PersistentVolumeClaims",
            Self::Node => "Nodes",
            Self::ServiceAccount => "ServiceAccounts",
            Self::Role => "Roles",
            Self::RoleBinding => "RoleBindings",
            Self::ClusterRole => "ClusterRoles",
            Self::ClusterRoleBinding => "ClusterRoleBindings",
            Self::NetworkPolicy => "NetworkPolicies",
            Self::StorageClass => "StorageClasses",
            Self::HorizontalPodAutoscaler => "HorizontalPodAutoscalers",
            Self::PodDisruptionBudget => "PodDisruptionBudgets",
            Self::Event => "Events",
            Self::CustomResourceDefinition => "CustomResourceDefinitions",
        }
    }

    pub fn category(&self) -> &str {
        match self {
            Self::Namespace => "Cluster",
            Self::Node => "Cluster",
            Self::Pod
            | Self::Deployment
            | Self::StatefulSet
            | Self::DaemonSet
            | Self::ReplicaSet => "Workloads",
            Self::Job
            | Self::CronJob
            | Self::HorizontalPodAutoscaler
            | Self::PodDisruptionBudget => "Workloads",
            Self::Service | Self::Ingress | Self::NetworkPolicy => "Network",
            Self::ConfigMap | Self::Secret => "Config",
            Self::PersistentVolume | Self::PersistentVolumeClaim | Self::StorageClass => "Storage",
            Self::ServiceAccount
            | Self::Role
            | Self::RoleBinding
            | Self::ClusterRole
            | Self::ClusterRoleBinding => "Access Control",
            Self::Event => "Cluster",
            Self::CustomResourceDefinition => "Cluster",
        }
    }

    /// The fully-qualified Kubernetes kind, used for generic (dynamic) API access.
    pub fn group_version_kind(&self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Namespace => ("", "v1", "Namespace"),
            Self::Pod => ("", "v1", "Pod"),
            Self::Deployment => ("apps", "v1", "Deployment"),
            Self::StatefulSet => ("apps", "v1", "StatefulSet"),
            Self::DaemonSet => ("apps", "v1", "DaemonSet"),
            Self::ReplicaSet => ("apps", "v1", "ReplicaSet"),
            Self::Service => ("", "v1", "Service"),
            Self::Job => ("batch", "v1", "Job"),
            Self::CronJob => ("batch", "v1", "CronJob"),
            Self::ConfigMap => ("", "v1", "ConfigMap"),
            Self::Secret => ("", "v1", "Secret"),
            Self::Ingress => ("networking.k8s.io", "v1", "Ingress"),
            Self::PersistentVolume => ("", "v1", "PersistentVolume"),
            Self::PersistentVolumeClaim => ("", "v1", "PersistentVolumeClaim"),
            Self::Node => ("", "v1", "Node"),
            Self::ServiceAccount => ("", "v1", "ServiceAccount"),
            Self::Role => ("rbac.authorization.k8s.io", "v1", "Role"),
            Self::RoleBinding => ("rbac.authorization.k8s.io", "v1", "RoleBinding"),
            Self::ClusterRole => ("rbac.authorization.k8s.io", "v1", "ClusterRole"),
            Self::ClusterRoleBinding => ("rbac.authorization.k8s.io", "v1", "ClusterRoleBinding"),
            Self::NetworkPolicy => ("networking.k8s.io", "v1", "NetworkPolicy"),
            Self::StorageClass => ("storage.k8s.io", "v1", "StorageClass"),
            Self::HorizontalPodAutoscaler => ("autoscaling", "v2", "HorizontalPodAutoscaler"),
            Self::PodDisruptionBudget => ("policy", "v1", "PodDisruptionBudget"),
            Self::Event => ("", "v1", "Event"),
            Self::CustomResourceDefinition => {
                ("apiextensions.k8s.io", "v1", "CustomResourceDefinition")
            }
        }
    }

    /// API resource plural name, used for dynamic requests and kubectl-style references.
    pub fn plural(&self) -> &'static str {
        match self {
            Self::Namespace => "namespaces",
            Self::Pod => "pods",
            Self::Deployment => "deployments",
            Self::StatefulSet => "statefulsets",
            Self::DaemonSet => "daemonsets",
            Self::ReplicaSet => "replicasets",
            Self::Service => "services",
            Self::Job => "jobs",
            Self::CronJob => "cronjobs",
            Self::ConfigMap => "configmaps",
            Self::Secret => "secrets",
            Self::Ingress => "ingresses",
            Self::PersistentVolume => "persistentvolumes",
            Self::PersistentVolumeClaim => "persistentvolumeclaims",
            Self::Node => "nodes",
            Self::ServiceAccount => "serviceaccounts",
            Self::Role => "roles",
            Self::RoleBinding => "rolebindings",
            Self::ClusterRole => "clusterroles",
            Self::ClusterRoleBinding => "clusterrolebindings",
            Self::NetworkPolicy => "networkpolicies",
            Self::StorageClass => "storageclasses",
            Self::HorizontalPodAutoscaler => "horizontalpodautoscalers",
            Self::PodDisruptionBudget => "poddisruptionbudgets",
            Self::Event => "events",
            Self::CustomResourceDefinition => "customresourcedefinitions",
        }
    }

    pub fn is_namespaced(&self) -> bool {
        !matches!(
            self,
            Self::Namespace
                | Self::Node
                | Self::PersistentVolume
                | Self::ClusterRole
                | Self::ClusterRoleBinding
                | Self::StorageClass
                | Self::CustomResourceDefinition
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResourceItem {
    pub kind: ResourceKind,
    pub name: String,
    pub namespace: Option<String>,
    pub status: String,
    pub age: String,
    pub restart_count: Option<i32>,
    pub node_name: Option<String>,
    pub pod_ip: Option<String>,
    pub metadata: serde_json::Value,
}

#[derive(Debug, Clone, Default)]
pub struct ClusterOverview {
    pub total_nodes: usize,
    pub ready_nodes: usize,
    pub total_pods: usize,
    pub running_pods: usize,
    pub ready_pods: usize,
    pub total_containers: usize,
    pub ready_containers: usize,
    pub restart_count: u64,
    pub restarting_pods: usize,
    pub namespace_count: usize,
    /// Total allocatable CPU across all nodes, in millicores.
    pub cpu_capacity_millicores: u64,
    /// Total allocatable memory across all nodes, in bytes.
    pub memory_capacity_bytes: u64,
    pub recent_events: Vec<ClusterEvent>,
    pub events_error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ClusterEvent {
    pub event_name: String,
    pub namespace: String,
    pub reason: String,
    pub message: String,
    pub object_name: String,
    pub event_type: String,
    pub age: String,
    /// Unix epoch milliseconds of the latest event occurrence.
    pub last_timestamp_ms: i64,
}

/// Latest occurrence timestamp for a Kubernetes Event object (epoch ms).
pub fn event_timestamp_ms(value: &serde_json::Value) -> i64 {
    let parse = |text: &str| {
        chrono::DateTime::parse_from_rfc3339(text)
            .ok()
            .map(|time| time.timestamp_millis())
    };
    let from_path = |path: &str| {
        value
            .pointer(path)
            .and_then(|raw| raw.as_str())
            .and_then(parse)
    };
    from_path("/series/lastObservedTime")
        .or_else(|| from_path("/lastTimestamp"))
        .or_else(|| from_path("/eventTime"))
        .or_else(|| from_path("/firstTimestamp"))
        .or_else(|| from_path("/metadata/creationTimestamp"))
        .unwrap_or(0)
}

/// Compact age string for an epoch-millisecond timestamp.
pub fn event_age_ms(timestamp_ms: i64) -> String {
    if timestamp_ms <= 0 {
        return "Unknown".to_string();
    }
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(timestamp_ms)
        .map(|timestamp| client::format_age(&timestamp))
        .unwrap_or_else(|| "Unknown".to_string())
}

/// Build a normalized dashboard event from a raw Kubernetes Event JSON value.
pub fn cluster_event_from_value(value: &serde_json::Value) -> Option<ClusterEvent> {
    let last_timestamp_ms = event_timestamp_ms(value);
    let event_name = value
        .pointer("/metadata/name")
        .and_then(|raw| raw.as_str())
        .unwrap_or_default()
        .to_string();
    let namespace = value
        .pointer("/metadata/namespace")
        .and_then(|raw| raw.as_str())
        .unwrap_or_default()
        .to_string();
    let reason = value
        .get("reason")
        .and_then(|raw| raw.as_str())
        .unwrap_or("Event")
        .to_string();
    let message = value
        .get("message")
        .and_then(|raw| raw.as_str())
        .unwrap_or_default()
        .to_string();
    let object_name = value
        .pointer("/involvedObject/name")
        .and_then(|raw| raw.as_str())
        .unwrap_or_default()
        .to_string();
    let event_type = value
        .get("type")
        .and_then(|raw| raw.as_str())
        .unwrap_or("Normal")
        .to_string();
    Some(ClusterEvent {
        event_name,
        namespace,
        reason,
        message,
        object_name,
        event_type,
        age: event_age_ms(last_timestamp_ms),
        last_timestamp_ms,
    })
}

/// Build a fresh dashboard event from a watched Event resource item.
pub fn cluster_event_from_item(item: &ResourceItem) -> Option<ClusterEvent> {
    cluster_event_from_value(&item.metadata)
}

/// Sort Event resources newest-first using their latest occurrence timestamp.
pub fn sort_event_items(items: &mut [ResourceItem]) {
    items.sort_by(|a, b| {
        event_timestamp_ms(&b.metadata)
            .cmp(&event_timestamp_ms(&a.metadata))
            .then_with(|| a.name.cmp(&b.name))
    });
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum WatchEvent {
    Added(ResourceItem),
    Modified(ResourceItem),
    Deleted(ResourceItem),
}

#[cfg(test)]
mod event_tests {
    use super::*;

    fn event(name: &str, metadata: serde_json::Value) -> ResourceItem {
        ResourceItem {
            kind: ResourceKind::Event,
            name: name.to_string(),
            namespace: Some("shop".to_string()),
            status: "Normal".to_string(),
            age: String::new(),
            restart_count: None,
            node_name: None,
            pod_ip: None,
            metadata,
        }
    }

    #[test]
    fn event_timestamp_prefers_the_latest_series_observation() {
        let value = serde_json::json!({
            "metadata": {
                "name": "checkout.1",
                "namespace": "shop",
                "creationTimestamp": "2026-01-01T00:00:00Z"
            },
            "lastTimestamp": "2026-01-01T00:02:00Z",
            "series": {"lastObservedTime": "2026-01-01T00:03:00Z"},
            "reason": "BackOff",
            "message": "Restarting container",
            "involvedObject": {"name": "checkout-1"},
            "type": "Warning"
        });
        let parsed = cluster_event_from_value(&value).unwrap();
        assert_eq!(parsed.event_name, "checkout.1");
        assert_eq!(parsed.namespace, "shop");
        assert_eq!(parsed.object_name, "checkout-1");
        assert_eq!(
            parsed.last_timestamp_ms,
            chrono::DateTime::parse_from_rfc3339("2026-01-01T00:03:00Z")
                .unwrap()
                .timestamp_millis()
        );
    }

    #[test]
    fn event_resources_are_sorted_newest_first() {
        let mut items = vec![
            event(
                "old",
                serde_json::json!({"lastTimestamp": "2026-01-01T00:01:00Z"}),
            ),
            event(
                "new",
                serde_json::json!({"eventTime": "2026-01-01T00:04:00Z"}),
            ),
            event(
                "middle",
                serde_json::json!({
                    "metadata": {"creationTimestamp": "2026-01-01T00:02:00Z"}
                }),
            ),
        ];
        sort_event_items(&mut items);
        assert_eq!(
            items
                .iter()
                .map(|item| item.name.as_str())
                .collect::<Vec<_>>(),
            vec!["new", "middle", "old"]
        );
    }
}

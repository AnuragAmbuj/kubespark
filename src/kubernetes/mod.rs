pub mod admin;
pub mod client;
pub mod resources;

pub use client::KubeClient;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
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
    pub reason: String,
    pub message: String,
    pub object_name: String,
    pub event_type: String,
    pub age: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum WatchEvent {
    Added(ResourceItem),
    Modified(ResourceItem),
    Deleted(ResourceItem),
}

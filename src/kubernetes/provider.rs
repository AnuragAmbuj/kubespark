use kube::config::Kubeconfig;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Best-effort classification of the provider behind a kubeconfig context.
///
/// The provider is used for labelling and for choosing sensible cloud import
/// defaults; it never gates connecting, because every context still goes
/// through the normal kubeconfig/exec-plugin path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ClusterProvider {
    AwsEks,
    GoogleGke,
    AzureAks,
    DigitalOcean,
    OracleCloud,
    OtherCloud,
    Local,
    #[default]
    Kubernetes,
}

impl ClusterProvider {
    /// Compact label used on context badges.
    pub fn short_label(self) -> &'static str {
        match self {
            Self::AwsEks => "AWS",
            Self::GoogleGke => "GKE",
            Self::AzureAks => "AKS",
            Self::DigitalOcean => "DOC",
            Self::OracleCloud => "OCI",
            Self::OtherCloud => "Cloud",
            Self::Local => "Local",
            Self::Kubernetes => "K8s",
        }
    }

    /// Human-readable provider name for tooltips and the context picker.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::AwsEks => "Amazon EKS",
            Self::GoogleGke => "Google GKE",
            Self::AzureAks => "Azure AKS",
            Self::DigitalOcean => "DigitalOcean Kubernetes",
            Self::OracleCloud => "Oracle Kubernetes Engine",
            Self::OtherCloud => "Cloud Kubernetes",
            Self::Local => "Local cluster",
            Self::Kubernetes => "Kubernetes",
        }
    }

    pub fn is_cloud(self) -> bool {
        matches!(
            self,
            Self::AwsEks
                | Self::GoogleGke
                | Self::AzureAks
                | Self::DigitalOcean
                | Self::OracleCloud
                | Self::OtherCloud
        )
    }

    pub fn is_local(self) -> bool {
        self == Self::Local
    }
}

/// Metadata for one kubeconfig context, including its detected provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextInfo {
    pub name: String,
    pub cluster: String,
    pub user: Option<String>,
    pub namespace: Option<String>,
    pub server: Option<String>,
    pub provider: ClusterProvider,
}

impl ContextInfo {
    pub fn provider_label(&self) -> &'static str {
        self.provider.display_name()
    }
}

/// Build context metadata from a parsed kubeconfig, preserving file order.
pub fn build_context_infos(kubeconfig: &Kubeconfig) -> Vec<ContextInfo> {
    let clusters: HashMap<&str, &kube::config::Cluster> = kubeconfig
        .clusters
        .iter()
        .filter_map(|named| Some((named.name.as_str(), named.cluster.as_ref()?)))
        .collect();
    let users: HashMap<&str, &kube::config::AuthInfo> = kubeconfig
        .auth_infos
        .iter()
        .filter_map(|named| Some((named.name.as_str(), named.auth_info.as_ref()?)))
        .collect();

    kubeconfig
        .contexts
        .iter()
        .map(|named| {
            let context = named.context.as_ref();
            let cluster_name = context.map(|ctx| ctx.cluster.clone()).unwrap_or_default();
            let user_name = context.and_then(|ctx| ctx.user.clone());
            let namespace = context.and_then(|ctx| ctx.namespace.clone());
            let cluster = clusters.get(cluster_name.as_str()).copied();
            let server = cluster.and_then(|cluster| cluster.server.clone());
            let auth = user_name
                .as_deref()
                .and_then(|user| users.get(user).copied());
            let exec_command = auth
                .and_then(|auth| auth.exec.as_ref())
                .and_then(|exec| exec.command.clone());
            let auth_provider = auth
                .and_then(|auth| auth.auth_provider.as_ref())
                .map(|provider| provider.name.clone());
            let provider = detect_provider(
                &named.name,
                &cluster_name,
                server.as_deref(),
                exec_command.as_deref(),
                auth_provider.as_deref(),
            );

            ContextInfo {
                name: named.name.clone(),
                cluster: cluster_name,
                user: user_name,
                namespace,
                server,
                provider,
            }
        })
        .collect()
}

/// Detect a kubeconfig context's provider from its exec plugin, auth provider,
/// API server URL and naming conventions.
pub fn detect_provider(
    context_name: &str,
    cluster_name: &str,
    server: Option<&str>,
    exec_command: Option<&str>,
    auth_provider: Option<&str>,
) -> ClusterProvider {
    let exec = exec_command.unwrap_or_default().to_ascii_lowercase();
    let auth = auth_provider.unwrap_or_default().to_ascii_lowercase();

    if !exec.is_empty() {
        if exec.contains("aws") {
            return ClusterProvider::AwsEks;
        }
        if exec.contains("gcloud") || exec.contains("gke") {
            return ClusterProvider::GoogleGke;
        }
        if exec.contains("kubelogin") || exec == "az" || exec.contains("az ") {
            return ClusterProvider::AzureAks;
        }
        if exec.contains("doctl") {
            return ClusterProvider::DigitalOcean;
        }
        if exec.contains("oci") {
            return ClusterProvider::OracleCloud;
        }
    }

    if !auth.is_empty() {
        if auth.contains("gcp") || auth.contains("gke") {
            return ClusterProvider::GoogleGke;
        }
        if auth.contains("azure") || auth.contains("aks") {
            return ClusterProvider::AzureAks;
        }
        if auth.contains("eks") || auth.contains("aws") {
            return ClusterProvider::AwsEks;
        }
    }

    let server_lower = server.unwrap_or_default().to_ascii_lowercase();
    let host = server_host(server.unwrap_or_default());
    if server_lower.contains("eks.amazonaws.com")
        || server_lower.contains("amazonaws.com")
        || server_lower.contains(".eks.")
    {
        return ClusterProvider::AwsEks;
    }
    if server_lower.contains("googleapis.com") || server_lower.contains("container.googleapis") {
        return ClusterProvider::GoogleGke;
    }
    if server_lower.contains("azmk8s.io") {
        return ClusterProvider::AzureAks;
    }
    if server_lower.contains("digitalocean.com") {
        return ClusterProvider::DigitalOcean;
    }
    if server_lower.contains("oraclecloud.com") || server_lower.contains("oci.") {
        return ClusterProvider::OracleCloud;
    }

    let combined = format!("{context_name} {cluster_name}").to_ascii_lowercase();
    if combined.contains("minikube")
        || combined.contains("kind-")
        || combined.contains("k3d-")
        || combined.contains("k3s")
        || combined.contains("docker-desktop")
        || combined.contains("rancher-desktop")
        || combined.contains("colima")
        || combined.contains("orbstack")
        || combined.contains("localhost")
    {
        return ClusterProvider::Local;
    }
    if combined.starts_with("gke_") || combined.contains(" gke_") || combined.contains("gke-") {
        return ClusterProvider::GoogleGke;
    }
    if combined.contains("arn:aws:eks") || combined.contains("eks") {
        return ClusterProvider::AwsEks;
    }
    if combined.starts_with("aks") || combined.contains(" aks") || combined.contains("azure") {
        return ClusterProvider::AzureAks;
    }
    if looks_local(host) {
        return ClusterProvider::Local;
    }
    if !exec.is_empty() || !auth.is_empty() {
        return ClusterProvider::OtherCloud;
    }
    ClusterProvider::Kubernetes
}

fn server_host(server: &str) -> &str {
    let authority = server.split("://").nth(1).unwrap_or(server);
    let authority = authority.split('/').next().unwrap_or(authority);
    if let Some(rest) = authority.strip_prefix('[') {
        rest.split(']').next().unwrap_or(rest)
    } else {
        authority.split(':').next().unwrap_or(authority)
    }
}

fn looks_local(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    host == "localhost"
        || host == "::1"
        || host.starts_with("127.")
        || host.ends_with(".local")
        || host.ends_with(".localhost")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_cloud_providers_from_servers_and_plugins() {
        assert_eq!(
            detect_provider(
                "prod",
                "prod",
                Some("https://ABC.gr7.us-west-2.eks.amazonaws.com"),
                None,
                None
            ),
            ClusterProvider::AwsEks
        );
        assert_eq!(
            detect_provider("prod", "prod", Some("https://1.2.3.4"), Some("aws"), None),
            ClusterProvider::AwsEks
        );
        assert_eq!(
            detect_provider(
                "gke_acme_us-central1_prod",
                "gke_acme_us-central1_prod",
                Some("https://34.1.2.3"),
                None,
                None
            ),
            ClusterProvider::GoogleGke
        );
        assert_eq!(
            detect_provider(
                "prod",
                "prod",
                Some("https://prod.hcp.eastus.azmk8s.io:443"),
                None,
                None
            ),
            ClusterProvider::AzureAks
        );
        assert_eq!(
            detect_provider(
                "cluster",
                "cluster",
                Some("https://abc.k8s.ondigitalocean.com"),
                None,
                None
            ),
            ClusterProvider::DigitalOcean
        );
        assert_eq!(
            detect_provider(
                "oke",
                "oke",
                Some("https://abc.cluster.us-ashburn-1.oci.oraclecloud.com"),
                None,
                None
            ),
            ClusterProvider::OracleCloud
        );
        assert_eq!(
            detect_provider(
                "custom",
                "custom",
                Some("https://k8s.example.com"),
                Some("my-cloud-auth"),
                None
            ),
            ClusterProvider::OtherCloud
        );
    }

    #[test]
    fn detects_local_and_generic_kubeconfig_contexts() {
        assert_eq!(
            detect_provider(
                "kind-dev",
                "kind-dev",
                Some("https://127.0.0.1:6443"),
                None,
                None
            ),
            ClusterProvider::Local
        );
        assert_eq!(
            detect_provider(
                "minikube",
                "minikube",
                Some("https://192.168.49.2:8443"),
                None,
                None
            ),
            ClusterProvider::Local
        );
        assert_eq!(
            detect_provider(
                "homelab",
                "homelab",
                Some("https://127.0.0.1:6443"),
                None,
                None
            ),
            ClusterProvider::Local
        );
        assert_eq!(
            detect_provider(
                "default",
                "default",
                Some("https://k8s.example.com"),
                None,
                None
            ),
            ClusterProvider::Kubernetes
        );
    }

    #[test]
    fn provider_labels_cover_cloud_and_local_clusters() {
        assert!(ClusterProvider::AwsEks.is_cloud());
        assert!(ClusterProvider::GoogleGke.is_cloud());
        assert!(ClusterProvider::AzureAks.is_cloud());
        assert!(ClusterProvider::OtherCloud.is_cloud());
        assert!(ClusterProvider::Local.is_local());
        assert_eq!(ClusterProvider::Local.short_label(), "Local");
        assert_eq!(ClusterProvider::AwsEks.display_name(), "Amazon EKS");
    }
}

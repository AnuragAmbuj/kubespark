use anyhow::{anyhow, bail, Context, Result};
use serde_json::Value;
use std::collections::HashSet;
use std::io::ErrorKind;
use tokio::process::Command;

use super::client::{resolve_kubeconfig_path, KubeClient};
use super::provider::{ClusterProvider, ContextInfo};

/// Cloud CLIs that KubeSpark can drive to add a context to kubeconfig.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CloudProvider {
    #[default]
    AwsEks,
    Gke,
    Aks,
}

impl CloudProvider {
    pub fn all() -> [Self; 3] {
        [Self::AwsEks, Self::Gke, Self::Aks]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::AwsEks => "AWS EKS",
            Self::Gke => "Google GKE",
            Self::Aks => "Azure AKS",
        }
    }

    pub fn cli_program(self) -> &'static str {
        match self {
            Self::AwsEks => "aws",
            Self::Gke => "gcloud",
            Self::Aks => "az",
        }
    }

    pub fn cli_label(self) -> &'static str {
        match self {
            Self::AwsEks => "AWS CLI (aws)",
            Self::Gke => "Google Cloud CLI (gcloud)",
            Self::Aks => "Azure CLI (az)",
        }
    }

    pub fn cluster_provider(self) -> ClusterProvider {
        match self {
            Self::AwsEks => ClusterProvider::AwsEks,
            Self::Gke => ClusterProvider::GoogleGke,
            Self::Aks => ClusterProvider::AzureAks,
        }
    }
}

/// One cluster returned by a cloud CLI listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloudCluster {
    pub name: String,
    pub location: String,
    pub project: Option<String>,
    pub resource_group: Option<String>,
}

impl CloudCluster {
    pub fn detail(&self) -> String {
        match (&self.resource_group, &self.project) {
            (Some(group), _) if !group.is_empty() => {
                if self.location.is_empty() {
                    format!("resource group {group}")
                } else {
                    format!("{group} · {}", self.location)
                }
            }
            (_, Some(project)) if !project.is_empty() => {
                if self.location.is_empty() {
                    project.clone()
                } else {
                    format!("{project} · {}", self.location)
                }
            }
            _ if self.location.is_empty() => "default location".to_string(),
            _ => self.location.clone(),
        }
    }
}

/// Optional filters used while listing clusters.
#[derive(Debug, Clone, Default)]
pub struct CloudListOptions {
    pub region: String,
    pub profile: String,
    pub project: String,
}

/// Inputs for adding one cloud cluster to kubeconfig.
#[derive(Debug, Clone, Default)]
pub struct CloudImportRequest {
    pub provider: CloudProvider,
    pub cluster: String,
    pub region: String,
    pub profile: String,
    pub project: String,
    pub resource_group: String,
}

/// Successful import: the context that should now be selected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloudImportOutcome {
    pub context_name: String,
    pub command: String,
}

/// List clusters available to the signed-in cloud CLI.
pub async fn list_clusters(
    provider: CloudProvider,
    options: &CloudListOptions,
) -> Result<Vec<CloudCluster>> {
    match provider {
        CloudProvider::AwsEks => {
            let mut args = vec![
                "eks".to_string(),
                "list-clusters".to_string(),
                "--output".to_string(),
                "json".to_string(),
            ];
            if !options.region.trim().is_empty() {
                args.push("--region".to_string());
                args.push(options.region.trim().to_string());
            }
            if !options.profile.trim().is_empty() {
                args.push("--profile".to_string());
                args.push(options.profile.trim().to_string());
            }
            let stdout = run_cli("aws", &args, None).await?;
            parse_aws_clusters(&stdout, options.region.trim())
        }
        CloudProvider::Gke => {
            let mut args = vec![
                "container".to_string(),
                "clusters".to_string(),
                "list".to_string(),
                "--format=json".to_string(),
            ];
            if !options.project.trim().is_empty() {
                args.push("--project".to_string());
                args.push(options.project.trim().to_string());
            }
            let stdout = run_cli("gcloud", &args, None).await?;
            parse_gke_clusters(&stdout, options.project.trim())
        }
        CloudProvider::Aks => {
            let args = vec![
                "aks".to_string(),
                "list".to_string(),
                "--output".to_string(),
                "json".to_string(),
            ];
            let stdout = run_cli("az", &args, None).await?;
            parse_aks_clusters(&stdout)
        }
    }
}

/// Run the provider's get-credentials/update-kubeconfig command and return the
/// context that now points at the requested cluster.
pub async fn import_cluster(
    request: &CloudImportRequest,
    kubeconfig_path: Option<&str>,
) -> Result<CloudImportOutcome> {
    validate_import(request)?;
    let before = KubeClient::list_context_infos(kubeconfig_path)
        .await
        .unwrap_or_default();
    let resolved_path = kubeconfig_path
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(resolve_kubeconfig_path);
    let (program, args) = build_import_command(request, resolved_path.as_deref());
    let env_path = resolved_path.as_deref().and_then(|path| path.to_str());
    run_cli(program, &args, env_path).await?;

    let after = KubeClient::list_context_infos(kubeconfig_path)
        .await
        .context("The cloud CLI updated kubeconfig, but its contexts could not be read back")?;
    let context_name = resolve_imported_context(request, &before, &after).ok_or_else(|| {
        anyhow!(
            "Added '{}' to kubeconfig, but could not identify the new context. Pick it from the context menu.",
            request.cluster.trim()
        )
    })?;

    Ok(CloudImportOutcome {
        context_name,
        command: format_command(program, &args),
    })
}

fn validate_import(request: &CloudImportRequest) -> Result<()> {
    if request.cluster.trim().is_empty() {
        bail!("Cluster name is required");
    }
    if request.provider == CloudProvider::Aks && request.resource_group.trim().is_empty() {
        bail!("Resource group is required for AKS");
    }
    Ok(())
}

fn build_import_command(
    request: &CloudImportRequest,
    kubeconfig_path: Option<&std::path::Path>,
) -> (&'static str, Vec<String>) {
    let cluster = request.cluster.trim().to_string();
    let kubeconfig = kubeconfig_path
        .and_then(|path| path.to_str())
        .map(str::to_string);
    match request.provider {
        CloudProvider::AwsEks => {
            let mut args = vec![
                "eks".to_string(),
                "update-kubeconfig".to_string(),
                "--name".to_string(),
                cluster,
            ];
            if !request.region.trim().is_empty() {
                args.push("--region".to_string());
                args.push(request.region.trim().to_string());
            }
            if !request.profile.trim().is_empty() {
                args.push("--profile".to_string());
                args.push(request.profile.trim().to_string());
            }
            if let Some(path) = kubeconfig {
                args.push("--kubeconfig".to_string());
                args.push(path);
            }
            ("aws", args)
        }
        CloudProvider::Gke => {
            let mut args = vec![
                "container".to_string(),
                "clusters".to_string(),
                "get-credentials".to_string(),
                cluster,
            ];
            if !request.region.trim().is_empty() {
                args.push("--location".to_string());
                args.push(request.region.trim().to_string());
            }
            if !request.project.trim().is_empty() {
                args.push("--project".to_string());
                args.push(request.project.trim().to_string());
            }
            ("gcloud", args)
        }
        CloudProvider::Aks => {
            let mut args = vec![
                "aks".to_string(),
                "get-credentials".to_string(),
                "--resource-group".to_string(),
                request.resource_group.trim().to_string(),
                "--name".to_string(),
                cluster,
            ];
            if let Some(path) = kubeconfig {
                args.push("--file".to_string());
                args.push(path);
            }
            ("az", args)
        }
    }
}

async fn run_cli(program: &str, args: &[String], kubeconfig_env: Option<&str>) -> Result<String> {
    let mut command = Command::new(program);
    command.args(args);
    if let Some(path) = kubeconfig_env {
        command.env("KUBECONFIG", path);
    }
    let output = command.output().await.map_err(|error| {
        if error.kind() == ErrorKind::NotFound {
            let provider = match program {
                "aws" => CloudProvider::AwsEks,
                "gcloud" => CloudProvider::Gke,
                "az" => CloudProvider::Aks,
                _ => CloudProvider::AwsEks,
            };
            anyhow!(
                "{} was not found in PATH. Install it and sign in, or use the Kubeconfig tab.",
                provider.cli_label()
            )
        } else {
            anyhow!("Failed to run {program}: {error}")
        }
    })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let detail = if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("command exited with {}", output.status)
        };
        bail!("{detail}");
    }

    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn parse_json(stdout: &str, provider: CloudProvider) -> Result<Value> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(trimmed)
        .with_context(|| format!("{} returned an unexpected JSON response", provider.label()))
}

pub(crate) fn parse_aws_clusters(stdout: &str, region: &str) -> Result<Vec<CloudCluster>> {
    let value = parse_json(stdout, CloudProvider::AwsEks)?;
    let names = value
        .get("clusters")
        .and_then(|clusters| clusters.as_array())
        .cloned()
        .unwrap_or_default();
    let location = if region.is_empty() {
        "default region".to_string()
    } else {
        region.to_string()
    };
    let mut clusters: Vec<CloudCluster> = names
        .into_iter()
        .filter_map(|name| name.as_str().map(str::to_string))
        .map(|name| CloudCluster {
            name,
            location: location.clone(),
            project: None,
            resource_group: None,
        })
        .collect();
    clusters.sort_by_key(|a| a.name.to_lowercase());
    Ok(clusters)
}

pub(crate) fn parse_gke_clusters(stdout: &str, project: &str) -> Result<Vec<CloudCluster>> {
    let value = parse_json(stdout, CloudProvider::Gke)?;
    let entries = value.as_array().cloned().unwrap_or_default();
    let mut clusters: Vec<CloudCluster> = entries
        .into_iter()
        .filter_map(|entry| {
            let name = entry.get("name")?.as_str()?.to_string();
            let location = entry
                .get("location")
                .and_then(|v| v.as_str())
                .or_else(|| entry.get("zone").and_then(|v| v.as_str()))
                .unwrap_or_default()
                .to_string();
            let project_name = entry
                .get("project")
                .and_then(|v| v.as_str())
                .filter(|name| !name.is_empty())
                .unwrap_or(project)
                .to_string();
            Some(CloudCluster {
                name,
                location,
                project: (!project_name.is_empty()).then_some(project_name),
                resource_group: None,
            })
        })
        .collect();
    clusters.sort_by_key(|a| a.name.to_lowercase());
    Ok(clusters)
}

pub(crate) fn parse_aks_clusters(stdout: &str) -> Result<Vec<CloudCluster>> {
    let value = parse_json(stdout, CloudProvider::Aks)?;
    let entries = value.as_array().cloned().unwrap_or_default();
    let mut clusters: Vec<CloudCluster> = entries
        .into_iter()
        .filter_map(|entry| {
            let name = entry.get("name")?.as_str()?.to_string();
            let location = entry
                .get("location")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let resource_group = entry
                .get("resourceGroup")
                .and_then(|v| v.as_str())
                .filter(|group| !group.is_empty())
                .map(str::to_string);
            Some(CloudCluster {
                name,
                location,
                project: None,
                resource_group,
            })
        })
        .collect();
    clusters.sort_by_key(|a| a.name.to_lowercase());
    Ok(clusters)
}

pub(crate) fn resolve_imported_context(
    request: &CloudImportRequest,
    before: &[ContextInfo],
    after: &[ContextInfo],
) -> Option<String> {
    let before_names: HashSet<&str> = before.iter().map(|ctx| ctx.name.as_str()).collect();
    let cluster = request.cluster.trim();
    let provider = request.provider.cluster_provider();

    let score = |info: &ContextInfo| -> i32 {
        let mut score = 0;
        if info.provider == provider {
            score += 10;
        }
        if info.name == cluster {
            score += 100;
        } else if info.name.ends_with(cluster) {
            score += 60;
        } else if info.name.contains(cluster) {
            score += 30;
        }
        if request.provider == CloudProvider::Gke && info.name.starts_with("gke_") {
            score += 20;
        }
        if request.provider == CloudProvider::AwsEks && info.name.contains(":cluster/") {
            score += 20;
        }
        if !before_names.contains(info.name.as_str()) {
            score += 25;
        }
        score
    };

    after
        .iter()
        .filter(|info| score(info) > 0)
        .max_by_key(|info| score(info))
        .map(|info| info.name.clone())
        .or_else(|| {
            after
                .iter()
                .find(|info| !before_names.contains(info.name.as_str()))
                .map(|info| info.name.clone())
        })
}

fn format_command(program: &str, args: &[String]) -> String {
    std::iter::once(program.to_string())
        .chain(args.iter().cloned())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(name: &str, provider: ClusterProvider) -> ContextInfo {
        ContextInfo {
            name: name.to_string(),
            cluster: name.to_string(),
            user: None,
            namespace: None,
            server: None,
            provider,
        }
    }

    #[test]
    fn parses_provider_cluster_lists() {
        let aws = parse_aws_clusters(r#"{"clusters":["beta","alpha"]}"#, "us-east-1").unwrap();
        assert_eq!(aws.len(), 2);
        assert_eq!(aws[0].name, "alpha");
        assert_eq!(aws[0].detail(), "us-east-1");

        let gke = parse_gke_clusters(
            r#"[{"name":"prod","location":"us-central1","project":"acme"}]"#,
            "",
        )
        .unwrap();
        assert_eq!(gke[0].detail(), "acme · us-central1");

        let gke_zone = parse_gke_clusters(
            r#"[{"name":"dev","zone":"us-central1-a"}]"#,
            "fallback-project",
        )
        .unwrap();
        assert_eq!(gke_zone[0].location, "us-central1-a");
        assert_eq!(gke_zone[0].project.as_deref(), Some("fallback-project"));

        let aks = parse_aks_clusters(
            r#"[{"name":"prod","location":"eastus","resourceGroup":"rg-prod"}]"#,
        )
        .unwrap();
        assert_eq!(aks[0].detail(), "rg-prod · eastus");
        assert!(parse_aws_clusters("not json", "").is_err());
    }

    #[test]
    fn builds_import_commands_for_each_provider() {
        let mut request = CloudImportRequest {
            provider: CloudProvider::AwsEks,
            cluster: "prod".into(),
            region: "us-west-2".into(),
            profile: "work".into(),
            ..Default::default()
        };
        let (program, args) = build_import_command(&request, None);
        assert_eq!(program, "aws");
        assert_eq!(
            args,
            vec![
                "eks",
                "update-kubeconfig",
                "--name",
                "prod",
                "--region",
                "us-west-2",
                "--profile",
                "work"
            ]
        );

        request.provider = CloudProvider::Gke;
        request.cluster = "gke-prod".into();
        request.region = "us-central1".into();
        request.project = "acme".into();
        let (program, args) = build_import_command(&request, None);
        assert_eq!(program, "gcloud");
        assert_eq!(
            args,
            vec![
                "container",
                "clusters",
                "get-credentials",
                "gke-prod",
                "--location",
                "us-central1",
                "--project",
                "acme"
            ]
        );

        request.provider = CloudProvider::Aks;
        request.cluster = "aks-prod".into();
        request.resource_group = "rg-prod".into();
        let (program, args) = build_import_command(&request, None);
        assert_eq!(program, "az");
        assert_eq!(
            args,
            vec![
                "aks",
                "get-credentials",
                "--resource-group",
                "rg-prod",
                "--name",
                "aks-prod"
            ]
        );
    }

    #[test]
    fn resolves_the_context_created_or_updated_by_import() {
        let before = vec![context("default", ClusterProvider::Kubernetes)];
        let after = vec![
            context("default", ClusterProvider::Kubernetes),
            context(
                "arn:aws:eks:us-west-2:123:cluster/prod",
                ClusterProvider::AwsEks,
            ),
        ];
        let request = CloudImportRequest {
            provider: CloudProvider::AwsEks,
            cluster: "prod".into(),
            ..Default::default()
        };
        assert_eq!(
            resolve_imported_context(&request, &before, &after).as_deref(),
            Some("arn:aws:eks:us-west-2:123:cluster/prod")
        );

        // Updating an existing context still resolves it even though it is not new.
        let request = CloudImportRequest {
            provider: CloudProvider::Gke,
            cluster: "prod".into(),
            project: "acme".into(),
            region: "us-central1".into(),
            ..Default::default()
        };
        let before_gke = vec![context(
            "gke_acme_us-central1_prod",
            ClusterProvider::GoogleGke,
        )];
        let after_gke = before_gke.clone();
        assert_eq!(
            resolve_imported_context(&request, &before_gke, &after_gke).as_deref(),
            Some("gke_acme_us-central1_prod")
        );
    }

    #[test]
    fn validates_required_import_fields() {
        let empty = CloudImportRequest::default();
        assert!(validate_import(&empty).is_err());
        let no_rg = CloudImportRequest {
            provider: CloudProvider::Aks,
            cluster: "prod".into(),
            ..Default::default()
        };
        assert!(validate_import(&no_rg).is_err());
    }
}

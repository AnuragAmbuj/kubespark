//! Local CI/CD configuration, pipeline validation, registries, runners, and retention rules.
//! Secrets are referenced by OS Keychain / Kubernetes Secret keys and never stored in plaintext.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RolloutStrategy {
    Canary,
    RollingUpdate,
    BlueGreen,
}

impl RolloutStrategy {
    pub fn label(self) -> &'static str {
        match self {
            RolloutStrategy::Canary => "Canary (25% → 100%)",
            RolloutStrategy::RollingUpdate => "RollingUpdate",
            RolloutStrategy::BlueGreen => "Blue / Green",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitRepoConfig {
    pub id: String,
    pub url: String,
    pub provider: String,
    pub auth_method: String,
    pub branch: String,
    pub trigger_mode: String,
    pub pipeline_file: String,
    pub connected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegistryConfig {
    pub id: String,
    pub host: String,
    pub provider: String,
    pub auth_method: String,
    pub signing_mode: String,
    pub default_namespace: String,
    pub verified: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildRunner {
    pub name: String,
    pub executor: String,
    pub arch: String,
    pub cache_spec: String,
    pub max_jobs: u32,
    pub online: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CicdSecretRef {
    pub key: String,
    pub is_secret: bool,
    pub scope: String,
    pub store: String,
    pub rotated_age: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CicdRelease {
    pub service: String,
    pub commit: String,
    pub version: String,
    pub env: String,
    pub current_replicas: u32,
    pub desired_replicas: u32,
    pub status: String,
    pub strategy: RolloutStrategy,
    pub canary_pct: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageRetentionPolicy {
    pub keep_tagged: u32,
    pub prune_untagged_days: u32,
    pub dry_run_before_delete: bool,
}

impl Default for ImageRetentionPolicy {
    fn default() -> Self {
        Self {
            keep_tagged: 20,
            prune_untagged_days: 7,
            dry_run_before_delete: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalTriggerPolicy {
    pub repo_path: String,
    pub push_to_main: bool,
    pub semver_tags: bool,
    pub poll_interval_secs: u64,
}

impl Default for LocalTriggerPolicy {
    fn default() -> Self {
        Self {
            repo_path: String::new(),
            push_to_main: true,
            semver_tags: true,
            poll_interval_secs: 60,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CicdStore {
    pub releases: Vec<CicdRelease>,
    pub repos: Vec<GitRepoConfig>,
    pub registries: Vec<RegistryConfig>,
    pub runners: Vec<BuildRunner>,
    pub secrets: Vec<CicdSecretRef>,
    pub retention: ImageRetentionPolicy,
    pub local_triggers: LocalTriggerPolicy,
}

/// Validates a `kubespark.yaml` pipeline manifest and returns human-readable errors.
pub fn validate_pipeline_yaml(yaml: &str) -> Result<Vec<String>, String> {
    let value: serde_yaml::Value =
        serde_yaml::from_str(yaml).map_err(|err| format!("Invalid YAML: {err}"))?;
    let mut warnings = Vec::new();
    let Some(map) = value.as_mapping() else {
        return Err("Pipeline root must be a YAML mapping".to_string());
    };
    for required in ["version", "repo", "stages"] {
        if !map.contains_key(serde_yaml::Value::String(required.to_string())) {
            return Err(format!("Missing required key: `{required}`"));
        }
    }
    if !map.contains_key(serde_yaml::Value::String("registry".to_string())) {
        warnings.push("No `registry` set; local-only build mode assumed.".to_string());
    }
    if !map.contains_key(serde_yaml::Value::String("autoscale".to_string())) {
        warnings.push("No `autoscale` block; HPA remains unchanged.".to_string());
    }
    Ok(warnings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_minimal_pipeline_yaml() {
        let yaml = r#"
version: 1
repo: github.com/acme/checkout-service
registry: ghcr.io/acme
stages:
  - build: { dockerfile: Dockerfile }
  - deploy: { cluster: prod-us-west-2 }
"#;
        let warnings = validate_pipeline_yaml(yaml).unwrap();
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn rejects_missing_stages() {
        let err = validate_pipeline_yaml("version: 1\nrepo: github.com/acme/app\n").unwrap_err();
        assert!(err.contains("stages"));
    }
}

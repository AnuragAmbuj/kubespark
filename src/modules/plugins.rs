//! Local Plugins & Extensions: declarative YAML/TOML manifest metadata,
//! stdio JSON-RPC CLI plugin permissions audit, and strict Secret/WebView bans.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PluginRuntime {
    Declarative,
    CliJsonRpc,
}

impl PluginRuntime {
    pub fn label(self) -> &'static str {
        match self {
            PluginRuntime::Declarative => "Declarative",
            PluginRuntime::CliJsonRpc => "CLI JSON-RPC",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalPlugin {
    pub name: String,
    pub version: String,
    pub runtime: PluginRuntime,
    pub ui_slots: Vec<String>,
    pub permissions: Vec<String>,
    pub sha256_prefix: String,
    pub enabled: bool,
    pub status: String,
}

impl LocalPlugin {
    /// Rejects any plugin requesting raw Kubernetes Secret access or embedded WebViews.
    pub fn audit_permissions(&self) -> Result<(), String> {
        for perm in &self.permissions {
            let lower = perm.to_ascii_lowercase();
            if lower.contains("secret") {
                return Err(format!(
                    "Plugin `{}` denied: Secrets access is forbidden ({perm})",
                    self.name
                ));
            }
            if lower.contains("webview") {
                return Err(format!(
                    "Plugin `{}` denied: WebViews are forbidden ({perm})",
                    self.name
                ));
            }
        }
        Ok(())
    }
}

/// All native structured extension slots supported by KubeSpark (no WebViews).
pub const NATIVE_EXTENSION_SLOTS: &[&str] = &[
    "Sidebar Group",
    "Table Columns",
    "Inspector Tab",
    "Row Actions",
    "Command Palette",
    "Dashboard Card",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_secrets_and_webview_permissions() {
        let ok = LocalPlugin {
            name: "acme-crd-explorer".to_string(),
            version: "1.2.0".to_string(),
            runtime: PluginRuntime::Declarative,
            ui_slots: vec!["Sidebar Group".to_string()],
            permissions: vec!["k8s:read:custom".to_string()],
            sha256_prefix: "9f4a..c21e".to_string(),
            enabled: true,
            status: "Enabled".to_string(),
        };
        assert!(ok.audit_permissions().is_ok());

        let bad = LocalPlugin {
            permissions: vec!["k8s:read:secrets".to_string()],
            ..ok
        };
        assert!(bad.audit_permissions().is_err());
    }
}

//! Jump Host / SSH Bastion configuration for remote kubeconfig mode.
//! Kubeconfig stays on the jump host; all API/watch/log/exec/PF traffic is tunneled over SSH.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SshAuthMode {
    KeyAgent,
    Certificate,
    Password,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SshBastionConfig {
    pub jump_host: String,
    pub port: u16,
    pub user: String,
    pub auth_mode: SshAuthMode,
    pub identity_path: String,
    pub remote_kubeconfig: String,
    pub strict_host_keys: bool,
    pub read_only: bool,
}

impl Default for SshBastionConfig {
    fn default() -> Self {
        Self {
            jump_host: String::new(),
            port: 22,
            user: String::new(),
            auth_mode: SshAuthMode::KeyAgent,
            identity_path: "~/.ssh/id_ed25519".to_string(),
            remote_kubeconfig: "~/.kube/config".to_string(),
            strict_host_keys: true,
            read_only: false,
        }
    }
}

impl SshBastionConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.jump_host.trim().is_empty() {
            return Err("Jump host is required".to_string());
        }
        if self.user.trim().is_empty() {
            return Err("SSH user is required".to_string());
        }
        if self.port == 0 {
            return Err("SSH port must be greater than 0".to_string());
        }
        if self.remote_kubeconfig.trim().is_empty() {
            return Err("Remote kubeconfig path is required".to_string());
        }
        Ok(())
    }

    pub fn display_target(&self) -> String {
        format!("{}@{}:{}", self.user, self.jump_host, self.port)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_bastion_fields() {
        let mut cfg = SshBastionConfig::default();
        assert!(cfg.validate().is_err());
        cfg.jump_host = "bastion.internal.acme.dev".to_string();
        cfg.user = "ops".to_string();
        assert!(cfg.validate().is_ok());
        assert_eq!(cfg.display_target(), "ops@bastion.internal.acme.dev:22");
    }
}

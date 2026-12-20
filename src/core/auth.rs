//! Kubeconfig credential inspection and auth error detection.
use base64::Engine;
use kube::config::Kubeconfig;
use serde_json::Value;
use std::path::{Path, PathBuf};

const EXPIRY_WARNING_WINDOW_MS: i64 = 5 * 60 * 1000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuthState {
    Healthy,
    ExpiringSoon { expires_at_ms: i64 },
    Expired { since_ms: i64 },
    Static,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthReport {
    pub context: String,
    pub user: Option<String>,
    pub method: String,
    pub state: AuthState,
}

impl AuthReport {
    pub fn is_expired(&self) -> bool {
        matches!(self.state, AuthState::Expired { .. })
    }

    pub fn is_expiring(&self) -> bool {
        matches!(self.state, AuthState::ExpiringSoon { .. })
    }

    pub fn needs_attention(&self) -> bool {
        self.is_expired() || self.is_expiring()
    }

    pub fn summary(&self, now_ms: i64) -> String {
        let who = match &self.user {
            Some(user) => format!("{} as {}", self.context, user),
            None => self.context.clone(),
        };
        let state = match &self.state {
            AuthState::Healthy => format!("{} credentials valid", self.method),
            AuthState::ExpiringSoon { expires_at_ms } => {
                let minutes = ((expires_at_ms - now_ms).max(0) / 60_000).max(1);
                format!("{} token expires in {minutes}m", self.method)
            }
            AuthState::Expired { since_ms } => {
                let minutes = ((now_ms - since_ms).max(0) / 60_000).max(1);
                format!("{} token expired {minutes}m ago", self.method)
            }
            AuthState::Static => format!("{} static credentials", self.method),
            AuthState::Unknown => {
                format!("{} credentials (expiry managed externally)", self.method)
            }
        };
        format!("{who} · {state}")
    }
}

/// Decode the `exp` claim (epoch seconds) from a JWT without verifying the
/// signature. Returns epoch milliseconds.
pub fn decode_jwt_exp_ms(token: &str) -> Option<i64> {
    let payload = token.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload.trim_end_matches('='))
        .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(payload))
        .ok()?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    let exp = value.get("exp")?;
    if let Some(seconds) = exp.as_i64() {
        return Some(seconds * 1000);
    }
    exp.as_f64().map(|seconds| (seconds * 1000.0) as i64)
}

pub fn parse_timestamp_ms(text: &str) -> Option<i64> {
    let trimmed = text.trim();
    if let Ok(seconds) = trimmed.parse::<i64>() {
        return Some(if seconds > 10_000_000_000 {
            seconds
        } else {
            seconds * 1000
        });
    }
    chrono::DateTime::parse_from_rfc3339(trimmed)
        .ok()
        .map(|time| time.timestamp_millis())
}

fn state_from_expiry(expiry_ms: Option<i64>, now_ms: i64) -> AuthState {
    match expiry_ms {
        Some(expiry_ms) if expiry_ms <= now_ms => AuthState::Expired {
            since_ms: expiry_ms,
        },
        Some(expiry_ms) if expiry_ms - now_ms <= EXPIRY_WARNING_WINDOW_MS => {
            AuthState::ExpiringSoon {
                expires_at_ms: expiry_ms,
            }
        }
        Some(_) => AuthState::Healthy,
        None => AuthState::Unknown,
    }
}

/// Inspect the credentials of a context in a kubeconfig JSON value.
pub fn inspect_kubeconfig_value(
    value: &Value,
    context_override: Option<&str>,
    now_ms: i64,
) -> AuthReport {
    let context_name = context_override
        .map(str::to_string)
        .or_else(|| {
            value
                .get("current-context")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .unwrap_or_default();

    let user_name = value
        .get("contexts")
        .and_then(Value::as_array)
        .and_then(|contexts| {
            contexts.iter().find(|context| {
                context.get("name").and_then(Value::as_str) == Some(context_name.as_str())
            })
        })
        .and_then(|context| context.get("context"))
        .and_then(|context| context.get("user"))
        .and_then(Value::as_str)
        .map(str::to_string);

    let Some(user_name) = user_name else {
        return AuthReport {
            context: context_name,
            user: None,
            method: "Kubeconfig".into(),
            state: AuthState::Unknown,
        };
    };

    let user = value
        .get("users")
        .and_then(Value::as_array)
        .and_then(|users| {
            users
                .iter()
                .find(|user| user.get("name").and_then(Value::as_str) == Some(user_name.as_str()))
        })
        .and_then(|user| user.get("user"))
        .cloned()
        .unwrap_or(Value::Null);

    if let Some(expiry_text) = user.get("expiry").and_then(Value::as_str) {
        if let Some(expiry_ms) = parse_timestamp_ms(expiry_text) {
            return AuthReport {
                context: context_name,
                user: Some(user_name),
                method: "Kubeconfig".into(),
                state: state_from_expiry(Some(expiry_ms), now_ms),
            };
        }
    }

    if let Some(token) = user.get("token").and_then(Value::as_str) {
        if let Some(expiry_ms) = decode_jwt_exp_ms(token) {
            return AuthReport {
                context: context_name,
                user: Some(user_name),
                method: "Bearer token".into(),
                state: state_from_expiry(Some(expiry_ms), now_ms),
            };
        }
        return AuthReport {
            context: context_name,
            user: Some(user_name),
            method: "Bearer token".into(),
            state: AuthState::Static,
        };
    }

    if let Some(auth_provider) = user.get("auth-provider") {
        let provider_name = auth_provider
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("auth-provider");
        let config = auth_provider.get("config");
        let mut expiry_ms = None;
        if let Some(config) = config {
            for key in [
                "expiry",
                "expires-on",
                "expires-at",
                "expiration",
                "expiry-time",
            ] {
                if let Some(text) = config.get(key).and_then(Value::as_str) {
                    if let Some(ms) = parse_timestamp_ms(text) {
                        expiry_ms = Some(ms);
                        break;
                    }
                }
            }
            if expiry_ms.is_none() {
                for key in ["id-token", "access-token", "token"] {
                    if let Some(token) = config.get(key).and_then(Value::as_str) {
                        if let Some(ms) = decode_jwt_exp_ms(token) {
                            expiry_ms = Some(ms);
                            break;
                        }
                    }
                }
            }
        }
        return AuthReport {
            context: context_name,
            user: Some(user_name),
            method: provider_name.to_string(),
            state: state_from_expiry(expiry_ms, now_ms),
        };
    }

    if user.get("exec").is_some() {
        return AuthReport {
            context: context_name,
            user: Some(user_name),
            method: "Exec plugin".into(),
            state: AuthState::Unknown,
        };
    }

    let method = if user.get("client-certificate-data").is_some()
        || user.get("client-certificate").is_some()
    {
        "Client certificate"
    } else if user.get("username").is_some() {
        "Basic auth"
    } else {
        "Unknown"
    };
    AuthReport {
        context: context_name,
        user: Some(user_name),
        method: method.into(),
        state: AuthState::Static,
    }
}

pub fn inspect_kubeconfig(
    kubeconfig: &Kubeconfig,
    context_override: Option<&str>,
    now_ms: i64,
) -> AuthReport {
    match serde_json::to_value(kubeconfig) {
        Ok(value) => inspect_kubeconfig_value(&value, context_override, now_ms),
        Err(_) => AuthReport {
            context: context_override.unwrap_or_default().to_string(),
            user: None,
            method: "Kubeconfig".into(),
            state: AuthState::Unknown,
        },
    }
}

/// True when the error text looks like an authentication/credential problem
/// that re-authenticating would fix.
pub fn is_auth_error(message: &str) -> bool {
    let lower = message.to_lowercase();
    lower.contains("401")
        || lower.contains("unauthorized")
        || lower.contains("token has expired")
        || lower.contains("expired token")
        || lower.contains("invalid bearer token")
        || lower.contains("invalid credentials")
        || (lower.contains("expired") && lower.contains("credential"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileStamp {
    pub modified_ms: Option<u128>,
    pub len: u64,
}

pub fn file_stamp(path: &Path) -> Option<FileStamp> {
    let metadata = std::fs::metadata(path).ok()?;
    let modified_ms = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis());
    Some(FileStamp {
        modified_ms,
        len: metadata.len(),
    })
}

/// Resolve the active kubeconfig path from an explicit preference, KUBECONFIG,
/// or ~/.kube/config.
pub fn active_kubeconfig_path(explicit: &str) -> Option<PathBuf> {
    let explicit = explicit.trim();
    if !explicit.is_empty() {
        return Some(crate::kubernetes::client::resolve_kubeconfig_path(explicit));
    }
    if let Ok(env_path) = std::env::var("KUBECONFIG") {
        if let Some(first) = env_path.split(':').find(|part| !part.trim().is_empty()) {
            return Some(PathBuf::from(first.trim()));
        }
    }
    dirs::home_dir().map(|home| home.join(".kube").join("config"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use serde_json::json;

    fn jwt_with_exp(exp: i64) -> String {
        let header = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(r#"{"alg":"none"}"#);
        let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(format!(r#"{{"sub":"user","exp":{exp}}}"#));
        format!("{header}.{payload}.sig")
    }

    #[test]
    fn detects_expired_and_expiring_jwt_tokens() {
        let now = 1_700_000_000_000i64;
        let now_s = now / 1000;
        let value = json!({
            "current-context": "prod",
            "contexts": [{"name": "prod", "context": {"cluster": "c", "user": "u"}}],
            "users": [{"name": "u", "user": {"token": jwt_with_exp(now_s - 600)}}]
        });
        let report = inspect_kubeconfig_value(&value, None, now);
        assert!(report.is_expired());
        assert!(report.summary(now).contains("expired"));

        let value = json!({
            "current-context": "prod",
            "contexts": [{"name": "prod", "context": {"cluster": "c", "user": "u"}}],
            "users": [{"name": "u", "user": {"token": jwt_with_exp(now_s + 120)}}]
        });
        assert!(inspect_kubeconfig_value(&value, None, now).is_expiring());

        let value = json!({
            "current-context": "prod",
            "contexts": [{"name": "prod", "context": {"cluster": "c", "user": "u"}}],
            "users": [{"name": "u", "user": {"token": jwt_with_exp(now_s + 3600)}}]
        });
        assert_eq!(
            inspect_kubeconfig_value(&value, None, now).state,
            AuthState::Healthy
        );
    }

    #[test]
    fn detects_gke_auth_provider_expiry_and_exec_plugins() {
        let now = 1_700_000_000_000i64;
        let value = json!({
            "current-context": "gke",
            "contexts": [{"name": "gke", "context": {"user": "g"}}],
            "users": [{"name": "g", "user": {"auth-provider": {
                "name": "gcp",
                "config": {"expiry": "2023-11-14T22:13:20Z"}
            }}}]
        });
        assert!(inspect_kubeconfig_value(&value, None, now).is_expired());

        let value = json!({
            "current-context": "eks",
            "contexts": [{"name": "eks", "context": {"user": "e"}}],
            "users": [{"name": "e", "user": {"exec": {"command": "aws"}}}]
        });
        let report = inspect_kubeconfig_value(&value, None, now);
        assert_eq!(report.state, AuthState::Unknown);
        assert_eq!(report.method, "Exec plugin");
    }

    #[test]
    fn recognizes_auth_errors() {
        assert!(is_auth_error("HTTP 401 Unauthorized: token has expired"));
        assert!(is_auth_error("invalid bearer token"));
        assert!(!is_auth_error("404 not found"));
    }
}

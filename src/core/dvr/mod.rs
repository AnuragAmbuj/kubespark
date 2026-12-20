pub mod reader;
pub mod redact;
pub mod schema;
pub mod writer;

pub use reader::{DvrReader, StoredResource, UsageStats};
pub use redact::{redact_resource_item, redact_resource_value};
pub use writer::{DvrHandle, DvrStatus};

use serde::{Deserialize, Serialize};

/// Critical incident reasons highlighted as red tall ticks on the DVR timeline.
pub const CRITICAL_REASONS: &[&str] = &[
    "OOMKilled",
    "Evicted",
    "CrashLoopBackOff",
    "FailedScheduling",
    "NodeNotReady",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DvrEvent {
    pub ts_ms: i64,
    pub severity: i64,
    pub kind: String,
    pub namespace: String,
    pub name: String,
    pub uid: String,
    pub reason: String,
    pub message: String,
}

impl DvrEvent {
    pub fn from_resource(
        item: &crate::kubernetes::ResourceItem,
        fallback_ts_ms: i64,
    ) -> Option<Self> {
        if item.kind != crate::kubernetes::ResourceKind::Event {
            return None;
        }
        let value = &item.metadata;
        let event_ts = crate::kubernetes::event_timestamp_ms(value);
        let ts_ms = if event_ts > 0 {
            event_ts
        } else {
            fallback_ts_ms
        };
        let reason = value
            .get("reason")
            .and_then(|v| v.as_str())
            .unwrap_or("Event")
            .to_string();
        let message = value
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let event_type = value
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or("Normal");
        let severity = severity_for_event(event_type, &reason);
        let involved = value.get("involvedObject");
        let uid = involved
            .and_then(|v| v.get("uid"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let kind = involved
            .and_then(|v| v.get("kind"))
            .and_then(|v| v.as_str())
            .unwrap_or("Event")
            .to_string();
        let namespace = involved
            .and_then(|v| v.get("namespace"))
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .or_else(|| item.namespace.clone())
            .unwrap_or_default();
        let name = involved
            .and_then(|v| v.get("name"))
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .unwrap_or_else(|| item.name.clone());
        Some(Self {
            ts_ms,
            severity,
            kind,
            namespace,
            name,
            uid,
            reason,
            message,
        })
    }
}

pub fn severity_for_event(event_type: &str, reason: &str) -> i64 {
    let lower = reason.to_lowercase();
    if CRITICAL_REASONS
        .iter()
        .any(|critical| lower == critical.to_lowercase())
        || lower.contains("oom")
        || lower.contains("evict")
        || lower.contains("crashloop")
        || lower.contains("failedscheduling")
        || lower.contains("nodenotready")
    {
        2
    } else if event_type.eq_ignore_ascii_case("Warning") {
        1
    } else {
        0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MetricSample {
    pub ts_ms: i64,
    pub uid: String,
    pub cpu_m: Option<i64>,
    pub mem_bytes: Option<i64>,
    pub gpu_util_pct: Option<f64>,
    pub vram_bytes: Option<i64>,
    pub cost_cents_hr: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LogErrorBucket {
    pub bucket_ts_ms: i64,
    pub uid: String,
    pub error_count: i64,
    pub samples: Vec<String>,
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub fn context_db_path(context_name: &str) -> std::path::PathBuf {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(context_name.as_bytes());
    let hash = hex::encode(digest);
    let key = &hash[..16];
    let base = dirs::data_dir()
        .or_else(dirs::config_dir)
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("kubespark")
        .join("dvr");
    base.join(format!("{key}.sqlite"))
}

pub fn context_key(context_name: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(context_name.as_bytes());
    hex::encode(&digest[..8])
}

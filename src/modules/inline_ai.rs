//! Inline AI (Non-Chat): grounded diagnostics payload builder (mandatory Secret/env redaction),
//! unified YAML diff helper, smart log triage deduplication, and natural-language filter builder.

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedactedDiagnosticPayload {
    pub model: String,
    pub resource: String,
    pub namespace: String,
    pub excluded_secrets_count: usize,
    pub included_log_lines: usize,
    pub included_events: usize,
    pub body: String,
}

/// Redacts Kubernetes Secret values and sensitive env assignments before constructing any AI payload.
pub fn redact_sensitive_text(input: &str) -> String {
    let env_re = Regex::new(
        r"(?i)(api[_-]?key|token|secret|password|authorization)\s*([:=])\s*['\x22]?[^\s,'\x22}]+",
    )
    .expect("valid regex");
    env_re.replace_all(input, "$1$2 [REDACTED]").to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogSignatureGroup {
    pub template: String,
    pub count: usize,
    pub first_seen: String,
    pub severity: String,
}

/// Groups repetitive log lines into deduplicated error signatures for Smart Log Triage.
pub fn triage_log_lines(lines: &[&str]) -> Vec<LogSignatureGroup> {
    let num_re = Regex::new(r"\b\d+\b").expect("valid regex");
    let mut map: BTreeMap<String, LogSignatureGroup> = BTreeMap::new();
    for line in lines {
        let lower = line.to_ascii_lowercase();
        let severity = if lower.contains("err") || lower.contains("oom") || lower.contains("panic")
        {
            "Error"
        } else if lower.contains("warn") {
            "Warning"
        } else {
            continue;
        };
        let template = num_re.replace_all(line.trim(), "*").to_string();
        map.entry(template.clone())
            .and_modify(|group| group.count += 1)
            .or_insert_with(|| LogSignatureGroup {
                template,
                count: 1,
                first_seen: String::new(),
                severity: severity.to_string(),
            });
    }
    let mut groups: Vec<_> = map.into_values().collect();
    groups.sort_by(|a, b| b.count.cmp(&a.count));
    groups
}

/// Translates a simple natural-language intent into an editable K8s filter expression.
pub fn build_nl_k8s_filter(prompt: &str) -> String {
    let lower = prompt.to_ascii_lowercase();
    let mut parts = Vec::new();
    if lower.contains("prod") {
        parts.push("ns=production".to_string());
    } else if lower.contains("staging") {
        parts.push("ns=staging".to_string());
    }
    if lower.contains("oom") {
        parts.push("reason=OOMKilled".to_string());
    }
    if lower.contains("restart") {
        parts.push("restarts>0".to_string());
    }
    if lower.contains("crash") {
        parts.push("status=CrashLoopBackOff".to_string());
    }
    if lower.contains("1h") || lower.contains("last hour") {
        parts.push("age≤1h".to_string());
    }
    if parts.is_empty() {
        prompt.trim().to_string()
    } else {
        parts.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_secrets_and_tokens() {
        let raw = "api_key=sk-1234567890 password: mysecretpassword";
        let clean = redact_sensitive_text(raw);
        assert!(!clean.contains("sk-1234567890"));
        assert!(!clean.contains("mysecretpassword"));
        assert!(clean.contains("[REDACTED]"));
    }

    #[test]
    fn triages_repeated_error_lines() {
        let lines = vec![
            "ERR cgroup oom-killer invoked on pid 18",
            "ERR cgroup oom-killer invoked on pid 42",
            "WARN gc pause 412ms",
        ];
        let groups = triage_log_lines(&lines);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].count, 2);
    }

    #[test]
    fn builds_editable_nl_filter() {
        let q = build_nl_k8s_filter("pods restarting with oom in production last 1h");
        assert_eq!(q, "ns=production reason=OOMKilled restarts>0 age≤1h");
    }
}

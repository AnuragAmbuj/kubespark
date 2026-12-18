use anyhow::{anyhow, bail, Result};
use serde_json::Value;
use std::collections::BTreeMap;

/// Normalized OpenTelemetry-style event shown in the telemetry UI.
#[derive(Debug, Clone, PartialEq)]
pub struct TelemetryEvent {
    /// Unix epoch milliseconds.
    pub timestamp_ms: i64,
    pub namespace: String,
    pub service: String,
    pub pod: String,
    pub severity: String,
    pub name: String,
    pub body: String,
    pub trace_id: Option<String>,
    pub span_id: Option<String>,
    pub attributes: Vec<(String, String)>,
    pub source: String,
}

/// Parse a Loki `query_range` response into events, newest first.
pub fn parse_loki_response(text: &str, source: &str) -> Result<Vec<TelemetryEvent>> {
    let root: Value =
        serde_json::from_str(text).map_err(|e| anyhow!("Invalid Loki response: {e}"))?;
    if root.get("status").and_then(|s| s.as_str()) != Some("success") {
        let message = root
            .get("error")
            .and_then(|e| e.as_str())
            .unwrap_or("query failed");
        bail!("Loki query failed: {message}");
    }
    let results = root
        .pointer("/data/result")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let mut events = Vec::new();
    for stream in results {
        let labels = stream
            .get("stream")
            .and_then(|s| s.as_object())
            .map(|map| {
                map.iter()
                    .filter_map(|(key, value)| {
                        value.as_str().map(|value| (key.clone(), value.to_string()))
                    })
                    .collect::<BTreeMap<_, _>>()
            })
            .unwrap_or_default();
        let Some(values) = stream.get("values").and_then(|v| v.as_array()) else {
            continue;
        };
        for pair in values {
            let Some(entry) = pair.as_array() else {
                continue;
            };
            if entry.len() < 2 {
                continue;
            }
            let timestamp_ns = entry[0]
                .as_str()
                .and_then(|value| value.parse::<i64>().ok())
                .or_else(|| entry[0].as_i64())
                .unwrap_or(0);
            let timestamp_ms = timestamp_ns / 1_000_000;
            let line = entry[1].as_str().unwrap_or_default();
            events.push(event_from_line(line, &labels, timestamp_ms, source));
        }
    }
    events.sort_by_key(|event| std::cmp::Reverse(event.timestamp_ms));
    events.truncate(200);
    Ok(events)
}

fn event_from_line(
    line: &str,
    labels: &BTreeMap<String, String>,
    timestamp_ms: i64,
    source: &str,
) -> TelemetryEvent {
    let parsed = serde_json::from_str::<Value>(line).ok();
    let explicit_severity = parsed
        .as_ref()
        .and_then(|value| {
            find_string(
                value,
                &[
                    "severity_text",
                    "severityText",
                    "severity",
                    "level",
                    "levelname",
                ],
            )
        })
        .or_else(|| labels.get("severity").cloned())
        .or_else(|| labels.get("level").cloned());
    let severity = normalize_severity(explicit_severity.as_deref(), line);

    let service = labels
        .get("service_name")
        .cloned()
        .or_else(|| labels.get("service").cloned())
        .or_else(|| labels.get("app").cloned())
        .or_else(|| labels.get("container").cloned())
        .or_else(|| {
            parsed
                .as_ref()
                .and_then(|value| find_string(value, &["service_name", "service", "service.name"]))
        })
        .unwrap_or_else(|| "unknown".to_string());
    let namespace = labels
        .get("namespace")
        .cloned()
        .or_else(|| labels.get("kubernetes_namespace_name").cloned())
        .or_else(|| {
            parsed
                .as_ref()
                .and_then(|value| find_string(value, &["namespace", "k8s.namespace.name"]))
        })
        .unwrap_or_default();
    let pod = labels
        .get("pod")
        .cloned()
        .or_else(|| labels.get("pod_name").cloned())
        .or_else(|| {
            parsed
                .as_ref()
                .and_then(|value| find_string(value, &["pod", "pod_name", "k8s.pod.name"]))
        })
        .unwrap_or_default();
    let name = parsed
        .as_ref()
        .and_then(|value| find_string(value, &["event_name", "event.name", "name", "scope"]))
        .or_else(|| labels.get("event_name").cloned())
        .unwrap_or_default();
    let body = parsed
        .as_ref()
        .and_then(|value| find_string(value, &["body", "message", "msg", "text"]))
        .unwrap_or_else(|| line.to_string());
    let trace_id = parsed
        .as_ref()
        .and_then(|value| find_string(value, &["trace_id", "traceId", "trace.id"]))
        .or_else(|| labels.get("trace_id").cloned())
        .map(|value| normalize_trace_id(&value));
    let span_id = parsed
        .as_ref()
        .and_then(|value| find_string(value, &["span_id", "spanId", "span.id"]))
        .or_else(|| labels.get("span_id").cloned());

    let mut attributes = Vec::new();
    for (key, value) in labels {
        if matches!(
            key.as_str(),
            "service_name" | "service" | "app" | "namespace" | "pod" | "pod_name" | "container"
        ) {
            continue;
        }
        attributes.push((key.clone(), value.clone()));
        if attributes.len() >= 8 {
            break;
        }
    }
    if let Some(Value::Object(map)) = parsed.as_ref() {
        for (key, value) in map {
            if attributes.len() >= 12 {
                break;
            }
            if matches!(
                key.as_str(),
                "body"
                    | "message"
                    | "msg"
                    | "severity"
                    | "severity_text"
                    | "severityText"
                    | "level"
                    | "trace_id"
                    | "traceId"
                    | "span_id"
                    | "spanId"
                    | "event_name"
                    | "event.name"
                    | "service"
                    | "service_name"
                    | "namespace"
                    | "pod"
            ) {
                continue;
            }
            if let Some(text) = scalar_to_string(value) {
                attributes.push((key.clone(), text));
            }
        }
    }

    TelemetryEvent {
        timestamp_ms,
        namespace,
        service,
        pod,
        severity,
        name,
        body: truncate_chars(&body, 420),
        trace_id: trace_id.filter(|value| !value.is_empty()),
        span_id: span_id.filter(|value| !value.is_empty()),
        attributes,
        source: source.to_string(),
    }
}

fn find_string(value: &Value, keys: &[&str]) -> Option<String> {
    if let Some(object) = value.as_object() {
        for key in keys {
            let mut current: Option<&Value> = Some(value);
            let mut found = true;
            for part in key.split('.') {
                current = current.and_then(|v| v.get(part));
                if current.is_none() {
                    found = false;
                    break;
                }
            }
            if found {
                if let Some(text) = current.and_then(scalar_to_string) {
                    return Some(text);
                }
            }
        }
        for nested in ["attributes", "resource", "resource_attributes", "labels"] {
            if let Some(child) = object.get(nested) {
                if let Some(found) = find_string(child, keys) {
                    return Some(found);
                }
            }
        }
    }
    None
}

fn scalar_to_string(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

fn normalize_severity(explicit: Option<&str>, line: &str) -> String {
    if let Some(raw) = explicit.map(str::trim).filter(|raw| !raw.is_empty()) {
        let upper = raw.to_uppercase();
        if upper.contains("ERROR") || upper.contains("FATAL") || upper.contains("CRIT") {
            return "ERROR".to_string();
        }
        if upper.contains("WARN") {
            return "WARN".to_string();
        }
        if upper.contains("DEBUG") || upper.contains("TRACE") {
            return "DEBUG".to_string();
        }
        if upper.contains("INFO") {
            return "INFO".to_string();
        }
        return upper;
    }
    let upper = line.to_uppercase();
    if upper.contains("ERROR") || upper.contains("FATAL") || upper.contains("PANIC") {
        "ERROR".to_string()
    } else if upper.contains("WARN") {
        "WARN".to_string()
    } else {
        "INFO".to_string()
    }
}

fn normalize_trace_id(value: &str) -> String {
    value.rsplit('/').next().unwrap_or(value).trim().to_string()
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_string();
    }
    let mut out: String = value.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_loki_streams_into_sorted_otel_events() {
        let response = r#"{
            "status": "success",
            "data": {
                "resultType": "streams",
                "result": [
                    {
                        "stream": {"namespace": "shop", "service_name": "checkout", "pod": "checkout-1"},
                        "values": [
                            ["1700000000000000000", "{\"severity\":\"error\",\"name\":\"request.failed\",\"body\":\"payment declined\",\"trace_id\":\"projects/p/traces/abc123\"}"],
                            ["1700000001000000000", "{\"severity\":\"info\",\"message\":\"order placed\",\"trace_id\":\"def456\"}"]
                        ]
                    }
                ]
            }
        }"#;
        let events = parse_loki_response(response, "Loki").expect("valid response");
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].timestamp_ms, 1_700_000_001_000);
        assert_eq!(events[0].service, "checkout");
        assert_eq!(events[0].namespace, "shop");
        assert_eq!(events[0].severity, "INFO");
        assert_eq!(events[0].body, "order placed");
        assert_eq!(events[1].severity, "ERROR");
        assert_eq!(events[1].name, "request.failed");
        assert_eq!(events[1].trace_id.as_deref(), Some("abc123"));
    }

    #[test]
    fn falls_back_to_plain_log_lines() {
        let event = event_from_line("WARN cache miss ratio high", &BTreeMap::new(), 42, "Loki");
        assert_eq!(event.severity, "WARN");
        assert_eq!(event.service, "unknown");
        assert_eq!(event.body, "WARN cache miss ratio high");
    }
}

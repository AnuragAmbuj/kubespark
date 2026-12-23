use anyhow::{anyhow, bail, Result};
use std::collections::BTreeMap;

/// One sample parsed from a Prometheus text exposition endpoint.
#[derive(Debug, Clone, PartialEq)]
pub struct MetricSample {
    pub name: String,
    pub labels: Vec<(String, String)>,
    pub value: f64,
}

/// One vector entry returned by the Prometheus HTTP query API.
#[derive(Debug, Clone, PartialEq)]
pub struct LabeledValue {
    pub labels: BTreeMap<String, String>,
    pub value: f64,
}

/// Application service health derived from Prometheus vector queries.
#[derive(Debug, Clone, PartialEq)]
pub struct ServiceHealth {
    pub service: String,
    pub namespace: String,
    pub request_rate: f64,
    pub error_rate_percent: f64,
    pub p95_latency_ms: Option<f64>,
}

/// Database client health derived from Prometheus vector queries.
#[derive(Debug, Clone, PartialEq)]
pub struct DatabaseHealth {
    pub service: String,
    pub namespace: String,
    pub operation_rate: f64,
    pub p95_latency_ms: Option<f64>,
}

/// Parse the Prometheus text exposition format. Comments and malformed lines are
/// skipped so partial or noisy endpoints still produce useful results.
pub fn parse_prometheus_text(input: &str) -> Vec<MetricSample> {
    let mut samples = Vec::new();
    for raw_line in input.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((name, rest)) = split_metric_name(line) else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        let (labels, rest) = if let Some(after_brace) = rest.strip_prefix('{') {
            match parse_labels(after_brace) {
                Some((labels, remaining)) => (labels, remaining),
                None => continue,
            }
        } else {
            (Vec::new(), rest)
        };
        let value_text = rest.split_whitespace().next().unwrap_or("");
        let Ok(value) = value_text.parse::<f64>() else {
            continue;
        };
        if !value.is_finite() {
            continue;
        }
        samples.push(MetricSample {
            name: name.to_string(),
            labels,
            value,
        });
    }
    samples
}

fn split_metric_name(line: &str) -> Option<(&str, &str)> {
    let mut end = 0;
    for (index, ch) in line.char_indices() {
        if ch == '{' || ch.is_whitespace() {
            end = index;
            break;
        }
        end = index + ch.len_utf8();
    }
    if end == 0 {
        return None;
    }
    Some((&line[..end], &line[end..]))
}

fn parse_labels(input: &str) -> Option<(Vec<(String, String)>, &str)> {
    let mut labels = Vec::new();
    let mut rest = input;
    loop {
        rest = rest.trim_start();
        if let Some(after) = rest.strip_prefix('}') {
            return Some((labels, after));
        }
        let eq = rest.find('=')?;
        let key = rest[..eq].trim();
        if key.is_empty() {
            return None;
        }
        rest = rest[eq + 1..].trim_start();
        if !rest.starts_with('"') {
            return None;
        }
        rest = &rest[1..];
        let mut value = String::new();
        let mut chars = rest.char_indices();
        let mut end = None;
        while let Some((index, ch)) = chars.next() {
            match ch {
                '\\' => {
                    if let Some((_, escaped)) = chars.next() {
                        match escaped {
                            'n' => value.push('\n'),
                            't' => value.push('\t'),
                            other => value.push(other),
                        }
                    }
                }
                '"' => {
                    end = Some(index + 1);
                    break;
                }
                other => value.push(other),
            }
        }
        let end = end?;
        rest = &rest[end..];
        labels.push((key.to_string(), value));
        rest = rest.trim_start();
        if let Some(after) = rest.strip_prefix(',') {
            rest = after;
            continue;
        }
        if let Some(after) = rest.strip_prefix('}') {
            return Some((labels, after));
        }
        return None;
    }
}

/// Parse a Prometheus instant-query response (resultType `vector`).
pub fn parse_api_vector(text: &str) -> Result<Vec<LabeledValue>> {
    let root: serde_json::Value =
        serde_json::from_str(text).map_err(|e| anyhow!("Invalid Prometheus response: {e}"))?;
    if root.get("status").and_then(|s| s.as_str()) != Some("success") {
        let message = root
            .get("error")
            .and_then(|e| e.as_str())
            .unwrap_or("query failed");
        bail!("Prometheus query failed: {message}");
    }
    let result = root
        .pointer("/data/result")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let mut values = Vec::new();
    for item in result {
        let labels = item
            .get("metric")
            .and_then(|m| m.as_object())
            .map(|map| {
                map.iter()
                    .filter_map(|(key, value)| {
                        value.as_str().map(|value| (key.clone(), value.to_string()))
                    })
                    .collect::<BTreeMap<_, _>>()
            })
            .unwrap_or_default();
        let value = item
            .get("value")
            .and_then(|v| v.as_array())
            .and_then(|pair| pair.get(1))
            .and_then(|raw| {
                raw.as_str()
                    .and_then(|raw| raw.parse::<f64>().ok())
                    .or_else(|| raw.as_f64())
            });
        let Some(value) = value.filter(|value| value.is_finite()) else {
            continue;
        };
        values.push(LabeledValue { labels, value });
    }
    Ok(values)
}

/// Convert vector rows into a map keyed by (service, namespace).
pub fn vector_to_service_map(
    rows: Vec<LabeledValue>,
    service_label: &str,
) -> BTreeMap<(String, String), f64> {
    let mut map = BTreeMap::new();
    for row in rows {
        let Some(service) = row
            .labels
            .get(service_label)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let namespace = ["namespace", "k8s_namespace_name", "namespace_name"]
            .iter()
            .find_map(|key| {
                row.labels
                    .get(*key)
                    .map(|value| value.trim())
                    .filter(|value| !value.is_empty())
            })
            .unwrap_or_default()
            .to_string();
        map.insert((service.to_string(), namespace), row.value);
    }
    map
}

/// Merge request rate, error count and p95 latency maps into sorted service health.
pub fn build_service_health(
    rates: BTreeMap<(String, String), f64>,
    errors: BTreeMap<(String, String), f64>,
    latencies: BTreeMap<(String, String), f64>,
) -> Vec<ServiceHealth> {
    let mut health = Vec::new();
    for ((service, namespace), rate) in rates {
        let rate = rate.max(0.0);
        let error_count = errors
            .get(&(service.clone(), namespace.clone()))
            .copied()
            .unwrap_or(0.0)
            .max(0.0);
        let error_rate_percent = if rate > 0.0 {
            (error_count / rate * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        };
        let p95_latency_ms = latencies
            .get(&(service.clone(), namespace.clone()))
            .copied()
            .filter(|value| value.is_finite())
            .map(|seconds| (seconds * 1000.0).max(0.0));
        health.push(ServiceHealth {
            service,
            namespace,
            request_rate: rate,
            error_rate_percent,
            p95_latency_ms,
        });
    }
    health.sort_by(|a, b| {
        b.error_rate_percent
            .total_cmp(&a.error_rate_percent)
            .then_with(|| b.request_rate.total_cmp(&a.request_rate))
            .then_with(|| a.service.cmp(&b.service))
    });
    health
}

/// Merge database operation rates and p95 latencies into sorted database health.
pub fn build_database_health(
    rates: BTreeMap<(String, String), f64>,
    latencies: BTreeMap<(String, String), f64>,
) -> Vec<DatabaseHealth> {
    let mut health = Vec::new();
    for ((service, namespace), rate) in rates {
        let p95_latency_ms = latencies
            .get(&(service.clone(), namespace.clone()))
            .copied()
            .filter(|value| value.is_finite())
            .map(|seconds| (seconds * 1000.0).max(0.0));
        health.push(DatabaseHealth {
            service,
            namespace,
            operation_rate: rate.max(0.0),
            p95_latency_ms,
        });
    }
    health.sort_by(|a, b| {
        b.operation_rate
            .total_cmp(&a.operation_rate)
            .then_with(|| a.service.cmp(&b.service))
    });
    health
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_prometheus_text_with_labels_and_escapes() {
        let input = r#"
# HELP http_requests_total total requests
http_requests_total{method="GET",route="/a\"b"} 42
process_cpu_seconds_total 12.5
"#;
        let samples = parse_prometheus_text(input);
        assert_eq!(samples.len(), 2);
        assert_eq!(samples[0].name, "http_requests_total");
        assert_eq!(samples[0].value, 42.0);
        assert!(samples[0]
            .labels
            .contains(&("route".to_string(), "/a\"b".to_string())));
        assert_eq!(samples[1].name, "process_cpu_seconds_total");
    }

    #[test]
    fn parses_prometheus_vector_response() {
        let response = r#"{
            "status": "success",
            "data": {
                "resultType": "vector",
                "result": [
                    {"metric": {"service": "api", "namespace": "shop"}, "value": [1700000000, "2.5"]},
                    {"metric": {"service": "worker"}, "value": [1700000000, "0.5"]}
                ]
            }
        }"#;
        let rows = parse_api_vector(response).expect("valid response");
        assert_eq!(rows.len(), 2);
        let map = vector_to_service_map(rows, "service");
        assert_eq!(map.get(&("api".into(), "shop".into())), Some(&2.5));
        assert_eq!(map.get(&("worker".into(), String::new())), Some(&0.5));
    }

    #[test]
    fn builds_sorted_service_health() {
        let mut rates = BTreeMap::new();
        rates.insert(("checkout".to_string(), "shop".to_string()), 100.0);
        rates.insert(("catalog".to_string(), "shop".to_string()), 50.0);
        let mut errors = BTreeMap::new();
        errors.insert(("checkout".to_string(), "shop".to_string()), 10.0);
        errors.insert(("catalog".to_string(), "shop".to_string()), 0.5);
        let mut latencies = BTreeMap::new();
        latencies.insert(("checkout".to_string(), "shop".to_string()), 0.25);
        let health = build_service_health(rates, errors, latencies);
        assert_eq!(health.len(), 2);
        assert_eq!(health[0].service, "checkout");
        assert!((health[0].error_rate_percent - 10.0).abs() < 0.001);
        assert_eq!(health[0].p95_latency_ms, Some(250.0));
        assert_eq!(health[1].service, "catalog");
        assert_eq!(health[1].p95_latency_ms, None);
    }

    #[test]
    fn maps_beyla_otel_namespace_labels() {
        let response = r#"{
            "status": "success",
            "data": {
                "resultType": "vector",
                "result": [
                    {
                        "metric": {
                            "service_name": "chesster",
                            "k8s_namespace_name": "chesster"
                        },
                        "value": [1700000000, "1.5"]
                    }
                ]
            }
        }"#;
        let rows = parse_api_vector(response).expect("valid response");
        let map = vector_to_service_map(rows, "service_name");
        assert_eq!(map.get(&("chesster".into(), "chesster".into())), Some(&1.5));
    }

    #[test]
    fn builds_database_health_with_latency() {
        let mut rates = BTreeMap::new();
        rates.insert(("chesster".to_string(), "chesster".to_string()), 12.0);
        let mut latencies = BTreeMap::new();
        latencies.insert(("chesster".to_string(), "chesster".to_string()), 0.04);
        let health = build_database_health(rates, latencies);
        assert_eq!(health.len(), 1);
        assert_eq!(health[0].service, "chesster");
        assert_eq!(health[0].operation_rate, 12.0);
        assert_eq!(health[0].p95_latency_ms, Some(40.0));
    }
}

use crate::core::metrics_proxy::{MetricsError, MetricsProxy};
use crate::observability::prometheus::MetricSample;
use k8s_openapi::api::core::v1::Pod;
use kube::api::ListParams;
use kube::{Api, Client};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

pub const CILIUM_AGENT_LABEL_SELECTOR: &str = "k8s-app=cilium";
pub const CILIUM_DEFAULT_NAMESPACE: &str = "kube-system";
pub const CILIUM_PROMETHEUS_PORT: u16 = 9962;

const MAX_AGENT_TARGETS: usize = 8;
const TARGET_REFRESH_INTERVAL: Duration = Duration::from_secs(60);
const MAX_DROP_REASONS: usize = 5;

/// One Cilium eBPF drop reason aggregate from `cilium_drop_*_total`.
#[derive(Clone, Debug, PartialEq)]
pub struct EbpfDropReason {
    pub reason: String,
    pub count: f64,
    pub bytes: f64,
}

/// Latest eBPF dataplane counters scraped from Cilium agent Prometheus endpoints.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EbpfMetricsSnapshot {
    pub detected: bool,
    pub agents_total: usize,
    pub agents_sampled: usize,
    pub agents_scraped: usize,
    pub forwarded_packets_total: f64,
    pub forwarded_bytes_total: f64,
    pub dropped_packets_total: f64,
    pub dropped_bytes_total: f64,
    pub forwarded_packets_per_sec: Option<f64>,
    pub forwarded_bytes_per_sec: Option<f64>,
    pub dropped_packets_per_sec: Option<f64>,
    pub dropped_bytes_per_sec: Option<f64>,
    pub hubble_flows_seen: bool,
    pub hubble_flows_total: f64,
    pub hubble_flows_per_sec: Option<f64>,
    pub drop_percent: Option<f64>,
    pub drop_reasons: Vec<EbpfDropReason>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct EbpfTarget {
    namespace: String,
    pod: String,
    port: u16,
}

impl EbpfTarget {
    fn pod_key(&self) -> String {
        format!("{}/{}", self.namespace, self.pod)
    }
}

#[derive(Clone, Debug, Default)]
struct RawTotals {
    forwarded_packets: f64,
    forwarded_bytes: f64,
    dropped_packets: f64,
    dropped_bytes: f64,
    hubble_flows: f64,
    hubble_flows_seen: bool,
    drop_reasons: BTreeMap<String, (f64, f64)>,
    recognized: usize,
}

/// Owns scrape proxy circuit state and previous counters for one watcher.
pub struct EbpfCollector {
    proxy: Option<MetricsProxy>,
    targets: Vec<EbpfTarget>,
    agents_total: usize,
    agents_sampled: usize,
    targets_checked_at: Option<Instant>,
    discovery_denied: bool,
    scrape_denied: bool,
    last_error: Option<String>,
    previous: Option<(Instant, RawTotals)>,
}

impl Default for EbpfCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl EbpfCollector {
    pub fn new() -> Self {
        Self {
            proxy: None,
            targets: Vec::new(),
            agents_total: 0,
            agents_sampled: 0,
            targets_checked_at: None,
            discovery_denied: false,
            scrape_denied: false,
            last_error: None,
            previous: None,
        }
    }

    /// Discover Cilium agents, scrape their Prometheus endpoints through the
    /// Kubernetes API proxy and return cluster-wide dataplane counters/rates.
    pub async fn collect(&mut self, client: &Client) -> EbpfMetricsSnapshot {
        let mut snapshot = EbpfMetricsSnapshot {
            detected: true,
            agents_total: self.agents_total,
            agents_sampled: self.agents_sampled,
            ..Default::default()
        };
        if self.discovery_denied || self.scrape_denied {
            snapshot.error = Some(
                self.last_error
                    .clone()
                    .unwrap_or_else(|| "Cilium agent metrics unavailable (RBAC)".to_string()),
            );
            return snapshot;
        }

        let needs_refresh = self.targets.is_empty()
            || self
                .targets_checked_at
                .map_or(true, |checked| checked.elapsed() >= TARGET_REFRESH_INTERVAL);
        if needs_refresh {
            self.targets_checked_at = Some(Instant::now());
            match discover_targets(client).await {
                Ok((targets, agents_total, agents_sampled)) => {
                    self.targets = targets;
                    self.agents_total = agents_total;
                    self.agents_sampled = agents_sampled;
                    if self.targets.is_empty() {
                        self.last_error = Some("No Cilium agent pods discovered".to_string());
                    }
                }
                Err(error) if is_forbidden(&error) => {
                    self.discovery_denied = true;
                    self.targets.clear();
                    self.agents_total = 0;
                    self.agents_sampled = 0;
                    self.last_error = Some(
                        "Insufficient RBAC to list Cilium agent pods for eBPF metrics".to_string(),
                    );
                }
                Err(error) => {
                    self.targets.clear();
                    self.agents_total = 0;
                    self.agents_sampled = 0;
                    self.last_error = Some(format!("Unable to list Cilium agent pods: {error}"));
                }
            }
        }
        snapshot.agents_total = self.agents_total;
        snapshot.agents_sampled = self.agents_sampled;
        if self.targets.is_empty() {
            snapshot.error = self.last_error.clone();
            return snapshot;
        }

        let proxy = self
            .proxy
            .get_or_insert_with(|| MetricsProxy::new(client.clone()))
            .clone();
        let targets = self.targets.clone();
        let results = futures::future::join_all(targets.into_iter().map(|target| {
            let proxy = proxy.clone();
            async move {
                let result = proxy
                    .scrape_pod(
                        &target.namespace,
                        &target.pod,
                        "http",
                        target.port,
                        "metrics",
                    )
                    .await;
                (target, result)
            }
        }))
        .await;

        let mut totals = RawTotals::default();
        let mut endpoint_ok: BTreeSet<String> = BTreeSet::new();
        let mut last_error: Option<String> = None;
        let mut rbac_denied = false;
        for (target, result) in results {
            match result {
                Ok(samples) => {
                    endpoint_ok.insert(target.pod_key());
                    accumulate_samples(&samples, &mut totals);
                }
                Err(MetricsError::RbacDenied) => {
                    rbac_denied = true;
                    last_error = Some("Metrics proxy forbidden (RBAC)".to_string());
                }
                Err(error) => {
                    last_error = Some(error.to_string());
                }
            }
        }

        snapshot.agents_scraped = endpoint_ok.len();
        if rbac_denied {
            self.scrape_denied = true;
        }
        if endpoint_ok.is_empty() {
            snapshot.error =
                Some(last_error.unwrap_or_else(|| "No Cilium agent metrics collected".to_string()));
            self.last_error = snapshot.error.clone();
            return snapshot;
        }
        if totals.recognized == 0 {
            snapshot.error = Some("Cilium agents did not expose eBPF metrics".to_string());
            self.last_error = snapshot.error.clone();
            return snapshot;
        }

        let now = Instant::now();
        if let Some((previous_at, previous)) = &self.previous {
            let elapsed = now.saturating_duration_since(*previous_at).as_secs_f64();
            if elapsed > 0.0 {
                snapshot.forwarded_packets_per_sec = counter_rate(
                    previous.forwarded_packets,
                    totals.forwarded_packets,
                    elapsed,
                );
                snapshot.forwarded_bytes_per_sec =
                    counter_rate(previous.forwarded_bytes, totals.forwarded_bytes, elapsed);
                snapshot.dropped_packets_per_sec =
                    counter_rate(previous.dropped_packets, totals.dropped_packets, elapsed);
                snapshot.dropped_bytes_per_sec =
                    counter_rate(previous.dropped_bytes, totals.dropped_bytes, elapsed);
                if totals.hubble_flows_seen && previous.hubble_flows_seen {
                    snapshot.hubble_flows_per_sec =
                        counter_rate(previous.hubble_flows, totals.hubble_flows, elapsed);
                }
            }
        }

        snapshot.forwarded_packets_total = totals.forwarded_packets;
        snapshot.forwarded_bytes_total = totals.forwarded_bytes;
        snapshot.dropped_packets_total = totals.dropped_packets;
        snapshot.dropped_bytes_total = totals.dropped_bytes;
        snapshot.hubble_flows_seen = totals.hubble_flows_seen;
        snapshot.hubble_flows_total = totals.hubble_flows;
        snapshot.drop_percent = drop_percent(totals.forwarded_packets, totals.dropped_packets);

        let mut reasons: Vec<EbpfDropReason> = std::mem::take(&mut totals.drop_reasons)
            .into_iter()
            .filter_map(|(reason, (count, bytes))| {
                (count > 0.0 || bytes > 0.0).then_some(EbpfDropReason {
                    reason,
                    count,
                    bytes,
                })
            })
            .collect();
        reasons.sort_by(|a, b| {
            b.count
                .partial_cmp(&a.count)
                .unwrap_or(Ordering::Equal)
                .then_with(|| b.bytes.partial_cmp(&a.bytes).unwrap_or(Ordering::Equal))
                .then_with(|| a.reason.cmp(&b.reason))
        });
        reasons.truncate(MAX_DROP_REASONS);
        snapshot.drop_reasons = reasons;
        snapshot.error = None;
        self.last_error = None;
        self.previous = Some((now, totals));
        snapshot
    }
}

fn is_forbidden(error: &kube::Error) -> bool {
    matches!(error, kube::Error::Api(response) if response.code == 403 || response.code == 404)
}

async fn list_cilium_agent_pods(client: &Client) -> Result<Vec<Pod>, kube::Error> {
    let params = ListParams::default().labels(CILIUM_AGENT_LABEL_SELECTOR);
    match Api::<Pod>::all(client.clone()).list(&params).await {
        Ok(list) => Ok(list.items),
        Err(error) if is_forbidden(&error) => {
            Api::<Pod>::namespaced(client.clone(), CILIUM_DEFAULT_NAMESPACE)
                .list(&params)
                .await
                .map(|list| list.items)
        }
        Err(error) => Err(error),
    }
}

async fn discover_targets(client: &Client) -> Result<(Vec<EbpfTarget>, usize, usize), kube::Error> {
    let pods = list_cilium_agent_pods(client).await?;
    let mut running: Vec<Pod> = pods.into_iter().filter(agent_pod_running).collect();
    running.sort_by(|a, b| {
        a.metadata
            .namespace
            .cmp(&b.metadata.namespace)
            .then_with(|| a.metadata.name.cmp(&b.metadata.name))
    });
    let agents_total = running.len();
    running.truncate(MAX_AGENT_TARGETS);
    let mut targets = Vec::new();
    let mut agents_sampled = 0;
    for pod in running {
        let (Some(namespace), Some(name)) =
            (pod.metadata.namespace.clone(), pod.metadata.name.clone())
        else {
            continue;
        };
        let ports = target_ports_for_pod(&pod);
        if ports.is_empty() {
            continue;
        }
        agents_sampled += 1;
        for port in ports {
            targets.push(EbpfTarget {
                namespace: namespace.clone(),
                pod: name.clone(),
                port,
            });
        }
    }
    Ok((targets, agents_total, agents_sampled))
}

fn agent_pod_running(pod: &Pod) -> bool {
    if pod.metadata.deletion_timestamp.is_some() {
        return false;
    }
    let Some(status) = &pod.status else {
        return false;
    };
    if status.phase.as_deref() != Some("Running") {
        return false;
    }
    status
        .conditions
        .as_ref()
        .and_then(|conditions| {
            conditions
                .iter()
                .find(|condition| condition.type_ == "Ready")
        })
        .map(|condition| condition.status.as_str())
        .map_or(true, |status| status == "True")
}

fn target_ports_for_pod(pod: &Pod) -> Vec<u16> {
    let mut ports = BTreeSet::new();
    let mut found_prometheus = false;
    if let Some(spec) = &pod.spec {
        for container in &spec.containers {
            let is_agent = container.name == "cilium-agent";
            for port in container.ports.as_deref().unwrap_or(&[]) {
                let Ok(port_number) = u16::try_from(port.container_port) else {
                    continue;
                };
                if port_number == 0 {
                    continue;
                }
                let name = port.name.as_deref().unwrap_or("").to_lowercase();
                let is_hubble = name.contains("hubble");
                if is_hubble && (name.contains("metric") || name.contains("prom")) {
                    ports.insert(port_number);
                    continue;
                }
                if is_hubble {
                    continue;
                }
                if port_number == CILIUM_PROMETHEUS_PORT
                    || matches!(name.as_str(), "prometheus" | "metrics" | "http-metrics")
                    || (is_agent && (name.contains("prom") || name.contains("metric")))
                {
                    ports.insert(port_number);
                    found_prometheus = true;
                }
            }
        }
    }
    if !found_prometheus {
        // Also covers pods that only declare a Hubble metrics port.
        ports.insert(CILIUM_PROMETHEUS_PORT);
    }
    ports.into_iter().collect()
}

fn label_value<'a>(labels: &'a [(String, String)], keys: &[&str]) -> Option<&'a str> {
    for key in keys {
        if let Some((_, value)) = labels.iter().find(|(label, _)| label == key) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

fn accumulate_samples(samples: &[MetricSample], totals: &mut RawTotals) {
    for sample in samples {
        if !sample.value.is_finite() || sample.value < 0.0 {
            continue;
        }
        let value = sample.value;
        match sample.name.as_str() {
            "cilium_forward_count_total" | "cilium_forwarded_packets_total" => {
                totals.forwarded_packets += value;
                totals.recognized += 1;
            }
            "cilium_forward_bytes_total" | "cilium_forwarded_bytes_total" => {
                totals.forwarded_bytes += value;
                totals.recognized += 1;
            }
            "cilium_drop_count_total" | "cilium_dropped_packets_total" => {
                totals.dropped_packets += value;
                totals.recognized += 1;
                let reason = label_value(
                    &sample.labels,
                    &["reason", "drop_reason", "drop_reason_desc"],
                )
                .unwrap_or("Other");
                totals.drop_reasons.entry(reason.to_string()).or_default().0 += value;
            }
            "cilium_drop_bytes_total" | "cilium_dropped_bytes_total" => {
                totals.dropped_bytes += value;
                totals.recognized += 1;
                let reason = label_value(
                    &sample.labels,
                    &["reason", "drop_reason", "drop_reason_desc"],
                )
                .unwrap_or("Other");
                totals.drop_reasons.entry(reason.to_string()).or_default().1 += value;
            }
            "hubble_flows_processed_total" | "hubble_flows_total" => {
                totals.hubble_flows += value;
                totals.hubble_flows_seen = true;
                totals.recognized += 1;
            }
            _ => {}
        }
    }
}

fn counter_rate(previous: f64, current: f64, elapsed_secs: f64) -> Option<f64> {
    if elapsed_secs <= 0.0 || current + 1e-9 < previous {
        return None;
    }
    Some(((current - previous).max(0.0)) / elapsed_secs)
}

fn drop_percent(forwarded_packets: f64, dropped_packets: f64) -> Option<f64> {
    let total = forwarded_packets + dropped_packets;
    if total <= 0.0 {
        None
    } else {
        Some((dropped_packets / total * 100.0).clamp(0.0, 100.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::metrics_proxy::parse_prometheus_text;
    use k8s_openapi::api::core::v1::{Container, ContainerPort, PodSpec};

    #[test]
    fn aggregates_cilium_ebpf_counters_and_drop_reasons() {
        let text = r#"
# HELP cilium_forward_count_total Total forwarded packets
cilium_forward_count_total{direction="INGRESS",protocol="TCP"} 100
cilium_forward_count_total{direction="EGRESS",protocol="TCP"} 50
cilium_forward_bytes_total{direction="INGRESS"} 5000
cilium_drop_count_total{direction="INGRESS",reason="Policy denied"} 5
cilium_drop_count_total{direction="EGRESS",reason="Policy denied"} 2
cilium_drop_count_total{direction="INGRESS",reason="No route"} 1
cilium_drop_bytes_total{reason="Policy denied"} 300
hubble_flows_processed_total{type="L3_L4",verdict="FORWARDED"} 120
"#;
        let samples = parse_prometheus_text(text);
        let mut totals = RawTotals::default();
        accumulate_samples(&samples, &mut totals);
        assert_eq!(totals.forwarded_packets, 150.0);
        assert_eq!(totals.forwarded_bytes, 5000.0);
        assert_eq!(totals.dropped_packets, 8.0);
        assert_eq!(totals.dropped_bytes, 300.0);
        assert_eq!(totals.hubble_flows, 120.0);
        assert!(totals.hubble_flows_seen);
        assert_eq!(
            totals.drop_reasons.get("Policy denied"),
            Some(&(7.0, 300.0))
        );
        assert_eq!(totals.drop_reasons.get("No route"), Some(&(1.0, 0.0)));
        assert_eq!(totals.recognized, 8);
        assert_eq!(drop_percent(150.0, 8.0), Some(8.0 / 158.0 * 100.0));
    }

    #[test]
    fn counter_rates_skip_resets_and_compute_per_second() {
        assert_eq!(counter_rate(100.0, 130.0, 10.0), Some(3.0));
        assert_eq!(counter_rate(100.0, 100.0, 10.0), Some(0.0));
        assert_eq!(counter_rate(100.0, 50.0, 10.0), None);
        assert_eq!(counter_rate(100.0, 130.0, 0.0), None);
        assert_eq!(drop_percent(0.0, 0.0), None);
    }

    #[test]
    fn finds_agent_and_hubble_ports_with_fallback() {
        let pod = Pod {
            spec: Some(PodSpec {
                containers: vec![Container {
                    name: "cilium-agent".into(),
                    ports: Some(vec![
                        ContainerPort {
                            container_port: 9962,
                            name: Some("prometheus".into()),
                            ..Default::default()
                        },
                        ContainerPort {
                            container_port: 9965,
                            name: Some("hubble-metrics".into()),
                            ..Default::default()
                        },
                    ]),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(target_ports_for_pod(&pod), vec![9962, 9965]);

        let pod = Pod {
            spec: Some(PodSpec {
                containers: vec![Container {
                    name: "cilium-agent".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(target_ports_for_pod(&pod), vec![9962]);
    }
}

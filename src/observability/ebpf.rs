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
const MAX_PROTOCOL_ROWS: usize = 4;
const MAX_PORT_ROWS: usize = 5;

/// One Cilium eBPF drop reason aggregate from `cilium_drop_*_total`.
#[derive(Clone, Debug, PartialEq)]
pub struct EbpfDropReason {
    pub reason: String,
    pub count: f64,
    pub bytes: f64,
}

/// Traffic breakdown by protocol or other label.
#[derive(Clone, Debug, PartialEq)]
pub struct EbpfBreakdown {
    pub label: String,
    pub packets: f64,
    pub bytes: f64,
}

/// One Hubble destination port aggregate.
#[derive(Clone, Debug, PartialEq)]
pub struct EbpfPortCount {
    pub protocol: String,
    pub port: String,
    pub count: f64,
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
    pub forwarded_ingress_packets_total: f64,
    pub forwarded_egress_packets_total: f64,
    pub forwarded_ingress_bytes_total: f64,
    pub forwarded_egress_bytes_total: f64,
    pub forwarded_by_protocol: Vec<EbpfBreakdown>,
    pub dropped_packets_total: f64,
    pub dropped_bytes_total: f64,
    pub forwarded_packets_per_sec: Option<f64>,
    pub forwarded_bytes_per_sec: Option<f64>,
    pub dropped_packets_per_sec: Option<f64>,
    pub dropped_bytes_per_sec: Option<f64>,
    pub drop_percent: Option<f64>,
    pub drop_reasons: Vec<EbpfDropReason>,
    pub endpoints: Option<f64>,
    pub policies: Option<f64>,
    pub policy_revision: Option<f64>,
    pub policy_l7_total: f64,
    pub policy_missing_proxy_redirects: Option<f64>,
    pub conntrack_entries: Option<f64>,
    pub conntrack_gc_ran_total: f64,
    pub conntrack_key_fallbacks_total: f64,
    pub bpf_map_ops_total: f64,
    pub bpf_map_ops_errors_total: f64,
    pub bpf_map_memory_bytes: Option<f64>,
    pub bpf_prog_memory_bytes: Option<f64>,
    pub bpf_map_pressure_max: Option<f64>,
    pub bpf_ratelimit_dropped_total: f64,
    pub policy_import_errors_total: f64,
    pub ipsec_errors_total: f64,
    pub proxy_redirects_total: f64,
    pub unreachable_health_endpoints: Option<f64>,
    pub hubble_flows_seen: bool,
    pub hubble_flows_total: f64,
    pub hubble_flows_per_sec: Option<f64>,
    pub hubble_dropped_flows_total: f64,
    pub hubble_lost_events_total: f64,
    pub hubble_dns_queries_total: f64,
    pub hubble_dns_responses_total: f64,
    pub hubble_dns_errors_total: f64,
    pub hubble_dns_queries_per_sec: Option<f64>,
    pub hubble_http_requests_total: f64,
    pub hubble_http_responses_total: f64,
    pub hubble_http_errors_total: f64,
    pub hubble_http_requests_per_sec: Option<f64>,
    pub hubble_icmp_total: f64,
    pub hubble_tcp_resets_total: f64,
    pub hubble_top_ports: Vec<EbpfPortCount>,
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
    forwarded_ingress_packets: f64,
    forwarded_egress_packets: f64,
    forwarded_ingress_bytes: f64,
    forwarded_egress_bytes: f64,
    forwarded_by_protocol: BTreeMap<String, (f64, f64)>,
    dropped_packets: f64,
    dropped_bytes: f64,
    drop_reasons: BTreeMap<String, (f64, f64)>,
    endpoints: Option<f64>,
    policies: Option<f64>,
    policy_revision: Option<f64>,
    policy_l7_total: f64,
    policy_missing_proxy_redirects: Option<f64>,
    conntrack_entries: Option<f64>,
    conntrack_gc_ran: f64,
    conntrack_key_fallbacks: f64,
    bpf_map_ops: f64,
    bpf_map_ops_errors: f64,
    bpf_map_memory_bytes: Option<f64>,
    bpf_prog_memory_bytes: Option<f64>,
    bpf_map_pressure_max: Option<f64>,
    bpf_ratelimit_dropped: f64,
    policy_import_errors: f64,
    ipsec_errors: f64,
    proxy_redirects: f64,
    unreachable_health_endpoints: Option<f64>,
    hubble_flows: f64,
    hubble_flows_seen: bool,
    hubble_dropped_flows: f64,
    hubble_lost_events: f64,
    hubble_dns_queries: f64,
    hubble_dns_responses: f64,
    hubble_dns_errors: f64,
    hubble_http_requests: f64,
    hubble_http_responses: f64,
    hubble_http_request_errors: f64,
    hubble_http_response_errors: f64,
    hubble_icmp: f64,
    hubble_tcp_resets: f64,
    hubble_ports: BTreeMap<(String, String), f64>,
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
            snapshot.error = Some("Cilium agents did not expose network metrics".to_string());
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
                snapshot.hubble_dns_queries_per_sec = counter_rate(
                    previous.hubble_dns_queries,
                    totals.hubble_dns_queries,
                    elapsed,
                );
                snapshot.hubble_http_requests_per_sec = counter_rate(
                    previous.hubble_http_requests,
                    totals.hubble_http_requests,
                    elapsed,
                );
            }
        }

        snapshot.forwarded_packets_total = totals.forwarded_packets;
        snapshot.forwarded_bytes_total = totals.forwarded_bytes;
        snapshot.forwarded_ingress_packets_total = totals.forwarded_ingress_packets;
        snapshot.forwarded_egress_packets_total = totals.forwarded_egress_packets;
        snapshot.forwarded_ingress_bytes_total = totals.forwarded_ingress_bytes;
        snapshot.forwarded_egress_bytes_total = totals.forwarded_egress_bytes;
        snapshot.dropped_packets_total = totals.dropped_packets;
        snapshot.dropped_bytes_total = totals.dropped_bytes;
        snapshot.drop_percent = drop_percent(totals.forwarded_packets, totals.dropped_packets);
        snapshot.endpoints = totals.endpoints;
        snapshot.policies = totals.policies;
        snapshot.policy_revision = totals.policy_revision;
        snapshot.policy_l7_total = totals.policy_l7_total;
        snapshot.policy_missing_proxy_redirects = totals.policy_missing_proxy_redirects;
        snapshot.conntrack_entries = totals.conntrack_entries;
        snapshot.conntrack_gc_ran_total = totals.conntrack_gc_ran;
        snapshot.conntrack_key_fallbacks_total = totals.conntrack_key_fallbacks;
        snapshot.bpf_map_ops_total = totals.bpf_map_ops;
        snapshot.bpf_map_ops_errors_total = totals.bpf_map_ops_errors;
        snapshot.bpf_map_memory_bytes = totals.bpf_map_memory_bytes;
        snapshot.bpf_prog_memory_bytes = totals.bpf_prog_memory_bytes;
        snapshot.bpf_map_pressure_max = totals.bpf_map_pressure_max;
        snapshot.bpf_ratelimit_dropped_total = totals.bpf_ratelimit_dropped;
        snapshot.policy_import_errors_total = totals.policy_import_errors;
        snapshot.ipsec_errors_total = totals.ipsec_errors;
        snapshot.proxy_redirects_total = totals.proxy_redirects;
        snapshot.unreachable_health_endpoints = totals.unreachable_health_endpoints;
        snapshot.hubble_flows_seen = totals.hubble_flows_seen;
        snapshot.hubble_flows_total = totals.hubble_flows;
        snapshot.hubble_dropped_flows_total = totals.hubble_dropped_flows;
        snapshot.hubble_lost_events_total = totals.hubble_lost_events;
        snapshot.hubble_dns_queries_total = totals.hubble_dns_queries;
        snapshot.hubble_dns_responses_total = totals.hubble_dns_responses;
        snapshot.hubble_dns_errors_total = totals.hubble_dns_errors;
        snapshot.hubble_http_requests_total = totals.hubble_http_requests;
        snapshot.hubble_http_responses_total = totals.hubble_http_responses;
        snapshot.hubble_http_errors_total = if totals.hubble_http_responses > 0.0 {
            totals.hubble_http_response_errors
        } else {
            totals.hubble_http_request_errors
        };
        snapshot.hubble_icmp_total = totals.hubble_icmp;
        snapshot.hubble_tcp_resets_total = totals.hubble_tcp_resets;

        let mut protocols: Vec<EbpfBreakdown> = std::mem::take(&mut totals.forwarded_by_protocol)
            .into_iter()
            .map(|(label, (packets, bytes))| EbpfBreakdown {
                label,
                packets,
                bytes,
            })
            .filter(|breakdown| breakdown.packets > 0.0 || breakdown.bytes > 0.0)
            .collect();
        protocols.sort_by(|a, b| {
            b.packets
                .partial_cmp(&a.packets)
                .unwrap_or(Ordering::Equal)
                .then_with(|| b.bytes.partial_cmp(&a.bytes).unwrap_or(Ordering::Equal))
                .then_with(|| a.label.cmp(&b.label))
        });
        protocols.truncate(MAX_PROTOCOL_ROWS);
        snapshot.forwarded_by_protocol = protocols;

        let mut ports: Vec<EbpfPortCount> = std::mem::take(&mut totals.hubble_ports)
            .into_iter()
            .map(|((protocol, port), count)| EbpfPortCount {
                protocol,
                port,
                count,
            })
            .filter(|entry| entry.count > 0.0)
            .collect();
        ports.sort_by(|a, b| {
            b.count
                .partial_cmp(&a.count)
                .unwrap_or(Ordering::Equal)
                .then_with(|| a.protocol.cmp(&b.protocol))
                .then_with(|| a.port.cmp(&b.port))
        });
        ports.truncate(MAX_PORT_ROWS);
        snapshot.hubble_top_ports = ports;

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

fn label_truthy(sample: &MetricSample, keys: &[&str]) -> bool {
    for key in keys {
        if let Some((_, value)) = sample.labels.iter().find(|(label, _)| label == key) {
            let normalized = value.trim().to_ascii_lowercase();
            return !matches!(
                normalized.as_str(),
                "" | "0" | "false" | "no" | "ok" | "success" | "successful" | "none"
            );
        }
    }
    false
}

fn dns_rcode_is_error(sample: &MetricSample) -> bool {
    if let Some((_, value)) = sample.labels.iter().find(|(label, _)| label == "rcode") {
        let normalized = value.trim().to_ascii_uppercase();
        return !matches!(normalized.as_str(), "" | "0" | "NOERROR" | "NO ERROR");
    }
    false
}

fn http_status_is_error(sample: &MetricSample) -> bool {
    for key in ["status", "status_code", "code", "http_status"] {
        if let Some((_, value)) = sample.labels.iter().find(|(label, _)| label == key) {
            let trimmed = value.trim();
            if let Ok(code) = trimmed.parse::<u16>() {
                return (500..600).contains(&code);
            }
            return trimmed.starts_with('5');
        }
    }
    false
}

fn add_gauge(slot: &mut Option<f64>, value: f64) {
    *slot = Some(slot.unwrap_or(0.0) + value);
}

fn max_gauge(slot: &mut Option<f64>, value: f64) {
    *slot = Some(slot.map_or(value, |current| current.max(value)));
}

fn protocol_label(sample: &MetricSample) -> String {
    label_value(&sample.labels, &["protocol", "proto", "l4_protocol"])
        .unwrap_or("Other")
        .to_ascii_uppercase()
}

fn direction_label(sample: &MetricSample) -> String {
    label_value(&sample.labels, &["direction", "dir"])
        .unwrap_or("")
        .to_ascii_lowercase()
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
                let protocol = protocol_label(sample);
                totals.forwarded_by_protocol.entry(protocol).or_default().0 += value;
                let direction = direction_label(sample);
                if direction.contains("ingress") {
                    totals.forwarded_ingress_packets += value;
                } else if direction.contains("egress") {
                    totals.forwarded_egress_packets += value;
                }
                totals.recognized += 1;
            }
            "cilium_forward_bytes_total" | "cilium_forwarded_bytes_total" => {
                totals.forwarded_bytes += value;
                let protocol = protocol_label(sample);
                totals.forwarded_by_protocol.entry(protocol).or_default().1 += value;
                let direction = direction_label(sample);
                if direction.contains("ingress") {
                    totals.forwarded_ingress_bytes += value;
                } else if direction.contains("egress") {
                    totals.forwarded_egress_bytes += value;
                }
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
            "cilium_endpoint_count" | "cilium_endpoint" => {
                add_gauge(&mut totals.endpoints, value);
                totals.recognized += 1;
            }
            "cilium_policy_count" => {
                max_gauge(&mut totals.policies, value);
                totals.recognized += 1;
            }
            "cilium_policy_max_revision" => {
                max_gauge(&mut totals.policy_revision, value);
                totals.recognized += 1;
            }
            "cilium_policy_l7_total" => {
                totals.policy_l7_total += value;
                totals.recognized += 1;
            }
            "cilium_policy_missing_proxy_redirects" => {
                max_gauge(&mut totals.policy_missing_proxy_redirects, value);
                totals.recognized += 1;
            }
            "cilium_datapath_conntrack_gc_entries" => {
                let deleted = label_value(&sample.labels, &["status"])
                    .is_some_and(|status| status.eq_ignore_ascii_case("deleted"));
                if !deleted {
                    add_gauge(&mut totals.conntrack_entries, value);
                }
                totals.recognized += 1;
            }
            "cilium_datapath_conntrack_gc_runs_total"
            | "cilium_datapath_conntrack_gc_ran_total" => {
                totals.conntrack_gc_ran += value;
                totals.recognized += 1;
            }
            "cilium_datapath_conntrack_gc_key_fallbacks_total" => {
                totals.conntrack_key_fallbacks += value;
                totals.recognized += 1;
            }
            "cilium_bpf_map_ops_total" => {
                totals.bpf_map_ops += value;
                if label_truthy(sample, &["outcome", "error", "err"]) {
                    totals.bpf_map_ops_errors += value;
                }
                totals.recognized += 1;
            }
            "cilium_bpf_maps_virtual_memory_max_bytes" => {
                add_gauge(&mut totals.bpf_map_memory_bytes, value);
                totals.recognized += 1;
            }
            "cilium_bpf_progs_virtual_memory_max_bytes" => {
                add_gauge(&mut totals.bpf_prog_memory_bytes, value);
                totals.recognized += 1;
            }
            "cilium_bpf_map_pressure" => {
                max_gauge(&mut totals.bpf_map_pressure_max, value);
                totals.recognized += 1;
            }
            "cilium_bpf_ratelimit_dropped_total" => {
                totals.bpf_ratelimit_dropped += value;
                totals.recognized += 1;
            }
            "cilium_policy_import_errors_total" => {
                totals.policy_import_errors += value;
                totals.recognized += 1;
            }
            "cilium_ipsec_xfrm_errors_total" | "cilium_ipsec_xfrm_error" => {
                totals.ipsec_errors += value;
                totals.recognized += 1;
            }
            "cilium_proxy_redirects_total" | "cilium_proxy_redirects" => {
                totals.proxy_redirects += value;
                totals.recognized += 1;
            }
            "cilium_unreachable_health_endpoints" => {
                add_gauge(&mut totals.unreachable_health_endpoints, value);
                totals.recognized += 1;
            }
            "hubble_flows_processed_total" | "hubble_flows_total" => {
                totals.hubble_flows += value;
                totals.hubble_flows_seen = true;
                let verdict = label_value(&sample.labels, &["verdict"])
                    .unwrap_or("")
                    .to_ascii_uppercase();
                if verdict == "DROPPED" || verdict == "ERROR" {
                    totals.hubble_dropped_flows += value;
                }
                totals.recognized += 1;
            }
            "hubble_lost_events_total" => {
                totals.hubble_lost_events += value;
                totals.recognized += 1;
            }
            "hubble_dns_queries_total" => {
                totals.hubble_dns_queries += value;
                totals.recognized += 1;
            }
            "hubble_dns_responses_total" => {
                totals.hubble_dns_responses += value;
                if dns_rcode_is_error(sample) {
                    totals.hubble_dns_errors += value;
                }
                totals.recognized += 1;
            }
            "hubble_http_requests_total" => {
                totals.hubble_http_requests += value;
                if http_status_is_error(sample) {
                    totals.hubble_http_request_errors += value;
                }
                totals.recognized += 1;
            }
            "hubble_http_responses_total" => {
                totals.hubble_http_responses += value;
                if http_status_is_error(sample) {
                    totals.hubble_http_response_errors += value;
                }
                totals.recognized += 1;
            }
            "hubble_icmp_total" => {
                totals.hubble_icmp += value;
                totals.recognized += 1;
            }
            "hubble_tcp_flags_total" => {
                let flag = label_value(&sample.labels, &["flag", "flags"])
                    .unwrap_or("")
                    .to_ascii_uppercase();
                if flag.contains("RST") {
                    totals.hubble_tcp_resets += value;
                }
                totals.recognized += 1;
            }
            "hubble_port_distribution_total" => {
                if let Some(port) =
                    label_value(&sample.labels, &["destination_port", "dst_port", "port"])
                {
                    let protocol =
                        label_value(&sample.labels, &["protocol", "l4_protocol", "proto"])
                            .unwrap_or("TCP")
                            .to_ascii_uppercase();
                    *totals
                        .hubble_ports
                        .entry((protocol, port.to_string()))
                        .or_default() += value;
                    totals.recognized += 1;
                }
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
cilium_forward_bytes_total{direction="INGRESS",protocol="TCP"} 5000
cilium_drop_count_total{direction="INGRESS",reason="Policy denied"} 5
cilium_drop_count_total{direction="EGRESS",reason="Policy denied"} 2
cilium_drop_count_total{direction="INGRESS",reason="No route"} 1
cilium_drop_bytes_total{reason="Policy denied"} 300
cilium_endpoint 12
cilium_endpoint_count 3
cilium_policy_count 4
cilium_policy_count 6
cilium_policy_max_revision 42
cilium_policy_l7_total{rule="allow",proxy_type="http"} 11
cilium_policy_missing_proxy_redirects 2
cilium_datapath_conntrack_gc_entries{status="alive"} 20
cilium_datapath_conntrack_gc_entries{status="deleted"} 9
cilium_datapath_conntrack_gc_entries{status="alive"} 5
cilium_datapath_conntrack_gc_runs_total 7
cilium_datapath_conntrack_gc_key_fallbacks_total 2
cilium_bpf_map_ops_total{map_name="ct",operation="lookup",outcome="success"} 100
cilium_bpf_map_ops_total{map_name="ct",operation="update",outcome="failure"} 3
cilium_bpf_maps_virtual_memory_max_bytes 4194304
cilium_bpf_progs_virtual_memory_max_bytes 2097152
cilium_bpf_map_pressure{map_name="policy"} 0.85
cilium_bpf_map_pressure{map_name="ct"} 0.4
cilium_bpf_ratelimit_dropped_total 4
cilium_policy_import_errors_total 1
cilium_ipsec_xfrm_error{error="timeout",type="state"} 2
cilium_proxy_redirects{protocol_l7="http"} 9
cilium_unreachable_health_endpoints 0
hubble_flows_processed_total{type="L3_L4",verdict="FORWARDED"} 120
hubble_flows_processed_total{type="L3_L4",verdict="DROPPED"} 4
hubble_lost_events_total{source="hubble"} 6
hubble_dns_queries_total{type="L7",qtypes="A"} 10
hubble_dns_responses_total{type="L7",rcode="NOERROR"} 8
hubble_dns_responses_total{type="L7",rcode="NXDOMAIN"} 2
hubble_http_requests_total{method="GET",status="200"} 20
hubble_http_requests_total{method="POST",status="503"} 3
hubble_http_responses_total{method="GET",status="200"} 18
hubble_http_responses_total{method="POST",status="503"} 3
hubble_icmp_total{type="L3_L4"} 5
hubble_tcp_flags_total{flag="SYN",family="IPv4"} 50
hubble_tcp_flags_total{flag="RST",family="IPv4"} 2
hubble_port_distribution_total{protocol="TCP",port="443"} 30
hubble_port_distribution_total{protocol="UDP",port="53"} 10
"#;
        let samples = parse_prometheus_text(text);
        let mut totals = RawTotals::default();
        accumulate_samples(&samples, &mut totals);
        assert_eq!(totals.forwarded_packets, 150.0);
        assert_eq!(totals.forwarded_bytes, 5000.0);
        assert_eq!(totals.forwarded_ingress_packets, 100.0);
        assert_eq!(totals.forwarded_egress_packets, 50.0);
        assert_eq!(totals.forwarded_ingress_bytes, 5000.0);
        assert_eq!(
            totals.forwarded_by_protocol.get("TCP"),
            Some(&(150.0, 5000.0))
        );
        assert_eq!(totals.dropped_packets, 8.0);
        assert_eq!(totals.dropped_bytes, 300.0);
        assert_eq!(totals.endpoints, Some(15.0));
        assert_eq!(totals.policies, Some(6.0));
        assert_eq!(totals.policy_revision, Some(42.0));
        assert_eq!(totals.policy_l7_total, 11.0);
        assert_eq!(totals.policy_missing_proxy_redirects, Some(2.0));
        assert_eq!(totals.conntrack_entries, Some(25.0));
        assert_eq!(totals.conntrack_gc_ran, 7.0);
        assert_eq!(totals.conntrack_key_fallbacks, 2.0);
        assert_eq!(totals.bpf_map_ops, 103.0);
        assert_eq!(totals.bpf_map_ops_errors, 3.0);
        assert_eq!(totals.bpf_map_memory_bytes, Some(4_194_304.0));
        assert_eq!(totals.bpf_prog_memory_bytes, Some(2_097_152.0));
        assert_eq!(totals.bpf_map_pressure_max, Some(0.85));
        assert_eq!(totals.bpf_ratelimit_dropped, 4.0);
        assert_eq!(totals.policy_import_errors, 1.0);
        assert_eq!(totals.ipsec_errors, 2.0);
        assert_eq!(totals.proxy_redirects, 9.0);
        assert_eq!(totals.unreachable_health_endpoints, Some(0.0));
        assert_eq!(totals.hubble_flows, 124.0);
        assert_eq!(totals.hubble_dropped_flows, 4.0);
        assert!(totals.hubble_flows_seen);
        assert_eq!(totals.hubble_lost_events, 6.0);
        assert_eq!(totals.hubble_dns_queries, 10.0);
        assert_eq!(totals.hubble_dns_responses, 10.0);
        assert_eq!(totals.hubble_dns_errors, 2.0);
        assert_eq!(totals.hubble_http_requests, 23.0);
        assert_eq!(totals.hubble_http_responses, 21.0);
        assert_eq!(totals.hubble_http_request_errors, 3.0);
        assert_eq!(totals.hubble_http_response_errors, 3.0);
        assert_eq!(totals.hubble_icmp, 5.0);
        assert_eq!(totals.hubble_tcp_resets, 2.0);
        assert_eq!(
            totals.hubble_ports.get(&("TCP".into(), "443".into())),
            Some(&30.0)
        );
        assert_eq!(
            totals.hubble_ports.get(&("UDP".into(), "53".into())),
            Some(&10.0)
        );
        assert_eq!(
            totals.drop_reasons.get("Policy denied"),
            Some(&(7.0, 300.0))
        );
        assert_eq!(totals.drop_reasons.get("No route"), Some(&(1.0, 0.0)));
        assert!(totals.recognized >= 31);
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

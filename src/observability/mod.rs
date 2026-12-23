pub mod ebpf;
pub mod loki;
pub mod prometheus;

pub use ebpf::{EbpfBreakdown, EbpfCollector, EbpfDropReason, EbpfMetricsSnapshot, EbpfPortCount};
pub use loki::TelemetryEvent;
pub use prometheus::{DatabaseHealth, MetricSample, ServiceHealth};

use crate::kubernetes::KubeClient;
use crate::settings::ObservabilitySettings;
use anyhow::{anyhow, bail, Context, Result};
use futures::future::join_all;
use http::Request;
use k8s_openapi::api::core::v1::{Pod, Service};
use kube::api::ListParams;
use kube::Api;
use std::collections::BTreeMap;
use std::time::Duration;

const MAX_SCRAPE_TARGETS: usize = 8;
const MAX_SCRAPE_SAMPLES: usize = 160;

/// Latest application-level telemetry gathered from the cluster.
#[derive(Debug, Clone, Default)]
pub struct ObservabilitySnapshot {
    pub backends: Vec<BackendStatus>,
    pub service_health: Vec<ServiceHealth>,
    pub database_health: Vec<DatabaseHealth>,
    pub events: Vec<TelemetryEvent>,
    pub direct_scrapes: Vec<DirectScrape>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendKind {
    Prometheus,
    Loki,
    DirectScrape,
}

impl BackendKind {
    pub fn label(self) -> &'static str {
        match self {
            BackendKind::Prometheus => "Prometheus",
            BackendKind::Loki => "Loki / OTel Logs",
            BackendKind::DirectScrape => "Direct Metrics",
        }
    }
}

#[derive(Debug, Clone)]
pub struct BackendStatus {
    pub kind: BackendKind,
    pub connected: bool,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct DirectScrape {
    pub namespace: String,
    pub pod: String,
    pub port: u16,
    pub path: String,
    pub samples: Vec<MetricSample>,
    pub total_samples: usize,
    pub error: Option<String>,
}

/// Human-friendly age for an epoch-millisecond timestamp.
pub fn relative_time(timestamp_ms: i64) -> String {
    if timestamp_ms <= 0 {
        return "unknown".to_string();
    }
    let now = chrono::Utc::now().timestamp_millis();
    let seconds = ((now - timestamp_ms) / 1000).max(0);
    if seconds < 5 {
        "now".to_string()
    } else if seconds < 60 {
        format!("{seconds}s ago")
    } else if seconds < 3600 {
        format!("{}m ago", seconds / 60)
    } else if seconds < 86_400 {
        format!("{}h ago", seconds / 3600)
    } else {
        format!("{}d ago", seconds / 86_400)
    }
}

#[derive(Debug, Clone)]
struct Endpoint {
    base_url: Option<String>,
    namespace: String,
    service: String,
    port: u16,
}

impl Endpoint {
    fn location(&self) -> String {
        if let Some(base) = &self.base_url {
            base.clone()
        } else {
            format!("{}/{}:{}", self.namespace, self.service, self.port)
        }
    }
}

#[derive(Debug, Clone)]
struct ServiceInfo {
    name: String,
    namespace: String,
    labels: BTreeMap<String, String>,
    ports: Vec<ServicePortInfo>,
}

#[derive(Debug, Clone)]
struct ServicePortInfo {
    name: String,
    port: u16,
}

#[derive(Debug, Clone)]
struct ScrapeTarget {
    namespace: String,
    pod: String,
    port: u16,
    path: String,
}

const RATE_QUERIES: &[(&str, &str)] = &[
    (
        "sum by (service, namespace, k8s_namespace_name) (rate(http_server_duration_seconds_count[5m]))",
        "service",
    ),
    (
        "sum by (service, namespace, k8s_namespace_name) (rate(http_server_request_duration_seconds_count[5m]))",
        "service",
    ),
    (
        "sum by (service, namespace, k8s_namespace_name) (rate(http_server_requests_seconds_count[5m]))",
        "service",
    ),
    (
        "sum by (service, namespace, k8s_namespace_name) (rate(http_requests_total[5m]))",
        "service",
    ),
    (
        "sum by (service_name, namespace, k8s_namespace_name) (rate(http_server_duration_seconds_count[5m]))",
        "service_name",
    ),
    (
        "sum by (service_name, namespace, k8s_namespace_name) (rate(http_server_request_duration_seconds_count[5m]))",
        "service_name",
    ),
    (
        "sum by (service_name, namespace, k8s_namespace_name) (rate(http_requests_total[5m]))",
        "service_name",
    ),
    (
        "sum by (service_name, namespace, k8s_namespace_name) (rate(http_server_requests_seconds_count[5m]))",
        "service_name",
    ),
    (
        "sum by (job, namespace, k8s_namespace_name) (rate(http_requests_total[5m]))",
        "job",
    ),
];

const ERROR_QUERIES: &[(&str, &str)] = &[
    (
        "sum by (service, namespace, k8s_namespace_name) (rate(http_server_duration_seconds_count{http_response_status_code=~\"5..\"}[5m]))",
        "service",
    ),
    (
        "sum by (service, namespace, k8s_namespace_name) (rate(http_server_request_duration_seconds_count{http_response_status_code=~\"5..\"}[5m]))",
        "service",
    ),
    (
        "sum by (service, namespace, k8s_namespace_name) (rate(http_server_requests_seconds_count{status=~\"5..\"}[5m]))",
        "service",
    ),
    (
        "sum by (service, namespace, k8s_namespace_name) (rate(http_requests_total{status=~\"5..\"}[5m]))",
        "service",
    ),
    (
        "sum by (service_name, namespace, k8s_namespace_name) (rate(http_server_duration_seconds_count{http_response_status_code=~\"5..\"}[5m]))",
        "service_name",
    ),
    (
        "sum by (service_name, namespace, k8s_namespace_name) (rate(http_requests_total{status=~\"5..\"}[5m]))",
        "service_name",
    ),
    (
        "sum by (service_name, namespace, k8s_namespace_name) (rate(http_server_request_duration_seconds_count{http_response_status_code=~\"5..\"}[5m]))",
        "service_name",
    ),
    (
        "sum by (service_name, namespace, k8s_namespace_name) (rate(http_server_requests_seconds_count{status=~\"5..\"}[5m]))",
        "service_name",
    ),
];

const LATENCY_QUERIES: &[(&str, &str)] = &[
    (
        "histogram_quantile(0.95, sum by (le, service, namespace, k8s_namespace_name) (rate(http_server_duration_seconds_bucket[5m])))",
        "service",
    ),
    (
        "histogram_quantile(0.95, sum by (le, service, namespace, k8s_namespace_name) (rate(http_server_request_duration_seconds_bucket[5m])))",
        "service",
    ),
    (
        "histogram_quantile(0.95, sum by (le, service, namespace, k8s_namespace_name) (rate(http_server_requests_seconds_bucket[5m])))",
        "service",
    ),
    (
        "histogram_quantile(0.95, sum by (le, service, namespace, k8s_namespace_name) (rate(http_request_duration_seconds_bucket[5m])))",
        "service",
    ),
    (
        "histogram_quantile(0.95, sum by (le, service_name, namespace, k8s_namespace_name) (rate(http_server_duration_seconds_bucket[5m])))",
        "service_name",
    ),
    (
        "histogram_quantile(0.95, sum by (le, service_name, namespace, k8s_namespace_name) (rate(http_request_duration_seconds_bucket[5m])))",
        "service_name",
    ),
    (
        "histogram_quantile(0.95, sum by (le, service_name, namespace, k8s_namespace_name) (rate(http_server_request_duration_seconds_bucket[5m])))",
        "service_name",
    ),
];

const DB_RATE_QUERIES: &[(&str, &str)] = &[
    (
        "sum by (service_name, namespace, k8s_namespace_name) (rate(db_client_operation_duration_seconds_count[5m]))",
        "service_name",
    ),
    (
        "sum by (service, namespace, k8s_namespace_name) (rate(db_client_operation_duration_seconds_count[5m]))",
        "service",
    ),
];

const DB_LATENCY_QUERIES: &[(&str, &str)] = &[
    (
        "histogram_quantile(0.95, sum by (le, service_name, namespace, k8s_namespace_name) (rate(db_client_operation_duration_seconds_bucket[5m])))",
        "service_name",
    ),
    (
        "histogram_quantile(0.95, sum by (le, service, namespace, k8s_namespace_name) (rate(db_client_operation_duration_seconds_bucket[5m])))",
        "service",
    ),
];

impl KubeClient {
    /// Collect Cilium eBPF dataplane metrics through the Kubernetes API proxy.
    pub async fn collect_ebpf_metrics(&self, collector: &mut EbpfCollector) -> EbpfMetricsSnapshot {
        match self.get_client().await {
            Ok(client) => collector.collect(&client).await,
            Err(error) => EbpfMetricsSnapshot {
                detected: true,
                error: Some(error.to_string()),
                ..Default::default()
            },
        }
    }

    /// Gather Prometheus service health, Loki/OTel events and annotated pod metrics.
    pub async fn collect_observability(
        &self,
        settings: &ObservabilitySettings,
        namespace: Option<&str>,
    ) -> ObservabilitySnapshot {
        let mut snapshot = ObservabilitySnapshot::default();
        let client = match self.get_client().await {
            Ok(client) => client,
            Err(error) => {
                snapshot.errors.push(error.to_string());
                return snapshot;
            }
        };

        let services = if settings.auto_discover {
            match discover_services(&client).await {
                Ok(services) => services,
                Err(error) => {
                    snapshot.errors.push(error.to_string());
                    Vec::new()
                }
            }
        } else {
            Vec::new()
        };

        let prometheus_endpoint =
            resolve_endpoint(BackendKind::Prometheus, &settings.prometheus_url, &services);
        let loki_endpoint = resolve_endpoint(BackendKind::Loki, &settings.loki_url, &services);

        let prometheus_future = async {
            match &prometheus_endpoint {
                Some(endpoint) => Some(fetch_service_health(&client, endpoint).await),
                None => None,
            }
        };
        let loki_future = async {
            match &loki_endpoint {
                Some(endpoint) => Some(fetch_loki_events(&client, endpoint, namespace).await),
                None => None,
            }
        };
        let scrape_future = async {
            if settings.direct_pod_scrape {
                scrape_direct_pods(&client, namespace).await
            } else {
                Ok(Vec::new())
            }
        };
        let (prometheus_result, loki_result, scrape_result) =
            tokio::join!(prometheus_future, loki_future, scrape_future);

        match prometheus_result {
            Some(Ok((health, database_health))) => {
                let count = health.len();
                let database_count = database_health.len();
                snapshot.service_health = health;
                snapshot.database_health = database_health;
                let mut detail = format!(
                    "{} · {} {}",
                    prometheus_endpoint
                        .as_ref()
                        .map(Endpoint::location)
                        .unwrap_or_default(),
                    count,
                    if count == 1 { "service" } else { "services" }
                );
                if database_count > 0 {
                    detail.push_str(&format!(" · {database_count} db"));
                }
                snapshot.backends.push(BackendStatus {
                    kind: BackendKind::Prometheus,
                    connected: true,
                    detail,
                });
            }
            Some(Err(error)) => {
                let message = format!("Prometheus: {error}");
                snapshot.backends.push(BackendStatus {
                    kind: BackendKind::Prometheus,
                    connected: false,
                    detail: "Query failed".to_string(),
                });
                snapshot.errors.push(message);
            }
            None => snapshot.backends.push(BackendStatus {
                kind: BackendKind::Prometheus,
                connected: false,
                detail: "No Prometheus Service discovered".to_string(),
            }),
        }

        match loki_result {
            Some(Ok(events)) => {
                let count = events.len();
                snapshot.events = events;
                snapshot.backends.push(BackendStatus {
                    kind: BackendKind::Loki,
                    connected: true,
                    detail: format!(
                        "{} · {} {}",
                        loki_endpoint
                            .as_ref()
                            .map(Endpoint::location)
                            .unwrap_or_default(),
                        count,
                        if count == 1 { "event" } else { "events" }
                    ),
                });
            }
            Some(Err(error)) => {
                let message = format!("Loki: {error}");
                snapshot.backends.push(BackendStatus {
                    kind: BackendKind::Loki,
                    connected: false,
                    detail: "Query failed".to_string(),
                });
                snapshot.errors.push(message);
            }
            None => snapshot.backends.push(BackendStatus {
                kind: BackendKind::Loki,
                connected: false,
                detail: "No Loki Service discovered".to_string(),
            }),
        }

        match scrape_result {
            Ok(scrapes) => {
                let ok_count = scrapes
                    .iter()
                    .filter(|scrape| scrape.error.is_none())
                    .count();
                for scrape in &scrapes {
                    if let Some(error) = &scrape.error {
                        snapshot.errors.push(format!(
                            "Direct metrics {}/{}:{}: {error}",
                            scrape.namespace, scrape.pod, scrape.port
                        ));
                    }
                }
                let detail = if !settings.direct_pod_scrape {
                    "Disabled in Settings".to_string()
                } else if scrapes.is_empty() {
                    "No annotated pods".to_string()
                } else {
                    format!(
                        "{} {} · {} ok",
                        scrapes.len(),
                        if scrapes.len() == 1 {
                            "target"
                        } else {
                            "targets"
                        },
                        ok_count
                    )
                };
                let connected = ok_count > 0;
                snapshot.direct_scrapes = scrapes;
                snapshot.backends.push(BackendStatus {
                    kind: BackendKind::DirectScrape,
                    connected,
                    detail,
                });
            }
            Err(error) => {
                snapshot.errors.push(format!("Direct metrics: {error}"));
                snapshot.backends.push(BackendStatus {
                    kind: BackendKind::DirectScrape,
                    connected: false,
                    detail: "Scrape failed".to_string(),
                });
            }
        }

        snapshot
    }
}

async fn discover_services(client: &kube::Client) -> Result<Vec<ServiceInfo>> {
    let api: Api<Service> = Api::all(client.clone());
    let list = api
        .list(&ListParams::default())
        .await
        .context("Failed to list Services for telemetry discovery")?;
    Ok(list
        .items
        .into_iter()
        .filter_map(|service| {
            let name = service.metadata.name?;
            let namespace = service.metadata.namespace?;
            let labels = service.metadata.labels.unwrap_or_default();
            let ports = service
                .spec
                .and_then(|spec| spec.ports)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|port| {
                    let port_number = u16::try_from(port.port).ok()?;
                    if port_number == 0 {
                        return None;
                    }
                    Some(ServicePortInfo {
                        name: port.name.unwrap_or_default(),
                        port: port_number,
                    })
                })
                .collect();
            Some(ServiceInfo {
                name,
                namespace,
                labels,
                ports,
            })
        })
        .collect())
}

fn resolve_endpoint(
    kind: BackendKind,
    explicit_url: &str,
    services: &[ServiceInfo],
) -> Option<Endpoint> {
    let explicit = explicit_url.trim();
    if !explicit.is_empty() {
        let base = if explicit.starts_with("http://") || explicit.starts_with("https://") {
            explicit.to_string()
        } else {
            format!("http://{explicit}")
        };
        return Some(Endpoint {
            base_url: Some(base),
            namespace: String::new(),
            service: String::new(),
            port: 0,
        });
    }
    if services.is_empty() {
        return None;
    }
    pick_endpoint(kind, services)
}

fn pick_endpoint(kind: BackendKind, services: &[ServiceInfo]) -> Option<Endpoint> {
    let mut candidates: Vec<&ServiceInfo> = services
        .iter()
        .filter(|service| service_matches(kind, service))
        .collect();
    candidates.sort_by_key(|service| std::cmp::Reverse(service_score(kind, service)));
    let service = candidates.first()?;
    let port = choose_port(kind, &service.ports)?;
    Some(Endpoint {
        base_url: None,
        namespace: service.namespace.clone(),
        service: service.name.clone(),
        port,
    })
}

fn service_matches(kind: BackendKind, service: &ServiceInfo) -> bool {
    let haystack = format!(
        "{} {} {}",
        service.name,
        service.namespace,
        service
            .labels
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join(" ")
    )
    .to_lowercase();
    match kind {
        BackendKind::Prometheus => ["prometheus", "mimir", "victoriametrics", "thanos"]
            .iter()
            .any(|token| haystack.contains(token)),
        BackendKind::Loki => {
            haystack.contains("loki") && !haystack.contains("canary") && !haystack.contains("test")
        }
        BackendKind::DirectScrape => false,
    }
}

fn service_score(kind: BackendKind, service: &ServiceInfo) -> i32 {
    let name = service.name.to_lowercase();
    let namespace = service.namespace.to_lowercase();
    let mut score = 0;
    let preferred_ports: &[u16] = match kind {
        BackendKind::Prometheus => &[9090, 80, 8080],
        BackendKind::Loki => &[3100, 80, 8080],
        BackendKind::DirectScrape => &[],
    };
    if service
        .ports
        .iter()
        .any(|port| preferred_ports.contains(&port.port))
    {
        score += 50;
    }
    let primary: &[&str] = match kind {
        BackendKind::Prometheus => &["prometheus", "mimir", "victoriametrics", "thanos"],
        BackendKind::Loki => &["loki", "loki-gateway", "loki-distributed"],
        BackendKind::DirectScrape => &[],
    };
    if primary.iter().any(|token| name.contains(token)) {
        score += 25;
    }
    if namespace.contains("monitor") || namespace.contains("observ") {
        score += 10;
    }
    score
}

fn choose_port(kind: BackendKind, ports: &[ServicePortInfo]) -> Option<u16> {
    let preferred: &[u16] = match kind {
        BackendKind::Prometheus => &[9090, 80, 8080],
        BackendKind::Loki => &[3100, 80, 8080],
        BackendKind::DirectScrape => &[],
    };
    for wanted in preferred {
        if let Some(port) = ports.iter().find(|port| port.port == *wanted) {
            return Some(port.port);
        }
    }
    for port in ports {
        let name = port.name.to_lowercase();
        if ["http", "web", "prom", "loki"]
            .iter()
            .any(|t| name.contains(t))
        {
            return Some(port.port);
        }
    }
    ports.first().map(|port| port.port)
}

async fn endpoint_get(client: &kube::Client, endpoint: &Endpoint, path: &str) -> Result<String> {
    let path = path.trim_start_matches('/');
    if let Some(base) = &endpoint.base_url {
        let url = format!("{}/{}", base.trim_end_matches('/'), path);
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .build()
            .context("Failed to build telemetry HTTP client")?;
        let response = http
            .get(&url)
            .send()
            .await
            .with_context(|| format!("Request to {url} failed"))?;
        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            bail!(
                "HTTP {status}: {}",
                body.chars().take(120).collect::<String>().trim()
            );
        }
        response.text().await.context("Failed to read response")
    } else {
        let uri = format!(
            "/api/v1/namespaces/{}/services/{}:{}/proxy/{}",
            endpoint.namespace, endpoint.service, endpoint.port, path
        );
        let request = Request::builder()
            .method("GET")
            .uri(uri)
            .body(Vec::new())
            .context("Failed to build Kubernetes proxy request")?;
        client
            .request_text(request)
            .await
            .map_err(|error| anyhow!("{error}"))
    }
}

async fn query_metric_map(
    client: &kube::Client,
    endpoint: &Endpoint,
    candidates: &[(&str, &str)],
) -> Result<BTreeMap<(String, String), f64>> {
    let mut any_ok = false;
    let mut last_error = None;
    for (query, label_key) in candidates {
        let path = format!("api/v1/query?query={}", url_encode(query));
        let result = match endpoint_get(client, endpoint, &path).await {
            Ok(text) => prometheus::parse_api_vector(&text),
            Err(error) => Err(error),
        };
        match result {
            Ok(rows) => {
                any_ok = true;
                if !rows.is_empty() {
                    let map = prometheus::vector_to_service_map(rows, label_key);
                    if !map.is_empty() {
                        return Ok(map);
                    }
                }
            }
            Err(error) => last_error = Some(error),
        }
    }
    if any_ok {
        Ok(BTreeMap::new())
    } else {
        Err(last_error.unwrap_or_else(|| anyhow!("Prometheus unreachable")))
    }
}

async fn fetch_service_health(
    client: &kube::Client,
    endpoint: &Endpoint,
) -> Result<(Vec<ServiceHealth>, Vec<DatabaseHealth>)> {
    let (rates, errors, latencies, db_rates, db_latencies) = tokio::try_join!(
        query_metric_map(client, endpoint, RATE_QUERIES),
        query_metric_map(client, endpoint, ERROR_QUERIES),
        query_metric_map(client, endpoint, LATENCY_QUERIES),
        query_metric_map(client, endpoint, DB_RATE_QUERIES),
        query_metric_map(client, endpoint, DB_LATENCY_QUERIES),
    )?;
    Ok((
        prometheus::build_service_health(rates, errors, latencies),
        prometheus::build_database_health(db_rates, db_latencies),
    ))
}

async fn fetch_loki_events(
    client: &kube::Client,
    endpoint: &Endpoint,
    namespace: Option<&str>,
) -> Result<Vec<TelemetryEvent>> {
    let now_ns = chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default();
    let start_ns = now_ns.saturating_sub(15 * 60 * 1_000_000_000);
    let mut selectors = Vec::new();
    if let Some(namespace) = namespace {
        selectors.push(format!("{{namespace=\"{}\"}}", escape_label(namespace)));
    } else {
        selectors.push("{namespace=~\".+\"}".to_string());
    }
    selectors.extend([
        "{service_name=~\".+\"}".to_string(),
        "{job=~\".+\"}".to_string(),
        "{app=~\".+\"}".to_string(),
    ]);

    let mut any_ok = false;
    let mut last_error = None;
    for selector in selectors {
        let path = format!(
            "loki/api/v1/query_range?query={}&limit=200&direction=backward&start={}&end={}",
            url_encode(&selector),
            start_ns,
            now_ns
        );
        let result = match endpoint_get(client, endpoint, &path).await {
            Ok(text) => loki::parse_loki_response(&text, "Loki"),
            Err(error) => Err(error),
        };
        match result {
            Ok(events) => {
                any_ok = true;
                if !events.is_empty() {
                    return Ok(events);
                }
            }
            Err(error) => last_error = Some(error),
        }
    }
    if any_ok {
        Ok(Vec::new())
    } else {
        Err(last_error.unwrap_or_else(|| anyhow!("Loki unreachable")))
    }
}

async fn scrape_direct_pods(
    client: &kube::Client,
    namespace: Option<&str>,
) -> Result<Vec<DirectScrape>> {
    let api: Api<Pod> = match namespace {
        Some(namespace) => Api::namespaced(client.clone(), namespace),
        None => Api::all(client.clone()),
    };
    let list = api
        .list(&ListParams::default())
        .await
        .context("Failed to list Pods for direct metrics scrape")?;
    let mut targets: Vec<ScrapeTarget> = list
        .items
        .into_iter()
        .filter_map(scrape_target_from_pod)
        .collect();
    targets.sort_by(|a, b| {
        a.namespace
            .cmp(&b.namespace)
            .then_with(|| a.pod.cmp(&b.pod))
    });
    targets.truncate(MAX_SCRAPE_TARGETS);
    let scrapes = join_all(targets.into_iter().map(|target| {
        let client = client.clone();
        async move { scrape_target(&client, target).await }
    }))
    .await;
    Ok(scrapes)
}

fn scrape_target_from_pod(pod: Pod) -> Option<ScrapeTarget> {
    let annotations = pod.metadata.annotations.as_ref()?;
    let scrape_flag = annotations
        .get("prometheus.io/scrape")
        .map(|value| value.eq_ignore_ascii_case("true"));
    if matches!(scrape_flag, Some(false)) {
        return None;
    }
    let annotated_port = annotations
        .get("kubespark.io/metrics-port")
        .or_else(|| annotations.get("prometheus.io/port"))
        .and_then(|value| value.trim().parse::<u16>().ok());
    let named_port = pod
        .spec
        .as_ref()
        .into_iter()
        .flat_map(|spec| spec.containers.iter())
        .flat_map(|container| container.ports.clone().unwrap_or_default())
        .find(|port| {
            port.name.as_deref().is_some_and(|name| {
                matches!(name, "metrics" | "http-metrics" | "prom" | "prometheus")
            })
        })
        .and_then(|port| u16::try_from(port.container_port).ok());
    if scrape_flag.is_none() && annotated_port.is_none() && named_port.is_none() {
        return None;
    }
    let port = annotated_port.or(named_port)?;
    if port == 0 {
        return None;
    }
    let path = annotations
        .get("kubespark.io/metrics-path")
        .or_else(|| annotations.get("prometheus.io/path"))
        .map(String::as_str)
        .unwrap_or("/metrics");
    let path = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    };
    Some(ScrapeTarget {
        namespace: pod.metadata.namespace?,
        pod: pod.metadata.name?,
        port,
        path,
    })
}

async fn scrape_target(client: &kube::Client, target: ScrapeTarget) -> DirectScrape {
    let uri = format!(
        "/api/v1/namespaces/{}/pods/{}:{}/proxy{}",
        target.namespace, target.pod, target.port, target.path
    );
    let mut scrape = DirectScrape {
        namespace: target.namespace,
        pod: target.pod,
        port: target.port,
        path: target.path,
        samples: Vec::new(),
        total_samples: 0,
        error: None,
    };
    let request = match Request::builder().method("GET").uri(&uri).body(Vec::new()) {
        Ok(request) => request,
        Err(error) => {
            scrape.error = Some(error.to_string());
            return scrape;
        }
    };
    match client.request_text(request).await {
        Ok(text) => {
            let mut samples = prometheus::parse_prometheus_text(&text);
            samples.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.labels.cmp(&b.labels)));
            scrape.total_samples = samples.len();
            samples.truncate(MAX_SCRAPE_SAMPLES);
            scrape.samples = samples;
        }
        Err(error) => scrape.error = Some(error.to_string()),
    }
    scrape
}

fn url_encode(input: &str) -> String {
    let mut out = String::new();
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{:02X}", byte)),
        }
    }
    out
}

fn escape_label(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn service(name: &str, namespace: &str, port: u16) -> ServiceInfo {
        ServiceInfo {
            name: name.to_string(),
            namespace: namespace.to_string(),
            labels: BTreeMap::new(),
            ports: vec![ServicePortInfo {
                name: "http".to_string(),
                port,
            }],
        }
    }

    #[test]
    fn picks_preferred_backend_services() {
        let services = vec![
            service("loki-canary", "observability", 3100),
            service("loki", "observability", 3100),
            service("prometheus-operated", "monitoring", 9090),
            service("api", "shop", 8080),
        ];
        let prometheus = pick_endpoint(BackendKind::Prometheus, &services).unwrap();
        assert_eq!(prometheus.namespace, "monitoring");
        assert_eq!(prometheus.service, "prometheus-operated");
        assert_eq!(prometheus.port, 9090);
        let loki = pick_endpoint(BackendKind::Loki, &services).unwrap();
        assert_eq!(loki.service, "loki");
        assert_eq!(loki.port, 3100);
    }

    #[test]
    fn explicit_url_overrides_discovery() {
        let endpoint = resolve_endpoint(
            BackendKind::Prometheus,
            "prometheus.local:9090",
            &[service("prometheus", "monitoring", 9090)],
        )
        .unwrap();
        assert_eq!(
            endpoint.base_url.as_deref(),
            Some("http://prometheus.local:9090")
        );
        assert_eq!(endpoint.location(), "http://prometheus.local:9090");
    }

    #[test]
    fn encodes_urls_and_escapes_loki_labels() {
        assert_eq!(
            url_encode("sum(rate(x[5m]))"),
            "sum%28rate%28x%5B5m%5D%29%29"
        );
        assert_eq!(escape_label("a\"b\\c"), "a\\\"b\\\\c");
    }

    #[test]
    fn relative_time_uses_compact_units() {
        let now = chrono::Utc::now().timestamp_millis();
        assert_eq!(relative_time(now), "now");
        assert_eq!(relative_time(now - 30_000), "30s ago");
        assert_eq!(relative_time(now - 5 * 60_000), "5m ago");
        assert_eq!(relative_time(0), "unknown");
    }
}

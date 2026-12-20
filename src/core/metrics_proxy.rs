use kube::{Client, Error as KubeError};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;

pub use crate::observability::prometheus::{parse_prometheus_text, MetricSample};

/// Default scrape timeout per target.
pub const SCRAPE_TIMEOUT: Duration = Duration::from_secs(3);
/// Global cap on concurrent in-flight scrapes.
pub const MAX_CONCURRENT_SCRAPES: usize = 6;
/// Recommended intervals for visible views and background detectors.
pub const VISIBLE_SCRAPE_INTERVAL: Duration = Duration::from_secs(5);
pub const BACKGROUND_SCRAPE_INTERVAL: Duration = Duration::from_secs(30);
pub const BLURRED_PAUSE_AFTER: Duration = Duration::from_secs(60);
/// Circuit breaker thresholds.
pub const BACKOFF_STEPS: [Duration; 3] = [
    Duration::from_secs(10),
    Duration::from_secs(30),
    Duration::from_secs(60),
];
pub const CONSECUTIVE_FAILURES_BEFORE_BACKOFF: u32 = 3;

static SCRAPE_SEMAPHORE: LazyLock<Arc<Semaphore>> =
    LazyLock::new(|| Arc::new(Semaphore::new(MAX_CONCURRENT_SCRAPES)));

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProxyTargetKind {
    Pod,
    Service,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TargetKey {
    pub kind: ProxyTargetKind,
    pub namespace: String,
    pub name: String,
    pub scheme: String,
    pub port: u16,
    pub path: String,
}

impl TargetKey {
    pub fn pod(namespace: &str, name: &str, scheme: &str, port: u16, path: &str) -> Self {
        Self {
            kind: ProxyTargetKind::Pod,
            namespace: namespace.to_string(),
            name: name.to_string(),
            scheme: scheme.trim().to_string(),
            port,
            path: path.trim_start_matches('/').to_string(),
        }
    }

    pub fn service(namespace: &str, name: &str, scheme: &str, port: u16, path: &str) -> Self {
        Self {
            kind: ProxyTargetKind::Service,
            namespace: namespace.to_string(),
            name: name.to_string(),
            scheme: scheme.trim().to_string(),
            port,
            path: path.trim_start_matches('/').to_string(),
        }
    }

    /// API-server proxy URI for this target. Defaults to scheme=http and path=metrics
    /// when callers pass empty values.
    pub fn proxy_path(&self) -> String {
        let segment = match self.kind {
            ProxyTargetKind::Pod => "pods",
            ProxyTargetKind::Service => "services",
        };
        let scheme = if self.scheme.is_empty() {
            "http"
        } else {
            self.scheme.as_str()
        };
        let path = if self.path.is_empty() {
            "metrics"
        } else {
            self.path.as_str()
        };
        format!(
            "/api/v1/namespaces/{}/{}/{}:{}:{}/proxy/{}",
            self.namespace, segment, scheme, self.name, self.port, path
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MetricsError {
    RbacDenied,
    Backoff { retry_in: Duration },
    Timeout,
    HttpStatus(u16),
    Request(String),
}

impl std::fmt::Display for MetricsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MetricsError::RbacDenied => f.write_str("metrics proxy forbidden (RBAC)"),
            MetricsError::Backoff { retry_in } => {
                write!(f, "metrics target backing off for {}s", retry_in.as_secs())
            }
            MetricsError::Timeout => f.write_str("metrics scrape timed out"),
            MetricsError::HttpStatus(code) => write!(f, "metrics endpoint returned HTTP {code}"),
            MetricsError::Request(message) => write!(f, "metrics request failed: {message}"),
        }
    }
}

impl std::error::Error for MetricsError {}

#[derive(Clone, Debug, Default)]
struct TargetCircuit {
    rbac_denied: bool,
    consecutive_failures: u32,
    backoff_level: usize,
    retry_after: Option<Instant>,
}

impl TargetCircuit {
    fn is_open(&self, now: Instant) -> Option<Duration> {
        self.retry_after
            .filter(|retry_after| *retry_after > now)
            .map(|retry_after| retry_after.saturating_duration_since(now))
    }
}

#[derive(Clone)]
pub struct MetricsProxy {
    client: Client,
    timeout: Duration,
    circuits: Arc<Mutex<HashMap<TargetKey, TargetCircuit>>>,
    proxy_denied: Arc<AtomicBool>,
}

impl MetricsProxy {
    pub fn new(client: Client) -> Self {
        Self::with_timeout(client, SCRAPE_TIMEOUT)
    }

    pub fn with_timeout(client: Client, timeout: Duration) -> Self {
        Self {
            client,
            timeout: timeout.max(Duration::from_millis(100)),
            circuits: Arc::new(Mutex::new(HashMap::new())),
            proxy_denied: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn proxy_denied(&self) -> bool {
        self.proxy_denied.load(Ordering::Relaxed)
    }

    pub fn mark_proxy_denied(&self) {
        self.proxy_denied.store(true, Ordering::Relaxed);
    }

    pub fn scrape_pod(
        &self,
        namespace: &str,
        pod: &str,
        scheme: &str,
        port: u16,
        path: &str,
    ) -> impl std::future::Future<Output = Result<Vec<MetricSample>, MetricsError>> + '_ {
        let key = TargetKey::pod(namespace, pod, scheme, port, path);
        async move { self.scrape(&key).await }
    }

    pub fn scrape_service(
        &self,
        namespace: &str,
        service: &str,
        scheme: &str,
        port: u16,
        path: &str,
    ) -> impl std::future::Future<Output = Result<Vec<MetricSample>, MetricsError>> + '_ {
        let key = TargetKey::service(namespace, service, scheme, port, path);
        async move { self.scrape(&key).await }
    }

    pub async fn scrape(&self, key: &TargetKey) -> Result<Vec<MetricSample>, MetricsError> {
        let now = Instant::now();
        {
            let circuits = self.circuits.lock().unwrap();
            if let Some(circuit) = circuits.get(key) {
                if circuit.rbac_denied {
                    return Err(MetricsError::RbacDenied);
                }
                if let Some(retry_in) = circuit.is_open(now) {
                    return Err(MetricsError::Backoff { retry_in });
                }
            }
        }

        let permit = SCRAPE_SEMAPHORE
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| MetricsError::Request("scrape semaphore closed".to_string()))?;
        let uri = key.proxy_path();
        let request = http::Request::get(&uri)
            .body(Vec::new())
            .map_err(|error| MetricsError::Request(error.to_string()))?;

        let result = tokio::time::timeout(self.timeout, self.client.request_text(request)).await;
        drop(permit);

        match result {
            Ok(Ok(text)) => {
                self.record_success(key);
                Ok(parse_prometheus_text(&text))
            }
            Ok(Err(error)) => {
                let mapped = map_kube_error(&error);
                self.record_failure(key, &mapped);
                Err(mapped)
            }
            Err(_) => {
                self.record_failure(key, &MetricsError::Timeout);
                Err(MetricsError::Timeout)
            }
        }
    }

    fn record_success(&self, key: &TargetKey) {
        let mut circuits = self.circuits.lock().unwrap();
        let circuit = circuits.entry(key.clone()).or_default();
        circuit.consecutive_failures = 0;
        circuit.backoff_level = 0;
        circuit.retry_after = None;
    }

    fn record_failure(&self, key: &TargetKey, error: &MetricsError) {
        let mut circuits = self.circuits.lock().unwrap();
        let circuit = circuits.entry(key.clone()).or_default();
        match error {
            MetricsError::RbacDenied => {
                circuit.rbac_denied = true;
                self.mark_proxy_denied();
                if key.kind == ProxyTargetKind::Pod {
                    self.mark_proxy_denied();
                }
            }
            MetricsError::Timeout | MetricsError::HttpStatus(_) | MetricsError::Request(_) => {
                circuit.consecutive_failures += 1;
                if circuit.consecutive_failures >= CONSECUTIVE_FAILURES_BEFORE_BACKOFF {
                    let delay = backoff_delay(circuit.backoff_level);
                    circuit.backoff_level =
                        (circuit.backoff_level + 1).min(BACKOFF_STEPS.len() - 1);
                    circuit.retry_after = Some(Instant::now() + delay);
                }
            }
            MetricsError::Backoff { .. } => {}
        }
    }

    /// Exposed for tests and diagnostics.
    pub fn circuit_snapshot(&self, key: &TargetKey) -> Option<(u32, usize)> {
        let circuits = self.circuits.lock().unwrap();
        circuits
            .get(key)
            .map(|circuit| (circuit.consecutive_failures, circuit.backoff_level))
    }
}

fn map_kube_error(error: &KubeError) -> MetricsError {
    match error {
        KubeError::Api(resp) if resp.code == 403 => MetricsError::RbacDenied,
        KubeError::Api(resp) => MetricsError::HttpStatus(resp.code),
        KubeError::HyperError(_) => MetricsError::Request(error.to_string()),
        other => MetricsError::Request(other.to_string()),
    }
}

/// Exponential backoff sequence after the third consecutive failure:
/// 10s -> 30s -> 60s (then 60s).
pub fn backoff_delay(level: usize) -> Duration {
    BACKOFF_STEPS[level.min(BACKOFF_STEPS.len() - 1)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::observability::prometheus::parse_prometheus_text;

    #[test]
    fn proxy_paths_follow_kubernetes_proxy_format() {
        let pod = TargetKey::pod("prod", "api-0", "http", 8000, "/metrics");
        assert_eq!(
            pod.proxy_path(),
            "/api/v1/namespaces/prod/pods/http:api-0:8000/proxy/metrics"
        );
        let service = TargetKey::service("monitoring", "dcgm", "", 9400, "");
        assert_eq!(
            service.proxy_path(),
            "/api/v1/namespaces/monitoring/services/http:dcgm:9400/proxy/metrics"
        );
    }

    #[test]
    fn parser_handles_escapes_nan_and_infinity() {
        let payload = r#"
# HELP demo metric
demo_metric{route="/a\"b",path="c\\d"} 1.5
ignored_nan NaN
ignored_pos_inf +Inf
ignored_neg_inf -Inf
"#;
        let samples = parse_prometheus_text(payload);
        assert_eq!(samples.len(), 1);
        assert_eq!(samples[0].name, "demo_metric");
        assert_eq!(
            samples[0].labels,
            vec![
                ("route".to_string(), "/a\"b".to_string()),
                ("path".to_string(), "c\\d".to_string())
            ]
        );
    }

    #[test]
    fn backoff_steps_match_spec() {
        assert_eq!(backoff_delay(0), Duration::from_secs(10));
        assert_eq!(backoff_delay(1), Duration::from_secs(30));
        assert_eq!(backoff_delay(2), Duration::from_secs(60));
        assert_eq!(backoff_delay(99), Duration::from_secs(60));
    }
}

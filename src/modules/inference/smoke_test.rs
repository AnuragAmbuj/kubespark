use crate::core::port_forward::{EphemeralPortForwarder, PortForwardGuard};
use anyhow::{anyhow, bail, Context, Result};
use futures::StreamExt;
use kube::{Api, Client};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub struct SmokeTestResult {
    pub model: String,
    pub ttft_ms: Option<f64>,
    pub tpot_ms: Option<f64>,
    pub tokens: u64,
    pub total_ms: f64,
    pub output_preview: String,
    pub finish_reason: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct SseAccumulator {
    started_at: Option<Instant>,
    first_token_at: Option<Instant>,
    token_chunks: u64,
    usage_completion_tokens: Option<u64>,
    content: String,
    reasoning: String,
    finish_reason: Option<String>,
    buffer: String,
    done: bool,
    malformed_chunks: usize,
}

impl SseAccumulator {
    pub fn new(started_at: Instant) -> Self {
        Self {
            started_at: Some(started_at),
            ..Default::default()
        }
    }

    pub fn started_at(&self) -> Option<Instant> {
        self.started_at
    }

    pub fn is_done(&self) -> bool {
        self.done
    }

    pub fn malformed_chunks(&self) -> usize {
        self.malformed_chunks
    }

    pub fn content(&self) -> &str {
        &self.content
    }

    /// Feed an arbitrary text chunk from the response stream. Partial lines are
    /// buffered until a newline arrives.
    pub fn consume_chunk_at(&mut self, chunk: &str, now: Instant) {
        self.buffer.push_str(chunk);
        while let Some(newline) = self.buffer.find('\n') {
            let line = self.buffer[..newline].trim_end_matches('\r').to_string();
            self.buffer.drain(..=newline);
            self.process_line(&line, now);
        }
    }

    /// Flush a final line that did not end with a newline.
    pub fn finish_stream_at(&mut self, now: Instant) {
        if !self.buffer.trim().is_empty() {
            let line = self.buffer.trim_end_matches('\r').to_string();
            self.buffer.clear();
            self.process_line(&line, now);
        }
    }

    fn process_line(&mut self, line: &str, now: Instant) {
        let line = line.trim();
        if line.is_empty()
            || line.starts_with(':')
            || line.starts_with("event:")
            || line.starts_with("id:")
        {
            return;
        }
        let data = line.strip_prefix("data:").map(str::trim).unwrap_or("");
        if data.is_empty() {
            return;
        }
        if data == "[DONE]" {
            self.done = true;
            return;
        }
        let Ok(payload) = serde_json::from_str::<Value>(data) else {
            self.malformed_chunks += 1;
            return;
        };
        if let Some(usage) = payload.get("usage") {
            if let Some(completion) = usage.get("completion_tokens").and_then(Value::as_u64) {
                self.usage_completion_tokens = Some(completion);
            }
        }
        let Some(choice) = payload
            .get("choices")
            .and_then(Value::as_array)
            .and_then(|choices| choices.first())
        else {
            return;
        };
        if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
            if !reason.is_empty() {
                self.finish_reason = Some(reason.to_string());
            }
        }
        let Some(delta) = choice.get("delta") else {
            return;
        };
        let text = delta
            .get("content")
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .or_else(|| {
                delta
                    .get("reasoning_content")
                    .and_then(Value::as_str)
                    .filter(|text| !text.is_empty())
            });
        if let Some(text) = text {
            if self.first_token_at.is_none() {
                self.first_token_at = Some(now);
            }
            self.token_chunks += 1;
            if self.content.len() + text.len() <= 4096 {
                self.content.push_str(text);
            }
            if delta
                .get("reasoning_content")
                .and_then(Value::as_str)
                .is_some()
                && self.reasoning.len() + text.len() <= 4096
            {
                self.reasoning.push_str(text);
            }
        }
    }

    pub fn result(&self, model: &str, end: Instant) -> SmokeTestResult {
        let start = self.started_at.unwrap_or(end);
        let total_ms = end.saturating_duration_since(start).as_secs_f64() * 1000.0;
        let ttft_ms = self
            .first_token_at
            .map(|first| first.saturating_duration_since(start).as_secs_f64() * 1000.0);
        let tokens = self.usage_completion_tokens.unwrap_or(self.token_chunks);
        let tpot_ms = match (self.first_token_at, tokens) {
            (Some(first), tokens) if tokens > 1 => {
                let elapsed = end.saturating_duration_since(first).as_secs_f64() * 1000.0;
                Some(elapsed / (tokens.saturating_sub(1)) as f64)
            }
            _ => None,
        };
        SmokeTestResult {
            model: model.to_string(),
            ttft_ms,
            tpot_ms,
            tokens,
            total_ms,
            output_preview: self.content.chars().take(500).collect(),
            finish_reason: self.finish_reason.clone(),
        }
    }
}

pub fn parse_model_ids(payload: &Value) -> Vec<String> {
    payload
        .get("data")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.get("id").and_then(Value::as_str).map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn http_client(timeout: Duration) -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .connect_timeout(timeout.min(Duration::from_secs(5)))
        .timeout(timeout)
        .build()
        .context("Unable to build HTTP client")
}

pub async fn fetch_models(base_url: &str, timeout: Duration) -> Result<Vec<String>> {
    let client = http_client(timeout)?;
    let url = format!("{}/v1/models", base_url.trim_end_matches('/'));
    let response = client
        .get(&url)
        .send()
        .await
        .with_context(|| format!("Failed to GET {url}"))?;
    if !response.status().is_success() {
        bail!("GET {url} returned HTTP {}", response.status());
    }
    let payload: Value = response.json().await.context("Invalid model list JSON")?;
    Ok(parse_model_ids(&payload))
}

pub async fn fetch_ollama_models(base_url: &str, timeout: Duration) -> Result<Vec<String>> {
    let client = http_client(timeout)?;
    let url = format!("{}/api/tags", base_url.trim_end_matches('/'));
    let response = client.get(&url).send().await?;
    if !response.status().is_success() {
        bail!("GET {url} returned HTTP {}", response.status());
    }
    let payload: Value = response.json().await?;
    Ok(payload
        .get("models")
        .and_then(Value::as_array)
        .map(|models| {
            models
                .iter()
                .filter_map(|model| {
                    model
                        .get("name")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
                .collect()
        })
        .unwrap_or_default())
}

pub async fn run_chat_smoke_test(
    base_url: &str,
    model: &str,
    prompt: &str,
    max_tokens: Option<u32>,
    timeout: Duration,
) -> Result<SmokeTestResult> {
    let client = http_client(timeout)?;
    let url = format!("{}/v1/chat/completions", base_url.trim_end_matches('/'));
    let mut body = json!({
        "model": model,
        "messages": [{"role": "user", "content": prompt}],
        "stream": true,
        "stream_options": {"include_usage": true}
    });
    if let Some(max_tokens) = max_tokens {
        body["max_tokens"] = json!(max_tokens);
    }
    let started = Instant::now();
    let response = client
        .post(&url)
        .json(&body)
        .send()
        .await
        .with_context(|| format!("Failed to POST {url}"))?;
    if !response.status().is_success() {
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        bail!("Smoke test returned HTTP {status}: {}", text.trim());
    }
    let mut accumulator = SseAccumulator::new(started);
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let bytes = chunk.context("Inference stream failed")?;
        let text = String::from_utf8_lossy(&bytes);
        accumulator.consume_chunk_at(&text, Instant::now());
        if accumulator.is_done() {
            break;
        }
    }
    let end = Instant::now();
    accumulator.finish_stream_at(end);
    Ok(accumulator.result(model, end))
}

pub async fn run_embeddings_smoke_test(
    base_url: &str,
    model: &str,
    input: &str,
    timeout: Duration,
) -> Result<SmokeTestResult> {
    let client = http_client(timeout)?;
    let url = format!("{}/v1/embeddings", base_url.trim_end_matches('/'));
    let started = Instant::now();
    let response = client
        .post(&url)
        .json(&json!({"model": model, "input": input}))
        .send()
        .await
        .with_context(|| format!("Failed to POST {url}"))?;
    if !response.status().is_success() {
        bail!("Embeddings request returned HTTP {}", response.status());
    }
    let payload: Value = response.json().await.context("Invalid embeddings JSON")?;
    let end = Instant::now();
    let tokens = payload
        .pointer("/usage/total_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let dimensions = payload
        .pointer("/data/0/embedding")
        .and_then(Value::as_array)
        .map(|values| values.len())
        .unwrap_or(0);
    Ok(SmokeTestResult {
        model: model.to_string(),
        ttft_ms: None,
        tpot_ms: None,
        tokens,
        total_ms: end.saturating_duration_since(started).as_secs_f64() * 1000.0,
        output_preview: format!("embedding ({dimensions} dims)"),
        finish_reason: Some("completed".to_string()),
    })
}

/// Resolve a Ready backing Pod for a Service via EndpointSlice, then
/// Endpoints, then the Service selector as a last resort.
pub async fn resolve_service_pod(
    client: &Client,
    namespace: &str,
    service: &str,
) -> Result<String> {
    use k8s_openapi::api::core::v1::{Endpoints, Service};
    use k8s_openapi::api::discovery::v1::EndpointSlice;
    use kube::api::ListParams;

    let slices: Api<EndpointSlice> = Api::namespaced(client.clone(), namespace);
    if let Ok(list) = slices
        .list(&ListParams::default().labels(&format!("kubernetes.io/service-name={service}")))
        .await
    {
        for slice in list.items {
            for endpoint in slice.endpoints {
                if endpoint.conditions.as_ref().and_then(|c| c.ready) == Some(false) {
                    continue;
                }
                if let Some(name) = endpoint
                    .target_ref
                    .as_ref()
                    .and_then(|target| target.name.clone())
                {
                    return Ok(name);
                }
            }
        }
    }

    let endpoints: Api<Endpoints> = Api::namespaced(client.clone(), namespace);
    if let Ok(endpoints) = endpoints.get(service).await {
        for subset in endpoints.subsets.unwrap_or_default() {
            for address in subset.addresses.unwrap_or_default() {
                if let Some(name) = address.target_ref.and_then(|target| target.name) {
                    return Ok(name);
                }
            }
        }
    }

    let services: Api<Service> = Api::namespaced(client.clone(), namespace);
    let service_object = services.get(service).await?;
    let selector = service_object
        .spec
        .and_then(|spec| spec.selector)
        .map(|selector| {
            selector
                .into_iter()
                .map(|(key, value)| format!("{key}={value}"))
                .collect::<Vec<_>>()
                .join(",")
        })
        .filter(|selector| !selector.is_empty())
        .ok_or_else(|| anyhow!("Service {namespace}/{service} has no ready backing pods"))?;
    let pods: Api<k8s_openapi::api::core::v1::Pod> = Api::namespaced(client.clone(), namespace);
    let list = pods.list(&ListParams::default().labels(&selector)).await?;
    list.items
        .into_iter()
        .find(|pod| {
            pod.status
                .as_ref()
                .and_then(|status| status.phase.as_deref())
                == Some("Running")
        })
        .and_then(|pod| pod.metadata.name)
        .ok_or_else(|| anyhow!("Service {namespace}/{service} has no running backing pods"))
}

/// Ephemeral port-forward + model discovery; dropping the session closes the
/// listener immediately.
pub struct SmokeTestSession {
    pub guard: PortForwardGuard,
    pub base_url: String,
    pub models: Vec<String>,
}

pub async fn open_smoke_session(
    client: Client,
    namespace: &str,
    pod: &str,
    api_port: u16,
    timeout: Duration,
) -> Result<SmokeTestSession> {
    let guard = EphemeralPortForwarder::start(client, namespace, pod, api_port).await?;
    let base_url = format!("http://127.0.0.1:{}", guard.local_port());
    let models = match fetch_models(&base_url, timeout).await {
        Ok(models) => models,
        Err(_) => fetch_ollama_models(&base_url, timeout)
            .await
            .unwrap_or_default(),
    };
    Ok(SmokeTestSession {
        guard,
        base_url,
        models,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn sse_parser_computes_ttft_and_tpot_across_split_chunks() {
        let t0 = Instant::now();
        let mut accumulator = SseAccumulator::new(t0);
        let chunk1 = "data: {\"choices\":[{\"delta\":{\"content\":\"Hello\"}}]}\n\n";
        let chunk2 = "data: {\"choices\":[{\"delta\":{\"content\":\" wo";
        let chunk3 = "rld\"}}]}\n\n";
        accumulator.consume_chunk_at(chunk1, t0 + Duration::from_millis(100));
        accumulator.consume_chunk_at(chunk2, t0 + Duration::from_millis(200));
        accumulator.consume_chunk_at(chunk3, t0 + Duration::from_millis(250));
        accumulator.consume_chunk_at(
            "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"completion_tokens\":3}}\n\ndata: [DONE]\n\n",
            t0 + Duration::from_millis(400),
        );
        assert!(accumulator.is_done());
        let result = accumulator.result("llama3", t0 + Duration::from_millis(400));
        assert_eq!(result.output_preview, "Hello world");
        assert_eq!(result.finish_reason.as_deref(), Some("stop"));
        assert_eq!(result.tokens, 3);
        assert!((result.ttft_ms.unwrap() - 100.0).abs() < 0.01);
        assert!((result.tpot_ms.unwrap() - 150.0).abs() < 0.01);
        assert!((result.total_ms - 400.0).abs() < 0.01);
    }

    #[test]
    fn reasoning_content_counts_as_first_token() {
        let t0 = Instant::now();
        let mut accumulator = SseAccumulator::new(t0);
        accumulator.consume_chunk_at(
            "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"think\"}}]}\n\n",
            t0 + Duration::from_millis(50),
        );
        accumulator.consume_chunk_at(
            "data: {\"choices\":[{\"delta\":{\"content\":\"answer\"}}]}\n\n",
            t0 + Duration::from_millis(150),
        );
        let result = accumulator.result("m", t0 + Duration::from_millis(250));
        assert_eq!(result.tokens, 2);
        assert!((result.ttft_ms.unwrap() - 50.0).abs() < 0.01);
        assert!((result.tpot_ms.unwrap() - 200.0).abs() < 0.01);
    }

    #[tokio::test]
    async fn smoke_test_consumes_chunked_openai_sse_over_http() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = vec![0u8; 4096];
            let _ = socket.read(&mut request).await;
            let body = "data: {\"choices\":[{\"delta\":{\"content\":\"Hello\"}}]}\n\ndata: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"completion_tokens\":2}}\n\ndata: [DONE]\n\n";
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{:x}\r\n{}\r\n0\r\n\r\n",
                body.len(),
                body
            );
            socket.write_all(response.as_bytes()).await.unwrap();
        });
        let result = run_chat_smoke_test(
            &format!("http://{addr}"),
            "llama3",
            "Say hello",
            Some(8),
            Duration::from_secs(5),
        )
        .await
        .unwrap();
        server.await.unwrap();
        assert_eq!(result.model, "llama3");
        assert_eq!(result.output_preview, "Hello");
        assert_eq!(result.tokens, 2);
        assert!(result.ttft_ms.is_some());
        assert!(result.total_ms >= 0.0);
    }

    #[test]
    fn parses_model_list_and_ignores_malformed_sse() {
        let payload = json!({"data": [{"id": "llama3"}, {"id": "qwen2"}]});
        assert_eq!(parse_model_ids(&payload), vec!["llama3", "qwen2"]);

        let t0 = Instant::now();
        let mut accumulator = SseAccumulator::new(t0);
        accumulator.consume_chunk_at("data: {bad json}\n\n", t0);
        assert_eq!(accumulator.malformed_chunks(), 1);
    }
}

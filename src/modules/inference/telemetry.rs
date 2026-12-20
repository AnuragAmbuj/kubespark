use super::detector::InferenceEngine;
use crate::core::metrics_proxy::MetricSample;
use crate::core::ring_buffer::{CounterRateTracker, TimeSeriesRingBuffer};
use std::time::Instant;

#[derive(Clone, Debug, Default)]
pub struct InferenceMetrics {
    pub kv_cache_pct: Option<f32>,
    pub requests_running: Option<u64>,
    pub requests_waiting: Option<u64>,
    pub gen_tokens_per_sec: Option<f64>,
    pub history_kv_cache: TimeSeriesRingBuffer,
    pub history_tps: TimeSeriesRingBuffer,
}

#[derive(Clone, Debug, Default)]
pub struct InferenceTelemetryState {
    generation_tokens_counter: CounterRateTracker,
    request_success_counter: CounterRateTracker,
    sglang_generation_counter: CounterRateTracker,
    pending_previous: Option<(Instant, f64)>,
}

impl InferenceTelemetryState {
    pub fn reset(&mut self) {
        self.generation_tokens_counter.reset();
        self.request_success_counter.reset();
        self.sglang_generation_counter.reset();
        self.pending_previous = None;
    }
}

fn sum_samples(samples: &[MetricSample], name: &str) -> Option<f64> {
    let mut found = false;
    let mut total = 0.0;
    for sample in samples {
        if sample.name == name && sample.value.is_finite() {
            found = true;
            total += sample.value;
        }
    }
    found.then_some(total)
}

fn max_samples(samples: &[MetricSample], name: &str) -> Option<f64> {
    samples
        .iter()
        .filter(|sample| sample.name == name && sample.value.is_finite())
        .map(|sample| sample.value)
        .max_by(|a, b| a.total_cmp(b))
}

fn fraction_to_pct(value: f64) -> f32 {
    let pct = if value <= 1.0 { value * 100.0 } else { value };
    pct.clamp(0.0, 100.0) as f32
}

fn sum_as_u64(value: Option<f64>) -> Option<u64> {
    value
        .filter(|value| value.is_finite() && *value >= 0.0)
        .map(|value| value.round() as u64)
}

/// Normalize a single scrape into engine-independent inference metrics and
/// append the current values to the fixed-capacity ring buffers.
pub fn update_inference_metrics(
    engine: InferenceEngine,
    samples: &[MetricSample],
    now: Instant,
    state: &mut InferenceTelemetryState,
    metrics: &mut InferenceMetrics,
) {
    match engine {
        InferenceEngine::Vllm => {
            let kv = max_samples(samples, "vllm:kv_cache_usage_perc")
                .or_else(|| max_samples(samples, "vllm:gpu_cache_usage_perc"))
                .map(fraction_to_pct);
            metrics.kv_cache_pct = kv;
            metrics.requests_running =
                sum_as_u64(sum_samples(samples, "vllm:num_requests_running"));
            metrics.requests_waiting =
                sum_as_u64(sum_samples(samples, "vllm:num_requests_waiting"));
            metrics.gen_tokens_per_sec = sum_samples(samples, "vllm:generation_tokens_total")
                .and_then(|total| state.generation_tokens_counter.observe(now, total));
        }
        InferenceEngine::Sglang => {
            metrics.kv_cache_pct = max_samples(samples, "sglang:token_usage").map(fraction_to_pct);
            metrics.requests_running = sum_as_u64(sum_samples(samples, "sglang:num_running_reqs"));
            metrics.requests_waiting = sum_as_u64(sum_samples(samples, "sglang:num_queue_reqs"));
            metrics.gen_tokens_per_sec = sum_samples(samples, "sglang:gen_throughput")
                .filter(|value| value.is_finite())
                .or_else(|| {
                    sum_samples(samples, "sglang:generation_tokens_total")
                        .and_then(|total| state.sglang_generation_counter.observe(now, total))
                });
        }
        InferenceEngine::Triton => {
            metrics.kv_cache_pct = None;
            metrics.requests_running = None;
            let pending = sum_samples(samples, "nv_inference_pending_request_count");
            metrics.requests_waiting = sum_as_u64(pending);
            metrics.gen_tokens_per_sec = sum_samples(samples, "nv_inference_request_success")
                .and_then(|total| state.request_success_counter.observe(now, total));
            state.pending_previous = pending.map(|value| (now, value));
        }
        InferenceEngine::Tgi | InferenceEngine::Ollama => {
            metrics.kv_cache_pct = None;
            metrics.requests_running = None;
            metrics.requests_waiting = None;
            metrics.gen_tokens_per_sec = None;
        }
    }

    if let Some(kv) = metrics.kv_cache_pct {
        metrics.history_kv_cache.push(now, f64::from(kv));
    }
    if let Some(tps) = metrics.gen_tokens_per_sec {
        metrics.history_tps.push(now, tps);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::observability::prometheus::parse_prometheus_text;
    use std::time::Duration;

    const VLLM_V1: &str = r#"
vllm:kv_cache_usage_perc{model_name="llama"} 0.42
vllm:num_requests_running{model_name="llama"} 7
vllm:num_requests_waiting{model_name="llama"} 2
vllm:generation_tokens_total{model_name="llama"} 1200
"#;

    const VLLM_V0: &str = r#"
vllm:gpu_cache_usage_perc 0.25
vllm:num_requests_running 1
vllm:num_requests_waiting 0
vllm:generation_tokens_total 50
"#;

    const SGLANG: &str = r#"
sglang:token_usage 0.7
sglang:num_running_reqs 4
sglang:num_queue_reqs 1
sglang:gen_throughput 155.5
"#;

    const TRITON: &str = r#"
nv_inference_pending_request_count{model="m"} 3
nv_inference_request_success{model="m"} 900
"#;

    #[test]
    fn extracts_vllm_v1_metrics_and_tracks_token_rate() {
        let t0 = Instant::now();
        let mut state = InferenceTelemetryState::default();
        let mut metrics = InferenceMetrics::default();
        update_inference_metrics(
            InferenceEngine::Vllm,
            &parse_prometheus_text(VLLM_V1),
            t0,
            &mut state,
            &mut metrics,
        );
        assert_eq!(metrics.kv_cache_pct, Some(42.0));
        assert_eq!(metrics.requests_running, Some(7));
        assert_eq!(metrics.requests_waiting, Some(2));
        assert_eq!(metrics.gen_tokens_per_sec, None);

        let t1 = t0 + Duration::from_secs(10);
        update_inference_metrics(
            InferenceEngine::Vllm,
            &parse_prometheus_text("vllm:generation_tokens_total 1400\n"),
            t1,
            &mut state,
            &mut metrics,
        );
        assert_eq!(metrics.gen_tokens_per_sec, Some(20.0));
        assert_eq!(metrics.history_kv_cache.len(), 1);
        assert_eq!(metrics.history_tps.len(), 1);
    }

    #[test]
    fn vllm_v0_fallback_metric_is_supported() {
        let mut state = InferenceTelemetryState::default();
        let mut metrics = InferenceMetrics::default();
        update_inference_metrics(
            InferenceEngine::Vllm,
            &parse_prometheus_text(VLLM_V0),
            Instant::now(),
            &mut state,
            &mut metrics,
        );
        assert_eq!(metrics.kv_cache_pct, Some(25.0));
        assert_eq!(metrics.requests_running, Some(1));
    }

    #[test]
    fn extracts_sglang_metrics() {
        let t0 = Instant::now();
        let mut state = InferenceTelemetryState::default();
        let mut metrics = InferenceMetrics::default();
        update_inference_metrics(
            InferenceEngine::Sglang,
            &parse_prometheus_text(SGLANG),
            t0,
            &mut state,
            &mut metrics,
        );
        assert_eq!(metrics.kv_cache_pct, Some(70.0));
        assert_eq!(metrics.requests_running, Some(4));
        assert_eq!(metrics.requests_waiting, Some(1));
        assert_eq!(metrics.gen_tokens_per_sec, Some(155.5));
    }

    #[test]
    fn extracts_triton_metrics_and_handles_counter_reset() {
        let t0 = Instant::now();
        let mut state = InferenceTelemetryState::default();
        let mut metrics = InferenceMetrics::default();
        update_inference_metrics(
            InferenceEngine::Triton,
            &parse_prometheus_text(TRITON),
            t0,
            &mut state,
            &mut metrics,
        );
        assert_eq!(metrics.requests_waiting, Some(3));
        assert_eq!(metrics.gen_tokens_per_sec, None);

        let t1 = t0 + Duration::from_secs(10);
        update_inference_metrics(
            InferenceEngine::Triton,
            &parse_prometheus_text(
                "nv_inference_pending_request_count 1\nnv_inference_request_success 1000\n",
            ),
            t1,
            &mut state,
            &mut metrics,
        );
        assert_eq!(metrics.requests_waiting, Some(1));
        assert_eq!(metrics.gen_tokens_per_sec, Some(10.0));

        // Counter reset: new value is treated as delta since restart.
        let t2 = t1 + Duration::from_secs(5);
        update_inference_metrics(
            InferenceEngine::Triton,
            &parse_prometheus_text(
                "nv_inference_pending_request_count 0\nnv_inference_request_success 25\n",
            ),
            t2,
            &mut state,
            &mut metrics,
        );
        assert_eq!(metrics.gen_tokens_per_sec, Some(5.0));
    }
}

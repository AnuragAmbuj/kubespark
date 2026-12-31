//! Observability Hub: discovered telemetry backends, distributed trace waterfall models,
//! and local loopback OTLP sink configuration (127.0.0.1:4317 gRPC / 127.0.0.1:4318 HTTP).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OtlpSinkConfig {
    pub enabled: bool,
    pub grpc_addr: String,
    pub http_addr: String,
    pub max_memory_mb: u32,
}

impl Default for OtlpSinkConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            grpc_addr: "127.0.0.1:4317".to_string(),
            http_addr: "127.0.0.1:4318".to_string(),
            max_memory_mb: 64,
        }
    }
}

impl OtlpSinkConfig {
    /// Ensures the local OTLP sink never binds to a non-loopback interface.
    pub fn is_loopback_only(&self) -> bool {
        let check = |addr: &str| {
            addr.starts_with("127.0.0.1:")
                || addr.starts_with("localhost:")
                || addr.starts_with("[::1]:")
        };
        check(&self.grpc_addr) && check(&self.http_addr)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceSpan {
    pub span_id: String,
    pub parent_id: Option<String>,
    pub service: String,
    pub operation: String,
    pub start_offset_ms: f64,
    pub duration_ms: f64,
    pub is_error: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceSummary {
    pub trace_id: String,
    pub root_service: String,
    pub root_operation: String,
    pub total_duration_ms: f64,
    pub span_count: usize,
    pub status: String,
    pub age: String,
    pub spans: Vec<TraceSpan>,
}

/// Computes normalized `(left_pct, width_pct)` bar geometry for rendering a span waterfall.
pub fn span_bar_geometry(span: &TraceSpan, total_duration_ms: f64) -> (f32, f32) {
    let total = total_duration_ms.max(0.001);
    let left = ((span.start_offset_ms / total) * 100.0).clamp(0.0, 99.0) as f32;
    let width = ((span.duration_ms / total) * 100.0).clamp(1.0, 100.0 - left as f64) as f32;
    (left, width)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn otlp_sink_defaults_to_loopback_only() {
        let cfg = OtlpSinkConfig::default();
        assert!(cfg.is_loopback_only());
        let unsafe_cfg = OtlpSinkConfig {
            grpc_addr: "0.0.0.0:4317".to_string(),
            ..cfg
        };
        assert!(!unsafe_cfg.is_loopback_only());
    }

    #[test]
    fn span_waterfall_geometry_clamps_to_bounds() {
        let span = TraceSpan {
            span_id: "s1".to_string(),
            parent_id: None,
            service: "api-gateway".to_string(),
            operation: "POST /checkout".to_string(),
            start_offset_ms: 50.0,
            duration_ms: 100.0,
            is_error: false,
        };
        let (left, width) = span_bar_geometry(&span, 200.0);
        assert!((left - 25.0).abs() < 0.01);
        assert!((width - 50.0).abs() < 0.01);
    }
}

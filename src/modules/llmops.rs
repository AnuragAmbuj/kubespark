//! LLMOps Console: model/LoRA adapter inventory, KV-cache & token cost metrics,
//! eval suite progress, and traffic routing validation.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelDeployment {
    pub name: String,
    pub is_adapter: bool,
    pub kv_cache_pct: Option<u8>,
    pub cost_per_1m_usd: f64,
    pub routing_label: String,
    pub routing_weight_pct: u8,
    pub eval_score_pct: f32,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalSuiteMetric {
    pub name: String,
    pub passed: u32,
    pub total: u32,
}

impl EvalSuiteMetric {
    pub fn pct(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            (self.passed as f32 / self.total as f32) * 100.0
        }
    }
}

/// Ensures primary + canary traffic routing weights total 100%.
pub fn validate_routing_weights(weights: &[u8]) -> Result<(), String> {
    let total: u32 = weights.iter().map(|w| *w as u32).sum();
    if total == 100 {
        Ok(())
    } else {
        Err(format!("Routing weights must sum to 100% (got {total}%)"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_routing_weight_sum() {
        assert!(validate_routing_weights(&[80, 20]).is_ok());
        assert!(validate_routing_weights(&[70, 20]).is_err());
    }
}

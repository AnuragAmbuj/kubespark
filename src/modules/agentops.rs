//! Agent Observability (AgentOps): agent run summaries, tool-call span waterfalls,
//! token cost tracking, and loop/cost guardrail rules with mandatory PII/Secret masking.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentGuardrailRule {
    pub max_tool_repeats: u32,
    pub max_cost_per_run_usd: f64,
    /// Mandatory redaction of prompts/PII/Secrets in local DVR snapshots.
    pub auto_mask_pii: bool,
}

impl Default for AgentGuardrailRule {
    fn default() -> Self {
        Self {
            max_tool_repeats: 2,
            max_cost_per_run_usd: 0.50,
            auto_mask_pii: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentStep {
    pub name: String,
    pub kind: String,
    pub duration_ms: f64,
    pub tokens: u32,
    pub is_error: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentRun {
    pub agent: String,
    pub run_id: String,
    pub steps: Vec<AgentStep>,
    pub total_tokens: u32,
    pub cost_usd: f64,
    pub latency_secs: f64,
    pub status: String,
}

/// Detects consecutive identical tool calls that violate `max_tool_repeats`.
pub fn detect_tool_loop(steps: &[AgentStep], max_repeats: u32) -> Option<String> {
    if max_repeats == 0 {
        return None;
    }
    let mut prev = "";
    let mut streak = 0u32;
    for step in steps {
        if step.kind != "tool" {
            continue;
        }
        if step.name == prev {
            streak += 1;
            if streak >= max_repeats {
                return Some(step.name.clone());
            }
        } else {
            prev = &step.name;
            streak = 1;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_consecutive_tool_retry_loop() {
        let steps = vec![
            AgentStep {
                name: "search_docs".to_string(),
                kind: "tool".to_string(),
                duration_ms: 120.0,
                tokens: 0,
                is_error: false,
            },
            AgentStep {
                name: "sql_query".to_string(),
                kind: "tool".to_string(),
                duration_ms: 820.0,
                tokens: 0,
                is_error: false,
            },
            AgentStep {
                name: "sql_query".to_string(),
                kind: "tool".to_string(),
                duration_ms: 1200.0,
                tokens: 0,
                is_error: true,
            },
        ];
        assert_eq!(detect_tool_loop(&steps, 2).as_deref(), Some("sql_query"));
        assert_eq!(detect_tool_loop(&steps, 3), None);
    }
}

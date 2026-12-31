//! Data Pipelines (Airflow / Dagster / Spark / Flink) and MLOps Model Registry.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataPipeline {
    pub name: String,
    pub engine: String,
    pub last_run: String,
    pub lag_or_sla: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackfillRequest {
    pub pipeline: String,
    pub date_range: String,
    pub concurrency: u32,
    pub dry_run_first: bool,
}

impl BackfillRequest {
    pub fn validate(&self) -> Result<(), String> {
        if self.pipeline.trim().is_empty() {
            return Err("Pipeline name is required".to_string());
        }
        if self.concurrency == 0 || self.concurrency > 64 {
            return Err("Concurrency must be between 1 and 64".to_string());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegisteredModel {
    pub name: String,
    pub version: String,
    pub stage: String,
    pub eval_score: String,
    pub gpu_cost_usd: f64,
    pub lineage_or_drift: String,
    pub has_drift_alert: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_backfill_concurrency() {
        let ok = BackfillRequest {
            pipeline: "orders_etl_hourly".to_string(),
            date_range: "2026-12-30..2026-12-31".to_string(),
            concurrency: 4,
            dry_run_first: true,
        };
        assert!(ok.validate().is_ok());

        let bad = BackfillRequest {
            concurrency: 0,
            ..ok
        };
        assert!(bad.validate().is_err());
    }
}

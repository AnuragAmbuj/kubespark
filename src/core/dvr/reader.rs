use super::schema::open_reader_connection;
use super::{DvrEvent, LogErrorBucket, MetricSample};
use crate::kubernetes::ResourceItem;
use anyhow::{Context, Result};
use rusqlite::Connection;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const READ_POOL_MAX: usize = 4;

#[derive(Debug, Clone)]
pub struct StoredResource {
    pub uid: String,
    pub kind: String,
    pub namespace: String,
    pub name: String,
    pub valid_from_ms: i64,
    pub valid_to_ms: Option<i64>,
    pub item: ResourceItem,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DvrBounds {
    pub oldest_ms: Option<i64>,
    pub newest_ms: Option<i64>,
}

impl DvrBounds {
    pub fn has_history(&self) -> bool {
        self.oldest_ms.is_some() && self.newest_ms.is_some()
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct UsageStats {
    pub samples: usize,
    pub peak_cpu_m: Option<i64>,
    pub p95_cpu_m: Option<i64>,
    pub peak_mem_bytes: Option<i64>,
    pub p95_mem_bytes: Option<i64>,
    pub peak_gpu_util_pct: Option<f64>,
}

struct ReadPool {
    path: PathBuf,
    connections: Mutex<Vec<Connection>>,
    max: usize,
}

impl ReadPool {
    fn new(path: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
            connections: Mutex::new(Vec::new()),
            max: READ_POOL_MAX,
        }
    }

    fn with_connection<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let pooled = self.connections.lock().ok().and_then(|mut pool| pool.pop());
        let created = match pooled {
            Some(conn) => Some(conn),
            None => Some(open_reader_connection(&self.path)?),
        };
        let conn = created.context("Could not open DVR read connection")?;
        let result = f(&conn);
        if let Ok(mut pool) = self.connections.lock() {
            if pool.len() < self.max {
                pool.push(conn);
            }
        }
        result
    }
}

#[derive(Clone)]
pub struct DvrReader {
    pool: Arc<ReadPool>,
}

impl DvrReader {
    pub fn open(path: &Path) -> Result<Self> {
        let reader = Self {
            pool: Arc::new(ReadPool::new(path)),
        };
        // Validate the file and schema eagerly so callers fail fast.
        reader.pool.with_connection(|conn| {
            conn.query_row("SELECT count(*) FROM sqlite_master WHERE type='table' AND name='resource_versions'", [], |row| row.get::<_, i64>(0))
                .context("DVR schema not initialized")?;
            Ok(())
        })?;
        Ok(reader)
    }

    /// Reconstruct resources valid at the timestamp T using the temporal
    /// validity interval [valid_from_ms, valid_to_ms).
    pub fn state_at(
        &self,
        kind: Option<&str>,
        namespace: Option<&str>,
        ts_ms: i64,
    ) -> Result<Vec<StoredResource>> {
        self.pool.with_connection(|conn| {
            let mut stmt = conn.prepare_cached(
                "SELECT uid, kind, namespace, name, valid_from_ms, valid_to_ms, payload_zstd
                 FROM resource_versions
                 WHERE (?1 IS NULL OR kind = ?1)
                   AND (?2 IS NULL OR namespace = ?2)
                   AND valid_from_ms <= ?3
                   AND (valid_to_ms IS NULL OR valid_to_ms > ?3)
                 ORDER BY namespace, name",
            )?;
            let rows = stmt.query_map(rusqlite::params![kind, namespace, ts_ms], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, Option<i64>>(5)?,
                    row.get::<_, Vec<u8>>(6)?,
                ))
            })?;
            let mut resources = Vec::new();
            for row in rows {
                let (uid, kind, namespace, name, valid_from_ms, valid_to_ms, payload) = row?;
                let decoded = zstd::decode_all(&payload[..])
                    .context("Failed to decompress DVR resource payload")?;
                let item: ResourceItem = serde_json::from_slice(&decoded)
                    .context("Failed to deserialize DVR resource payload")?;
                resources.push(StoredResource {
                    uid,
                    kind,
                    namespace,
                    name,
                    valid_from_ms,
                    valid_to_ms,
                    item,
                });
            }
            Ok(resources)
        })
    }

    pub fn events_between(
        &self,
        start_ms: i64,
        end_ms: i64,
        min_severity: i64,
    ) -> Result<Vec<DvrEvent>> {
        self.pool.with_connection(|conn| {
            let mut stmt = conn.prepare_cached(
                "SELECT ts_ms, severity, kind, namespace, name, uid, reason, message
                 FROM dvr_events
                 WHERE ts_ms >= ?1 AND ts_ms <= ?2 AND severity >= ?3
                 ORDER BY ts_ms ASC",
            )?;
            let rows =
                stmt.query_map(rusqlite::params![start_ms, end_ms, min_severity], |row| {
                    Ok(DvrEvent {
                        ts_ms: row.get(0)?,
                        severity: row.get(1)?,
                        kind: row.get(2)?,
                        namespace: row.get(3)?,
                        name: row.get(4)?,
                        uid: row.get(5)?,
                        reason: row.get(6)?,
                        message: row.get(7)?,
                    })
                })?;
            let mut events = Vec::new();
            for row in rows {
                events.push(row?);
            }
            Ok(events)
        })
    }

    pub fn incidents_between(&self, start_ms: i64, end_ms: i64) -> Result<Vec<DvrEvent>> {
        self.events_between(start_ms, end_ms, 1)
    }

    pub fn gaps_between(&self, start_ms: i64, end_ms: i64) -> Result<Vec<(i64, i64)>> {
        self.pool.with_connection(|conn| {
            let mut stmt = conn.prepare_cached(
                "SELECT gap_start_ms, gap_end_ms FROM recording_gaps
                 WHERE gap_end_ms >= ?1 AND gap_start_ms <= ?2
                 ORDER BY gap_start_ms ASC",
            )?;
            let rows = stmt.query_map(rusqlite::params![start_ms, end_ms], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
            })?;
            let mut gaps = Vec::new();
            for row in rows {
                gaps.push(row?);
            }
            Ok(gaps)
        })
    }

    pub fn bounds(&self) -> Result<DvrBounds> {
        self.pool.with_connection(|conn| {
            let row = conn.query_row(
                "SELECT MIN(ts), MAX(ts) FROM (
                    SELECT valid_from_ms AS ts FROM resource_versions
                    UNION ALL SELECT valid_to_ms FROM resource_versions WHERE valid_to_ms IS NOT NULL
                    UNION ALL SELECT ts_ms FROM dvr_events
                    UNION ALL SELECT ts_ms FROM metric_samples
                    UNION ALL SELECT gap_start_ms FROM recording_gaps
                    UNION ALL SELECT gap_end_ms FROM recording_gaps
                    UNION ALL SELECT bucket_ts_ms FROM log_error_buckets
                 )",
                [],
                |row| Ok(DvrBounds {
                    oldest_ms: row.get(0)?,
                    newest_ms: row.get(1)?,
                }),
            )?;
            Ok(row)
        })
    }

    pub fn metrics_between(
        &self,
        uid: Option<&str>,
        start_ms: i64,
        end_ms: i64,
    ) -> Result<Vec<MetricSample>> {
        self.pool.with_connection(|conn| {
            let mut stmt = conn.prepare_cached(
                "SELECT ts_ms, uid, cpu_m, mem_bytes, gpu_util_pct, vram_bytes, cost_cents_hr
                 FROM metric_samples
                 WHERE (?1 IS NULL OR uid = ?1)
                   AND ts_ms >= ?2 AND ts_ms <= ?3
                 ORDER BY ts_ms ASC",
            )?;
            let rows = stmt.query_map(rusqlite::params![uid, start_ms, end_ms], |row| {
                Ok(MetricSample {
                    ts_ms: row.get(0)?,
                    uid: row.get(1)?,
                    cpu_m: row.get(2)?,
                    mem_bytes: row.get(3)?,
                    gpu_util_pct: row.get(4)?,
                    vram_bytes: row.get(5)?,
                    cost_cents_hr: row.get(6)?,
                })
            })?;
            let mut samples = Vec::new();
            for row in rows {
                samples.push(row?);
            }
            Ok(samples)
        })
    }

    pub fn usage_stats(&self, uid: &str, window_ms: i64, now_ms: i64) -> Result<UsageStats> {
        let start = now_ms.saturating_sub(window_ms);
        let samples = self.metrics_between(Some(uid), start, now_ms)?;
        let mut cpu: Vec<i64> = samples.iter().filter_map(|s| s.cpu_m).collect();
        let mut mem: Vec<i64> = samples.iter().filter_map(|s| s.mem_bytes).collect();
        cpu.sort_unstable();
        mem.sort_unstable();
        let p95 = |values: &[i64]| -> Option<i64> {
            if values.is_empty() {
                return None;
            }
            let rank = ((values.len() as f64 * 0.95).ceil() as usize)
                .saturating_sub(1)
                .min(values.len() - 1);
            Some(values[rank])
        };
        Ok(UsageStats {
            samples: samples.len(),
            peak_cpu_m: cpu.last().copied(),
            p95_cpu_m: p95(&cpu),
            peak_mem_bytes: mem.last().copied(),
            p95_mem_bytes: p95(&mem),
            peak_gpu_util_pct: samples
                .iter()
                .filter_map(|s| s.gpu_util_pct)
                .max_by(|a, b| a.total_cmp(b)),
        })
    }

    pub fn log_error_buckets_between(
        &self,
        start_ms: i64,
        end_ms: i64,
    ) -> Result<Vec<LogErrorBucket>> {
        self.pool.with_connection(|conn| {
            let mut stmt = conn.prepare_cached(
                "SELECT bucket_ts_ms, uid, error_count, samples_json
                 FROM log_error_buckets
                 WHERE bucket_ts_ms >= ?1 AND bucket_ts_ms <= ?2
                 ORDER BY bucket_ts_ms ASC",
            )?;
            let rows = stmt.query_map(rusqlite::params![start_ms, end_ms], |row| {
                let samples_json: String = row.get(3)?;
                let samples: Vec<String> = serde_json::from_str(&samples_json).unwrap_or_default();
                Ok(LogErrorBucket {
                    bucket_ts_ms: row.get(0)?,
                    uid: row.get(1)?,
                    error_count: row.get(2)?,
                    samples,
                })
            })?;
            let mut buckets = Vec::new();
            for row in rows {
                buckets.push(row?);
            }
            Ok(buckets)
        })
    }

    /// Mirrors the PRD's temporal query for callers that only need raw JSON.
    pub fn raw_state_at(
        &self,
        kind: Option<&str>,
        namespace: Option<&str>,
        ts_ms: i64,
    ) -> Result<Vec<serde_json::Value>> {
        Ok(self
            .state_at(kind, namespace, ts_ms)?
            .into_iter()
            .map(|stored| stored.item.metadata)
            .collect())
    }
}

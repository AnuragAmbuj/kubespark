use super::redact::redact_resource_item;
use super::schema::open_writer_connection;
use super::{context_db_path, context_key, DvrEvent, DvrReader, LogErrorBucket, MetricSample};
use crate::kubernetes::ResourceItem;
use crate::settings::DvrSettings;
use anyhow::{Context, Result};
use crossbeam_channel::{bounded, RecvTimeoutError, Sender};
use rusqlite::{params, Connection};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const QUEUE_CAPACITY: usize = 2048;
const BATCH_ITEMS: usize = 250;
const BATCH_INTERVAL: Duration = Duration::from_millis(1000);
const PRUNE_INTERVAL: Duration = Duration::from_secs(60);
const GAP_THRESHOLD_MS: i64 = 15_000;

enum WriterMsg {
    Resource {
        ts_ms: i64,
        item: ResourceItem,
        deleted: bool,
    },
    Event {
        event: DvrEvent,
    },
    Metrics {
        samples: Vec<MetricSample>,
    },
    LogErrors {
        buckets: Vec<LogErrorBucket>,
    },
    Tick {
        ts_ms: i64,
    },
    Flush {
        ack: Sender<Result<(), String>>,
    },
    Clear {
        ack: Sender<Result<(), String>>,
    },
    PruneNow {
        now_ms: i64,
        ack: Sender<Result<(), String>>,
    },
    Shutdown,
}

struct SharedFlags {
    paused: AtomicBool,
    disk_error: AtomicBool,
    last_error: RwLock<Option<String>>,
}

impl SharedFlags {
    fn set_error(&self, error: impl Into<String>) {
        let error = error.into();
        if let Ok(mut guard) = self.last_error.write() {
            *guard = Some(error);
        }
        self.disk_error.store(true, Ordering::SeqCst);
    }
}

struct WriterInner {
    tx: Sender<WriterMsg>,
    flags: Arc<SharedFlags>,
    path: PathBuf,
    context_key: String,
    thread: Mutex<Option<JoinHandle<()>>>,
}

#[derive(Clone)]
pub struct DvrHandle {
    inner: Arc<WriterInner>,
}

#[derive(Debug, Clone)]
pub struct DvrStatus {
    pub paused: bool,
    pub disk_error: bool,
    pub last_error: Option<String>,
    pub path: PathBuf,
    pub context_key: String,
}

impl DvrHandle {
    pub fn open(context_name: &str, config: &DvrSettings) -> Result<Self> {
        let path = context_db_path(context_name);
        Self::open_at(&path, config, context_key(context_name))
    }

    pub fn open_at(path: &Path, config: &DvrSettings, key: impl Into<String>) -> Result<Self> {
        let conn = open_writer_connection(path)?;
        let flags = Arc::new(SharedFlags {
            paused: AtomicBool::new(!config.enabled),
            disk_error: AtomicBool::new(false),
            last_error: RwLock::new(None),
        });
        let config = config.clone();
        let path_buf = path.to_path_buf();
        let thread_flags = flags.clone();
        let (tx, rx) = bounded::<WriterMsg>(QUEUE_CAPACITY);
        let thread = std::thread::Builder::new()
            .name("kubespark-dvr-writer".to_string())
            .spawn(move || {
                writer_loop(conn, rx, &config, &thread_flags);
            })
            .context("Failed to spawn DVR writer thread")?;
        Ok(Self {
            inner: Arc::new(WriterInner {
                tx,
                flags,
                path: path_buf,
                context_key: key.into(),
                thread: Mutex::new(Some(thread)),
            }),
        })
    }

    pub fn path(&self) -> &Path {
        &self.inner.path
    }

    pub fn reader(&self) -> Result<DvrReader> {
        DvrReader::open(&self.inner.path)
    }

    pub fn status(&self) -> DvrStatus {
        DvrStatus {
            paused: self.inner.flags.paused.load(Ordering::SeqCst)
                || self.inner.flags.disk_error.load(Ordering::SeqCst),
            disk_error: self.inner.flags.disk_error.load(Ordering::SeqCst),
            last_error: self
                .inner
                .flags
                .last_error
                .read()
                .ok()
                .and_then(|guard| guard.clone()),
            path: self.inner.path.clone(),
            context_key: self.inner.context_key.clone(),
        }
    }

    pub fn set_paused(&self, paused: bool) {
        self.inner.flags.paused.store(paused, Ordering::SeqCst);
        if !paused {
            self.inner.flags.disk_error.store(false, Ordering::SeqCst);
            if let Ok(mut guard) = self.inner.flags.last_error.write() {
                *guard = None;
            }
        }
    }

    pub fn is_paused(&self) -> bool {
        self.inner.flags.paused.load(Ordering::SeqCst)
    }

    fn enqueue(&self, message: WriterMsg) {
        if self.inner.flags.paused.load(Ordering::SeqCst)
            || self.inner.flags.disk_error.load(Ordering::SeqCst)
        {
            return;
        }
        // Never block the UI thread or an async watcher. If the bounded queue is
        // saturated we drop the newest sample rather than stall live browsing.
        let _ = self.inner.tx.try_send(message);
    }

    pub fn record_resource_at(&self, item: ResourceItem, ts_ms: i64) {
        self.enqueue(WriterMsg::Resource {
            ts_ms,
            item,
            deleted: false,
        });
    }

    pub fn record_resource(&self, item: ResourceItem) {
        self.record_resource_at(item, super::now_ms());
    }

    pub fn record_deletion_at(&self, item: ResourceItem, ts_ms: i64) {
        self.enqueue(WriterMsg::Resource {
            ts_ms,
            item,
            deleted: true,
        });
    }

    pub fn record_deletion(&self, item: ResourceItem) {
        self.record_deletion_at(item, super::now_ms());
    }

    pub fn record_event_at(&self, event: DvrEvent) {
        self.enqueue(WriterMsg::Event { event });
    }

    pub fn record_event(&self, event: DvrEvent) {
        self.record_event_at(event);
    }

    pub fn record_metrics_at(&self, samples: Vec<MetricSample>) {
        if !samples.is_empty() {
            self.enqueue(WriterMsg::Metrics { samples });
        }
    }

    pub fn record_metrics(&self, samples: Vec<MetricSample>) {
        let ts = super::now_ms();
        let samples = samples
            .into_iter()
            .map(|mut sample| {
                if sample.ts_ms <= 0 {
                    sample.ts_ms = ts;
                }
                sample
            })
            .collect();
        self.record_metrics_at(samples);
    }

    pub fn record_log_errors_at(&self, buckets: Vec<LogErrorBucket>) {
        if !buckets.is_empty() {
            self.enqueue(WriterMsg::LogErrors { buckets });
        }
    }

    pub fn record_tick_at(&self, ts_ms: i64) {
        self.enqueue(WriterMsg::Tick { ts_ms });
    }

    pub fn record_tick(&self) {
        self.record_tick_at(super::now_ms());
    }

    pub fn flush(&self) -> Result<()> {
        let (ack, rx) = bounded(1);
        self.inner
            .tx
            .send(WriterMsg::Flush { ack })
            .context("DVR writer is not running")?;
        rx.recv_timeout(Duration::from_secs(10))
            .context("Timed out waiting for DVR flush")?
            .map_err(anyhow::Error::msg)
    }

    pub fn clear_history(&self) -> Result<()> {
        let (ack, rx) = bounded(1);
        self.inner
            .tx
            .send(WriterMsg::Clear { ack })
            .context("DVR writer is not running")?;
        rx.recv_timeout(Duration::from_secs(30))
            .context("Timed out waiting for DVR clear")?
            .map_err(anyhow::Error::msg)?;
        if let Ok(mut guard) = self.inner.flags.last_error.write() {
            *guard = None;
        }
        self.inner.flags.disk_error.store(false, Ordering::SeqCst);
        Ok(())
    }

    pub fn prune_now_at(&self, now_ms: i64) -> Result<()> {
        let (ack, rx) = bounded(1);
        self.inner
            .tx
            .send(WriterMsg::PruneNow { now_ms, ack })
            .context("DVR writer is not running")?;
        rx.recv_timeout(Duration::from_secs(30))
            .context("Timed out waiting for DVR prune")?
            .map_err(anyhow::Error::msg)
    }

    pub fn shutdown(&self) {
        let _ = self.inner.tx.send(WriterMsg::Shutdown);
        if let Ok(mut guard) = self.inner.thread.lock() {
            if let Some(handle) = guard.take() {
                let _ = handle.join();
            }
        }
    }
}

impl Drop for WriterInner {
    fn drop(&mut self) {
        let _ = self.tx.try_send(WriterMsg::Shutdown);
    }
}

#[derive(Clone)]
struct OpenVersion {
    hash: i64,
    valid_from_ms: i64,
    kind: String,
    namespace: String,
    name: String,
    payload_zstd: Vec<u8>,
}

fn load_open_versions(conn: &Connection) -> Result<HashMap<String, OpenVersion>> {
    let mut stmt = conn.prepare(
        "SELECT uid, content_hash, valid_from_ms, kind, namespace, name, payload_zstd
         FROM resource_versions WHERE valid_to_ms IS NULL",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            OpenVersion {
                hash: row.get(1)?,
                valid_from_ms: row.get(2)?,
                kind: row.get(3)?,
                namespace: row.get(4)?,
                name: row.get(5)?,
                payload_zstd: row.get(6)?,
            },
        ))
    })?;
    let mut map = HashMap::new();
    for row in rows {
        let (uid, version) = row?;
        map.insert(uid, version);
    }
    Ok(map)
}

fn writer_loop(
    mut conn: Connection,
    rx: crossbeam_channel::Receiver<WriterMsg>,
    config: &DvrSettings,
    flags: &SharedFlags,
) {
    let mut open_versions = match load_open_versions(&conn) {
        Ok(map) => map,
        Err(error) => {
            flags.set_error(format!("{error:#}"));
            HashMap::new()
        }
    };
    let mut batch: Vec<WriterMsg> = Vec::with_capacity(BATCH_ITEMS);
    let mut batch_started: Option<Instant> = None;
    let mut last_prune = Instant::now();
    let mut last_ts_ms: i64 = 0;

    loop {
        let timeout = if batch.is_empty() {
            Duration::from_secs(1)
        } else {
            let elapsed = batch_started.unwrap_or_else(Instant::now).elapsed();
            BATCH_INTERVAL.saturating_sub(elapsed)
        };

        match rx.recv_timeout(timeout) {
            Ok(WriterMsg::Flush { ack }) => {
                let result = flush_batch(
                    &mut conn,
                    &mut batch,
                    &mut open_versions,
                    &mut last_ts_ms,
                    flags,
                );
                let _ = ack.send(result.map_err(|error| format!("{error:#}")));
            }
            Ok(WriterMsg::Clear { ack }) => {
                let _ = flush_batch(
                    &mut conn,
                    &mut batch,
                    &mut open_versions,
                    &mut last_ts_ms,
                    flags,
                );
                let result = clear_database(&conn);
                if let Err(error) = &result {
                    flags.set_error(format!("{error:#}"));
                } else {
                    open_versions.clear();
                }
                let _ = ack.send(result.map_err(|error| format!("{error:#}")));
            }
            Ok(WriterMsg::PruneNow { now_ms, ack }) => {
                let result = prune_database(&conn, config, now_ms);
                if let Err(error) = &result {
                    flags.set_error(format!("{error:#}"));
                }
                let _ = ack.send(result.map_err(|error| format!("{error:#}")));
            }
            Ok(WriterMsg::Shutdown) => {
                let _ = flush_batch(
                    &mut conn,
                    &mut batch,
                    &mut open_versions,
                    &mut last_ts_ms,
                    flags,
                );
                break;
            }
            Ok(message) => {
                if batch.is_empty() {
                    batch_started = Some(Instant::now());
                }
                batch.push(message);
                if batch.len() >= BATCH_ITEMS {
                    let _ = flush_batch(
                        &mut conn,
                        &mut batch,
                        &mut open_versions,
                        &mut last_ts_ms,
                        flags,
                    );
                    batch_started = None;
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                if !batch.is_empty() {
                    let _ = flush_batch(
                        &mut conn,
                        &mut batch,
                        &mut open_versions,
                        &mut last_ts_ms,
                        flags,
                    );
                    batch_started = None;
                }
                if last_prune.elapsed() >= PRUNE_INTERVAL {
                    last_prune = Instant::now();
                    if !flags.disk_error.load(Ordering::SeqCst) {
                        if let Err(error) = prune_database(&conn, config, super::now_ms()) {
                            flags.set_error(format!("{error:#}"));
                        }
                    }
                }
            }
            Err(RecvTimeoutError::Disconnected) => {
                let _ = flush_batch(
                    &mut conn,
                    &mut batch,
                    &mut open_versions,
                    &mut last_ts_ms,
                    flags,
                );
                break;
            }
        }
    }
}

fn flush_batch(
    conn: &mut Connection,
    batch: &mut Vec<WriterMsg>,
    open_versions: &mut HashMap<String, OpenVersion>,
    last_ts_ms: &mut i64,
    flags: &SharedFlags,
) -> Result<()> {
    if batch.is_empty() {
        return Ok(());
    }
    if flags.disk_error.load(Ordering::SeqCst) {
        batch.clear();
        return Ok(());
    }
    let messages = std::mem::take(batch);
    let result = (|| -> Result<()> {
        let tx = conn.transaction()?;
        for message in messages {
            match message {
                WriterMsg::Resource {
                    ts_ms,
                    item,
                    deleted,
                } => {
                    observe_time(&tx, ts_ms, last_ts_ms, open_versions)?;
                    apply_resource(&tx, ts_ms, &item, deleted, open_versions)?;
                }
                WriterMsg::Event { event } => {
                    observe_time(&tx, event.ts_ms, last_ts_ms, open_versions)?;
                    tx.execute(
                        "INSERT INTO dvr_events (ts_ms, severity, kind, namespace, name, uid, reason, message)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                        params![
                            event.ts_ms,
                            event.severity,
                            event.kind,
                            event.namespace,
                            event.name,
                            event.uid,
                            event.reason,
                            event.message
                        ],
                    )?;
                }
                WriterMsg::Metrics { samples } => {
                    for sample in samples {
                        observe_time(&tx, sample.ts_ms, last_ts_ms, open_versions)?;
                        tx.execute(
                            "INSERT OR REPLACE INTO metric_samples
                             (ts_ms, uid, cpu_m, mem_bytes, gpu_util_pct, vram_bytes, cost_cents_hr)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                            params![
                                sample.ts_ms,
                                sample.uid,
                                sample.cpu_m,
                                sample.mem_bytes,
                                sample.gpu_util_pct,
                                sample.vram_bytes,
                                sample.cost_cents_hr
                            ],
                        )?;
                    }
                }
                WriterMsg::LogErrors { buckets } => {
                    for bucket in buckets {
                        observe_time(&tx, bucket.bucket_ts_ms, last_ts_ms, open_versions)?;
                        let samples: Vec<String> = bucket.samples.into_iter().take(3).collect();
                        let samples_json = serde_json::to_string(&samples)?;
                        tx.execute(
                            "INSERT OR REPLACE INTO log_error_buckets
                             (bucket_ts_ms, uid, error_count, samples_json)
                             VALUES (?1, ?2, ?3, ?4)",
                            params![
                                bucket.bucket_ts_ms,
                                bucket.uid,
                                bucket.error_count,
                                samples_json
                            ],
                        )?;
                    }
                }
                WriterMsg::Tick { ts_ms } => {
                    observe_time(&tx, ts_ms, last_ts_ms, open_versions)?;
                }
                WriterMsg::Flush { .. }
                | WriterMsg::Clear { .. }
                | WriterMsg::PruneNow { .. }
                | WriterMsg::Shutdown => {}
            }
        }
        tx.commit()?;
        Ok(())
    })();
    if let Err(error) = &result {
        flags.set_error(format!("{error:#}"));
    }
    result
}

fn observe_time(
    tx: &rusqlite::Transaction<'_>,
    ts_ms: i64,
    last_ts_ms: &mut i64,
    open_versions: &mut HashMap<String, OpenVersion>,
) -> Result<()> {
    if ts_ms <= 0 {
        return Ok(());
    }
    if *last_ts_ms <= 0 {
        *last_ts_ms = ts_ms;
        return Ok(());
    }
    if ts_ms > *last_ts_ms && ts_ms - *last_ts_ms > GAP_THRESHOLD_MS {
        let gap_start = *last_ts_ms;
        tx.execute(
            "INSERT INTO recording_gaps (gap_start_ms, gap_end_ms) VALUES (?1, ?2)",
            params![gap_start, ts_ms],
        )?;
        // Do not claim resources stayed unchanged across a sleep/disconnect gap:
        // close all open versions at the gap start, then re-open the last known
        // state at the gap end so continuity resumes without claiming anything
        // existed during the gap itself.
        let open_rows: Vec<(String, OpenVersion)> = open_versions.drain().collect();
        for (uid, version) in open_rows {
            tx.execute(
                "UPDATE resource_versions SET valid_to_ms = ?1
                 WHERE uid = ?2 AND valid_to_ms IS NULL AND valid_from_ms < ?1",
                params![gap_start, uid],
            )?;
            tx.execute(
                "UPDATE resource_versions SET valid_to_ms = ?1
                 WHERE uid = ?2 AND valid_to_ms IS NULL",
                params![gap_start, uid],
            )?;
            tx.execute(
                "INSERT INTO resource_versions
                 (uid, kind, namespace, name, valid_from_ms, valid_to_ms, content_hash, payload_zstd)
                 VALUES (?1, ?2, ?3, ?4, ?5, NULL, ?6, ?7)",
                params![
                    uid,
                    version.kind,
                    version.namespace,
                    version.name,
                    ts_ms,
                    version.hash,
                    version.payload_zstd
                ],
            )?;
            open_versions.insert(
                uid,
                OpenVersion {
                    valid_from_ms: ts_ms,
                    ..version
                },
            );
        }
    }
    if ts_ms > *last_ts_ms {
        *last_ts_ms = ts_ms;
    }
    Ok(())
}

fn apply_resource(
    tx: &rusqlite::Transaction<'_>,
    ts_ms: i64,
    item: &ResourceItem,
    deleted: bool,
    open_versions: &mut HashMap<String, OpenVersion>,
) -> Result<()> {
    let Some(redacted) = redact_resource_item(item) else {
        return Ok(());
    };
    let kind = format!("{:?}", redacted.kind);
    let namespace = redacted.namespace.clone().unwrap_or_default();
    let name = redacted.name.clone();
    let uid = redacted
        .metadata
        .pointer("/metadata/uid")
        .and_then(|value| value.as_str())
        .map(str::to_string)
        .unwrap_or_else(|| format!("{kind}:{namespace}:{name}"));

    if deleted {
        if let Some(open) = open_versions.remove(&uid) {
            let close_at = ts_ms.max(open.valid_from_ms.saturating_add(1));
            tx.execute(
                "UPDATE resource_versions SET valid_to_ms = ?1 WHERE uid = ?2 AND valid_to_ms IS NULL",
                params![close_at, uid],
            )?;
        }
        return Ok(());
    }

    let payload_bytes = serde_json::to_vec(&redacted)?;
    let content_hash = xxhash_rust::xxh64::xxh64(&payload_bytes, 0) as i64;
    let mut effective_ts = ts_ms;
    if let Some(open) = open_versions.get(&uid) {
        if open.hash == content_hash {
            return Ok(());
        }
        // If two meaningful states arrive in the same millisecond, bump the
        // boundary so intervals remain non-overlapping.
        if effective_ts <= open.valid_from_ms {
            effective_ts = open.valid_from_ms.saturating_add(1);
        }
        tx.execute(
            "UPDATE resource_versions SET valid_to_ms = ?1 WHERE uid = ?2 AND valid_to_ms IS NULL",
            params![effective_ts, uid],
        )?;
    }
    let payload_zstd = zstd::encode_all(&payload_bytes[..], 3)?;
    tx.execute(
        "INSERT INTO resource_versions
         (uid, kind, namespace, name, valid_from_ms, valid_to_ms, content_hash, payload_zstd)
         VALUES (?1, ?2, ?3, ?4, ?5, NULL, ?6, ?7)",
        params![
            uid,
            kind,
            namespace,
            name,
            effective_ts,
            content_hash,
            payload_zstd
        ],
    )?;
    open_versions.insert(
        uid,
        OpenVersion {
            hash: content_hash,
            valid_from_ms: effective_ts,
            kind,
            namespace,
            name,
            payload_zstd,
        },
    );
    Ok(())
}

fn clear_database(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "DELETE FROM resource_versions;
         DELETE FROM dvr_events;
         DELETE FROM metric_samples;
         DELETE FROM recording_gaps;
         DELETE FROM log_error_buckets;",
    )?;
    conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); VACUUM;")?;
    Ok(())
}

fn database_size_bytes(path: &Path) -> u64 {
    let mut total = 0;
    for suffix in ["", "-wal", "-shm"] {
        let mut candidate = path.as_os_str().to_os_string();
        candidate.push(suffix);
        if let Ok(metadata) = std::fs::metadata(PathBuf::from(candidate)) {
            total += metadata.len();
        }
    }
    total
}

fn prune_database(conn: &Connection, config: &DvrSettings, now_ms: i64) -> Result<()> {
    let retention_ms = i64::try_from(config.retention_minutes.max(1))
        .unwrap_or(120)
        .saturating_mul(60_000);
    let cutoff = now_ms.saturating_sub(retention_ms);
    // Preserve the active state at the start of the retention window by clamping
    // open rows instead of deleting them.
    conn.execute(
        "UPDATE resource_versions SET valid_from_ms = ?1
         WHERE valid_to_ms IS NULL AND valid_from_ms < ?1",
        params![cutoff],
    )?;
    conn.execute(
        "DELETE FROM resource_versions WHERE valid_to_ms IS NOT NULL AND valid_to_ms <= ?1",
        params![cutoff],
    )?;
    conn.execute("DELETE FROM dvr_events WHERE ts_ms < ?1", params![cutoff])?;
    conn.execute(
        "DELETE FROM metric_samples WHERE ts_ms < ?1",
        params![cutoff],
    )?;
    conn.execute(
        "DELETE FROM log_error_buckets WHERE bucket_ts_ms < ?1",
        params![cutoff],
    )?;
    conn.execute(
        "DELETE FROM recording_gaps WHERE gap_end_ms < ?1",
        params![cutoff],
    )?;

    let cap_bytes = config.disk_cap_mb.max(1).saturating_mul(1024 * 1024);
    if database_size_bytes(&conn_path(conn)?) <= cap_bytes {
        return Ok(());
    }
    let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
    for _ in 0..200 {
        if database_size_bytes(&conn_path(conn)?) <= cap_bytes {
            break;
        }
        let mut deleted = 0usize;
        deleted += conn.execute(
            "DELETE FROM resource_versions WHERE id IN (
                SELECT id FROM resource_versions
                WHERE valid_to_ms IS NOT NULL
                ORDER BY COALESCE(valid_to_ms, valid_from_ms) ASC LIMIT 500
            )",
            [],
        )?;
        deleted += conn.execute(
            "DELETE FROM dvr_events WHERE id IN (
                SELECT id FROM dvr_events ORDER BY ts_ms ASC LIMIT 500
            )",
            [],
        )?;
        // WITHOUT ROWID tables use the primary key for ordering.
        deleted += conn.execute(
            "DELETE FROM metric_samples WHERE (uid, ts_ms) IN (
                SELECT uid, ts_ms FROM metric_samples ORDER BY ts_ms ASC LIMIT 500
            )",
            [],
        )?;
        deleted += conn.execute(
            "DELETE FROM log_error_buckets WHERE (uid, bucket_ts_ms) IN (
                SELECT uid, bucket_ts_ms FROM log_error_buckets ORDER BY bucket_ts_ms ASC LIMIT 500
            )",
            [],
        )?;
        deleted += conn.execute(
            "DELETE FROM recording_gaps WHERE rowid IN (
                SELECT rowid FROM recording_gaps ORDER BY gap_start_ms ASC LIMIT 500
            )",
            [],
        )?;
        if deleted == 0 {
            break;
        }
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); VACUUM;")?;
    }
    Ok(())
}

fn conn_path(conn: &Connection) -> Result<PathBuf> {
    let path: String = conn.query_row("PRAGMA database_list;", [], |row| {
        let name: String = row.get(1)?;
        let file: String = row.get(2)?;
        Ok(if name == "main" { file } else { String::new() })
    })?;
    if path.is_empty() {
        let mut stmt = conn.prepare("PRAGMA database_list")?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let name: String = row.get(1)?;
            let file: String = row.get(2)?;
            if name == "main" {
                return Ok(PathBuf::from(file));
            }
        }
        anyhow::bail!("DVR database has no main file");
    }
    Ok(PathBuf::from(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kubernetes::{ResourceItem, ResourceKind};
    use serde_json::json;

    fn pod(name: &str, phase: &str, env_value: &str) -> ResourceItem {
        ResourceItem {
            kind: ResourceKind::Pod,
            name: name.into(),
            namespace: Some("shop".into()),
            status: phase.into(),
            age: "1m".into(),
            restart_count: None,
            node_name: Some("node-a".into()),
            pod_ip: None,
            metadata: json!({
                "kind": "Pod",
                "metadata": {"name": name, "namespace": "shop", "uid": "uid-1", "resourceVersion": "1"},
                "spec": {"containers": [{
                    "name": "app",
                    "env": [{"name": "SECRET_TOKEN", "value": env_value}]
                }]},
                "status": {"phase": phase}
            }),
        }
    }

    fn temp_db(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "kubespark-dvr-test-{}-{}",
            name,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("dvr.sqlite")
    }

    #[test]
    fn temporal_queries_reconstruct_deleted_pods() {
        let path = temp_db("temporal");
        let handle = DvrHandle::open_at(&path, &DvrSettings::default(), "test").unwrap();
        let reader = handle.reader().unwrap();

        handle.record_resource_at(pod("web", "Running", "a"), 1_000);
        handle.record_resource_at(pod("web", "OOMKilled", "b"), 2_000);
        handle.record_deletion_at(pod("web", "OOMKilled", "b"), 3_000);
        handle.flush().unwrap();

        assert_eq!(
            reader
                .state_at(Some("Pod"), Some("shop"), 1_500)
                .unwrap()
                .len(),
            1
        );
        let at_1500 = &reader.state_at(Some("Pod"), Some("shop"), 1_500).unwrap()[0];
        assert_eq!(at_1500.item.status, "Running");
        let at_2500 = &reader.state_at(Some("Pod"), Some("shop"), 2_500).unwrap()[0];
        assert_eq!(at_2500.item.status, "OOMKilled");
        assert!(reader
            .state_at(Some("Pod"), Some("shop"), 3_000)
            .unwrap()
            .is_empty());

        // Stale content hash is stripped: env value changes do not create versions
        // unless meaningful fields change.
        handle.record_resource_at(pod("web", "Running", "x"), 4_000);
        handle.record_resource_at(pod("web", "Running", "y"), 5_000);
        handle.flush().unwrap();
        let rows: i64 = conn_scalar(
            &path,
            "SELECT COUNT(*) FROM resource_versions WHERE uid='uid-1'",
        );
        assert_eq!(rows, 3); // Running, OOMKilled, Running again after deletion
        handle.shutdown();
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    fn conn_scalar(path: &Path, sql: &str) -> i64 {
        let conn = Connection::open(path).unwrap();
        conn.query_row(sql, [], |row| row.get(0)).unwrap()
    }

    #[test]
    fn scrubbing_before_delete_reappears_oomkilled_pod() {
        let path = temp_db("oom-replay");
        let handle = DvrHandle::open_at(&path, &DvrSettings::default(), "test").unwrap();
        let reader = handle.reader().unwrap();
        handle.record_resource_at(pod("checkout-1", "Running", "x"), 10_000);
        handle.record_resource_at(pod("checkout-1", "OOMKilled", "x"), 20_000);
        handle.record_event_at(DvrEvent {
            ts_ms: 20_000,
            severity: 2,
            kind: "Pod".into(),
            namespace: "shop".into(),
            name: "checkout-1".into(),
            uid: "uid-1".into(),
            reason: "OOMKilled".into(),
            message: "Memory limit exceeded".into(),
        });
        handle.record_deletion_at(pod("checkout-1", "OOMKilled", "x"), 30_000);
        handle.flush().unwrap();

        // Live/end state has no pod.
        assert!(reader
            .state_at(Some("Pod"), Some("shop"), 30_000)
            .unwrap()
            .is_empty());
        // Scrub six seconds past the OOM marker (snap to tick_ts - 5s).
        let at_tick = reader.state_at(Some("Pod"), Some("shop"), 15_000).unwrap();
        assert_eq!(at_tick.len(), 1);
        assert_eq!(at_tick[0].item.name, "checkout-1");
        let at_oom = reader.state_at(Some("Pod"), Some("shop"), 25_000).unwrap();
        assert_eq!(at_oom[0].item.status, "OOMKilled");
        let incidents = reader.incidents_between(0, 30_000).unwrap();
        assert_eq!(incidents.len(), 1);
        assert_eq!(incidents[0].reason, "OOMKilled");
        assert_eq!(incidents[0].severity, 2);
        handle.shutdown();
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn secrets_and_env_values_never_reach_disk() {
        let path = temp_db("redaction");
        let handle = DvrHandle::open_at(&path, &DvrSettings::default(), "test").unwrap();
        let secret = ResourceItem {
            kind: ResourceKind::Secret,
            name: "db-password".into(),
            namespace: Some("shop".into()),
            status: "".into(),
            age: "1m".into(),
            restart_count: None,
            node_name: None,
            pod_ip: None,
            metadata: json!({"kind": "Secret", "metadata": {"name": "db-password", "uid": "s1"}, "data": {"pw": "c2VjcmV0"}}),
        };
        handle.record_resource_at(secret, 1_000);
        handle.record_resource_at(pod("app", "Running", "super-secret-token"), 1_500);
        handle.flush().unwrap();
        let stored = handle
            .reader()
            .unwrap()
            .state_at(Some("Pod"), Some("shop"), 2_000)
            .unwrap();
        assert_eq!(stored.len(), 1);
        let payload = serde_json::to_string(&stored[0].item).unwrap();
        assert!(!payload.contains("super-secret-token"));
        handle.shutdown();
        let bytes = std::fs::read(&path).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("super-secret-token"));
        assert!(!text.contains("db-password"));
        assert_eq!(
            conn_scalar(
                &path,
                "SELECT COUNT(*) FROM resource_versions WHERE kind='Secret'"
            ),
            0
        );
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn sleep_gap_is_recorded_and_open_versions_closed() {
        let path = temp_db("gap");
        let handle = DvrHandle::open_at(&path, &DvrSettings::default(), "test").unwrap();
        let reader = handle.reader().unwrap();
        handle.record_resource_at(pod("web", "Running", "a"), 1_000);
        handle.record_tick_at(5_000);
        handle.record_tick_at(25_000); // 20s jump > 15s threshold
        handle.record_resource_at(pod("web", "Running", "b"), 26_000);
        handle.flush().unwrap();
        let gaps = reader.gaps_between(0, 100_000).unwrap();
        assert_eq!(gaps, vec![(5_000, 25_000)]);
        assert!(reader
            .state_at(Some("Pod"), None, 10_000)
            .unwrap()
            .is_empty());
        assert_eq!(reader.state_at(Some("Pod"), None, 26_000).unwrap().len(), 1);
        handle.shutdown();
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn thousand_pod_scrub_reconstruction_is_fast() {
        let path = temp_db("perf");
        let handle = DvrHandle::open_at(&path, &DvrSettings::default(), "test").unwrap();
        let reader = handle.reader().unwrap();
        for index in 0..1000 {
            let mut item = pod(&format!("pod-{index}"), "Running", "v");
            item.metadata["metadata"]["uid"] = json!(format!("uid-{index}"));
            item.metadata["metadata"]["name"] = json!(format!("pod-{index}"));
            handle.record_resource_at(item, 10_000);
        }
        handle.flush().unwrap();
        let start = std::time::Instant::now();
        let rows = reader.state_at(Some("Pod"), Some("shop"), 10_500).unwrap();
        let elapsed = start.elapsed();
        assert_eq!(rows.len(), 1000);
        assert!(elapsed.as_millis() < 100, "scrub took {elapsed:?}");
        handle.shutdown();
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn pruner_enforces_retention_and_disk_cap() {
        let path = temp_db("prune");
        let config = DvrSettings {
            enabled: true,
            retention_minutes: 30,
            disk_cap_mb: 1,
        };
        let handle = DvrHandle::open_at(&path, &config, "test").unwrap();
        let reader = handle.reader().unwrap();
        let start = 1_000_000;
        for index in 0..3000 {
            let ts = start + index * 10;
            let event = DvrEvent {
                ts_ms: ts,
                severity: 1,
                kind: "Pod".into(),
                namespace: "shop".into(),
                name: format!("p-{index}"),
                uid: format!("u-{index}"),
                reason: "BackOff".into(),
                message: "x".repeat(600),
            };
            handle.record_event_at(event);
        }
        handle.flush().unwrap();
        // Retention: prune far enough ahead that only the last 30 minutes survive.
        handle.prune_now_at(start + 4_000_000).unwrap();
        let remaining = reader.events_between(0, i64::MAX, 0).unwrap().len();
        assert_eq!(remaining, 0);

        // Disk cap with fresh data: create enough rows to exceed 1 MiB.
        for index in 0..4000 {
            let ts = 5_000_000 + index * 10;
            let event = DvrEvent {
                ts_ms: ts,
                severity: 1,
                kind: "Pod".into(),
                namespace: "shop".into(),
                name: format!("q-{index}"),
                uid: format!("v-{index}"),
                reason: "BackOff".into(),
                message: "y".repeat(700),
            };
            handle.record_event_at(event);
        }
        handle.flush().unwrap();
        handle.prune_now_at(5_000_000 + 50_000).unwrap();
        let size = database_size_bytes(&path);
        assert!(
            size <= 1024 * 1024 + 20 * 1024 * 1024,
            "DVR size {size} exceeded cap + 20MB"
        );
        assert!(
            reader.events_between(0, i64::MAX, 0).unwrap().len() < 4000,
            "pruner should evict oldest records when over cap"
        );

        handle.shutdown();
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn clearing_history_empties_tables() {
        let path = temp_db("clear");
        let handle = DvrHandle::open_at(&path, &DvrSettings::default(), "test").unwrap();
        let reader = handle.reader().unwrap();
        handle.record_resource_at(pod("web", "Running", "a"), 1_000);
        handle.record_event_at(DvrEvent {
            ts_ms: 1_100,
            severity: 2,
            kind: "Pod".into(),
            namespace: "shop".into(),
            name: "web".into(),
            uid: "uid-1".into(),
            reason: "OOMKilled".into(),
            message: "killed".into(),
        });
        handle.record_metrics_at(vec![MetricSample {
            ts_ms: 1_200,
            uid: "uid-1".into(),
            cpu_m: Some(100),
            mem_bytes: Some(1024),
            gpu_util_pct: Some(50.0),
            vram_bytes: Some(2048),
            cost_cents_hr: Some(3),
        }]);
        handle.flush().unwrap();
        assert_eq!(reader.state_at(Some("Pod"), None, 1_500).unwrap().len(), 1);
        assert_eq!(reader.incidents_between(0, 2_000).unwrap().len(), 1);
        handle.clear_history().unwrap();
        assert!(reader
            .state_at(Some("Pod"), None, 1_500)
            .unwrap()
            .is_empty());
        assert!(reader.incidents_between(0, 2_000).unwrap().is_empty());
        assert_eq!(
            reader.usage_stats("uid-1", 10_000, 2_000).unwrap().samples,
            0
        );
        handle.shutdown();
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}

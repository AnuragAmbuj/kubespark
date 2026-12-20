use anyhow::Result;
use rusqlite::Connection;
use std::path::Path;

pub const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS resource_versions (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    uid           TEXT    NOT NULL,
    kind          TEXT    NOT NULL,
    namespace     TEXT    NOT NULL,
    name          TEXT    NOT NULL,
    valid_from_ms INTEGER NOT NULL,
    valid_to_ms   INTEGER,
    content_hash  INTEGER NOT NULL,
    payload_zstd  BLOB    NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_rv_lookup ON resource_versions(kind, namespace, valid_from_ms, valid_to_ms);
CREATE INDEX IF NOT EXISTS idx_rv_uid_open ON resource_versions(uid) WHERE valid_to_ms IS NULL;

CREATE TABLE IF NOT EXISTS dvr_events (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    ts_ms         INTEGER NOT NULL,
    severity      INTEGER NOT NULL,
    kind          TEXT    NOT NULL,
    namespace     TEXT    NOT NULL,
    name          TEXT    NOT NULL,
    uid           TEXT    NOT NULL,
    reason        TEXT    NOT NULL,
    message       TEXT    NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_ev_ts ON dvr_events(ts_ms);

CREATE TABLE IF NOT EXISTS metric_samples (
    ts_ms         INTEGER NOT NULL,
    uid           TEXT    NOT NULL,
    cpu_m         INTEGER,
    mem_bytes     INTEGER,
    gpu_util_pct  REAL,
    vram_bytes    INTEGER,
    cost_cents_hr INTEGER,
    PRIMARY KEY (uid, ts_ms)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS idx_ms_ts ON metric_samples(ts_ms);

CREATE TABLE IF NOT EXISTS recording_gaps (
    gap_start_ms  INTEGER NOT NULL,
    gap_end_ms    INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS log_error_buckets (
    bucket_ts_ms  INTEGER NOT NULL,
    uid           TEXT    NOT NULL,
    error_count   INTEGER NOT NULL,
    samples_json  TEXT    NOT NULL,
    PRIMARY KEY (uid, bucket_ts_ms)
);
CREATE INDEX IF NOT EXISTS idx_leb_ts ON log_error_buckets(bucket_ts_ms);
"#;

pub fn open_writer_connection(path: &Path) -> Result<Connection> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let conn = Connection::open(path)?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    // auto_vacuum must be set before tables are created to take effect.
    conn.execute_batch("PRAGMA auto_vacuum = INCREMENTAL;")?;
    // journal_mode returns a row, so query_row is used instead of pragma_update.
    let _: String = conn.query_row("PRAGMA journal_mode = WAL;", [], |row| row.get(0))?;
    conn.execute_batch(
        "PRAGMA synchronous = NORMAL;
         PRAGMA temp_store = MEMORY;
         PRAGMA cache_size = -16000;",
    )?;
    conn.execute_batch(SCHEMA_SQL)?;
    Ok(conn)
}

pub fn open_reader_connection(path: &Path) -> Result<Connection> {
    use rusqlite::OpenFlags;
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    conn.busy_timeout(std::time::Duration::from_secs(2))?;
    conn.execute_batch("PRAGMA query_only = ON; PRAGMA temp_store = MEMORY;")?;
    Ok(conn)
}

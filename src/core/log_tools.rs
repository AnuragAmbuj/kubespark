//! Structured log parsing, filtering and formatting for the log viewer.
use serde_json::Value;

pub const MAX_LOG_LINES: usize = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
    Fatal,
    Unknown,
}

impl LogLevel {
    pub fn label(self) -> &'static str {
        match self {
            LogLevel::Trace => "TRACE",
            LogLevel::Debug => "DEBUG",
            LogLevel::Info => "INFO",
            LogLevel::Warn => "WARN",
            LogLevel::Error => "ERROR",
            LogLevel::Fatal => "FATAL",
            LogLevel::Unknown => "",
        }
    }

    pub fn from_text(raw: &str) -> Self {
        match raw.trim().trim_matches(['[', ']']).to_lowercase().as_str() {
            "trace" | "trc" => LogLevel::Trace,
            "debug" | "dbg" => LogLevel::Debug,
            "info" | "information" | "notice" => LogLevel::Info,
            "warn" | "warning" | "wrn" => LogLevel::Warn,
            "error" | "err" | "severe" => LogLevel::Error,
            "fatal" | "panic" | "critical" | "crit" | "emerg" => LogLevel::Fatal,
            _ => LogLevel::Unknown,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedLogLine {
    pub raw: String,
    pub timestamp: Option<String>,
    pub level: LogLevel,
    pub message: String,
    pub fields: Vec<(String, String)>,
    pub is_json: bool,
}

impl ParsedLogLine {
    pub fn is_error(&self) -> bool {
        if matches!(self.level, LogLevel::Error | LogLevel::Fatal) {
            return true;
        }
        let lower = self.raw.to_lowercase();
        [
            "error",
            "fatal",
            "panic",
            "exception",
            "traceback",
            "failed",
            "failure",
            "oomkilled",
            "crashloop",
            "denied",
            "refused",
        ]
        .iter()
        .any(|needle| lower.contains(needle))
    }

    pub fn display_text(&self, show_timestamp: bool) -> String {
        let mut text = String::new();
        if show_timestamp {
            if let Some(timestamp) = &self.timestamp {
                text.push_str(timestamp);
                text.push(' ');
            }
        }
        if self.level != LogLevel::Unknown {
            text.push_str(self.level.label());
            text.push(' ');
        }
        text.push_str(&self.message);
        if !self.fields.is_empty() {
            text.push_str("  ");
            let fields = self
                .fields
                .iter()
                .map(|(key, value)| format!("{key}={value}"))
                .collect::<Vec<_>>()
                .join(" ");
            text.push_str(&fields);
        }
        text
    }

    pub fn plain_line(&self, show_timestamp: bool) -> String {
        if show_timestamp {
            if let Some(timestamp) = &self.timestamp {
                if !self.raw.starts_with(timestamp) {
                    return format!("{timestamp} {}", self.raw);
                }
            }
        }
        self.raw.clone()
    }
}

fn looks_like_timestamp(token: &str) -> bool {
    chrono::DateTime::parse_from_rfc3339(token).is_ok()
        || (token.len() >= 10
            && token
                .chars()
                .all(|c| c.is_ascii_digit() || c == '.' || c == '-'))
}

pub fn parse_log_line(raw: &str) -> ParsedLogLine {
    let trimmed = raw.trim();
    if trimmed.starts_with('{') {
        if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(trimmed) {
            return parse_json_object(raw, map);
        }
    }
    let mut timestamp = None;
    let mut message = raw.to_string();
    let mut parts = trimmed.splitn(2, char::is_whitespace);
    if let Some(first) = parts.next() {
        if looks_like_timestamp(first) {
            if let Some(rest) = parts.next() {
                timestamp = Some(first.to_string());
                message = rest.to_string();
            }
        }
    }
    let level = detect_plain_level(&message);
    ParsedLogLine {
        raw: raw.to_string(),
        timestamp,
        level,
        message,
        fields: Vec::new(),
        is_json: false,
    }
}

fn parse_json_object(raw: &str, mut map: serde_json::Map<String, Value>) -> ParsedLogLine {
    let timestamp = take_first_string(
        &mut map,
        &["timestamp", "time", "ts", "@timestamp", "datetime", "t"],
    );
    let level = take_first_string(
        &mut map,
        &["level", "severity", "lvl", "log.level", "loglevel"],
    )
    .map(|level| LogLevel::from_text(&level))
    .unwrap_or(LogLevel::Unknown);
    let mut message = take_first_message(&mut map).unwrap_or_default();
    if message.is_empty() {
        message = raw.to_string();
    }
    let mut fields: Vec<(String, String)> = map
        .into_iter()
        .map(|(key, value)| {
            let value = match value {
                Value::String(text) => text,
                other => other.to_string(),
            };
            (key, value)
        })
        .collect();
    fields.sort_by(|a, b| a.0.cmp(&b.0));
    ParsedLogLine {
        raw: raw.to_string(),
        timestamp,
        level,
        message,
        fields,
        is_json: true,
    }
}

fn take_first_string(map: &mut serde_json::Map<String, Value>, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(value) = map.remove(*key) {
            match value {
                Value::String(text) if !text.trim().is_empty() => return Some(text),
                Value::Number(number) => return Some(number.to_string()),
                Value::String(_) | Value::Null => {}
                other => return Some(other.to_string()),
            }
        }
    }
    None
}

fn take_first_message(map: &mut serde_json::Map<String, Value>) -> Option<String> {
    for key in ["message", "msg", "log", "event", "error"] {
        if let Some(value) = map.remove(key) {
            let text = match value {
                Value::String(text) => text,
                other => other.to_string(),
            };
            if !text.trim().is_empty() {
                return Some(text);
            }
        }
    }
    None
}

fn detect_plain_level(raw: &str) -> LogLevel {
    let trimmed = raw.trim_start();
    if let Some(rest) = trimmed.strip_prefix('[') {
        if let Some(end) = rest.find(']') {
            let token = &rest[..end];
            let level = LogLevel::from_text(token);
            if level != LogLevel::Unknown {
                return level;
            }
        }
    }
    for token in trimmed
        .split(|c: char| c.is_whitespace() || c == ':' || c == '-' || c == '|' || c == ',')
        .take(4)
    {
        let level = LogLevel::from_text(token);
        if level != LogLevel::Unknown {
            return level;
        }
    }
    LogLevel::Unknown
}

pub fn matches_query(line: &ParsedLogLine, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return true;
    }
    if line.raw.to_lowercase().contains(&query) {
        return true;
    }
    if line.message.to_lowercase().contains(&query) {
        return true;
    }
    line.fields.iter().any(|(key, value)| {
        key.to_lowercase().contains(&query) || value.to_lowercase().contains(&query)
    })
}

pub fn filtered_indices(lines: &[ParsedLogLine], query: &str, errors_only: bool) -> Vec<usize> {
    lines
        .iter()
        .enumerate()
        .filter(|(_, line)| (!errors_only || line.is_error()) && matches_query(line, query))
        .map(|(index, _)| index)
        .collect()
}

/// Render visible lines as plain text for download/copy.
pub fn render_text(
    lines: &[ParsedLogLine],
    query: &str,
    errors_only: bool,
    show_timestamps: bool,
) -> String {
    let mut out = String::new();
    for index in filtered_indices(lines, query, errors_only) {
        out.push_str(&lines[index].plain_line(show_timestamps));
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_json_logs_with_level_timestamp_and_fields() {
        let line = parse_log_line(
            r#"{"timestamp":"2026-01-02T03:04:05Z","level":"error","message":"payment failed","order_id":42,"region":"eu"}"#,
        );
        assert!(line.is_json);
        assert_eq!(line.level, LogLevel::Error);
        assert_eq!(line.timestamp.as_deref(), Some("2026-01-02T03:04:05Z"));
        assert_eq!(line.message, "payment failed");
        assert!(line.fields.contains(&("order_id".into(), "42".into())));
        assert!(line.is_error());
    }

    #[test]
    fn parses_plain_and_bracket_levels() {
        let line = parse_log_line("[WARN] disk almost full");
        assert_eq!(line.level, LogLevel::Warn);
        assert!(!line.is_error());
        let error = parse_log_line("2026-01-01T00:00:00Z ERROR connection refused");
        assert_eq!(error.level, LogLevel::Error);
        assert!(error.is_error());
        let plain = parse_log_line("hello world");
        assert_eq!(plain.level, LogLevel::Unknown);
        assert!(!plain.is_json);
    }

    #[test]
    fn filters_by_text_and_errors_only() {
        let lines = vec![
            parse_log_line("starting server"),
            parse_log_line(r#"{"level":"info","message":"ready"}"#),
            parse_log_line(r#"{"level":"error","message":"db timeout"}"#),
            parse_log_line("panic: nil pointer"),
        ];
        assert_eq!(filtered_indices(&lines, "", false).len(), 4);
        assert_eq!(filtered_indices(&lines, "", true).len(), 2);
        assert_eq!(filtered_indices(&lines, "READY", false).len(), 1);
        assert_eq!(filtered_indices(&lines, "timeout", true).len(), 1);
    }

    #[test]
    fn renders_plain_text_and_timestamps() {
        let lines = vec![parse_log_line(
            r#"{"time":"10:00:01","level":"warn","msg":"slow query","ms":900}"#,
        )];
        let text = render_text(&lines, "", false, true);
        assert!(text.starts_with("10:00:01 {\"time\""));
        assert!(text.ends_with('\n'));
        let display = lines[0].display_text(true);
        assert!(display.contains("10:00:01"));
        assert!(display.contains("WARN"));
        assert!(display.contains("slow query"));
        assert!(display.contains("ms=900"));
    }
}

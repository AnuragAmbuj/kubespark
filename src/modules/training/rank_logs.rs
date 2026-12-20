use regex::Regex;
use std::collections::{BTreeMap, VecDeque};
use std::sync::OnceLock;

pub const MAX_WORKER_STREAMS: usize = 16;
pub const RANK_LOG_BUFFER_CAP: usize = 10_000;
pub const COORDINATOR_TAIL_LINES: i64 = 500;

const ERROR_PATTERN: &str = r"(?i)(error|exception|traceback|nccl|cuda out of memory|oom|watchdog|sigkill|sigsegv|exit code [1-9])";

pub fn error_filter_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| Regex::new(ERROR_PATTERN).expect("valid rank log error filter"))
}

pub fn line_matches_error_filter(line: &str) -> bool {
    error_filter_regex().is_match(line)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerCandidate {
    pub rank: usize,
    pub pod_name: String,
    pub phase: Option<String>,
    pub waiting_reason: Option<String>,
    pub restarts: i32,
}

impl WorkerCandidate {
    pub fn is_failing(&self) -> bool {
        self.restarts > 0
            || self.phase.as_deref() == Some("Failed")
            || self.waiting_reason.as_deref().is_some_and(|reason| {
                matches!(
                    reason,
                    "CrashLoopBackOff" | "OOMKilled" | "Error" | "RunContainerError"
                )
            })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerSelection {
    pub selected: Vec<WorkerCandidate>,
    pub total: usize,
    pub banner: Option<String>,
}

/// Select at most cap worker log streams, prioritizing failing pods and then
/// lowest rank index.
pub fn select_worker_streams(candidates: &[WorkerCandidate], cap: usize) -> WorkerSelection {
    let mut ordered = candidates.to_vec();
    ordered.sort_by(|a, b| {
        b.is_failing()
            .cmp(&a.is_failing())
            .then_with(|| a.rank.cmp(&b.rank))
            .then_with(|| a.pod_name.cmp(&b.pod_name))
    });
    let total = ordered.len();
    ordered.truncate(cap);
    let banner = (total > ordered.len()).then(|| {
        format!(
            "Showing {} of {} workers (prioritizing failing pods). Click to select specific ranks.",
            ordered.len(),
            total
        )
    });
    WorkerSelection {
        selected: ordered,
        total,
        banner,
    }
}

pub fn pod_short_name(pod_name: &str) -> String {
    let trimmed = pod_name.trim();
    if trimmed.chars().count() <= 14 {
        return trimmed.to_string();
    }
    let head: String = trimmed.chars().take(8).collect();
    let tail: String = trimmed
        .chars()
        .rev()
        .take(4)
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    format!("{head}..{tail}")
}

pub fn format_rank_line(rank: usize, pod_name: &str, line: &str) -> String {
    format!("[rank-{rank} | {}] {line}", pod_short_name(pod_name))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CappedLines {
    capacity: usize,
    lines: VecDeque<String>,
}

impl Default for CappedLines {
    fn default() -> Self {
        Self::new(RANK_LOG_BUFFER_CAP)
    }
}

impl CappedLines {
    pub fn new(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            capacity,
            lines: VecDeque::with_capacity(capacity.min(1024)),
        }
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn push(&mut self, line: impl Into<String>) {
        if self.lines.len() == self.capacity {
            self.lines.pop_front();
        }
        self.lines.push_back(line.into());
    }

    pub fn lines(&self) -> impl Iterator<Item = &String> {
        self.lines.iter()
    }

    pub fn clear(&mut self) {
        self.lines.clear();
    }
}

/// Captures the two panes of the rank-0 split log view: the full coordinator
/// log and the error-filtered worker multiplexer.
#[derive(Clone, Debug)]
pub struct RankLogMultiplexer {
    pub coordinator_pod: Option<String>,
    pub coordinator: CappedLines,
    pub workers: CappedLines,
    pub errors_only: bool,
    pub rank_pods: BTreeMap<usize, String>,
    pub selected_ranks: Vec<usize>,
    pub banner: Option<String>,
}

impl Default for RankLogMultiplexer {
    fn default() -> Self {
        Self {
            coordinator_pod: None,
            coordinator: CappedLines::default(),
            workers: CappedLines::default(),
            errors_only: true,
            rank_pods: BTreeMap::new(),
            selected_ranks: Vec::new(),
            banner: None,
        }
    }
}

impl RankLogMultiplexer {
    pub fn plan(coordinator: Option<(usize, String)>, workers: &[WorkerCandidate]) -> Self {
        let selection = select_worker_streams(workers, MAX_WORKER_STREAMS);
        let mut rank_pods = BTreeMap::new();
        for worker in &selection.selected {
            rank_pods.insert(worker.rank, worker.pod_name.clone());
        }
        Self {
            coordinator_pod: coordinator.map(|(_, pod)| pod),
            selected_ranks: selection
                .selected
                .iter()
                .map(|worker| worker.rank)
                .collect(),
            banner: selection.banner,
            rank_pods,
            ..Default::default()
        }
    }

    pub fn append_coordinator_line(&mut self, line: impl Into<String>) {
        self.coordinator.push(line);
    }

    pub fn append_worker_line(&mut self, rank: usize, pod_name: &str, line: &str) -> bool {
        if self.errors_only && !line_matches_error_filter(line) {
            return false;
        }
        self.workers.push(format_rank_line(rank, pod_name, line));
        true
    }

    pub fn set_errors_only(&mut self, errors_only: bool) {
        self.errors_only = errors_only;
    }

    pub fn clear(&mut self) {
        self.coordinator.clear();
        self.workers.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_filter_matches_common_training_failures() {
        assert!(line_matches_error_filter(
            "RuntimeError: CUDA out of memory"
        ));
        assert!(line_matches_error_filter("NCCL WARN watchdog timeout"));
        assert!(line_matches_error_filter(
            "Traceback (most recent call last):"
        ));
        assert!(line_matches_error_filter("process exited with exit code 1"));
        assert!(!line_matches_error_filter("epoch 1 loss=0.42"));
        assert!(!line_matches_error_filter("exit code 0"));
    }

    #[test]
    fn selects_failing_workers_first_and_caps_at_sixteen() {
        let mut candidates = Vec::new();
        for rank in 0..20 {
            candidates.push(WorkerCandidate {
                rank,
                pod_name: format!("worker-{rank}"),
                phase: Some("Running".into()),
                waiting_reason: None,
                restarts: 0,
            });
        }
        candidates[17].phase = Some("Failed".into());
        candidates[18].waiting_reason = Some("CrashLoopBackOff".into());
        candidates[19].restarts = 2;
        let selection = select_worker_streams(&candidates, MAX_WORKER_STREAMS);
        assert_eq!(selection.selected.len(), 16);
        assert_eq!(selection.total, 20);
        assert!(selection.selected[..3]
            .iter()
            .all(WorkerCandidate::is_failing));
        assert_eq!(selection.selected[0].rank, 17);
        assert_eq!(selection.selected[1].rank, 18);
        assert_eq!(selection.selected[2].rank, 19);
        assert_eq!(
            selection.banner.as_deref(),
            Some("Showing 16 of 20 workers (prioritizing failing pods). Click to select specific ranks.")
        );
    }

    #[test]
    fn no_banner_when_all_workers_fit() {
        let candidates = vec![WorkerCandidate {
            rank: 0,
            pod_name: "w-0".into(),
            phase: None,
            waiting_reason: None,
            restarts: 0,
        }];
        let selection = select_worker_streams(&candidates, MAX_WORKER_STREAMS);
        assert_eq!(selection.selected.len(), 1);
        assert_eq!(selection.banner, None);
    }

    #[test]
    fn multiplexer_prefixes_filters_and_caps_lines() {
        let mut multiplexer = RankLogMultiplexer::default();
        assert!(multiplexer.append_worker_line(3, "training-worker-abcdef", "NCCL error: timeout"));
        assert!(!multiplexer.append_worker_line(3, "training-worker-abcdef", "epoch 2 done"));
        let line = multiplexer.workers.lines().next().unwrap();
        assert!(line.starts_with("[rank-3 | "));
        assert!(line.ends_with("] NCCL error: timeout"));

        multiplexer.set_errors_only(false);
        assert!(multiplexer.append_worker_line(4, "w-4", "epoch 2 done"));
        multiplexer.append_coordinator_line("coordinator line");
        assert_eq!(multiplexer.coordinator.len(), 1);

        let mut capped = CappedLines::new(2);
        capped.push("a");
        capped.push("b");
        capped.push("c");
        assert_eq!(capped.lines().cloned().collect::<Vec<_>>(), vec!["b", "c"]);
    }
}

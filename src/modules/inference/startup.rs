use chrono::{DateTime, Utc};
use k8s_openapi::api::core::v1::{Event, PersistentVolumeClaim, Pod};
use regex::Regex;
use std::sync::OnceLock;

#[derive(Clone, Debug, PartialEq)]
pub struct WeightProgress {
    pub percent: f32,
    pub downloaded: Option<String>,
    pub total: Option<String>,
    pub raw_line: String,
}

fn tqdm_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(r"(?P<pct>\d+)%\|.*\|\s*(?P<done>[\d\.]+[KMGT]?B?)/(?P<total>[\d\.]+[KMGT]?B?)")
            .expect("valid tqdm regex")
    })
}

fn percent_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| Regex::new(r"(?P<pct>\d{1,3}(?:\.\d+)?)%").expect("valid percent regex"))
}

/// Parse a weight-download progress line (tqdm / HuggingFace or generic %).
pub fn parse_progress_line(line: &str) -> Option<WeightProgress> {
    if let Some(captures) = tqdm_regex().captures(line) {
        let percent = captures
            .name("pct")
            .and_then(|m| m.as_str().parse::<f32>().ok())?;
        return Some(WeightProgress {
            percent: percent.clamp(0.0, 100.0),
            downloaded: captures.name("done").map(|m| m.as_str().to_string()),
            total: captures.name("total").map(|m| m.as_str().to_string()),
            raw_line: line.to_string(),
        });
    }
    if let Some(captures) = percent_regex().captures(line) {
        let percent = captures
            .name("pct")
            .and_then(|m| m.as_str().parse::<f32>().ok())?;
        return Some(WeightProgress {
            percent: percent.clamp(0.0, 100.0),
            downloaded: None,
            total: None,
            raw_line: line.to_string(),
        });
    }
    None
}

pub fn parse_log_progress(lines: &[String]) -> Option<WeightProgress> {
    let start = lines.len().saturating_sub(20);
    lines[start..]
        .iter()
        .rev()
        .find_map(|line| parse_progress_line(line))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PvcMountInfo {
    pub claim_name: String,
    pub mount_paths: Vec<String>,
    pub capacity: Option<String>,
    pub phase: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PullingEvent {
    pub reason: String,
    pub message: String,
    pub elapsed_seconds: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StartupTracker {
    pub pod_name: String,
    pub namespace: String,
    pub phase: String,
    pub ready: bool,
    pub waiting_reason: Option<String>,
    pub init_container_running: Option<String>,
    pub progress: Option<WeightProgress>,
    pub pvc_mounts: Vec<PvcMountInfo>,
    pub pulling_events: Vec<PullingEvent>,
}

fn pod_ready(pod: &Pod) -> bool {
    pod.status
        .as_ref()
        .and_then(|status| status.conditions.as_ref())
        .is_some_and(|conditions| {
            conditions
                .iter()
                .any(|condition| condition.type_ == "Ready" && condition.status == "True")
        })
}

pub fn should_track_pod_startup(pod: &Pod) -> bool {
    let Some(status) = pod.status.as_ref() else {
        return false;
    };
    let phase = status.phase.as_deref().unwrap_or("Unknown");
    if phase == "Pending" {
        return true;
    }
    let init_running = status
        .init_container_statuses
        .as_ref()
        .is_some_and(|statuses| {
            statuses.iter().any(|container| {
                container
                    .state
                    .as_ref()
                    .and_then(|state| state.running.as_ref())
                    .is_some()
            })
        });
    if init_running {
        return true;
    }
    let container_creating = status.container_statuses.as_ref().is_some_and(|statuses| {
        statuses.iter().any(|container| {
            container
                .state
                .as_ref()
                .and_then(|state| state.waiting.as_ref())
                .and_then(|waiting| waiting.reason.as_deref())
                .is_some_and(|reason| reason == "ContainerCreating")
        })
    });
    if container_creating {
        return true;
    }
    phase == "Running" && !pod_ready(pod)
}

fn mount_paths_for_claim(pod: &Pod, claim_name: &str) -> Vec<String> {
    let Some(spec) = pod.spec.as_ref() else {
        return Vec::new();
    };
    let volume_names: Vec<&str> = spec
        .volumes
        .as_ref()
        .map(|volumes| {
            volumes
                .iter()
                .filter(|volume| {
                    volume
                        .persistent_volume_claim
                        .as_ref()
                        .is_some_and(|claim| claim.claim_name == claim_name)
                })
                .map(|volume| volume.name.as_str())
                .collect()
        })
        .unwrap_or_default();
    let mut mounts = Vec::new();
    for container in &spec.containers {
        if let Some(volume_mounts) = &container.volume_mounts {
            for mount in volume_mounts {
                if volume_names.contains(&mount.name.as_str()) {
                    mounts.push(mount.mount_path.clone());
                }
            }
        }
    }
    mounts.sort();
    mounts.dedup();
    mounts
}

fn event_time(event: &Event) -> Option<DateTime<Utc>> {
    event
        .first_timestamp
        .as_ref()
        .map(|time| time.0)
        .or_else(|| event.last_timestamp.as_ref().map(|time| time.0))
        .or_else(|| event.event_time.as_ref().map(|micro| micro.0))
        .or_else(|| {
            event
                .metadata
                .creation_timestamp
                .as_ref()
                .map(|time| time.0)
        })
}

pub fn analyze_pod_startup(
    pod: &Pod,
    pvcs: &[PersistentVolumeClaim],
    events: &[Event],
    init_log_lines: &[String],
    now: DateTime<Utc>,
) -> Option<StartupTracker> {
    if !should_track_pod_startup(pod) {
        return None;
    }
    let status = pod.status.as_ref()?;
    let pod_name = pod.metadata.name.clone().unwrap_or_default();
    let namespace = pod.metadata.namespace.clone().unwrap_or_default();

    let init_container_running = status
        .init_container_statuses
        .as_ref()
        .and_then(|statuses| {
            statuses.iter().find_map(|container| {
                container
                    .state
                    .as_ref()
                    .and_then(|state| state.running.as_ref())
                    .map(|_| container.name.clone())
            })
        });
    let waiting_reason = status
        .container_statuses
        .as_ref()
        .and_then(|statuses| {
            statuses.iter().find_map(|container| {
                container
                    .state
                    .as_ref()
                    .and_then(|state| state.waiting.as_ref())
                    .and_then(|waiting| waiting.reason.clone())
            })
        })
        .or_else(|| {
            status
                .init_container_statuses
                .as_ref()
                .and_then(|statuses| {
                    statuses.iter().find_map(|container| {
                        container
                            .state
                            .as_ref()
                            .and_then(|state| state.waiting.as_ref())
                            .and_then(|waiting| waiting.reason.clone())
                    })
                })
        });
    let progress = parse_log_progress(init_log_lines);

    let mut pvc_mounts = Vec::new();
    if let Some(volumes) = pod.spec.as_ref().and_then(|spec| spec.volumes.as_ref()) {
        for volume in volumes {
            let Some(claim_name) = volume
                .persistent_volume_claim
                .as_ref()
                .map(|claim| claim.claim_name.clone())
            else {
                continue;
            };
            let pvc = pvcs.iter().find(|pvc| {
                pvc.metadata.name.as_deref() == Some(claim_name.as_str())
                    && pvc
                        .metadata
                        .namespace
                        .as_deref()
                        .map(|ns| ns == namespace)
                        .unwrap_or(true)
            });
            pvc_mounts.push(PvcMountInfo {
                mount_paths: mount_paths_for_claim(pod, &claim_name),
                capacity: pvc.and_then(|pvc| {
                    pvc.status
                        .as_ref()
                        .and_then(|status| status.capacity.as_ref())
                        .and_then(|capacity| capacity.get("storage"))
                        .map(|quantity| quantity.0.clone())
                }),
                phase: pvc
                    .and_then(|pvc| pvc.status.as_ref())
                    .and_then(|status| status.phase.clone()),
                claim_name,
            });
        }
    }

    let mut pulling_events = Vec::new();
    for event in events {
        let involved = &event.involved_object;
        if involved.name.as_deref() != Some(pod_name.as_str()) {
            continue;
        }
        if let Some(ns) = involved.namespace.as_deref() {
            if ns != namespace {
                continue;
            }
        }
        let reason = event.reason.clone().unwrap_or_default();
        if reason != "Pulling" && reason != "Pulled" {
            continue;
        }
        let elapsed_seconds = event_time(event)
            .map(|time| now.signed_duration_since(time).num_seconds().max(0))
            .unwrap_or(0);
        pulling_events.push(PullingEvent {
            reason,
            message: event.message.clone().unwrap_or_default(),
            elapsed_seconds,
        });
    }

    Some(StartupTracker {
        pod_name,
        namespace,
        phase: status.phase.clone().unwrap_or_else(|| "Unknown".into()),
        ready: pod_ready(pod),
        waiting_reason,
        init_container_running,
        progress,
        pvc_mounts,
        pulling_events,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tqdm_and_generic_progress_lines() {
        let line =
            "Downloading model.safetensors:  42%|####      | 1.2G/2.9G [00:30<00:40, 40MB/s]";
        let progress = parse_progress_line(line).unwrap();
        assert_eq!(progress.percent, 42.0);
        assert_eq!(progress.downloaded.as_deref(), Some("1.2G"));
        assert_eq!(progress.total.as_deref(), Some("2.9G"));

        let generic = parse_progress_line("loading weights: 87.5% done").unwrap();
        assert_eq!(generic.percent, 87.5);
        assert_eq!(generic.downloaded, None);
    }

    #[test]
    fn parse_log_progress_uses_last_matching_line() {
        let lines = vec![
            "10%".to_string(),
            "loading 55%".to_string(),
            "done".to_string(),
        ];
        assert_eq!(parse_log_progress(&lines).unwrap().percent, 55.0);
    }

    #[test]
    fn startup_trigger_checks_pending_init_and_not_ready_running() {
        let pending: Pod = serde_json::from_value(serde_json::json!({
            "metadata": {"name": "p", "namespace": "ml"},
            "spec": {"containers": [{"name": "c", "image": "img"}]},
            "status": {"phase": "Pending"}
        }))
        .unwrap();
        assert!(should_track_pod_startup(&pending));

        let running_ready: Pod = serde_json::from_value(serde_json::json!({
            "metadata": {"name": "p", "namespace": "ml"},
            "spec": {"containers": [{"name": "c", "image": "img"}]},
            "status": {
                "phase": "Running",
                "conditions": [{"type": "Ready", "status": "True"}]
            }
        }))
        .unwrap();
        assert!(!should_track_pod_startup(&running_ready));

        let running_not_ready: Pod = serde_json::from_value(serde_json::json!({
            "metadata": {"name": "p", "namespace": "ml"},
            "spec": {"containers": [{"name": "c", "image": "img"}]},
            "status": {
                "phase": "Running",
                "conditions": [{"type": "Ready", "status": "False"}]
            }
        }))
        .unwrap();
        assert!(should_track_pod_startup(&running_not_ready));
    }

    #[test]
    fn analyzes_init_progress_pvcs_and_pull_events() {
        let pod: Pod = serde_json::from_value(serde_json::json!({
            "metadata": {"name": "llm-0", "namespace": "ml"},
            "spec": {
                "containers": [{
                    "name": "vllm",
                    "image": "vllm/vllm-openai",
                    "volumeMounts": [{"name": "cache", "mountPath": "/root/.cache/huggingface"}]
                }],
                "volumes": [{
                    "name": "cache",
                    "persistentVolumeClaim": {"claimName": "model-cache"}
                }]
            },
            "status": {
                "phase": "Pending",
                "initContainerStatuses": [{
                    "name": "download",
                    "image": "img",
                    "state": {"running": {"startedAt": "2026-01-01T00:00:00Z"}}
                }]
            }
        }))
        .unwrap();
        let pvc: PersistentVolumeClaim = serde_json::from_value(serde_json::json!({
            "metadata": {"name": "model-cache", "namespace": "ml"},
            "status": {
                "phase": "Bound",
                "capacity": {"storage": "200Gi"}
            }
        }))
        .unwrap();
        let now: DateTime<Utc> = "2026-01-01T00:05:00Z".parse().unwrap();
        let event: Event = serde_json::from_value(serde_json::json!({
            "metadata": {"name": "evt"},
            "involvedObject": {"kind": "Pod", "name": "llm-0", "namespace": "ml"},
            "reason": "Pulling",
            "message": "Pulling image",
            "firstTimestamp": "2026-01-01T00:04:00Z"
        }))
        .unwrap();
        let logs = vec!["Downloading: 40%|#### | 400M/1G".to_string()];
        let tracker = analyze_pod_startup(&pod, &[pvc], &[event], &logs, now).unwrap();
        assert_eq!(tracker.init_container_running.as_deref(), Some("download"));
        assert_eq!(tracker.progress.unwrap().percent, 40.0);
        assert_eq!(tracker.pvc_mounts[0].claim_name, "model-cache");
        assert_eq!(tracker.pvc_mounts[0].capacity.as_deref(), Some("200Gi"));
        assert_eq!(tracker.pvc_mounts[0].phase.as_deref(), Some("Bound"));
        assert_eq!(
            tracker.pvc_mounts[0].mount_paths,
            vec!["/root/.cache/huggingface"]
        );
        assert_eq!(tracker.pulling_events[0].elapsed_seconds, 60);
    }
}

use crate::modules::gpu::discovery::pod_gpu_request;
use chrono::{DateTime, Utc};
use k8s_openapi::api::core::v1::Pod;
use std::collections::BTreeMap;

pub const PYTORCH_JOB_LABEL: &str = "training.kubeflow.org/job-name";
pub const PYTORCH_REPLICA_TYPE: &str = "training.kubeflow.org/replica-type";
pub const PYTORCH_REPLICA_INDEX: &str = "training.kubeflow.org/replica-index";
pub const TRAINJOB_LABEL: &str = "trainer.kubeflow.org/trainjob-name";
pub const JOBSET_NAME_LABEL: &str = "jobset.sigs.k8s.io/jobset-name";
pub const JOBSET_JOB_INDEX_LABEL: &str = "jobset.sigs.k8s.io/job-index";
pub const JOBSET_REPLICATED_JOB_LABEL: &str = "jobset.sigs.k8s.io/replicated-job-name";
pub const RAY_CLUSTER_LABEL: &str = "ray.io/cluster";
pub const RAY_NODE_TYPE_LABEL: &str = "ray.io/node-type";
pub const JOB_COMPLETION_INDEX_LABEL: &str = "batch.kubernetes.io/job-completion-index";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TrainingFramework {
    PyTorchJob,
    KubeflowTrainer,
    Ray,
    JobSet,
    IndexedJob,
}

impl TrainingFramework {
    pub fn label(self) -> &'static str {
        match self {
            TrainingFramework::PyTorchJob => "PyTorchJob",
            TrainingFramework::KubeflowTrainer => "TrainJob",
            TrainingFramework::Ray => "RayJob / RayCluster",
            TrainingFramework::JobSet => "JobSet",
            TrainingFramework::IndexedJob => "Indexed Job",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct GroupKey {
    framework: TrainingFramework,
    namespace: String,
    name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrainingJobGroup {
    pub job_name: String,
    pub namespace: String,
    pub framework: TrainingFramework,
    pub phase: String,
    pub workers_running: usize,
    pub workers_succeeded: usize,
    pub workers_failed: usize,
    pub workers_total: usize,
    pub total_gpus: u64,
    pub elapsed_seconds: Option<i64>,
    pub rank0_pod: Option<String>,
    pub pod_names: Vec<String>,
}

impl TrainingJobGroup {
    pub fn workers_label(&self) -> String {
        format!(
            "{}/{}/{}/{}",
            self.workers_running, self.workers_succeeded, self.workers_failed, self.workers_total
        )
    }
}

fn is_failing_pod(pod: &Pod) -> bool {
    let Some(status) = pod.status.as_ref() else {
        return false;
    };
    if status.phase.as_deref() == Some("Failed") {
        return true;
    }
    status.container_statuses.as_ref().is_some_and(|statuses| {
        statuses.iter().any(|container| {
            let waiting_failure = container
                .state
                .as_ref()
                .and_then(|state| state.waiting.as_ref())
                .and_then(|waiting| waiting.reason.as_deref())
                .is_some_and(|reason| {
                    matches!(
                        reason,
                        "CrashLoopBackOff"
                            | "ImagePullBackOff"
                            | "ErrImagePull"
                            | "CreateContainerError"
                    )
                });
            let terminated_failure = container
                .state
                .as_ref()
                .and_then(|state| state.terminated.as_ref())
                .is_some_and(|terminated| terminated.exit_code != 0);
            waiting_failure || terminated_failure
        })
    })
}

fn pod_is_succeeded(pod: &Pod) -> bool {
    pod.status
        .as_ref()
        .and_then(|status| status.phase.as_deref())
        == Some("Succeeded")
}

fn pod_is_running(pod: &Pod) -> bool {
    pod.status
        .as_ref()
        .and_then(|status| status.phase.as_deref())
        == Some("Running")
}

fn classify_pod(pod: &Pod) -> Option<(GroupKey, u8)> {
    let metadata = &pod.metadata;
    let labels = metadata.labels.as_ref();
    let namespace = metadata.namespace.clone().unwrap_or_default();
    let label = |key: &str| {
        labels
            .and_then(|labels| labels.get(key))
            .map(String::as_str)
            .filter(|value| !value.is_empty())
    };

    if let Some(job_name) = label(PYTORCH_JOB_LABEL) {
        let rank0_priority = if label(PYTORCH_REPLICA_TYPE) == Some("master") {
            2
        } else if label(PYTORCH_REPLICA_TYPE) == Some("worker")
            && label(PYTORCH_REPLICA_INDEX) == Some("0")
        {
            1
        } else {
            0
        };
        return Some((
            GroupKey {
                framework: TrainingFramework::PyTorchJob,
                namespace,
                name: job_name.to_string(),
            },
            rank0_priority,
        ));
    }

    if let Some(cluster) = label(RAY_CLUSTER_LABEL) {
        let rank0 = u8::from(label(RAY_NODE_TYPE_LABEL) == Some("head"));
        return Some((
            GroupKey {
                framework: TrainingFramework::Ray,
                namespace,
                name: cluster.to_string(),
            },
            rank0,
        ));
    }

    if let Some(train_job) = label(TRAINJOB_LABEL) {
        let completion_index = label(JOB_COMPLETION_INDEX_LABEL);
        let replicated_job = label(JOBSET_REPLICATED_JOB_LABEL)
            .unwrap_or("")
            .to_lowercase();
        let primary_replicated = replicated_job.is_empty()
            || replicated_job.contains("node")
            || replicated_job.contains("primary")
            || replicated_job.contains("master")
            || replicated_job.contains("launcher");
        let rank0 = u8::from(completion_index == Some("0") && primary_replicated);
        return Some((
            GroupKey {
                framework: TrainingFramework::KubeflowTrainer,
                namespace,
                name: train_job.to_string(),
            },
            rank0,
        ));
    }

    if let Some(jobset) = label(JOBSET_NAME_LABEL) {
        let rank0 = u8::from(
            label(JOBSET_JOB_INDEX_LABEL) == Some("0")
                && label(JOB_COMPLETION_INDEX_LABEL) == Some("0"),
        );
        return Some((
            GroupKey {
                framework: TrainingFramework::JobSet,
                namespace,
                name: jobset.to_string(),
            },
            rank0,
        ));
    }

    if label(JOB_COMPLETION_INDEX_LABEL).is_some() {
        if let Some(owner) = metadata
            .owner_references
            .as_ref()
            .and_then(|owners| owners.iter().find(|owner| owner.kind == "Job"))
        {
            let job_name = (!owner.name.is_empty())
                .then(|| owner.name.clone())
                .or_else(|| label("job-name").map(str::to_string))?;
            let rank0 = u8::from(label(JOB_COMPLETION_INDEX_LABEL) == Some("0"));
            return Some((
                GroupKey {
                    framework: TrainingFramework::IndexedJob,
                    namespace,
                    name: job_name,
                },
                rank0,
            ));
        }
    }

    None
}

fn pod_created_at(pod: &Pod) -> Option<DateTime<Utc>> {
    pod.metadata.creation_timestamp.as_ref().map(|time| time.0)
}

pub fn group_training_pods(pods: &[Pod], now: DateTime<Utc>) -> Vec<TrainingJobGroup> {
    struct Builder {
        framework: TrainingFramework,
        namespace: String,
        name: String,
        running: usize,
        succeeded: usize,
        failed: usize,
        total: usize,
        gpus: u64,
        earliest: Option<DateTime<Utc>>,
        rank0: Option<String>,
        rank0_priority: u8,
        pod_names: Vec<String>,
    }

    let mut groups: BTreeMap<GroupKey, Builder> = BTreeMap::new();
    for pod in pods {
        let Some((key, rank0_priority)) = classify_pod(pod) else {
            continue;
        };
        let entry = groups.entry(key.clone()).or_insert_with(|| Builder {
            framework: key.framework,
            namespace: key.namespace.clone(),
            name: key.name.clone(),
            running: 0,
            succeeded: 0,
            failed: 0,
            total: 0,
            gpus: 0,
            earliest: None,
            rank0: None,
            rank0_priority: 0,
            pod_names: Vec::new(),
        });
        entry.total += 1;
        if is_failing_pod(pod) {
            entry.failed += 1;
        } else if pod_is_succeeded(pod) {
            entry.succeeded += 1;
        } else if pod_is_running(pod) {
            entry.running += 1;
        }
        entry.gpus += pod_gpu_request(pod).requested_gpus();
        if let Some(created) = pod_created_at(pod) {
            entry.earliest = Some(match entry.earliest {
                Some(existing) => existing.min(created),
                None => created,
            });
        }
        if let Some(name) = &pod.metadata.name {
            entry.pod_names.push(name.clone());
            if rank0_priority > 0 && rank0_priority >= entry.rank0_priority {
                entry.rank0_priority = rank0_priority;
                entry.rank0 = Some(name.clone());
            }
        }
    }

    groups
        .into_values()
        .map(|mut builder| {
            builder.pod_names.sort();
            let phase = if builder.failed > 0 {
                "Failed".to_string()
            } else if builder.total > 0 && builder.succeeded == builder.total {
                "Succeeded".to_string()
            } else if builder.running > 0 {
                "Running".to_string()
            } else {
                "Pending".to_string()
            };
            let elapsed_seconds = builder
                .earliest
                .map(|created| now.signed_duration_since(created).num_seconds().max(0));
            TrainingJobGroup {
                job_name: builder.name,
                namespace: builder.namespace,
                framework: builder.framework,
                phase,
                workers_running: builder.running,
                workers_succeeded: builder.succeeded,
                workers_failed: builder.failed,
                workers_total: builder.total,
                total_gpus: builder.gpus,
                elapsed_seconds,
                rank0_pod: builder.rank0,
                pod_names: builder.pod_names,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pod(json: serde_json::Value) -> Pod {
        serde_json::from_value(json).unwrap()
    }

    fn base_pod(name: &str, labels: serde_json::Value, phase: &str) -> serde_json::Value {
        serde_json::json!({
            "metadata": {
                "name": name,
                "namespace": "ml",
                "labels": labels,
                "creationTimestamp": "2026-01-01T00:00:00Z"
            },
            "spec": {
                "containers": [{
                    "name": "train",
                    "image": "img",
                    "resources": {"limits": {"nvidia.com/gpu": "1"}}
                }]
            },
            "status": {"phase": phase}
        })
    }

    #[test]
    fn groups_pytorch_job_and_identifies_master_rank0() {
        let pods = vec![
            pod(base_pod(
                "pt-worker-0",
                serde_json::json!({
                    "training.kubeflow.org/job-name": "llama-pt",
                    "training.kubeflow.org/replica-type": "worker",
                    "training.kubeflow.org/replica-index": "0"
                }),
                "Running",
            )),
            pod(base_pod(
                "pt-master-0",
                serde_json::json!({
                    "training.kubeflow.org/job-name": "llama-pt",
                    "training.kubeflow.org/replica-type": "master",
                    "training.kubeflow.org/replica-index": "0"
                }),
                "Running",
            )),
        ];
        let now: DateTime<Utc> = "2026-01-01T01:00:00Z".parse().unwrap();
        let groups = group_training_pods(&pods, now);
        assert_eq!(groups.len(), 1);
        let group = &groups[0];
        assert_eq!(group.framework, TrainingFramework::PyTorchJob);
        assert_eq!(group.job_name, "llama-pt");
        assert_eq!(group.workers_running, 2);
        assert_eq!(group.total_gpus, 2);
        assert_eq!(group.rank0_pod.as_deref(), Some("pt-master-0"));
        assert_eq!(group.phase, "Running");
        assert_eq!(group.elapsed_seconds, Some(3600));
    }

    #[test]
    fn groups_ray_cluster_and_identifies_head() {
        let pods = vec![
            pod(base_pod(
                "ray-head",
                serde_json::json!({"ray.io/cluster": "ray-1", "ray.io/node-type": "head"}),
                "Running",
            )),
            pod(base_pod(
                "ray-worker",
                serde_json::json!({"ray.io/cluster": "ray-1", "ray.io/node-type": "worker"}),
                "Running",
            )),
        ];
        let now: DateTime<Utc> = "2026-01-01T00:10:00Z".parse().unwrap();
        let groups = group_training_pods(&pods, now);
        assert_eq!(groups[0].framework, TrainingFramework::Ray);
        assert_eq!(groups[0].rank0_pod.as_deref(), Some("ray-head"));
        assert_eq!(groups[0].workers_total, 2);
        assert_eq!(groups[0].total_gpus, 2);
    }

    #[test]
    fn groups_jobset_and_trainer_jobs() {
        let pods = vec![
            pod(base_pod(
                "jobset-0-0",
                serde_json::json!({
                    "jobset.sigs.k8s.io/jobset-name": "js-1",
                    "jobset.sigs.k8s.io/job-index": "0",
                    "batch.kubernetes.io/job-completion-index": "0"
                }),
                "Running",
            )),
            pod(base_pod(
                "jobset-1-0",
                serde_json::json!({
                    "jobset.sigs.k8s.io/jobset-name": "js-1",
                    "jobset.sigs.k8s.io/job-index": "1",
                    "batch.kubernetes.io/job-completion-index": "0"
                }),
                "Succeeded",
            )),
            pod(base_pod(
                "trainer-node-0",
                serde_json::json!({
                    "trainer.kubeflow.org/trainjob-name": "tj-1",
                    "jobset.sigs.k8s.io/jobset-name": "tj-1",
                    "jobset.sigs.k8s.io/replicated-job-name": "node",
                    "batch.kubernetes.io/job-completion-index": "0"
                }),
                "Running",
            )),
        ];
        let now: DateTime<Utc> = "2026-01-01T01:00:00Z".parse().unwrap();
        let groups = group_training_pods(&pods, now);
        assert_eq!(groups.len(), 2);
        let jobset = groups
            .iter()
            .find(|group| group.framework == TrainingFramework::JobSet)
            .unwrap();
        assert_eq!(jobset.rank0_pod.as_deref(), Some("jobset-0-0"));
        assert_eq!(jobset.phase, "Running");
        let trainer = groups
            .iter()
            .find(|group| group.framework == TrainingFramework::KubeflowTrainer)
            .unwrap();
        assert_eq!(trainer.job_name, "tj-1");
        assert_eq!(trainer.rank0_pod.as_deref(), Some("trainer-node-0"));
    }

    #[test]
    fn groups_indexed_kubernetes_jobs_by_owner_uid_and_rank0() {
        let mut first = base_pod(
            "indexed-job-0",
            serde_json::json!({"batch.kubernetes.io/job-completion-index": "0"}),
            "Running",
        );
        first["metadata"]["ownerReferences"] = serde_json::json!([{
            "apiVersion": "batch/v1", "kind": "Job", "name": "indexed-job", "uid": "uid-1"
        }]);
        let mut second = base_pod(
            "indexed-job-1",
            serde_json::json!({"batch.kubernetes.io/job-completion-index": "1"}),
            "Failed",
        );
        second["metadata"]["ownerReferences"] = serde_json::json!([{
            "apiVersion": "batch/v1", "kind": "Job", "name": "indexed-job", "uid": "uid-1"
        }]);
        let now: DateTime<Utc> = "2026-01-01T01:00:00Z".parse().unwrap();
        let groups = group_training_pods(&[pod(first), pod(second)], now);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].framework, TrainingFramework::IndexedJob);
        assert_eq!(groups[0].job_name, "indexed-job");
        assert_eq!(groups[0].rank0_pod.as_deref(), Some("indexed-job-0"));
        assert_eq!(groups[0].phase, "Failed");
        assert_eq!(groups[0].workers_failed, 1);
        assert_eq!(groups[0].workers_running, 1);
    }
}

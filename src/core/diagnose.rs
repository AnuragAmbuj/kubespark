//! Plain-English failure diagnosis for error banners and unhealthy resources.
use crate::kubernetes::{ClusterEvent, ResourceItem, ResourceKind};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnosis {
    pub title: String,
    pub explanation: String,
    pub steps: Vec<String>,
    pub detail: Option<String>,
}

impl Diagnosis {
    pub fn new(
        title: impl Into<String>,
        explanation: impl Into<String>,
        steps: &[&str],
        detail: Option<String>,
    ) -> Self {
        Self {
            title: title.into(),
            explanation: explanation.into(),
            steps: steps.iter().map(|step| step.to_string()).collect(),
            detail,
        }
    }
}

/// Turn raw API, kubeconfig or validation errors into a plain-English banner.
pub fn diagnose_error(message: &str) -> Diagnosis {
    let lower = message.to_lowercase();
    if lower.contains("401")
        || lower.contains("unauthorized")
        || lower.contains("token has expired")
        || lower.contains("expired token")
        || lower.contains("invalid bearer token")
        || lower.contains("credentials") && lower.contains("expired")
    {
        return Diagnosis::new(
            "Your cluster credentials have expired",
            "The Kubernetes API rejected the request because the current kubeconfig token is no longer valid.",
            &[
                "Re-authenticate with your cluster provider (for example refresh your AWS, GKE or AKS login).",
                "KubeSpark reloads kubeconfig automatically, then retry the connection.",
            ],
            Some(message.to_string()),
        );
    }
    if lower.contains("403")
        || lower.contains("forbidden")
        || lower.contains("cannot list resource")
        || lower.contains("cannot get resource")
    {
        return Diagnosis::new(
            "You do not have permission for this action",
            "The cluster accepted your identity but RBAC denied this request for the current user or ServiceAccount.",
            &[
                "Ask a cluster admin to grant the missing verb/resource in a Role or ClusterRole.",
                "Switch to a context whose user has access to this namespace.",
            ],
            Some(message.to_string()),
        );
    }
    if lower.contains("404") || lower.contains("not found") {
        return Diagnosis::new(
            "That resource no longer exists",
            "The object was deleted, renamed or lives in a different namespace than the one currently selected.",
            &[
                "Refresh the view to load the latest objects.",
                "Check the selected namespace and confirm the resource name.",
            ],
            Some(message.to_string()),
        );
    }
    if lower.contains("connection refused")
        || lower.contains("timed out")
        || lower.contains("timeout")
        || lower.contains("no route to host")
        || lower.contains("failed to lookup")
        || lower.contains("dns error")
        || lower.contains("error trying to connect")
    {
        return Diagnosis::new(
            "KubeSpark cannot reach the cluster API",
            "The API server address in kubeconfig did not respond. The cluster may be stopped, unreachable from this network, or behind a VPN.",
            &[
                "Check that the cluster is running and your VPN/proxy is connected.",
                "Verify the server URL in kubeconfig and retry.",
            ],
            Some(message.to_string()),
        );
    }
    if lower.contains("x509")
        || lower.contains("certificate")
        || lower.contains("tls")
        || lower.contains("ssl")
    {
        return Diagnosis::new(
            "The cluster's TLS certificate could not be verified",
            "The API server presented a certificate that does not match the configured CA or hostname.",
            &[
                "Check certificate-authority-data or insecure-skip-tls-verify in kubeconfig.",
                "Confirm you are connecting to the expected cluster endpoint.",
            ],
            Some(message.to_string()),
        );
    }
    if lower.contains("invalid yaml")
        || lower.contains("missing apiversion")
        || lower.contains("missing kind")
        || lower.contains("missing metadata.name")
        || lower.contains("invalid") && lower.contains("manifest")
        || lower.contains("no kubernetes resources found")
    {
        return Diagnosis::new(
            "The manifest could not be parsed",
            "KubeSpark could not find a valid apiVersion, kind and metadata.name in the YAML you supplied.",
            &[
                "Make sure the document has apiVersion, kind and metadata.name.",
                "For namespaced resources, set metadata.namespace or select a namespace first.",
            ],
            Some(message.to_string()),
        );
    }
    if lower.contains("quota")
        || lower.contains("exceeded quota")
        || lower.contains("insufficient cpu")
        || lower.contains("insufficient memory")
        || lower.contains("limitrange")
        || lower.contains("maximum allowed")
    {
        return Diagnosis::new(
            "The cluster is out of capacity for this change",
            "A ResourceQuota, LimitRange or available CPU/memory limit blocked the request.",
            &[
                "Lower resource requests/limits or scale down other workloads.",
                "Check ResourceQuota and LimitRange objects in the namespace.",
            ],
            Some(message.to_string()),
        );
    }
    if lower.contains("read-only") || lower.contains("time-travel") {
        return Diagnosis::new(
            "Mutating actions are locked",
            "Read-only mode or Time-Travel replay is active, so KubeSpark blocked this change before it reached the cluster.",
            &[
                "Turn off Read-only mode in Settings, or click Return to Live to leave Time-Travel.",
                "Then retry the action.",
            ],
            Some(message.to_string()),
        );
    }
    if lower.contains("already exists") {
        return Diagnosis::new(
            "A resource with that name already exists",
            "The API server rejected creation because the object is already present in this namespace.",
            &[
                "Edit the existing object instead of creating a new one.",
                "Choose a different metadata.name.",
            ],
            Some(message.to_string()),
        );
    }
    if lower.contains("immutable") || lower.contains("field is immutable") {
        return Diagnosis::new(
            "This field cannot be changed on a live object",
            "Kubernetes only allows some fields to be edited in place. The requested change touches an immutable field.",
            &[
                "Revert the immutable field in the manifest.",
                "If you truly need the change, delete and recreate the resource.",
            ],
            Some(message.to_string()),
        );
    }
    if lower.contains("kubeconfig")
        || lower.contains("no current context")
        || lower.contains("context") && lower.contains("not found")
    {
        return Diagnosis::new(
            "Kubeconfig could not be loaded",
            "No usable kubeconfig or current context was found for the selected configuration.",
            &[
                "Check the kubeconfig path in Settings or KUBECONFIG.",
                "Choose a context from the cluster picker or connect a cluster.",
            ],
            Some(message.to_string()),
        );
    }
    if lower.contains("dry-run failed") || lower.contains("dry run failed") {
        return Diagnosis::new(
            "The server rejected this change before it was applied",
            "A server-side dry run validated the request and found a problem, so nothing was changed.",
            &[
                "Read the validation detail below and correct the request.",
                "Retry once the manifest or value is fixed.",
            ],
            Some(message.to_string()),
        );
    }
    Diagnosis::new(
        "That action could not be completed",
        "KubeSpark could not complete the request. The detail below explains what the cluster or editor reported.",
        &[
            "Retry the action.",
            "If it keeps failing, check the cluster connection and recent events.",
        ],
        Some(message.to_string()),
    )
}

/// Diagnose an unhealthy resource using its status, conditions and related
/// warning events. Returns `None` for healthy resources.
pub fn diagnose_resource(resource: &ResourceItem, events: &[ClusterEvent]) -> Option<Diagnosis> {
    let metadata = &resource.metadata;
    let status = metadata.get("status");

    let failure = if resource.kind == ResourceKind::Pod {
        pod_failure(metadata, status)
    } else {
        generic_failure(resource.kind.clone(), metadata, status)
    };

    let warning = events.iter().rev().find(|event| {
        event.event_type.eq_ignore_ascii_case("warning")
            && event.object_name == resource.name
            && (resource.namespace.is_none()
                || event.namespace.is_empty()
                || resource.namespace.as_deref() == Some(event.namespace.as_str()))
    });

    if let (Some(reason), message) = failure {
        let generic_reason = matches!(
            reason.to_lowercase().as_str(),
            "pending" | "containercreating" | "podinitializing" | "unknown"
        );
        if generic_reason {
            if let Some(event) = warning {
                return Some(diagnosis_for_reason(&event.reason, Some(&event.message)));
            }
        }
        return Some(diagnosis_for_reason(&reason, message.as_deref()));
    }

    // Fall back to the latest warning event for this object.
    warning.map(|event| diagnosis_for_reason(&event.reason, Some(&event.message)))
}

fn pod_failure(metadata: &Value, status: Option<&Value>) -> (Option<String>, Option<String>) {
    let Some(status) = status else {
        return (None, None);
    };
    if let Some(statuses) = status.get("containerStatuses").and_then(Value::as_array) {
        for container in statuses {
            let state = container.get("state");
            if let Some(waiting) = state.and_then(|state| state.get("waiting")) {
                let reason = waiting
                    .get("reason")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                if reason.is_some() {
                    let message = waiting
                        .get("message")
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    return (reason, message);
                }
            }
            if let Some(terminated) = state.and_then(|state| state.get("terminated")) {
                let reason = terminated
                    .get("reason")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                if reason.as_deref() == Some("OOMKilled") || reason.as_deref() == Some("Error") {
                    let message = terminated
                        .get("message")
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    return (reason, message);
                }
            }
            if let Some(last) = container
                .get("lastState")
                .and_then(|state| state.get("terminated"))
            {
                let reason = last
                    .get("reason")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                if reason.as_deref() == Some("OOMKilled") {
                    let message = last
                        .get("message")
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    return (reason, message);
                }
            }
        }
    }
    if let Some(conditions) = status.get("conditions").and_then(Value::as_array) {
        for condition in conditions {
            if condition.get("type").and_then(Value::as_str) == Some("Ready")
                && condition.get("status").and_then(Value::as_str) == Some("False")
            {
                let reason = condition
                    .get("reason")
                    .and_then(Value::as_str)
                    .filter(|reason| !reason.is_empty() && *reason != "ContainersNotReady")
                    .map(str::to_string)
                    .or_else(|| {
                        status
                            .get("reason")
                            .and_then(Value::as_str)
                            .map(str::to_string)
                    });
                let message = status
                    .get("message")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .or_else(|| {
                        condition
                            .get("message")
                            .and_then(Value::as_str)
                            .map(str::to_string)
                    });
                if reason.is_some()
                    || status.get("phase").and_then(Value::as_str) == Some("Pending")
                {
                    return (reason.or_else(|| Some("Pending".into())), message);
                }
            }
        }
    }
    let phase = status.get("phase").and_then(Value::as_str);
    match phase {
        Some("Failed") => (
            Some(
                status
                    .get("reason")
                    .and_then(Value::as_str)
                    .unwrap_or("Failed")
                    .to_string(),
            ),
            status
                .get("message")
                .and_then(Value::as_str)
                .map(str::to_string),
        ),
        Some("Pending") => (
            Some("Pending".into()),
            status
                .get("message")
                .and_then(Value::as_str)
                .map(str::to_string),
        ),
        Some("Unknown") => (Some("Unknown".into()), None),
        _ => {
            let _ = metadata;
            (None, None)
        }
    }
}

fn generic_failure(
    kind: ResourceKind,
    metadata: &Value,
    status: Option<&Value>,
) -> (Option<String>, Option<String>) {
    let Some(status) = status else {
        return (None, None);
    };
    if let Some(conditions) = status.get("conditions").and_then(Value::as_array) {
        for condition in conditions {
            let condition_type = condition.get("type").and_then(Value::as_str).unwrap_or("");
            let condition_status = condition
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("");
            let failed = match kind {
                ResourceKind::Deployment => {
                    (condition_type == "Progressing" && condition_status == "False")
                        || (condition_type == "ReplicaFailure" && condition_status == "True")
                        || (condition_type == "Available" && condition_status == "False")
                }
                ResourceKind::Node => condition_type == "Ready" && condition_status != "True",
                ResourceKind::Job => condition_type == "Failed" && condition_status == "True",
                ResourceKind::CustomResourceDefinition | ResourceKind::Namespace => {
                    condition_type == "Established" && condition_status == "False"
                }
                _ => condition_type == "Failed" && condition_status == "True",
            };
            if failed {
                let reason = condition
                    .get("reason")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .or_else(|| {
                        if kind == ResourceKind::Deployment && condition_type == "Progressing" {
                            Some("ProgressDeadlineExceeded".into())
                        } else if kind == ResourceKind::Node {
                            Some("NodeNotReady".into())
                        } else {
                            None
                        }
                    });
                let message = condition
                    .get("message")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                if reason.is_some() {
                    return (reason, message);
                }
            }
        }
    }
    if kind == ResourceKind::Node {
        if let Some(conditions) = status.get("conditions").and_then(Value::as_array) {
            for condition in conditions {
                let condition_type = condition.get("type").and_then(Value::as_str).unwrap_or("");
                if matches!(
                    condition_type,
                    "MemoryPressure" | "DiskPressure" | "PIDPressure"
                ) && condition.get("status").and_then(Value::as_str) == Some("True")
                {
                    let why = condition_type
                        .to_lowercase()
                        .replace("pressure", " pressure");
                    return (
                        Some(condition_type.to_string()),
                        Some(format!("Node is reporting {why}.")),
                    );
                }
            }
        }
    }
    if kind == ResourceKind::PersistentVolumeClaim
        && status.get("phase").and_then(Value::as_str) == Some("Pending")
    {
        return (Some("Pending".into()), None);
    }
    let _ = metadata;
    (None, None)
}

fn diagnosis_for_reason(reason: &str, message: Option<&str>) -> Diagnosis {
    let lower = reason.to_lowercase();
    let detail = message.filter(|m| !m.trim().is_empty()).map(str::to_string);
    let (title, explanation, steps): (&str, &str, &[&str]) = if lower.contains("crashloop") {
        (
            "Container keeps crashing (CrashLoopBackOff)",
            "The container starts, exits and Kubernetes restarts it repeatedly.",
            &[
                "Open the logs (and Previous logs) to see why the process exits.",
                "Check the command, args, config and liveness probes for this container.",
            ],
        )
    } else if lower.contains("imagepull")
        || lower.contains("errimage")
        || lower.contains("invalidimagename")
    {
        (
            "The container image could not be pulled",
            "The node could not download the image. The tag may not exist or the registry may need credentials.",
            &[
                "Verify the image name and tag are spelled correctly.",
                "Check imagePullSecrets and that the node can reach the registry.",
            ],
        )
    } else if lower.contains("oomkilled") {
        (
            "Container was killed for running out of memory",
            "The container exceeded its memory limit and the kernel terminated it.",
            &[
                "Raise the container's memory limit/request if it genuinely needs more.",
                "Investigate the memory leak or reduce load.",
            ],
        )
    } else if lower.contains("createcontainerconfigerror")
        || lower.contains("createcontainer") && lower.contains("config")
    {
        (
            "Container configuration is missing or invalid",
            "A ConfigMap, Secret or volume referenced by the pod does not exist or lacks the requested key.",
            &[
                "Open the Related resources section to check the referenced ConfigMap/Secret.",
                "Create the missing key or fix the reference name.",
            ],
        )
    } else if lower.contains("failedscheduling") || lower.contains("unschedulable") {
        (
            "The pod cannot be scheduled on any node",
            "No node meets the pod's CPU/memory requests, affinity or taint tolerations.",
            &[
                "Lower resource requests or add capacity.",
                "Check node taints, affinity rules and PVC binding.",
            ],
        )
    } else if lower.contains("evicted") {
        (
            "Pod was evicted from its node",
            "The node ran low on memory, disk or PID capacity and evicted this pod.",
            &[
                "Check node pressure conditions and pod requests/limits.",
                "Free node resources or move the workload to a larger node.",
            ],
        )
    } else if lower.contains("failedmount") || lower.contains("unable to mount") {
        (
            "A volume could not be mounted",
            "The pod is waiting for a Secret, ConfigMap or PersistentVolumeClaim that is missing or attached to another pod.",
            &[
                "Check the referenced Secret/ConfigMap/PVC exists in this namespace.",
                "Look at the node and volume attach events for details.",
            ],
        )
    } else if lower.contains("pending") || lower.contains("containercreating") {
        (
            "Pod is still starting",
            "Kubernetes has accepted the pod but it is not running yet.",
            &[
                "Wait briefly and retry; if it stays Pending check events for scheduling or volume errors.",
                "Check CPU/memory availability and the referenced storage.",
            ],
        )
    } else if lower.contains("minimumreplicas") || lower.contains("unavailable") {
        (
            "Deployment does not have enough ready replicas",
            "Some pods from this Deployment are not Ready yet, so the desired replica count is not available.",
            &[
                "Open the Deployment's pods and check their status and logs.",
                "Confirm resource requests, probes and image pulls succeed.",
            ],
        )
    } else if lower.contains("progressdeadline") {
        (
            "Deployment rollout has not completed",
            "The new pods did not become ready before the progress deadline elapsed.",
            &[
                "Inspect the failing pods and events for this Deployment.",
                "Roll back to the previous revision if the new version is broken.",
            ],
        )
    } else if lower.contains("nodenotready")
        || lower.contains("ready") && reason.eq_ignore_ascii_case("Ready")
    {
        (
            "Node is not ready",
            "The kubelet on this node is not reporting healthy status.",
            &[
                "Check the node's disk, memory and network connectivity.",
                "Inspect kubelet logs on the node and recent node events.",
            ],
        )
    } else if lower.contains("memorypressure")
        || lower.contains("diskpressure")
        || lower.contains("pidpressure")
    {
        (
            "Node is under resource pressure",
            "The node is reporting memory, disk or PID pressure and may evict pods.",
            &[
                "Free disk or memory on the node or move workloads away.",
                "Check which pods are consuming the most resources.",
            ],
        )
    } else if lower.contains("replicafailure") {
        (
            "Deployment controller failed to create pods",
            "The Deployment's replica set could not create or manage pods.",
            &[
                "Read the condition message and related events.",
                "Check quota and admission policies in the namespace.",
            ],
        )
    } else {
        (
            "This resource is reporting a problem",
            "Kubernetes marked the resource unhealthy. The raw reason and message are shown below.",
            &[
                "Read the detail below and check related resources.",
                "Open logs or events for more context.",
            ],
        )
    };
    let mut diagnosis = Diagnosis::new(title, explanation, steps, detail);
    if diagnosis
        .detail
        .as_deref()
        .is_none_or(|detail| !detail.is_empty())
    {
        let suffix = message
            .filter(|m| !m.trim().is_empty())
            .map(|m| format!("{reason}: {m}"))
            .unwrap_or_else(|| reason.to_string());
        diagnosis.detail = Some(suffix);
    }
    diagnosis
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn item(kind: ResourceKind, metadata: Value) -> ResourceItem {
        ResourceItem {
            kind,
            name: "web".into(),
            namespace: Some("prod".into()),
            status: "Pending".into(),
            age: "1m".into(),
            restart_count: None,
            node_name: None,
            pod_ip: None,
            metadata,
        }
    }

    #[test]
    fn diagnoses_common_api_errors_in_plain_english() {
        let denied = diagnose_error("pods is forbidden: cannot list resource");
        assert!(denied.title.to_lowercase().contains("permission"));
        let expired = diagnose_error("Unauthorized: token has expired");
        assert!(expired.title.to_lowercase().contains("credentials"));
        let dns = diagnose_error("error trying to connect: dns error");
        assert!(dns.title.to_lowercase().contains("reach"));
        let quota = diagnose_error("exceeded quota: pods");
        assert!(quota.title.to_lowercase().contains("capacity"));
        let generic = diagnose_error("unexpected api response");
        assert_eq!(generic.title, "That action could not be completed");
        assert_eq!(generic.detail.as_deref(), Some("unexpected api response"));
        let locked =
            diagnose_error("Read-only in Time-Travel Mode. Click 'Return to Live' to act.");
        assert!(locked.title.contains("locked"));
    }

    #[test]
    fn diagnoses_pod_crash_loop_and_image_pull() {
        let pod = item(
            ResourceKind::Pod,
            json!({
                "metadata": {"name": "web"},
                "status": {
                    "phase": "Running",
                    "containerStatuses": [{
                        "name": "app",
                        "state": {"waiting": {"reason": "CrashLoopBackOff", "message": "back-off 5m"}}
                    }]
                }
            }),
        );
        let diagnosis = diagnose_resource(&pod, &[]).unwrap();
        assert!(diagnosis.title.contains("CrashLoopBackOff"));
        assert!(diagnosis.detail.unwrap().contains("back-off"));

        let pull = item(
            ResourceKind::Pod,
            json!({
                "status": {
                    "containerStatuses": [{
                        "state": {"waiting": {"reason": "ImagePullBackOff", "message": "not found"}}
                    }]
                }
            }),
        );
        assert!(diagnose_resource(&pull, &[])
            .unwrap()
            .title
            .contains("image"));
    }

    #[test]
    fn healthy_pods_have_no_diagnosis() {
        let pod = item(
            ResourceKind::Pod,
            json!({"status": {"phase": "Running", "containerStatuses": [{"state": {"running": {}}}]}}),
        );
        assert!(diagnose_resource(&pod, &[]).is_none());
    }

    #[test]
    fn deployment_condition_and_warning_event_fallback() {
        let deployment = item(
            ResourceKind::Deployment,
            json!({
                "status": {"conditions": [{
                    "type": "Progressing", "status": "False",
                    "reason": "ProgressDeadlineExceeded", "message": "deadline exceeded"
                }]}
            }),
        );
        assert!(diagnose_resource(&deployment, &[])
            .unwrap()
            .title
            .contains("rollout"));

        let healthy = item(ResourceKind::Service, json!({"status": {}}));
        let event = ClusterEvent {
            event_name: "web.123".into(),
            namespace: "prod".into(),
            reason: "FailedScheduling".into(),
            message: "0/3 nodes available".into(),
            object_name: "web".into(),
            event_type: "Warning".into(),
            age: "10s".into(),
            last_timestamp_ms: 0,
        };
        let diagnosis = diagnose_resource(&healthy, &[event]).unwrap();
        assert!(diagnosis.title.contains("scheduled"));
    }
}

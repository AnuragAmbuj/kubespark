use k8s_openapi::apimachinery::pkg::apis::meta::v1::ObjectMeta;
use serde_json::{json, Value};

pub const ARGO_TRACKING_ID_ANNOTATION: &str = "argocd.argoproj.io/tracking-id";
pub const ARGO_REFRESH_ANNOTATION: &str = "argocd.argoproj.io/refresh";
pub const FLUX_KUSTOMIZE_NAME_LABEL: &str = "kustomize.toolkit.fluxcd.io/name";
pub const FLUX_KUSTOMIZE_NAMESPACE_LABEL: &str = "kustomize.toolkit.fluxcd.io/namespace";
pub const FLUX_HELM_NAME_LABEL: &str = "helm.toolkit.fluxcd.io/name";
pub const FLUX_HELM_NAMESPACE_LABEL: &str = "helm.toolkit.fluxcd.io/namespace";
pub const FLUX_REQUESTED_AT_ANNOTATION: &str = "reconcile.fluxcd.io/requestedAt";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GitOpsTool {
    ArgoCD,
    Flux,
}

impl GitOpsTool {
    pub fn label(self) -> &'static str {
        match self {
            GitOpsTool::ArgoCD => "ArgoCD",
            GitOpsTool::Flux => "Flux",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FluxKind {
    Kustomization,
    HelmRelease,
}

impl FluxKind {
    pub fn label(self) -> &'static str {
        match self {
            FluxKind::Kustomization => "Kustomization",
            FluxKind::HelmRelease => "HelmRelease",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArgoApplicationInfo {
    pub name: String,
    pub namespace: String,
    pub sync_status: String,
    pub health_status: String,
    pub auto_sync: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FluxResourceInfo {
    pub kind: FluxKind,
    pub name: String,
    pub namespace: String,
    pub ready: bool,
    pub suspended: bool,
    pub message: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitOpsOwner {
    pub tool: GitOpsTool,
    pub name: String,
    pub namespace: Option<String>,
    pub resource_kind: Option<FluxKind>,
    pub sync_status: String,
    pub health_status: Option<String>,
    pub auto_sync: bool,
    pub suspended: bool,
}

impl GitOpsOwner {
    pub fn auto_sync_state(&self) -> &'static str {
        match self.tool {
            GitOpsTool::ArgoCD => {
                if self.auto_sync {
                    "auto-sync enabled"
                } else {
                    "manual sync"
                }
            }
            GitOpsTool::Flux => {
                if self.suspended {
                    "auto-sync suspended"
                } else {
                    "auto-sync enabled"
                }
            }
        }
    }

    pub fn drift_guard_message(&self) -> String {
        format!(
            "Managed by {} '{}' ({}). Manual cluster edits may be reverted on next reconciliation.",
            self.tool.label(),
            self.name,
            self.auto_sync_state()
        )
    }
}

fn string_at(value: &Value, pointer: &str) -> Option<String> {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn metadata_name_namespace(value: &Value, default_kind: Option<&str>) -> Option<(String, String)> {
    let metadata = value.get("metadata")?;
    let name = string_at(metadata, "/name")?;
    let namespace = string_at(metadata, "/namespace").unwrap_or_else(|| "default".to_string());
    let _ = default_kind;
    Some((name, namespace))
}

pub fn parse_argocd_application(value: &Value) -> Option<ArgoApplicationInfo> {
    let (name, namespace) = metadata_name_namespace(value, None)?;
    let sync_status = string_at(value, "/status/sync/status").unwrap_or_else(|| "Unknown".into());
    let health_status =
        string_at(value, "/status/health/status").unwrap_or_else(|| "Unknown".into());
    let auto_sync = value
        .pointer("/spec/syncPolicy/automated")
        .is_some_and(|automated| !automated.is_null());
    Some(ArgoApplicationInfo {
        name,
        namespace,
        sync_status,
        health_status,
        auto_sync,
    })
}

pub fn parse_flux_resource(
    value: &Value,
    default_kind: Option<FluxKind>,
) -> Option<FluxResourceInfo> {
    let (name, namespace) = metadata_name_namespace(value, None)?;
    let kind = match value.get("kind").and_then(Value::as_str) {
        Some("Kustomization") => FluxKind::Kustomization,
        Some("HelmRelease") => FluxKind::HelmRelease,
        _ => default_kind?,
    };
    let conditions = value
        .pointer("/status/conditions")
        .and_then(Value::as_array);
    let ready_condition = conditions.and_then(|conditions| {
        conditions
            .iter()
            .find(|condition| condition.get("type").and_then(Value::as_str) == Some("Ready"))
    });
    let ready = ready_condition
        .and_then(|condition| condition.get("status").and_then(Value::as_str))
        == Some("True");
    let message = ready_condition
        .and_then(|condition| condition.get("message").and_then(Value::as_str))
        .map(str::to_string);
    let suspended = value
        .pointer("/spec/suspend")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    Some(FluxResourceInfo {
        kind,
        name,
        namespace,
        ready,
        suspended,
        message,
    })
}

#[derive(Clone, Debug, Default)]
pub struct GitOpsIndex {
    argocd: Vec<ArgoApplicationInfo>,
    flux: Vec<FluxResourceInfo>,
}

impl GitOpsIndex {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_objects(applications: &[Value], flux_objects: &[Value]) -> Self {
        let mut index = Self::new();
        for value in applications {
            if let Some(app) = parse_argocd_application(value) {
                index.upsert_argocd(app);
            }
        }
        for value in flux_objects {
            if let Some(resource) = parse_flux_resource(value, None) {
                index.upsert_flux(resource);
            }
        }
        index
    }

    pub fn clear(&mut self) {
        self.argocd.clear();
        self.flux.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.argocd.is_empty() && self.flux.is_empty()
    }

    pub fn upsert_argocd(&mut self, app: ArgoApplicationInfo) {
        if let Some(existing) = self
            .argocd
            .iter_mut()
            .find(|existing| existing.name == app.name && existing.namespace == app.namespace)
        {
            *existing = app;
        } else {
            self.argocd.push(app);
        }
    }

    pub fn upsert_flux(&mut self, resource: FluxResourceInfo) {
        if let Some(existing) = self.flux.iter_mut().find(|existing| {
            existing.kind == resource.kind
                && existing.name == resource.name
                && existing.namespace == resource.namespace
        }) {
            *existing = resource;
        } else {
            self.flux.push(resource);
        }
    }

    pub fn argocd_applications(&self) -> &[ArgoApplicationInfo] {
        &self.argocd
    }

    pub fn flux_resources(&self) -> &[FluxResourceInfo] {
        &self.flux
    }

    fn argo_owner(&self, app: &ArgoApplicationInfo) -> GitOpsOwner {
        GitOpsOwner {
            tool: GitOpsTool::ArgoCD,
            name: app.name.clone(),
            namespace: Some(app.namespace.clone()),
            resource_kind: None,
            sync_status: app.sync_status.clone(),
            health_status: Some(app.health_status.clone()),
            auto_sync: app.auto_sync,
            suspended: false,
        }
    }

    fn flux_owner(&self, resource: &FluxResourceInfo) -> GitOpsOwner {
        GitOpsOwner {
            tool: GitOpsTool::Flux,
            name: resource.name.clone(),
            namespace: Some(resource.namespace.clone()),
            resource_kind: Some(resource.kind),
            sync_status: if resource.suspended {
                "Suspended".to_string()
            } else if resource.ready {
                "Ready".to_string()
            } else {
                "NotReady".to_string()
            },
            health_status: None,
            auto_sync: !resource.suspended,
            suspended: resource.suspended,
        }
    }

    /// Look up the GitOps owner for a Kubernetes object using annotations and
    /// labels. ArgoCD tracking-id wins, then instance label; Flux kustomize and
    /// helm labels are checked in that order.
    pub fn lookup(&self, meta: &ObjectMeta) -> Option<GitOpsOwner> {
        let namespace = meta.namespace.as_deref().unwrap_or("");
        if let Some(annotations) = &meta.annotations {
            if let Some(tracking_id) = annotations.get(ARGO_TRACKING_ID_ANNOTATION) {
                let app_name = tracking_id.split(':').next().unwrap_or("").trim();
                if !app_name.is_empty() {
                    if let Some(app) = self
                        .argocd
                        .iter()
                        .filter(|app| app.name == app_name)
                        .find(|app| app.namespace == namespace || namespace.is_empty())
                        .or_else(|| self.argocd.iter().find(|app| app.name == app_name))
                    {
                        return Some(self.argo_owner(app));
                    }
                }
            }
        }
        if let Some(labels) = &meta.labels {
            if let Some(instance) = labels.get("app.kubernetes.io/instance") {
                if let Some(app) = self.argocd.iter().find(|app| &app.name == instance) {
                    return Some(self.argo_owner(app));
                }
            }
            if let (Some(name), Some(ns)) = (
                labels.get(FLUX_KUSTOMIZE_NAME_LABEL),
                labels.get(FLUX_KUSTOMIZE_NAMESPACE_LABEL),
            ) {
                if let Some(resource) = self.flux.iter().find(|resource| {
                    resource.kind == FluxKind::Kustomization
                        && &resource.name == name
                        && &resource.namespace == ns
                }) {
                    return Some(self.flux_owner(resource));
                }
            }
            if let (Some(name), Some(ns)) = (
                labels.get(FLUX_HELM_NAME_LABEL),
                labels.get(FLUX_HELM_NAMESPACE_LABEL),
            ) {
                if let Some(resource) = self.flux.iter().find(|resource| {
                    resource.kind == FluxKind::HelmRelease
                        && &resource.name == name
                        && &resource.namespace == ns
                }) {
                    return Some(self.flux_owner(resource));
                }
            }
        }
        None
    }
}

pub fn drift_guard_message(owner: &GitOpsOwner) -> String {
    owner.drift_guard_message()
}

/// Merge patch to request a Flux reconciliation on a Kustomization or HelmRelease.
pub fn flux_reconcile_patch(timestamp_rfc3339: &str) -> Value {
    json!({
        "metadata": {
            "annotations": {
                FLUX_REQUESTED_AT_ANNOTATION: timestamp_rfc3339
            }
        }
    })
}

/// Merge patch to trigger an ArgoCD hard refresh on an Application.
pub fn argocd_hard_refresh_patch() -> Value {
    json!({
        "metadata": {
            "annotations": {
                ARGO_REFRESH_ANNOTATION: "hard"
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(annotations: Option<Value>, labels: Option<Value>) -> ObjectMeta {
        ObjectMeta {
            annotations: annotations.and_then(|v| serde_json::from_value(v).ok()),
            labels: labels.and_then(|v| serde_json::from_value(v).ok()),
            ..Default::default()
        }
    }

    fn index() -> GitOpsIndex {
        let app = serde_json::json!({
            "metadata": {"name": "web", "namespace": "argocd"},
            "spec": {"syncPolicy": {"automated": {"prune": true}}},
            "status": {"sync": {"status": "Synced"}, "health": {"status": "Healthy"}}
        });
        let kustomization = serde_json::json!({
            "kind": "Kustomization",
            "metadata": {"name": "apps", "namespace": "flux-system"},
            "spec": {"suspend": false},
            "status": {"conditions": [{"type": "Ready", "status": "True", "message": "Applied"}]}
        });
        let helm = serde_json::json!({
            "kind": "HelmRelease",
            "metadata": {"name": "db", "namespace": "flux-system"},
            "spec": {"suspend": true},
            "status": {"conditions": [{"type": "Ready", "status": "False"}]}
        });
        GitOpsIndex::from_objects(&[app], &[kustomization, helm])
    }

    #[test]
    fn matches_argocd_tracking_id_and_instance_label() {
        let index = index();
        let by_annotation = index.lookup(&meta(
            Some(json!({"argocd.argoproj.io/tracking-id": "web:apps/Deployment:prod/api"})),
            None,
        ));
        let owner = by_annotation.unwrap();
        assert_eq!(owner.tool, GitOpsTool::ArgoCD);
        assert_eq!(owner.name, "web");
        assert_eq!(owner.sync_status, "Synced");
        assert_eq!(owner.health_status.as_deref(), Some("Healthy"));
        assert!(owner.auto_sync);
        assert_eq!(
            drift_guard_message(&owner),
            "Managed by ArgoCD 'web' (auto-sync enabled). Manual cluster edits may be reverted on next reconciliation."
        );

        let by_label = index.lookup(&meta(
            None,
            Some(json!({"app.kubernetes.io/instance": "web"})),
        ));
        assert_eq!(by_label.unwrap().tool, GitOpsTool::ArgoCD);
    }

    #[test]
    fn matches_flux_kustomization_and_helmrelease_labels() {
        let index = index();
        let kustomize_owner = index
            .lookup(&meta(
                None,
                Some(json!({
                    "kustomize.toolkit.fluxcd.io/name": "apps",
                    "kustomize.toolkit.fluxcd.io/namespace": "flux-system"
                })),
            ))
            .unwrap();
        assert_eq!(kustomize_owner.tool, GitOpsTool::Flux);
        assert_eq!(kustomize_owner.resource_kind, Some(FluxKind::Kustomization));
        assert_eq!(kustomize_owner.sync_status, "Ready");
        assert!(!kustomize_owner.suspended);

        let helm_owner = index
            .lookup(&meta(
                None,
                Some(json!({
                    "helm.toolkit.fluxcd.io/name": "db",
                    "helm.toolkit.fluxcd.io/namespace": "flux-system"
                })),
            ))
            .unwrap();
        assert_eq!(helm_owner.resource_kind, Some(FluxKind::HelmRelease));
        assert_eq!(helm_owner.sync_status, "Suspended");
        assert!(helm_owner.suspended);
        assert!(!helm_owner.auto_sync);
        assert!(drift_guard_message(&helm_owner).contains("Flux 'db' (auto-sync suspended)"));
    }

    #[test]
    fn unmatched_objects_return_none_and_patches_have_expected_annotations() {
        let index = index();
        assert!(index
            .lookup(&meta(None, Some(json!({"app": "unmanaged"}))))
            .is_none());
        assert_eq!(
            flux_reconcile_patch("2026-01-01T00:00:00Z")["metadata"]["annotations"]
                ["reconcile.fluxcd.io/requestedAt"],
            "2026-01-01T00:00:00Z"
        );
        assert_eq!(
            argocd_hard_refresh_patch()["metadata"]["annotations"]["argocd.argoproj.io/refresh"],
            "hard"
        );
    }
}

use k8s_openapi::api::core::v1::{Node, Pod};
use k8s_openapi::apimachinery::pkg::apis::meta::v1::ObjectMeta;

use super::capabilities::ClusterCapabilities;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadgeTone {
    Neutral,
    Info,
    Success,
    Warning,
    Danger,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Badge {
    pub label: String,
    pub tone: BadgeTone,
    pub tooltip: Option<String>,
}

impl Badge {
    pub fn new(label: impl Into<String>, tone: BadgeTone) -> Self {
        Self {
            label: label.into(),
            tone,
            tooltip: None,
        }
    }

    pub fn with_tooltip(mut self, tooltip: impl Into<String>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }
}

/// Extension point used by optional modules to annotate rows in the shared
/// resource browser without coupling modules to the UI.
pub trait WorkloadInspector: Send + Sync {
    fn id(&self) -> &'static str;

    fn is_enabled(&self, caps: ClusterCapabilities) -> bool;

    fn pod_badges(&self, _pod: &Pod) -> Vec<Badge> {
        Vec::new()
    }

    fn node_badges(&self, _node: &Node) -> Vec<Badge> {
        Vec::new()
    }

    fn resource_badges(&self, _meta: &ObjectMeta, _gvk: &str) -> Vec<Badge> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct StaticInspector;

    impl WorkloadInspector for StaticInspector {
        fn id(&self) -> &'static str {
            "static"
        }

        fn is_enabled(&self, caps: ClusterCapabilities) -> bool {
            caps.contains(ClusterCapabilities::KUEUE)
        }
    }

    #[test]
    fn badge_builder_sets_tooltip() {
        let badge = Badge::new("Idle GPU", BadgeTone::Warning).with_tooltip("No work for 15m");
        assert_eq!(badge.label, "Idle GPU");
        assert_eq!(badge.tone, BadgeTone::Warning);
        assert_eq!(badge.tooltip.as_deref(), Some("No work for 15m"));
    }

    #[test]
    fn trait_gates_on_capabilities() {
        let inspector = StaticInspector;
        assert!(!inspector.is_enabled(ClusterCapabilities::empty()));
        assert!(inspector.is_enabled(ClusterCapabilities::KUEUE));
        assert!(inspector.pod_badges(&Pod::default()).is_empty());
    }
}

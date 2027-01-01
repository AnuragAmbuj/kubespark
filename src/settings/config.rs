use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppSettings {
    pub appearance: AppearanceSettings,
    pub kubernetes: KubernetesSettings,
    pub editor: EditorSettings,
    pub window: WindowSettings,
    #[serde(default)]
    pub observability: ObservabilitySettings,
    #[serde(default)]
    pub resources_table: ResourceTableSettings,
    #[serde(default)]
    pub dvr: DvrSettings,
    #[serde(default)]
    pub finops: FinOpsSettings,
    #[serde(default)]
    pub ui: UiSessionSettings,
    #[serde(default)]
    pub ai_privacy: AiPrivacySettings,
}

/// Inline AI & Privacy configuration (per-context, explicit click only, secrets excluded).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiPrivacySettings {
    /// Policy: "local_only", "hybrid", or "disabled".
    pub provider_policy: String,
    /// Local Ollama endpoint (defaults to localhost).
    pub local_ollama_url: String,
    /// Monthly spend cap in USD for optional cloud fallback.
    pub monthly_spend_cap_usd: f32,
    /// Never trigger AI calls automatically in the background.
    pub explicit_click_only: bool,
    /// Mandatory exclusion of Kubernetes Secrets and env values (cannot be disabled).
    pub exclude_secrets: bool,
}

impl Default for AiPrivacySettings {
    fn default() -> Self {
        Self {
            provider_policy: "local_only".to_string(),
            local_ollama_url: "http://127.0.0.1:11434".to_string(),
            monthly_spend_cap_usd: 15.0,
            explicit_click_only: true,
            exclude_secrets: true,
        }
    }
}

/// Persisted workspace UI session (UI state only, never cluster data).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UiSessionSettings {
    /// Open workspace tabs with their active view and selection.
    pub workspace_tabs: Vec<PersistedWorkspaceTab>,
    /// Index into `workspace_tabs` for the active tab.
    pub active_tab: usize,
    /// Sidebar group names collapsed by the user.
    pub sidebar_collapsed_groups: Vec<String>,
    /// Sidebar row ids hidden by the user.
    pub sidebar_hidden_items: Vec<String>,
    /// Optional custom order for sidebar rows within their groups.
    pub sidebar_item_order: Vec<String>,
    /// Persisted vertical scroll offsets (UI state only, Issue #12).
    pub sidebar_scroll_y: f32,
    pub table_scroll_y: f32,
    pub logs_scroll_y: f32,
}

/// Serializable description of a workspace tab.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct PersistedWorkspaceTab {
    /// Logical view identifier such as "dashboard", "resource:Pod",
    /// "accelerators", "inference", "training", "data" or "virtualmachines".
    pub view: String,
    pub selected_namespace: Option<String>,
    pub selected_resource_kind: String,
    pub selected_resource_name: String,
    pub selected_resource_namespace: Option<String>,
    pub show_detail: bool,
    pub inspector_tab: String,
}

/// Local Incident DVR configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DvrSettings {
    pub enabled: bool,
    pub retention_minutes: u64,
    pub disk_cap_mb: u64,
}

impl Default for DvrSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            retention_minutes: 120,
            disk_cap_mb: 250,
        }
    }
}

/// Instant Live FinOps configuration and per-cluster overrides.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct FinOpsSettings {
    pub discount_pct: f32,
    pub fallback_vcpu_hr: f64,
    pub fallback_gib_hr: f64,
    pub fallback_gpu_hr: f64,
    pub fallback_gpu_model_rates: BTreeMap<String, f64>,
    pub storage_rate_per_gib_mo: f64,
    pub catalog_refresh_enabled: bool,
    pub catalog_last_checked_ms: i64,
}

impl Default for FinOpsSettings {
    fn default() -> Self {
        Self {
            discount_pct: 0.0,
            fallback_vcpu_hr: 0.0,
            fallback_gib_hr: 0.0,
            fallback_gpu_hr: 0.0,
            fallback_gpu_model_rates: BTreeMap::new(),
            storage_rate_per_gib_mo: 0.08,
            catalog_refresh_enabled: true,
            catalog_last_checked_ms: 0,
        }
    }
}

/// Persisted layout and ordering preferences for the resource DataTable.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ResourceTableSettings {
    /// Active sort column and direction; empty column means cluster order.
    pub sort: Option<ResourceTableSort>,
    /// User-resized column widths, keyed by stable column key.
    pub column_widths: BTreeMap<String, f32>,
    /// User-reordered column keys from left to right.
    pub column_order: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceTableSort {
    pub column: String,
    pub direction: SortDirection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortDirection {
    Ascending,
    Descending,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ObservabilitySettings {
    /// Discover Prometheus/Loki Services in the cluster automatically.
    pub auto_discover: bool,
    /// Scrape pods annotated with prometheus.io/scrape=true directly.
    pub direct_pod_scrape: bool,
    /// Optional explicit Prometheus base URL (overrides discovery).
    pub prometheus_url: String,
    /// Optional explicit Loki base URL (overrides discovery).
    pub loki_url: String,
    /// How often application telemetry refreshes, in seconds (0 = off).
    pub refresh_seconds: u64,
}

impl Default for ObservabilitySettings {
    fn default() -> Self {
        Self {
            auto_discover: true,
            direct_pod_scrape: true,
            prometheus_url: String::new(),
            loki_url: String::new(),
            refresh_seconds: 10,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceSettings {
    /// Follow macOS/desktop light/dark appearance when true; `theme` is then
    /// resolved to the matching default light or dark palette.
    pub follow_system_appearance: bool,

    /// Enable glassomorphic effects (blur, transparency)
    pub glassomorphism_enabled: bool,

    /// Blur intensity (0.0 - 100.0)
    pub blur_intensity: f32,

    /// Background opacity for glass panels (0.0 - 1.0)
    pub glass_opacity: f32,

    /// Theme selection
    pub theme: Theme,

    /// Font size for UI elements
    pub ui_font_size: f32,

    /// Font size for code/YAML
    pub code_font_size: f32,

    /// UI font family
    pub ui_font_family: String,

    /// Code font family
    pub code_font_family: String,

    /// Show sidebar icons
    pub show_sidebar_icons: bool,

    /// Sidebar width
    pub sidebar_width: f32,

    /// Enable animations
    pub animations_enabled: bool,

    /// Animation duration in milliseconds
    pub animation_duration: u32,

    /// Is sidebar collapsed
    pub sidebar_collapsed: bool,
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            follow_system_appearance: true,
            glassomorphism_enabled: true,
            blur_intensity: 20.0,
            glass_opacity: 0.85,
            theme: Theme::Dark,
            ui_font_size: 13.0,
            code_font_size: 12.0,
            ui_font_family: "'SF Pro Display', 'Inter', 'Segoe UI', system-ui, sans-serif"
                .to_string(),
            code_font_family: "'JetBrains Mono', 'Fira Code', 'SF Mono', Menlo, monospace"
                .to_string(),
            show_sidebar_icons: true,
            sidebar_width: 224.0,
            animations_enabled: true,
            animation_duration: 200,
            sidebar_collapsed: false,
        }
    }
}

impl AppearanceSettings {
    /// Resolve the active palette from the system light/dark state.
    /// When `follow_system_appearance` is enabled, the resolved palette is
    /// Quiet Obsidian on a dark desktop and Alabaster Paper on a light desktop.
    pub fn resolved_theme(&self, system_is_dark: bool) -> Theme {
        if self.follow_system_appearance {
            if system_is_dark {
                Theme::Dark
            } else {
                Theme::Light
            }
        } else {
            self.theme
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    Dark,
    Light,
    CatppuccinLatte,
    SolarizedLight,
    GitHubLight,
    HighContrastLight,
    Parchment,
    SageMist,
    TokyoNight,
    CatppuccinMocha,
    Dracula,
    Nord,
    HighContrast,
    HighContrastBlue,
    EmberContrast,
    TwilightSlate,
    Cinder,
}

impl Theme {
    pub fn all() -> Vec<Theme> {
        vec![
            Theme::Dark,
            Theme::Light,
            Theme::CatppuccinLatte,
            Theme::SolarizedLight,
            Theme::GitHubLight,
            Theme::HighContrastLight,
            Theme::Parchment,
            Theme::SageMist,
            Theme::TokyoNight,
            Theme::CatppuccinMocha,
            Theme::Dracula,
            Theme::Nord,
            Theme::HighContrast,
            Theme::HighContrastBlue,
            Theme::EmberContrast,
            Theme::TwilightSlate,
            Theme::Cinder,
        ]
    }

    pub fn name(&self) -> &'static str {
        match self {
            Theme::Dark => "Quiet Obsidian",
            Theme::Light => "Alabaster Paper",
            Theme::CatppuccinLatte => "Catppuccin Latte",
            Theme::SolarizedLight => "Solarized Light",
            Theme::GitHubLight => "GitHub Light",
            Theme::HighContrastLight => "High Contrast Light",
            Theme::Parchment => "Parchment",
            Theme::SageMist => "Sage Mist",
            Theme::TokyoNight => "Tokyo Night",
            Theme::CatppuccinMocha => "Catppuccin Mocha",
            Theme::Dracula => "Dracula",
            Theme::Nord => "Nord",
            Theme::HighContrast => "High Contrast",
            Theme::HighContrastBlue => "High Contrast Blue",
            Theme::EmberContrast => "Ember Contrast",
            Theme::TwilightSlate => "Twilight Slate",
            Theme::Cinder => "Cinder",
        }
    }

    pub fn is_light(&self) -> bool {
        matches!(
            self,
            Theme::Light
                | Theme::CatppuccinLatte
                | Theme::SolarizedLight
                | Theme::GitHubLight
                | Theme::HighContrastLight
                | Theme::Parchment
                | Theme::SageMist
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct KubernetesSettings {
    /// Auto-refresh interval in seconds (0 = disabled)
    pub auto_refresh_interval: u64,

    /// Default namespace to select on startup
    pub default_namespace: String,

    /// Show system namespaces (kube-system, etc.)
    pub show_system_namespaces: bool,

    /// Maximum number of items to display per resource type
    pub max_items_per_page: usize,

    /// Enable real-time watch mode
    pub watch_mode_enabled: bool,

    /// Kubeconfig path (empty = default)
    pub kubeconfig_path: String,

    /// Context to use (empty = current context)
    pub context: String,

    /// Show resource metrics (CPU, memory)
    pub show_metrics: bool,

    /// Enable event notifications
    pub enable_notifications: bool,

    /// Global read-only lock: disables every mutating action.
    pub read_only: bool,

    /// Idle GPU detector threshold percentage.
    pub gpu_idle_threshold_pct: f32,

    /// Idle GPU detector duration in minutes.
    pub gpu_idle_duration_minutes: u64,

    /// Run the GPU idle detector in the background even when not on the view.
    pub background_gpu_watcher: bool,

    /// Watch kubeconfig on disk and reconnect when credentials change.
    pub auto_reload_kubeconfig: bool,

    /// Contexts pinned to the top of the cluster picker and palette.
    pub pinned_contexts: Vec<String>,

    /// Namespaces pinned to the sidebar and picker.
    pub pinned_namespaces: Vec<String>,
}

impl Default for KubernetesSettings {
    fn default() -> Self {
        Self {
            auto_refresh_interval: 30,
            default_namespace: "default".to_string(),
            show_system_namespaces: true,
            max_items_per_page: 100,
            watch_mode_enabled: true,
            kubeconfig_path: String::new(),
            context: String::new(),
            show_metrics: true,
            enable_notifications: true,
            read_only: false,
            gpu_idle_threshold_pct: 5.0,
            gpu_idle_duration_minutes: 15,
            background_gpu_watcher: false,
            auto_reload_kubeconfig: true,
            pinned_contexts: Vec::new(),
            pinned_namespaces: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditorSettings {
    /// Enable YAML syntax highlighting
    pub syntax_highlighting: bool,

    /// Show line numbers in YAML editor
    pub show_line_numbers: bool,

    /// Tab size for YAML indentation
    pub tab_size: usize,

    /// Use spaces instead of tabs
    pub use_spaces: bool,

    /// Enable YAML validation
    pub yaml_validation: bool,

    /// Word wrap in editor
    pub word_wrap: bool,

    /// Show whitespace characters
    pub show_whitespace: bool,
}

impl Default for EditorSettings {
    fn default() -> Self {
        Self {
            syntax_highlighting: true,
            show_line_numbers: true,
            tab_size: 2,
            use_spaces: true,
            yaml_validation: true,
            word_wrap: false,
            show_whitespace: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowSettings {
    /// Remember window size and position
    pub remember_window_state: bool,

    /// Last window frame saved when the window moved or resized.
    pub last_window_x: Option<f32>,
    pub last_window_y: Option<f32>,
    pub last_window_width: Option<f32>,
    pub last_window_height: Option<f32>,

    /// Last selected Settings topic, restored when Settings opens.
    pub last_settings_tab: String,

    /// Whether the title-bar trailing toolbar group is visible.
    pub toolbar_visible: bool,

    /// Start in fullscreen
    pub start_fullscreen: bool,

    /// Show traffic light buttons (macOS)
    pub show_traffic_lights: bool,

    /// Traffic light position X
    pub traffic_light_x: f32,

    /// Traffic light position Y
    pub traffic_light_y: f32,

    /// Transparent titlebar
    pub transparent_titlebar: bool,

    /// Show status bar
    pub show_status_bar: bool,
}

impl Default for WindowSettings {
    fn default() -> Self {
        Self {
            remember_window_state: true,
            last_window_x: None,
            last_window_y: None,
            last_window_width: None,
            last_window_height: None,
            last_settings_tab: "Appearance".to_string(),
            toolbar_visible: true,
            start_fullscreen: false,
            show_traffic_lights: true,
            traffic_light_x: 20.0,
            traffic_light_y: 24.0,
            transparent_titlebar: true,
            show_status_bar: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn observability_defaults_apply_to_old_and_partial_settings() {
        let mut old_settings = serde_json::to_value(AppSettings::default()).unwrap();
        old_settings
            .as_object_mut()
            .unwrap()
            .remove("observability");
        let migrated: AppSettings = serde_json::from_value(old_settings.clone()).unwrap();
        assert!(migrated.observability.auto_discover);
        assert!(migrated.observability.direct_pod_scrape);
        assert_eq!(migrated.observability.refresh_seconds, 10);

        old_settings
            .as_object_mut()
            .unwrap()
            .remove("resources_table");
        let migrated: AppSettings = serde_json::from_value(old_settings).unwrap();
        assert!(migrated.resources_table.sort.is_none());
        assert!(migrated.resources_table.column_widths.is_empty());
        assert!(migrated.resources_table.column_order.is_empty());

        let partial: ObservabilitySettings =
            serde_json::from_str(r#"{"refresh_seconds":30}"#).unwrap();
        assert!(partial.auto_discover);
        assert_eq!(partial.refresh_seconds, 30);
        assert!(partial.prometheus_url.is_empty());
    }

    #[test]
    fn kubeconfig_management_settings_default_and_migrate() {
        let settings = KubernetesSettings::default();
        assert!(settings.auto_reload_kubeconfig);
        assert!(settings.pinned_contexts.is_empty());
        assert!(settings.pinned_namespaces.is_empty());

        let migrated: KubernetesSettings = serde_json::from_str("{}").unwrap();
        assert!(migrated.auto_reload_kubeconfig);
    }

    #[test]
    fn theme_catalog_includes_multiple_light_themes_with_distinct_names() {
        let themes = Theme::all();
        assert_eq!(themes.len(), 17);
        assert_eq!(themes.iter().filter(|t| t.is_light()).count(), 7);
        for theme in themes {
            assert!(
                theme.is_light()
                    == matches!(
                        theme,
                        Theme::Light
                            | Theme::CatppuccinLatte
                            | Theme::SolarizedLight
                            | Theme::GitHubLight
                            | Theme::HighContrastLight
                            | Theme::Parchment
                            | Theme::SageMist
                    )
            );
        }
        let mut names: Vec<&str> = Theme::all().iter().map(|t| t.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 17);
        let roundtrip: Theme =
            serde_json::from_str(&serde_json::to_string(&Theme::SolarizedLight).unwrap()).unwrap();
        assert_eq!(roundtrip, Theme::SolarizedLight);
    }
}

use crate::core::auth::{self, AuthReport};
use crate::core::capabilities::{CapabilityRegistry, ClusterCapabilities};
use crate::core::clean_yaml::{clean_resource_yaml, export_filename};
use crate::core::diagnose::diagnose_error;
use crate::core::dvr::{now_ms, DvrEvent, DvrHandle, DvrReader, DvrStatus, MetricSample};
use crate::core::fuzzy::best_fuzzy_score;
use crate::core::kubectl;
use crate::core::kv::{container_images, data_for_resource, ContainerImage};
use crate::core::references::ResourceRef;
use crate::core::tabs::{NavHistory, Tabs};
use crate::modules::extensions::databases::{
    cnpg_backup_manifest, cnpg_reload_patch, CnpgClusterInfo,
};
use crate::modules::extensions::gitops::{
    argocd_hard_refresh_patch, flux_reconcile_patch, FluxKind, GitOpsIndex, GitOpsOwner, GitOpsTool,
};
use crate::modules::extensions::hubble::{
    flow_to_row, FlowBuffer, HubbleFilter, HubbleFlowSession, HUBBLE_FLOW_BUFFER_CAP,
};
use crate::modules::extensions::kubevirt::{
    connect_serial_console, start_vnc_bridge, vm_action_request, VirtualMachineInfo, VmAction,
    VncBridgeGuard,
};
use crate::modules::finops::{
    collect_finops_snapshot, FinOpsEngine, FinOpsSnapshot, PodCost, PricingCatalog, WorkloadCost,
};
use crate::modules::gpu::waste::{IdleGpuDetector, WasteConfig};
use crate::modules::inference::detector::InferenceWorkload;
use crate::modules::inference::smoke_test::{
    open_smoke_session, run_chat_smoke_test, run_embeddings_smoke_test, SmokeTestResult,
    SmokeTestSession,
};
use crate::modules::snapshot::{
    collect_gpu_table_snapshot, fetch_gitops_index, replay_extension_snapshot, ExtensionCollector,
    ExtensionSnapshot, ExtensionViewKind, GpuTableSnapshot,
};
use crate::modules::training::grouping::TrainingJobGroup;
use crate::modules::training::rank_logs::{
    select_worker_streams, WorkerCandidate, MAX_WORKER_STREAMS,
};
use crate::ui::views::{render_extension_view, ExtensionViewActions};
use futures::channel::oneshot;
use gpui::component::input::{Editor, EditorState, Input, InputEvent, InputState};
use gpui::component::table::{ColumnSort, TableEvent, TableState};
use gpui::component::{h_resizable, resizable_panel, ResizableState, TitleBar};
use gpui::prelude::*;
use gpui::*;
use gpui::{AsyncApp, Context, InteractiveElement, Task, WeakEntity};
use log::{error, info};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use crate::kubernetes::admin::{
    ApiType, DrainReport, DynamicSummary, ExecOutput, NodeMetric, PodMetric, PortForwardSession,
};
use crate::kubernetes::cloud::{
    self, CloudCluster, CloudImportRequest, CloudListOptions, CloudProvider,
};
use crate::kubernetes::{
    cluster_event_from_item, event_age_ms, event_timestamp_ms, sort_event_items, ClusterEvent,
    ClusterOverview, ContextInfo, KubeClient, ResourceItem, ResourceKind,
};
use crate::menu::{ActiveMenuView, MenuModule, MenuState};
use crate::observability::{EbpfCollector, EbpfMetricsSnapshot, ObservabilitySnapshot};
use crate::settings::manager::SettingsManager;
use crate::settings::ui::SettingsWindow;
use crate::settings::Theme;
use crate::settings::{DvrSettings, ResourceTableSort, SortDirection};
use crate::theme::{sync_component_theme, ThemeColors, ThemeExt};
use crate::ui::components::{ui_button_with_icon, ButtonVariant, TooltipExt};
use crate::ui::dashboard::{UsageSample, MAX_USAGE_SAMPLES};
use crate::ui::detail_view::AdminAction;
use crate::ui::dvr_bar::{DvrBarActions, DvrBarView};
use crate::ui::resource_list::{
    push_row_sample, AdminCallback, NodeRowMetrics, PodRowMetrics, ResourceCallback, ResourceKey,
    ResourceRowMetrics, ResourceTableActions, ResourceTableDelegate, RowSample, SortChangeHandler,
};
use crate::ui::{
    icons, ActiveView, DashboardView, DetailView, GlassStyle, InspectorTab, LogView,
    ResourceListView, Sidebar,
};

/// Height of the custom title bar shared by the renderer and the window setup.
pub const TITLEBAR_HEIGHT: Pixels = px(44.0);
/// Width of the sidebar icon rail when collapsed. Kept wide enough on macOS to
/// hold the sidebar toggle beside the traffic lights without moving it into
/// the content tab strip.
pub const COLLAPSED_SIDEBAR_WIDTH: Pixels = px(96.0);
/// macOS traffic-light inset that vertically centers the 14px native buttons
/// inside the 44px title bar: (44 - 14) / 2 = 15.
pub const TRAFFIC_LIGHT_Y: Pixels = px(15.0);

type DvrGpuMap = Arc<std::sync::RwLock<std::collections::HashMap<String, (f64, Option<i64>)>>>;

pub struct KubeSparkApp {
    kube_client: Arc<KubeClient>,
    active_view: ActiveView,
    selected_namespace: Option<String>,
    resources: Vec<ResourceItem>,
    overview: Option<ClusterOverview>,
    is_loading: bool,
    is_dashboard_loading: bool,
    request_id: u64,
    dashboard_request_id: u64,
    context_generation: u64,
    selected_resource: Option<ResourceItem>,
    multi_selected: Vec<ResourceKey>,
    multi_anchor: Option<ResourceKey>,
    recent_palette_queries: Vec<String>,
    system_reduce_transparency: bool,
    force_reduce_motion: bool,
    suppress_table_select_event: bool,
    pending_delete: Option<ResourceItem>,
    is_deleting: bool,
    connection_status: ConnectionStatus,
    sidebar_width: Pixels,
    resizable_state: Entity<ResizableState>,
    is_sidebar_collapsed: bool,
    detail_width: Pixels,
    show_detail: bool,
    settings_manager: Arc<SettingsManager>,
    show_settings: bool,
    toolbar_visible: bool,
    available_contexts: Vec<ContextInfo>,
    available_namespaces: Vec<String>,
    current_context: String,
    show_context_menu: bool,
    inspector_tab: InspectorTab,
    last_error: Option<String>,
    // Watch streams for real-time updates
    watch_streams: Vec<Task<()>>,
    // Log follow streams
    log_follow_handles: Vec<Task<()>>,
    // Administrative surfaces
    overlay: Overlay,
    overlay_seq: u64,
    initialized_overlay_id: Option<u64>,
    overlay_focus: FocusHandle,
    filter: Entity<InputState>,
    resource_table: Entity<TableState<ResourceTableDelegate>>,
    manifest_input: Entity<EditorState>,
    scale_input: Entity<InputState>,
    exec_input: Entity<InputState>,
    port_input: Entity<InputState>,
    catalog_input: Entity<InputState>,
    palette_input: Entity<InputState>,
    settings_kubeconfig_input: Entity<InputState>,
    cloud_cluster_input: Entity<InputState>,
    cloud_region_input: Entity<InputState>,
    cloud_profile_input: Entity<InputState>,
    cloud_project_input: Entity<InputState>,
    cloud_resource_group_input: Entity<InputState>,
    pending_filter_clear: bool,
    _subscriptions: Vec<Subscription>,
    pod_metrics: Vec<PodMetric>,
    node_metrics: Vec<NodeMetric>,
    pod_metric_history: std::collections::HashMap<String, Vec<RowSample>>,
    node_metric_history: std::collections::HashMap<String, Vec<RowSample>>,
    usage_history: Vec<UsageSample>,
    port_forwards: Vec<PortForwardSession>,
    observability: ObservabilitySnapshot,
    observability_loading: bool,
    ebpf_metrics: EbpfMetricsSnapshot,
    ebpf_metrics_loading: bool,
    ebpf_watcher_running: bool,
    capability_registry: CapabilityRegistry,
    extension_snapshot: ExtensionSnapshot,
    extension_snapshot_loading: bool,
    extension_view_task: Option<Task<()>>,
    extension_tab: usize,
    gitops_index: GitOpsIndex,
    hubble_flow_task: Option<Task<()>>,
    hubble_flows: FlowBuffer,
    hubble_status: Option<String>,
    hubble_error: Option<String>,
    hubble_dropped_only: bool,
    smoke_prompt_input: Entity<InputState>,
    background_gpu_task: Option<Task<()>>,
    gpu_table_snapshot: GpuTableSnapshot,
    // Local Incident DVR state
    dvr: Option<DvrHandle>,
    dvr_reader: Option<DvrReader>,
    dvr_tasks: Vec<Task<()>>,
    dvr_timeline_task: Option<Task<()>>,
    dvr_oldest_ms: Option<i64>,
    dvr_newest_ms: Option<i64>,
    dvr_incidents: Vec<DvrEvent>,
    dvr_gaps: Vec<(i64, i64)>,
    dvr_time_travel_ms: Option<i64>,
    dvr_replay_resources: Vec<ResourceItem>,
    dvr_replay_extension: Option<ExtensionSnapshot>,
    dvr_scrub_seq: u64,
    dvr_last_scrub_at: Option<std::time::Instant>,
    dvr_bar_collapsed: bool,
    dvr_export_message: Option<(String, bool)>,
    dvr_gpu_map: DvrGpuMap,
    dvr_config: Option<DvrSettings>,
    // Instant Live FinOps ($ Cost Lens)
    finops_enabled: bool,
    finops_snapshot: Arc<FinOpsSnapshot>,
    finops_loading: bool,
    finops_error: Option<String>,
    finops_show_drawer: bool,
    finops_breakdown: Option<FinOpsBreakdown>,
    finops_task: Option<Task<()>>,
    finops_idle_detector: Arc<std::sync::Mutex<IdleGpuDetector>>,
    // Workspace tabs, split pane and navigation history
    tabs: Tabs<TabState>,
    split_pane: Option<SplitPane>,
    split_request: u64,
    nav_history: NavHistory<NavLocation>,
    resource_cache: Vec<ResourceItem>,
    pending_focus: Option<ResourceItem>,
    notice: Option<String>,
    last_menu_state: Option<MenuState>,
    pending_force_delete: bool,
    // Log viewer filter input
    log_filter_input: Entity<InputState>,
    pending_log_filter_clear: bool,
    // Quick action inputs
    kv_key_input: Entity<InputState>,
    kv_value_input: Entity<InputState>,
    image_input: Entity<InputState>,
    // Auth/kubeconfig auto-watch
    auth_report: Option<AuthReport>,
    kubeconfig_stamp: Option<auth::FileStamp>,
    kubeconfig_task: Option<Task<()>>,
    shutdown: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ConnectionStatus {
    Connecting,
    Connected,
    Error(String),
}

/// The modal currently owning the screen, if any. Only one runs at a time so
/// that every destructive operation has a single, obvious confirmation.
enum Overlay {
    None,
    Manifest(ManifestEditor),
    Scale(ScaleEditor),
    Exec(ExecPanel),
    PortForward(PortForwardPanel),
    Confirm(ConfirmDialog),
    Namespace(NamespacePicker),
    Catalog(CatalogBrowser),
    Palette(CommandPalette),
    CloudConnect(CloudConnect),
    SmokeTest(SmokeTestPanel),
    RankLogs(RankLogsPanel),
    SerialConsole(SerialConsolePanel),
    VncBridge(VncBridgePanel),
    KeyValues(KvEditor),
    ImageUpdate(ImageEditor),
    About,
}

impl Overlay {
    fn id(&self) -> Option<u64> {
        match self {
            Overlay::None => None,
            Overlay::Manifest(editor) => Some(editor.id),
            Overlay::Scale(editor) => Some(editor.id),
            Overlay::Exec(editor) => Some(editor.id),
            Overlay::PortForward(editor) => Some(editor.id),
            Overlay::Confirm(editor) => Some(editor.id),
            Overlay::Namespace(editor) => Some(editor.id),
            Overlay::Catalog(editor) => Some(editor.id),
            Overlay::Palette(editor) => Some(editor.id),
            Overlay::CloudConnect(editor) => Some(editor.id),
            Overlay::SmokeTest(editor) => Some(editor.id),
            Overlay::RankLogs(editor) => Some(editor.id),
            Overlay::SerialConsole(editor) => Some(editor.id),
            Overlay::VncBridge(editor) => Some(editor.id),
            Overlay::KeyValues(editor) => Some(editor.id),
            Overlay::ImageUpdate(editor) => Some(editor.id),
            Overlay::About => None,
        }
    }
}

struct ManifestEditor {
    id: u64,
    title: String,
    subtitle: String,
    initial_yaml: String,
    is_busy: bool,
    can_delete: bool,
    delete_armed: bool,
    message: Option<String>,
    error: Option<String>,
    gitops_owner: Option<GitOpsOwner>,
}

struct ScaleEditor {
    id: u64,
    resource: ResourceItem,
    initial_value: String,
    is_busy: bool,
    message: Option<String>,
    error: Option<String>,
}

struct ExecPanel {
    id: u64,
    resource: ResourceItem,
    containers: Vec<String>,
    container: Option<String>,
    initial_command: String,
    is_busy: bool,
    output: Option<ExecOutput>,
    error: Option<String>,
}

struct PortForwardPanel {
    id: u64,
    resource: ResourceItem,
    initial_port: String,
    is_busy: bool,
    message: Option<String>,
    error: Option<String>,
}

struct CatalogBrowser {
    id: u64,
    types: Vec<ApiType>,
    is_loading: bool,
    error: Option<String>,
    selected: Option<CatalogObjects>,
}

struct CatalogObjects {
    token: u64,
    api_type: ApiType,
    namespace: Option<String>,
    objects: Vec<DynamicSummary>,
    is_loading: bool,
    error: Option<String>,
    busy: bool,
}

impl CatalogBrowser {
    fn visible_types(&self, raw_query: &str) -> Vec<ApiType> {
        let query = raw_query.trim().to_lowercase();
        self.types
            .iter()
            .filter(|api_type| {
                query.is_empty()
                    || api_type.label().to_lowercase().contains(&query)
                    || api_type.plural.to_lowercase().contains(&query)
            })
            .cloned()
            .collect()
    }

    fn visible_objects(&self, raw_query: &str) -> Vec<DynamicSummary> {
        let query = raw_query.trim().to_lowercase();
        let Some(selected) = &self.selected else {
            return Vec::new();
        };
        selected
            .objects
            .iter()
            .filter(|object| {
                query.is_empty()
                    || object.name.to_lowercase().contains(&query)
                    || object.qualified_name().to_lowercase().contains(&query)
            })
            .cloned()
            .collect()
    }
}

#[derive(Clone)]
#[allow(clippy::large_enum_variant)]
enum PaletteAction {
    Dashboard,
    Resource(ResourceKind),
    Catalog,
    Settings,
    Namespace(Option<String>),
    Context(String),
    CloudConnect,
    OpenResource(ResourceItem),
    Reconnect,
    TogglePinContext(String),
    TogglePinNamespace(String),
}

struct PaletteEntry {
    label: String,
    hint: String,
    search: String,
    action: PaletteAction,
}

impl PaletteEntry {
    fn new(
        label: String,
        hint: impl Into<String>,
        search: impl Into<String>,
        action: PaletteAction,
    ) -> Self {
        Self {
            label,
            hint: hint.into(),
            search: search.into(),
            action,
        }
    }
}

struct CommandPalette {
    id: u64,
    entries: Vec<PaletteEntry>,
    selected: usize,
}

impl CommandPalette {
    fn visible(&self, query: &str) -> Vec<&PaletteEntry> {
        filter_palette_entries(query, &self.entries)
    }
}

/// Case-insensitive filter shared by the palette's rendering and selection.
fn filter_palette_entries<'a>(query: &str, entries: &'a [PaletteEntry]) -> Vec<&'a PaletteEntry> {
    let query = query.trim();
    if query.is_empty() {
        return entries.iter().collect();
    }
    let mut scored: Vec<(usize, i32, &PaletteEntry)> = entries
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            best_fuzzy_score(query, &[&entry.label, &entry.search, &entry.hint])
                .map(|score| (index, score, entry))
        })
        .collect();
    scored.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(&right.0)));
    scored.into_iter().map(|(_, _, entry)| entry).collect()
}
struct NamespacePicker {
    id: u64,
    focus: FocusHandle,
    current: Option<String>,
    namespaces: Vec<String>,
}

struct CloudConnect {
    id: u64,
    provider: CloudProvider,
    clusters: Vec<CloudCluster>,
    is_loading: bool,
    is_busy: bool,
    error: Option<String>,
    message: Option<String>,
    selected_cluster: Option<String>,
}

struct ConfirmDialog {
    id: u64,
    focus: FocusHandle,
    title: String,
    message: String,
    confirm_label: String,
    command: PendingCommand,
    is_busy: bool,
    error: Option<String>,
}

#[derive(Clone)]
enum PendingCommand {
    Drain(ResourceItem),
    Api(ApiMutation),
    ImageUpdate {
        resource: ResourceItem,
        container: String,
        image: String,
    },
    ConfigData {
        resource: ResourceItem,
        is_secret: bool,
        values: BTreeMap<String, String>,
        removed: Vec<String>,
    },
    Restart(ResourceItem),
    BulkDelete {
        resources: Vec<ResourceItem>,
        force: bool,
    },
}

#[derive(Clone)]
struct ApiMutation {
    summary: String,
    method: String,
    path: String,
    body: Option<serde_json::Value>,
    content_type: String,
}

struct SmokeTestPanel {
    id: u64,
    workload: InferenceWorkload,
    status: String,
    session: Option<SmokeTestSession>,
    models: Vec<String>,
    selected_model: usize,
    mode_chat: bool,
    is_busy: bool,
    result: Option<SmokeTestResult>,
    error: Option<String>,
}

struct RankLogsPanel {
    id: u64,
    group: TrainingJobGroup,
    status: String,
    coordinator_pod: Option<String>,
    coordinator_lines: Vec<String>,
    worker_lines: Vec<(usize, String, String)>,
    errors_only: bool,
    banner: Option<String>,
    is_loading: bool,
    error: Option<String>,
}

struct SerialConsolePanel {
    id: u64,
    vm_name: String,
    namespace: String,
    lines: Vec<String>,
    status: String,
    error: Option<String>,
    task: Option<Task<()>>,
}

#[derive(Clone)]
struct FinOpsBreakdown {
    title: String,
    subtitle: String,
    reserved_hr: f64,
    active_hr: Option<f64>,
    waste_hr: Option<f64>,
    idle_gpu_waste_hr: f64,
    cpu_hr: f64,
    ram_hr: f64,
    gpu_hr: f64,
    pvc_hr: f64,
    unpriced: bool,
    hint: String,
    hint_detail: String,
}

struct VncBridgePanel {
    id: u64,
    vm_name: String,
    namespace: String,
    url: Option<String>,
    error: Option<String>,
    guard: Option<VncBridgeGuard>,
    task: Option<Task<()>>,
}

struct KvEditor {
    id: u64,
    resource: ResourceItem,
    is_secret: bool,
    entries: BTreeMap<String, String>,
    original_keys: Vec<String>,
    selected_key: Option<String>,
    is_busy: bool,
    error: Option<String>,
    message: Option<String>,
}

struct ImageEditor {
    id: u64,
    resource: ResourceItem,
    containers: Vec<ContainerImage>,
    selected: usize,
    is_busy: bool,
    error: Option<String>,
    message: Option<String>,
}

#[derive(Clone)]
struct TabState {
    view: ActiveView,
    selected_namespace: Option<String>,
    selected_resource: Option<ResourceItem>,
    show_detail: bool,
    inspector_tab: InspectorTab,
}

#[derive(Clone)]
struct SplitPane {
    view: ActiveView,
    selected_namespace: Option<String>,
    selected_resource: Option<ResourceItem>,
    resources: Vec<ResourceItem>,
    is_loading: bool,
}

#[derive(Clone, Debug, PartialEq)]
#[allow(clippy::large_enum_variant)]
enum NavLocation {
    Dashboard,
    Resources {
        kind: ResourceKind,
        namespace: Option<String>,
        resource: Option<ResourceItem>,
    },
    Extension(ExtensionViewKind),
}

impl KubeSparkApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let kube_client = Arc::new(KubeClient::new());

        info!("Initializing KubeSparkApp");

        // Settings determine which kubeconfig and context to use from startup.
        let settings_manager = Arc::new(SettingsManager::new());
        let startup_dark = !matches!(
            window.appearance(),
            WindowAppearance::Light | WindowAppearance::VibrantLight
        );
        let startup_prefs = settings_manager.get_settings();
        if startup_prefs.appearance.follow_system_appearance {
            let wanted = if startup_dark {
                Theme::Dark
            } else {
                Theme::Light
            };
            if startup_prefs.appearance.theme != wanted {
                let _ = settings_manager.update_settings(|settings| {
                    settings.appearance.theme = wanted;
                });
            }
        }
        let startup_settings = settings_manager.get_settings();
        let startup_kubeconfig_path = startup_settings.kubernetes.kubeconfig_path.clone();
        let startup_context = startup_settings.kubernetes.context.clone();
        let startup_kubeconfig_for_input = startup_kubeconfig_path.clone();
        // Spawn initialization task
        let client_clone = kube_client.clone();
        let mut cx_async = cx.to_async();
        let (tx, rx) = oneshot::channel();

        tokio::spawn(async move {
            let mut err_msg: Option<String> = None;
            let kubeconfig_path = (!startup_kubeconfig_path.trim().is_empty())
                .then_some(startup_kubeconfig_path.as_str());
            let contexts = match KubeClient::list_context_infos(kubeconfig_path).await {
                Ok(c) => c,
                Err(e) => {
                    err_msg = Some(format!("Kubeconfig error: {}", e));
                    Vec::new()
                }
            };
            let current = match KubeClient::get_current_context_with_path(kubeconfig_path).await {
                Ok(_) if !startup_context.trim().is_empty() => startup_context.clone(),
                Ok(c) => c,
                Err(e) => {
                    if err_msg.is_none() {
                        err_msg = Some(format!("Context error: {}", e));
                    }
                    "No Context".to_string()
                }
            };
            let connect_result = if !startup_context.trim().is_empty() {
                client_clone
                    .connect_with_context_and_path(&startup_context, kubeconfig_path)
                    .await
            } else {
                client_clone.connect_with_path(kubeconfig_path).await
            };
            let contexts_after_connect = KubeClient::list_context_infos(kubeconfig_path).await.ok();
            if let Err(e) = connect_result {
                if err_msg.is_none() {
                    err_msg = Some(format!("Cluster connection failed: {}", e));
                }
            }
            let namespaces = client_clone.list_namespaces().await.unwrap_or_default();
            let (overview, overview_error) = if client_clone.is_connected().await {
                match client_clone.get_cluster_overview().await {
                    Ok(overview) => (Some(overview), None),
                    Err(error) => (
                        None,
                        Some(format!("Failed to load cluster overview: {error}")),
                    ),
                }
            } else {
                (None, None)
            };
            let _ = tx.send((
                contexts,
                contexts_after_connect,
                current,
                namespaces,
                overview,
                err_msg,
                overview_error,
            ));
        });

        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                if let Ok((
                    contexts,
                    contexts_after_connect,
                    current,
                    namespaces,
                    overview,
                    err_msg,
                    overview_error,
                )) = rx.await
                {
                    let _ = this.update(&mut cx_async, |app, cx| {
                        if app.context_generation != 0 {
                            return;
                        }
                        app.available_contexts = contexts_after_connect.unwrap_or(contexts);
                        app.available_namespaces = namespaces;
                        app.current_context = current;
                        app.overview = overview;
                        app.is_dashboard_loading = false;
                        if let Some(err) = err_msg.or(overview_error) {
                            app.connection_status = ConnectionStatus::Error(err.clone());
                            app.last_error = Some(err);
                        } else {
                            app.connection_status = ConnectionStatus::Connected;
                            app.last_error = None;
                        }
                        // Load metrics and keep the overview live from the start.
                        app.refresh_dashboard(cx);
                        app.start_overview_watcher(cx);
                        app.start_cluster_events_watcher(cx);
                        app.start_observability_watcher(cx);
                        app.start_capability_discovery(cx);
                        app.ensure_background_gpu_watcher(cx);
                        app.start_dvr(cx);
                        app.spawn_auth_refresh(cx);
                        app.start_kubeconfig_watcher(cx);
                        if matches!(app.active_view, ActiveView::Dashboard) {
                            app.sync_active_tab_title();
                        } else {
                            app.load_active_tab(cx);
                        }
                        cx.notify();
                    });
                }
            },
        )
        .detach();

        // 5. Global shortcuts. Actions are listened for at the app level so
        // they work no matter which element currently holds keyboard focus.
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::ToggleCommandPalette, cx| {
            let _ = weak_actions.update(cx, |app, cx| {
                app.toggle_command_palette(cx);
                cx.notify();
            });
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::OpenCommandPalette, cx| {
            let _ = weak_actions.update(cx, |app, cx| {
                app.open_command_palette_shortcut(cx);
                cx.notify();
            });
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::ToggleSettings, cx| {
            let _ = weak_actions.update(cx, |app, cx| {
                app.toggle_settings(cx);
                cx.notify();
            });
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::Quit, cx| {
            let _ = weak_actions.update(cx, |app, cx| {
                app.cleanup_on_quit(cx);
            });
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::ToggleCostLens, cx| {
            let _ = weak_actions.update(cx, |app, cx| {
                app.toggle_cost_lens(cx);
            });
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::DvrBack10, cx| {
            let _ = weak_actions.update(cx, |app, cx| {
                if !app.show_settings && matches!(app.overlay, Overlay::None) {
                    app.step_dvr(-10_000, cx);
                }
            });
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::DvrForward10, cx| {
            let _ = weak_actions.update(cx, |app, cx| {
                if !app.show_settings && matches!(app.overlay, Overlay::None) {
                    app.step_dvr(10_000, cx);
                }
            });
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::DvrBack60, cx| {
            let _ = weak_actions.update(cx, |app, cx| {
                if !app.show_settings && matches!(app.overlay, Overlay::None) {
                    app.step_dvr(-60_000, cx);
                }
            });
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::DvrForward60, cx| {
            let _ = weak_actions.update(cx, |app, cx| {
                if !app.show_settings && matches!(app.overlay, Overlay::None) {
                    app.step_dvr(60_000, cx);
                }
            });
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::DvrReturnLive, cx| {
            let _ = weak_actions.update(cx, |app, cx| {
                if app.is_time_traveling() && matches!(app.overlay, Overlay::None) {
                    app.return_to_live(cx);
                }
            });
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::NewTab, cx| {
            let _ = weak_actions.update(cx, |app, cx| app.new_tab(cx));
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::CloseTab, cx| {
            let _ = weak_actions.update(cx, |app, cx| app.close_active_tab(cx));
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::NextTab, cx| {
            let _ = weak_actions.update(cx, |app, cx| app.next_tab(cx));
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::PrevTab, cx| {
            let _ = weak_actions.update(cx, |app, cx| app.previous_tab(cx));
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::ToggleSplit, cx| {
            let _ = weak_actions.update(cx, |app, cx| app.toggle_split(cx));
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::NavigateBack, cx| {
            let _ = weak_actions.update(cx, |app, cx| {
                if matches!(app.overlay, Overlay::None) {
                    app.navigate_back(cx);
                }
            });
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::NavigateForward, cx| {
            let _ = weak_actions.update(cx, |app, cx| {
                if matches!(app.overlay, Overlay::None) {
                    app.navigate_forward(cx);
                }
            });
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::Refresh, cx| {
            let _ = weak_actions.update(cx, |app, cx| {
                if matches!(app.overlay, Overlay::None) {
                    app.manual_refresh(cx);
                    cx.notify();
                }
            });
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::CreateResource, cx| {
            let _ = weak_actions.update(cx, |app, cx| {
                if app.read_only_guard(cx) {
                    return;
                }
                app.begin_menu_command();
                app.open_create_manifest(cx);
                cx.notify();
            });
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::OpenCatalog, cx| {
            let _ = weak_actions.update(cx, |app, cx| {
                app.begin_menu_command();
                app.open_catalog(cx);
                cx.notify();
            });
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::ConnectCloud, cx| {
            let _ = weak_actions.update(cx, |app, cx| {
                app.begin_menu_command();
                app.open_cloud_connect(cx);
                cx.notify();
            });
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::OpenNamespacePicker, cx| {
            let _ = weak_actions.update(cx, |app, cx| {
                app.begin_menu_command();
                app.open_namespace_picker(cx);
                cx.notify();
            });
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::ReconnectCluster, cx| {
            let _ = weak_actions.update(cx, |app, cx| {
                app.reconnect_current_context(cx);
                cx.notify();
            });
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::OpenDashboard, cx| {
            let _ = weak_actions.update(cx, |app, cx| {
                app.begin_menu_command();
                app.open_view_tab(ActiveView::Dashboard, cx);
                cx.notify();
            });
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |action: &crate::menu::SelectResource, cx| {
            let kind = action.kind.clone();
            let _ = weak_actions.update(cx, |app, cx| {
                app.begin_menu_command();
                app.open_view_tab(ActiveView::Resources(kind), cx);
                cx.notify();
            });
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::OpenAccelerators, cx| {
            let _ = weak_actions.update(cx, |app, cx| {
                if app.module_available(MenuModule::Accelerators) {
                    app.begin_menu_command();
                    app.open_view_tab(ActiveView::Accelerators, cx);
                    cx.notify();
                }
            });
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::OpenInference, cx| {
            let _ = weak_actions.update(cx, |app, cx| {
                if app.module_available(MenuModule::Inference) {
                    app.begin_menu_command();
                    app.open_view_tab(ActiveView::Inference, cx);
                    cx.notify();
                }
            });
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::OpenTraining, cx| {
            let _ = weak_actions.update(cx, |app, cx| {
                if app.module_available(MenuModule::Training) {
                    app.begin_menu_command();
                    app.open_view_tab(ActiveView::Training, cx);
                    cx.notify();
                }
            });
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::OpenData, cx| {
            let _ = weak_actions.update(cx, |app, cx| {
                if app.module_available(MenuModule::Data) {
                    app.begin_menu_command();
                    app.open_view_tab(ActiveView::Data, cx);
                    cx.notify();
                }
            });
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::OpenVirtualMachines, cx| {
            let _ = weak_actions.update(cx, |app, cx| {
                if app.module_available(MenuModule::VirtualMachines) {
                    app.begin_menu_command();
                    app.open_view_tab(ActiveView::VirtualMachines, cx);
                    cx.notify();
                }
            });
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::ToggleSidebar, cx| {
            let _ = weak_actions.update(cx, |app, cx| app.toggle_sidebar(cx));
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::CycleTheme, cx| {
            let _ = weak_actions.update(cx, |app, cx| app.cycle_theme(cx));
        });
        let weak_actions = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::ToggleFinOps, cx| {
            let _ = weak_actions.update(cx, |app, cx| {
                if app.finops_enabled || app.finops_show_drawer {
                    app.begin_menu_command();
                    app.toggle_finops_drawer(cx);
                    cx.notify();
                }
            });
        });
        App::on_action(&mut *cx, |_: &crate::OpenDocumentation, cx| {
            cx.open_url(crate::menu::DOCUMENTATION_URL);
        });
        App::on_action(&mut *cx, |_: &crate::OpenRepository, cx| {
            cx.open_url(crate::menu::REPOSITORY_URL);
        });
        App::on_action(&mut *cx, |_: &crate::ReportIssue, cx| {
            cx.open_url(crate::menu::ISSUES_URL);
        });
        let weak_about = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::About, cx| {
            let _ = weak_about.update(cx, |app, cx| {
                app.overlay = Overlay::About;
                cx.notify();
            });
        });
        App::on_action(&mut *cx, |_: &crate::HideKubeSpark, cx| {
            cx.hide();
        });
        App::on_action(&mut *cx, |_: &crate::HideOtherApps, cx| {
            cx.hide_other_apps();
        });
        App::on_action(&mut *cx, |_: &crate::ShowAllApps, cx| {
            cx.unhide_other_apps();
            cx.activate(true);
        });
        App::on_action(&mut *cx, |_: &crate::MinimizeWindow, cx| {
            if let Some(handle) = cx.active_window() {
                let _ = cx.update_window(handle, |_, window, _| window.minimize_window());
            }
        });
        App::on_action(&mut *cx, |_: &crate::ZoomWindow, cx| {
            if let Some(handle) = cx.active_window() {
                let _ = cx.update_window(handle, |_, window, _| window.zoom_window());
            }
        });
        App::on_action(&mut *cx, |_: &crate::BringAllToFront, cx| {
            cx.activate(true);
        });
        App::on_action(&mut *cx, |_: &crate::EnterFullScreen, cx| {
            if let Some(handle) = cx.active_window() {
                let _ = cx.update_window(handle, |_, window, _| window.toggle_fullscreen());
            }
        });
        let weak_inspector = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::ToggleInspector, cx| {
            let _ = weak_inspector.update(cx, |app, cx| {
                app.toggle_inspector(cx);
            });
        });
        let weak_toolbar = cx.entity().downgrade();
        App::on_action(&mut *cx, move |_: &crate::ToggleToolbar, cx| {
            let _ = weak_toolbar.update(cx, |app, cx| {
                app.toggle_toolbar(cx);
            });
        });
        let weak_resource_cmd = cx.entity().downgrade();
        App::on_action(
            &mut *cx,
            move |action: &crate::menu::RunResourceCommand, cx| {
                let command = action.command;
                let _ = weak_resource_cmd.update(cx, |app, cx| {
                    app.run_resource_command(command, cx);
                });
            },
        );

        // 6. Return Initial State
        let startup_settings = settings_manager.get_settings();
        let initial_appearance = startup_settings.appearance;
        sync_component_theme(initial_appearance.theme, &mut *cx);
        let is_sidebar_collapsed = initial_appearance.sidebar_collapsed;
        let initial_toolbar_visible = startup_settings.window.toolbar_visible;
        let initial_sidebar_width = px(initial_appearance.sidebar_width.clamp(160.0, 420.0));
        let resizable_state = cx.new(|_| ResizableState::default());
        // Track live drags so the title bar column stays aligned with the
        // sidebar divider while it is being dragged.
        let resizable_subscription = cx.observe(&resizable_state, |this, state, cx| {
            if !this.is_sidebar_collapsed {
                if let Some(width) = state.read(cx).sizes().first().copied() {
                    if width >= px(120.0) {
                        this.sidebar_width = width;
                    }
                }
            }
            cx.notify();
        });
        let appearance_subscription = cx.observe_window_appearance(window, |this, window, cx| {
            this.sync_system_appearance(window, cx);
            cx.notify();
        });
        let activation_subscription = cx.observe_window_activation(window, |_this, _window, cx| {
            cx.notify();
        });
        let prefs_weak = cx.entity().downgrade();
        cx.spawn(async move |_this, cx| loop {
            tokio::time::sleep(std::time::Duration::from_secs(4)).await;
            let reduced = tokio::task::spawn_blocking(
                crate::core::system_prefs::prefers_reduced_transparency,
            )
            .await
            .unwrap_or(false);
            let motion = crate::core::system_prefs::prefers_reduced_motion();
            let _ = prefs_weak.update(cx, |app, cx| {
                if app.system_reduce_transparency != reduced || app.force_reduce_motion != motion {
                    app.system_reduce_transparency = reduced;
                    app.force_reduce_motion = motion;
                    cx.notify();
                }
            });
        })
        .detach();
        let bounds_subscription = cx.observe_window_bounds(window, |this, window, _cx| {
            if !this
                .settings_manager
                .get_settings()
                .window
                .remember_window_state
            {
                return;
            }
            let bounds = window.bounds();
            let x = bounds.origin.x / px(1.0);
            let y = bounds.origin.y / px(1.0);
            let width = bounds.size.width / px(1.0);
            let height = bounds.size.height / px(1.0);
            if width >= 800.0 && height >= 600.0 {
                let _ = this.settings_manager.update_settings(|settings| {
                    settings.window.last_window_x = Some(x);
                    settings.window.last_window_y = Some(y);
                    settings.window.last_window_width = Some(width);
                    settings.window.last_window_height = Some(height);
                });
            }
        });
        let filter = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Filter in this list by name, namespace or status")
        });
        let log_filter_input = cx
            .new(|cx| InputState::new(window, cx).placeholder("Filter logs (text or JSON field)…"));
        let kv_key_input = cx.new(|cx| InputState::new(window, cx).placeholder("Key"));
        let kv_value_input = cx.new(|cx| InputState::new(window, cx).placeholder("Value"));
        let image_input = cx.new(|cx| InputState::new(window, cx).placeholder("nginx:1.27"));
        let manifest_input = cx.new(|cx| {
            let mut state = EditorState::new(window, cx)
                .language("yaml")
                .line_number(true)
                .folding(true)
                .auto_close(true)
                .smart_indent(true);
            state.lsp_mut().completion_provider = Some(crate::ui::yaml_completion::provider());
            state
        });
        let scale_input = cx.new(|cx| InputState::new(window, cx).placeholder("3"));
        let exec_input = cx.new(|cx| InputState::new(window, cx).placeholder("ls -la /"));
        let port_input = cx.new(|cx| InputState::new(window, cx).placeholder("8080"));
        let catalog_input = cx
            .new(|cx| InputState::new(window, cx).placeholder("Filter by name, namespace or kind"));
        let palette_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Search resources, views, namespaces and contexts")
        });
        let settings_kubeconfig_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Default kubeconfig"));
        settings_kubeconfig_input.update(cx, |state, cx| {
            state.set_value(startup_kubeconfig_for_input.clone(), window, cx);
        });
        let cloud_cluster_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Cluster name"));
        let cloud_region_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Region / location"));
        let cloud_profile_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("AWS profile (optional)"));
        let cloud_project_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Google Cloud project (optional)"));
        let cloud_resource_group_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Azure resource group"));
        let smoke_prompt_input = cx.new(|cx| {
            let mut state = InputState::new(window, cx).placeholder("Ask the model something…");
            state.set_value("Say hello in one short sentence.", window, cx);
            state
        });

        let filter_subscription = cx.subscribe(&filter, |this, _input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.sync_resource_table(cx);
                cx.notify();
            }
        });
        let manifest_subscription = cx.subscribe(
            &manifest_input,
            |this, _input, event: &InputEvent, cx| match event {
                InputEvent::Change => {
                    if let Overlay::Manifest(editor) = &mut this.overlay {
                        editor.delete_armed = false;
                    }
                    cx.notify();
                }
                InputEvent::PressEnter {
                    secondary: true, ..
                } => this.submit_overlay(cx),
                _ => {}
            },
        );
        let scale_subscription =
            cx.subscribe(&scale_input, |this, _input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.submit_overlay(cx);
                }
            });
        let exec_subscription =
            cx.subscribe(&exec_input, |this, _input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.submit_overlay(cx);
                }
            });
        let port_subscription =
            cx.subscribe(&port_input, |this, _input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.submit_overlay(cx);
                }
            });
        let catalog_subscription =
            cx.subscribe(&catalog_input, |_this, _input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            });
        let palette_subscription = cx.subscribe(
            &palette_input,
            |this, _input, event: &InputEvent, cx| match event {
                InputEvent::Change => {
                    if let Overlay::Palette(palette) = &mut this.overlay {
                        palette.selected = 0;
                    }
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.run_palette_selection(cx),
                _ => {}
            },
        );
        let kubeconfig_subscription = cx.subscribe(
            &settings_kubeconfig_input,
            |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let path = input.read(cx).value().trim().to_string();
                    if this
                        .settings_manager
                        .get_settings()
                        .kubernetes
                        .kubeconfig_path
                        != path
                    {
                        let saved = path.clone();
                        let _ = this.settings_manager.update_settings(move |settings| {
                            settings.kubernetes.kubeconfig_path = saved;
                        });
                    }
                    cx.notify();
                }
            },
        );

        let log_filter_subscription =
            cx.subscribe(&log_filter_input, |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let query = input.read(cx).value().to_string();
                    if let ActiveView::Logs(view) = &mut this.active_view {
                        view.set_query(query);
                    }
                    cx.notify();
                }
            });
        let kv_key_subscription =
            cx.subscribe(&kv_key_input, |this, _input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.kv_commit_entry(cx);
                }
            });
        let kv_value_subscription =
            cx.subscribe(&kv_value_input, |this, _input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.kv_commit_entry(cx);
                }
            });
        let image_subscription =
            cx.subscribe(&image_input, |this, _input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.submit_image_editor(cx);
                }
            });

        let weak_table_actions = cx.entity().downgrade();
        let on_inspect: ResourceCallback = {
            let weak = weak_table_actions.clone();
            Rc::new(move |resource, _window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.inspect_resource(resource, cx);
                });
            })
        };
        let on_view_logs: ResourceCallback = {
            let weak = weak_table_actions.clone();
            Rc::new(move |resource, _window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    let namespace = resource.namespace.clone().unwrap_or_default();
                    this.inspect_resource(resource.clone(), cx);
                    this.open_pod_logs(resource.name.clone(), namespace, cx);
                    cx.notify();
                });
            })
        };
        let on_restart: ResourceCallback = {
            let weak = weak_table_actions.clone();
            Rc::new(move |resource, _window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.restart_resource(resource, cx);
                });
            })
        };
        let on_delete: ResourceCallback = {
            let weak = weak_table_actions.clone();
            Rc::new(move |resource, _window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    let targets = this.selected_resources(&resource);
                    if targets.len() > 1 {
                        this.confirm_bulk_delete(targets, false, cx);
                    } else {
                        this.inspect_resource(resource.clone(), cx);
                        this.request_delete(resource);
                    }
                    cx.notify();
                });
            })
        };
        let on_admin: AdminCallback = {
            let weak = weak_table_actions;
            Rc::new(move |action, resource, _window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.handle_admin_action(action, resource, cx);
                    cx.notify();
                });
            })
        };
        let on_cost: ResourceCallback = {
            let weak = cx.entity().downgrade();
            Rc::new(move |resource, _window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.open_finops_breakdown_for_resource(&resource, cx);
                });
            })
        };
        let on_force_delete: ResourceCallback = {
            let weak = cx.entity().downgrade();
            Rc::new(move |resource, _window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    let targets = this.selected_resources(&resource);
                    if targets.len() > 1 {
                        this.confirm_bulk_delete(targets, true, cx);
                    } else {
                        this.inspect_resource(resource.clone(), cx);
                        this.request_delete(resource);
                        this.pending_force_delete = true;
                    }
                    cx.notify();
                });
            })
        };
        let on_copy_yaml: ResourceCallback = {
            let weak = cx.entity().downgrade();
            Rc::new(move |resource, _window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    let targets = this.selected_resources(&resource);
                    if targets.len() > 1 {
                        this.copy_bulk_yaml(targets, cx);
                    } else {
                        this.copy_clean_yaml(resource, cx);
                    }
                });
            })
        };
        let on_copy_kubectl: ResourceCallback = {
            let weak = cx.entity().downgrade();
            Rc::new(move |resource, _window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    let targets = this.selected_resources(&resource);
                    if targets.len() > 1 {
                        this.copy_bulk_kubectl(targets, cx);
                    } else {
                        let command = kubectl::kubectl_resource(&resource);
                        this.copy_text(command, "kubectl command", cx);
                    }
                });
            })
        };
        let on_modifier_select: Rc<dyn Fn(ResourceKey, bool, bool, &mut App)> = {
            let weak = cx.entity().downgrade();
            Rc::new(move |key, secondary, shift, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.handle_modifier_selection(key, secondary, shift, cx);
                });
            })
        };
        let table_actions = ResourceTableActions {
            on_inspect,
            on_view_logs,
            on_restart,
            on_delete,
            on_force_delete,
            on_copy_yaml,
            on_copy_kubectl,
            on_admin,
            on_cost,
            on_modifier_select,
        };
        let table_settings = settings_manager.get_settings().resources_table;
        let sort_settings = settings_manager.clone();
        let on_sort_changed: SortChangeHandler = Rc::new(move |sort, _app| {
            let persisted = sort.and_then(|(column, sort)| match sort {
                ColumnSort::Ascending => Some(ResourceTableSort {
                    column,
                    direction: SortDirection::Ascending,
                }),
                ColumnSort::Descending => Some(ResourceTableSort {
                    column,
                    direction: SortDirection::Descending,
                }),
                ColumnSort::Default => None,
            });
            let _ = sort_settings.update_settings(move |settings| {
                settings.resources_table.sort = persisted;
            });
        });
        let table_delegate = ResourceTableDelegate::new(
            initial_appearance.theme.colors(),
            table_actions,
            on_sort_changed,
            &table_settings,
        );
        let resource_table = cx.new(|cx| {
            TableState::new(table_delegate, window, cx)
                .row_selectable(true)
                .col_selectable(false)
                .cell_selectable(false)
                .sortable(true)
                .col_resizable(true)
                .col_movable(true)
                .select_on_modifier_click(false)
                .loop_selection(false)
        });
        let table_weak = resource_table.downgrade();
        resource_table.update(cx, |state, _| {
            state.delegate_mut().set_table_weak(table_weak)
        });
        let table_subscription =
            cx.subscribe(&resource_table, |this, _table, event: &TableEvent, cx| {
                this.handle_resource_table_event(event, cx);
            });

        let system_reduce_transparency = crate::core::system_prefs::prefers_reduced_transparency();
        let restore_glass = GlassStyle::new(
            initial_appearance.glassomorphism_enabled && !system_reduce_transparency,
            initial_appearance.blur_intensity,
            initial_appearance.glass_opacity,
        );
        let mut tabs = Tabs::new();
        let persisted_tabs = startup_settings.ui.workspace_tabs.clone();
        let persisted_active = startup_settings.ui.active_tab;
        let mut restored_active_id = None;
        for (index, persisted) in persisted_tabs.iter().enumerate() {
            if let Some(state) = Self::restore_persisted_tab(persisted, restore_glass) {
                let title = Self::tab_title_for_view(&state.view);
                let id = tabs.add(title, state);
                if index == persisted_active {
                    restored_active_id = Some(id);
                }
            }
        }
        if tabs.is_empty() {
            tabs.add(
                "Cluster Overview",
                TabState {
                    view: ActiveView::Dashboard,
                    selected_namespace: None,
                    selected_resource: None,
                    show_detail: false,
                    inspector_tab: InspectorTab::Summary,
                },
            );
        } else if let Some(id) = restored_active_id {
            tabs.activate(id);
        }
        let restored_state = tabs
            .active_entry()
            .map(|entry| entry.state.clone())
            .unwrap_or_else(|| TabState {
                view: ActiveView::Dashboard,
                selected_namespace: None,
                selected_resource: None,
                show_detail: false,
                inspector_tab: InspectorTab::Summary,
            });
        let initial_view = restored_state.view.clone();
        let initial_namespace = restored_state.selected_namespace.clone();
        let initial_resource = restored_state.selected_resource.clone();
        let initial_show_detail =
            restored_state.show_detail && restored_state.selected_resource.is_some();
        let initial_inspector_tab = restored_state.inspector_tab;
        let initial_pending_focus = initial_resource.clone();

        Self {
            kube_client,
            settings_manager,
            active_view: initial_view,
            selected_namespace: initial_namespace,
            resources: Vec::new(),
            overview: None,
            is_loading: false,
            is_dashboard_loading: true,
            request_id: 0,
            dashboard_request_id: 0,
            context_generation: 0,
            selected_resource: initial_resource,
            multi_selected: Vec::new(),
            multi_anchor: None,
            recent_palette_queries: Vec::new(),
            system_reduce_transparency,
            force_reduce_motion: crate::core::system_prefs::prefers_reduced_motion(),
            suppress_table_select_event: false,
            pending_delete: None,
            is_deleting: false,
            connection_status: ConnectionStatus::Connecting,
            sidebar_width: initial_sidebar_width,
            resizable_state,
            is_sidebar_collapsed,
            detail_width: px(396.0),
            show_detail: initial_show_detail,
            show_settings: false,
            toolbar_visible: initial_toolbar_visible,
            available_contexts: Vec::new(),
            available_namespaces: Vec::new(),
            current_context: "Loading...".to_string(),
            show_context_menu: false,
            inspector_tab: initial_inspector_tab,
            last_error: None,
            watch_streams: Vec::new(),
            log_follow_handles: Vec::new(),
            overlay: Overlay::None,
            overlay_seq: 0,
            initialized_overlay_id: None,
            overlay_focus: cx.focus_handle(),
            filter,
            resource_table,
            manifest_input,
            scale_input,
            exec_input,
            port_input,
            catalog_input,
            palette_input,
            settings_kubeconfig_input,
            cloud_cluster_input,
            cloud_region_input,
            cloud_profile_input,
            cloud_project_input,
            cloud_resource_group_input,
            pending_filter_clear: false,
            _subscriptions: vec![
                resizable_subscription,
                appearance_subscription,
                activation_subscription,
                bounds_subscription,
                filter_subscription,
                manifest_subscription,
                scale_subscription,
                exec_subscription,
                port_subscription,
                catalog_subscription,
                palette_subscription,
                kubeconfig_subscription,
                log_filter_subscription,
                kv_key_subscription,
                kv_value_subscription,
                image_subscription,
                table_subscription,
            ],
            pod_metrics: Vec::new(),
            node_metrics: Vec::new(),
            pod_metric_history: std::collections::HashMap::new(),
            node_metric_history: std::collections::HashMap::new(),
            usage_history: Vec::new(),
            port_forwards: Vec::new(),
            observability: ObservabilitySnapshot::default(),
            observability_loading: false,
            ebpf_metrics: EbpfMetricsSnapshot::default(),
            ebpf_metrics_loading: false,
            ebpf_watcher_running: false,
            capability_registry: CapabilityRegistry::empty(),
            extension_snapshot: ExtensionSnapshot::default(),
            extension_snapshot_loading: false,
            extension_view_task: None,
            extension_tab: 0,
            gitops_index: GitOpsIndex::new(),
            hubble_flow_task: None,
            hubble_flows: FlowBuffer::new(HUBBLE_FLOW_BUFFER_CAP),
            hubble_status: None,
            hubble_error: None,
            hubble_dropped_only: false,
            smoke_prompt_input,
            background_gpu_task: None,
            gpu_table_snapshot: GpuTableSnapshot::default(),
            dvr: None,
            dvr_reader: None,
            dvr_tasks: Vec::new(),
            dvr_timeline_task: None,
            dvr_oldest_ms: None,
            dvr_newest_ms: None,
            dvr_incidents: Vec::new(),
            dvr_gaps: Vec::new(),
            dvr_time_travel_ms: None,
            dvr_replay_resources: Vec::new(),
            dvr_replay_extension: None,
            dvr_scrub_seq: 0,
            dvr_last_scrub_at: None,
            dvr_bar_collapsed: false,
            dvr_export_message: None,
            dvr_gpu_map: Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())),
            dvr_config: None,
            finops_enabled: false,
            finops_snapshot: Arc::new(FinOpsSnapshot::default()),
            finops_loading: false,
            finops_error: None,
            finops_show_drawer: false,
            finops_breakdown: None,
            finops_task: None,
            finops_idle_detector: Arc::new(std::sync::Mutex::new(IdleGpuDetector::new(
                WasteConfig::default(),
            ))),
            tabs,
            split_pane: None,
            split_request: 0,
            nav_history: NavHistory::default(),
            resource_cache: Vec::new(),
            pending_focus: initial_pending_focus,
            notice: None,
            last_menu_state: None,
            pending_force_delete: false,
            log_filter_input,
            pending_log_filter_clear: false,
            kv_key_input,
            kv_value_input,
            image_input,
            auth_report: None,
            kubeconfig_stamp: None,
            kubeconfig_task: None,
            shutdown: false,
        }
    }

    /// Clean up async tasks and subscriptions before quitting.
    pub fn cleanup_on_quit(&mut self, _cx: &mut Context<Self>) {
        // Cancel any pending async tasks by incrementing the context generation.
        // This causes all in-flight requests to discard their results when they complete.
        self.shutdown = true;
        self.context_generation = self.context_generation.wrapping_add(1);

        // Close any open overlays
        self.overlay = Overlay::None;
        self.show_settings = false;
        self.show_context_menu = false;

        // Drop watch streams and log handles to cancel them
        self.watch_streams.clear();
        self.log_follow_handles.clear();
        self.extension_view_task = None;
        self.hubble_flow_task = None;
        self.background_gpu_task = None;
        self.stop_dvr();
        self.finops_task = None;
        self.kubeconfig_task = None;

        info!("Application cleanup complete, quitting...");
    }

    /// Open the dedicated Settings window, or bring it to the front when it
    /// is already open.
    pub fn toggle_settings(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = cx
            .windows()
            .into_iter()
            .find(|handle| handle.root_entity_type_name().contains("SettingsWindow"))
        {
            let _ = handle.update(cx, |_, window, _| window.activate_window());
            return;
        }
        let manager = self.settings_manager.clone();
        let weak_main = cx.entity().downgrade();
        let mut options = WindowOptions::default();
        options.window_bounds = Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(620.0), px(680.0)),
            cx,
        )));
        options.window_min_size = Some(size(px(640.0), px(480.0)));
        options.window_background = WindowBackgroundAppearance::Opaque;
        gpui::open_window(options, &mut *cx, move |window, cx| {
            let manager = manager.clone();
            let weak = weak_main.clone();
            let entity = cx.new(|cx| SettingsWindow::new(manager, weak, cx));
            let focus = entity.read(cx).focus_handle();
            window.focus(&focus, cx);
            entity
        })
        .detach_and_log_err(cx);
    }

    pub fn toggle_inspector(&mut self, cx: &mut Context<Self>) {
        self.show_detail = !self.show_detail;
        self.save_active_tab_state();
        cx.notify();
    }

    pub fn toggle_toolbar(&mut self, cx: &mut Context<Self>) {
        self.toolbar_visible = !self.toolbar_visible;
        let visible = self.toolbar_visible;
        let _ = self.settings_manager.update_settings(|settings| {
            settings.window.toolbar_visible = visible;
        });
        cx.notify();
    }

    fn sync_system_appearance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.settings_manager.get_settings();
        if !settings.appearance.follow_system_appearance {
            return;
        }
        let dark = !matches!(
            window.appearance(),
            WindowAppearance::Light | WindowAppearance::VibrantLight
        );
        let wanted = if dark { Theme::Dark } else { Theme::Light };
        if settings.appearance.theme != wanted {
            let _ = self.settings_manager.update_settings(|settings| {
                if settings.appearance.follow_system_appearance {
                    settings.appearance.theme = wanted;
                }
            });
            self.apply_theme(wanted, cx);
        }
    }

    /// Called by the standalone Settings window whenever a preference changes.
    pub fn apply_settings_from_settings_window(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sync_system_appearance(window, cx);
        let settings = self.settings_manager.get_settings();
        let theme = settings.appearance.resolved_theme(!matches!(
            window.appearance(),
            WindowAppearance::Light | WindowAppearance::VibrantLight
        ));
        self.apply_theme(theme, cx);
        self.sync_resource_table(cx);
        self.ensure_background_gpu_watcher(cx);
        let dvr_settings = settings.dvr;
        if self.dvr_config.as_ref() != Some(&dvr_settings)
            && (self.dvr.is_some() || dvr_settings.enabled)
        {
            if !matches!(self.connection_status, ConnectionStatus::Connected) {
                self.dvr_config = Some(dvr_settings);
            } else {
                self.start_dvr(cx);
            }
        }
        if self.finops_enabled {
            self.sync_resource_table(cx);
            self.start_finops_watcher(cx);
        }
        cx.notify();
    }

    fn run_resource_command(
        &mut self,
        command: crate::menu::ResourceCommand,
        cx: &mut Context<Self>,
    ) {
        use crate::menu::ResourceCommand as Cmd;
        let Some(resource) = self
            .selected_resource
            .clone()
            .or_else(|| self.pending_focus.clone())
        else {
            return;
        };
        let targets = self.selected_resources(&resource);
        let bulk = targets.len() > 1;
        self.begin_menu_command();
        match command {
            Cmd::Inspect => self.inspect_resource(resource, cx),
            Cmd::ViewLogs => {
                let namespace = resource.namespace.clone().unwrap_or_default();
                self.inspect_resource(resource.clone(), cx);
                self.open_pod_logs(resource.name.clone(), namespace, cx);
            }
            Cmd::Restart => self.restart_resource(resource, cx),
            Cmd::Exec => self.handle_admin_action(AdminAction::Exec, resource, cx),
            Cmd::PortForward => self.handle_admin_action(AdminAction::PortForward, resource, cx),
            Cmd::Scale => self.handle_admin_action(AdminAction::Scale, resource, cx),
            Cmd::RolloutUndo => self.handle_admin_action(AdminAction::RolloutUndo, resource, cx),
            Cmd::Cordon => self.handle_admin_action(AdminAction::Cordon, resource, cx),
            Cmd::Drain => self.handle_admin_action(AdminAction::Drain, resource, cx),
            Cmd::EditYaml => self.handle_admin_action(AdminAction::EditYaml, resource, cx),
            Cmd::EditKeys => self.handle_admin_action(AdminAction::EditKeys, resource, cx),
            Cmd::UpdateImage => self.handle_admin_action(AdminAction::UpdateImage, resource, cx),
            Cmd::CopyYaml => {
                if bulk {
                    self.copy_bulk_yaml(targets, cx);
                } else {
                    self.copy_clean_yaml(resource, cx);
                }
            }
            Cmd::CopyKubectl => {
                if bulk {
                    self.copy_bulk_kubectl(targets, cx);
                } else {
                    let command = kubectl::kubectl_resource(&resource);
                    self.copy_text(command, "kubectl command", cx);
                }
            }
            Cmd::Delete => {
                if bulk {
                    self.confirm_bulk_delete(targets, false, cx);
                } else {
                    self.inspect_resource(resource.clone(), cx);
                    self.request_delete(resource);
                }
            }
            Cmd::ForceDelete => {
                if bulk {
                    self.confirm_bulk_delete(targets, true, cx);
                } else {
                    self.inspect_resource(resource.clone(), cx);
                    self.request_delete(resource);
                    self.pending_force_delete = true;
                }
            }
        }
        cx.notify();
    }

    pub fn toggle_context_menu(&mut self) {
        info!("Toggling context menu");
        self.show_context_menu = !self.show_context_menu;
    }

    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        info!("Toggling sidebar");
        self.is_sidebar_collapsed = !self.is_sidebar_collapsed;

        let collapsed = self.is_sidebar_collapsed;
        self.settings_manager
            .update_settings(move |s| {
                s.appearance.sidebar_collapsed = collapsed;
            })
            .ok();

        cx.notify();
    }

    fn sidebar_toggle_button(cx: &mut Context<Self>, colors: &ThemeColors) -> impl IntoElement {
        let hover_bg = colors.bg_element_hover;
        let icon_color = colors.text_secondary;
        div()
            .id("sidebar-toggle")
            .w(px(28.0))
            .h(px(28.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded_md()
            .cursor(CursorStyle::PointingHand)
            .hover(move |style| style.bg(hover_bg))
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_sidebar(cx);
            }))
            .role(Role::Button)
            .aria_label("Toggle sidebar")
            .tooltip_content(
                "Toggle sidebar",
                if cfg!(target_os = "macos") {
                    "Collapse or expand the navigation sidebar (⌃⌘S)"
                } else {
                    "Collapse or expand the navigation sidebar (Ctrl+Alt+S)"
                },
                colors,
            )
            .child(icons::icon(icons::SIDEBAR, 15.0, icon_color))
    }

    pub fn switch_context(&mut self, ctx_name: String, cx: &mut Context<Self>) {
        info!("Switching context to: {}", ctx_name);
        self.show_context_menu = false;
        self.connection_status = ConnectionStatus::Connecting;
        self.last_error = None;
        self.resources.clear();
        self.overview = None;
        self.usage_history.clear();
        self.pod_metrics.clear();
        self.node_metrics.clear();
        self.pod_metric_history.clear();
        self.node_metric_history.clear();
        self.ebpf_metrics = EbpfMetricsSnapshot::default();
        self.ebpf_metrics_loading = false;
        self.capability_registry = CapabilityRegistry::empty();
        if matches!(self.active_view, ActiveView::Logs(_)) {
            self.active_view = ActiveView::Dashboard;
        }
        self.close_detail(cx);
        self.sync_resource_table(cx);
        self.stop_dvr();
        self.stop_watchers();
        self.reset_workspace_tabs();
        self.split_pane = None;
        self.nav_history = NavHistory::default();
        self.resource_cache.clear();
        self.pending_focus = None;
        self.pending_force_delete = false;
        self.pending_delete = None;
        self.auth_report = None;
        self.notice = None;
        self.finops_task = None;
        self.finops_breakdown = None;
        self.finops_loading = false;
        self.finops_snapshot = Arc::new(FinOpsSnapshot::default());
        for session in self.port_forwards.drain(..) {
            session.stop();
        }
        self.request_id = self.request_id.wrapping_add(1);
        self.dashboard_request_id = self.dashboard_request_id.wrapping_add(1);
        self.context_generation = self.context_generation.wrapping_add(1);
        let generation = self.context_generation;
        self.is_dashboard_loading = matches!(self.active_view, ActiveView::Dashboard);

        let client = self.kube_client.clone();
        let settings = self.settings_manager.get_settings().kubernetes;
        let kubeconfig_path = (!settings.kubeconfig_path.trim().is_empty())
            .then_some(settings.kubeconfig_path.clone());
        let mut cx_async = cx.to_async();
        cx.notify();

        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                match client
                    .connect_with_context_and_path(&ctx_name, kubeconfig_path.as_deref())
                    .await
                {
                    Ok(_) => {
                        let namespaces = client.list_namespaces().await;
                        let contexts = KubeClient::list_context_infos(kubeconfig_path.as_deref())
                            .await
                            .ok();
                        let connected_context = ctx_name.clone();
                        let _ = this.update(&mut cx_async, |app, cx| {
                            if app.context_generation != generation {
                                return;
                            }
                            app.current_context = connected_context.clone();
                            if let Some(contexts) = contexts {
                                app.available_contexts = contexts;
                            }
                            app.connection_status = ConnectionStatus::Connected;
                            match namespaces {
                                Ok(namespaces) => {
                                    if app
                                        .selected_namespace
                                        .as_ref()
                                        .is_some_and(|selected| !namespaces.contains(selected))
                                    {
                                        app.selected_namespace = None;
                                    }
                                    app.available_namespaces = namespaces;
                                    app.last_error = None;
                                }
                                Err(error) => {
                                    app.available_namespaces.clear();
                                    app.selected_namespace = None;
                                    app.last_error = Some(format!(
                                        "Connected, but failed to list namespaces: {error}"
                                    ));
                                }
                            }
                            let saved_context = connected_context;
                            app.settings_manager
                                .update_settings(move |settings| {
                                    settings.kubernetes.context = saved_context;
                                })
                                .ok();
                            // The old watchers were stopped before reconnecting;
                            // start matching ones for the new context.
                            match &app.active_view {
                                ActiveView::Dashboard => {
                                    app.start_overview_watcher(cx);
                                    app.start_cluster_events_watcher(cx);
                                }
                                ActiveView::Resources(kind) => {
                                    let kind = kind.clone();
                                    app.start_resource_watcher(kind, cx);
                                }
                                ActiveView::Logs(_)
            | ActiveView::CiCd
            | ActiveView::ObservabilityHub
            | ActiveView::AgentOps
            | ActiveView::DataPipelines
            | ActiveView::LlmOps
            | ActiveView::Plugins => {}
                                ActiveView::Accelerators
                                | ActiveView::Inference
                                | ActiveView::Training
                                | ActiveView::Data
                                | ActiveView::VirtualMachines => {
                                    if let Some(kind) = app.active_view.extension_kind() {
                                        app.start_extension_watcher(kind, cx);
                                    }
                                }
                            }
                            app.start_observability_watcher(cx);
                            app.start_capability_discovery(cx);
                            app.start_dvr(cx);
                            app.spawn_auth_refresh(cx);
                            app.sync_active_tab_title();
                            if app.finops_enabled {
                                app.start_finops_watcher(cx);
                            }
                            app.refresh(cx);
                            cx.notify();
                        });
                    }
                    Err(error) => {
                        let msg = format!("Failed to switch context '{}': {}", ctx_name, error);
                        error!("{}", msg);
                        let _ = this.update(&mut cx_async, |app, cx| {
                            if app.context_generation != generation {
                                return;
                            }
                            app.is_loading = false;
                            app.is_dashboard_loading = false;
                            app.connection_status = ConnectionStatus::Error(msg.clone());
                            app.last_error = Some(msg);
                            cx.notify();
                        });
                    }
                }
            },
        )
        .detach();
    }

    pub fn select_resource_kind(&mut self, kind: ResourceKind, cx: &mut Context<Self>) {
        self.pending_filter_clear = true;
        self.pending_force_delete = false;
        self.active_view = ActiveView::Resources(kind.clone());
        self.selected_resource = None;
        self.multi_selected.clear();
        self.multi_anchor = None;
        self.show_detail = false;
        self.stop_watchers();
        let is_gpu_table = matches!(kind, ResourceKind::Node | ResourceKind::Pod);
        self.sync_resource_table(cx);
        self.refresh(cx);
        self.start_resource_watcher(kind, cx);
        self.start_observability_watcher(cx);
        if is_gpu_table {
            self.refresh_gpu_table_snapshot(cx);
        }
        self.sync_active_tab_title();
    }

    pub fn select_dashboard(&mut self, cx: &mut Context<Self>) {
        self.active_view = ActiveView::Dashboard;
        self.pending_force_delete = false;
        self.close_detail(cx);
        self.stop_watchers();
        self.refresh_dashboard(cx);
        self.start_overview_watcher(cx);
        self.start_cluster_events_watcher(cx);
        self.start_observability_watcher(cx);
        self.start_ebpf_metrics_watcher(cx);
        self.sync_active_tab_title();
    }

    /// Stream Kubernetes Events into the dashboard feed so newly recorded
    /// events appear at the top immediately, without waiting for the poll.
    fn start_cluster_events_watcher(&mut self, cx: &mut Context<Self>) {
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let weak = cx.entity().downgrade();

        let handle = cx.spawn(async move |_this, cx| {
            use futures::StreamExt;
            loop {
                match client.watch_resources(ResourceKind::Event, None).await {
                    Ok(mut stream) => {
                        while let Some(event_result) = stream.next().await {
                            let event = match event_result {
                                Ok(event) => event,
                                Err(error) => {
                                    error!("Event watch error: {error}");
                                    break;
                                }
                            };
                            let _ = weak.update(cx, |app, cx| {
                                if app.context_generation != generation {
                                    return;
                                }
                                app.apply_event_feed_event(event);
                                cx.notify();
                            });
                        }
                    }
                    Err(error) => error!("Failed to start event watcher: {error}"),
                }

                let still_current = weak
                    .update(cx, |app, _| app.context_generation == generation)
                    .unwrap_or(false);
                if !still_current {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            }
        });

        self.watch_streams.push(handle);
    }

    fn apply_event_feed_event(&mut self, event: crate::kubernetes::WatchEvent) {
        use crate::kubernetes::WatchEvent;
        match event {
            WatchEvent::Added(item) | WatchEvent::Modified(item) => {
                if let Some(cluster_event) = cluster_event_from_item(&item) {
                    self.upsert_recent_event(cluster_event);
                }
            }
            WatchEvent::Deleted(item) => {
                if let Some(overview) = &mut self.overview {
                    overview.recent_events.retain(|existing| {
                        !(existing.event_name == item.name
                            && existing.namespace == item.namespace.clone().unwrap_or_default())
                    });
                }
            }
        }
    }

    fn upsert_recent_event(&mut self, event: ClusterEvent) {
        let Some(overview) = &mut self.overview else {
            return;
        };
        let same_key = |existing: &ClusterEvent| {
            if !event.event_name.is_empty() {
                existing.event_name == event.event_name && existing.namespace == event.namespace
            } else {
                existing.namespace == event.namespace
                    && existing.reason == event.reason
                    && existing.object_name == event.object_name
                    && existing.message == event.message
            }
        };
        overview
            .recent_events
            .retain(|existing| !same_key(existing));
        overview.recent_events.push(event);
        overview.recent_events.sort_by(|a, b| {
            b.last_timestamp_ms
                .cmp(&a.last_timestamp_ms)
                .then_with(|| a.reason.cmp(&b.reason))
        });
        overview.recent_events.truncate(8);
        for item in &mut overview.recent_events {
            item.age = event_age_ms(item.last_timestamp_ms);
        }
    }

    fn remove_event_from_overview(&mut self, item: &ResourceItem) {
        if let Some(overview) = &mut self.overview {
            let namespace = item.namespace.clone().unwrap_or_default();
            overview.recent_events.retain(|existing| {
                !(existing.event_name == item.name && existing.namespace == namespace)
            });
        }
    }

    /// Periodically collect application telemetry (Prometheus RED metrics,
    /// Loki/OTel events and annotated pod scrapes).
    fn start_observability_watcher(&mut self, cx: &mut Context<Self>) {
        let generation = self.context_generation;
        let namespace = self.selected_namespace.clone();
        let client = self.kube_client.clone();
        let settings = self.settings_manager.clone();
        let weak = cx.entity().downgrade();

        let handle = cx.spawn(async move |_this, cx| loop {
            let interval = settings.get_settings().observability.refresh_seconds;
            if interval == 0 {
                let _ = weak.update(cx, |app, cx| {
                    if app.observability_loading {
                        app.observability_loading = false;
                        cx.notify();
                    }
                });
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                continue;
            }

            let _ = weak.update(cx, |app, cx| {
                if app.context_generation == generation && !app.observability_loading {
                    app.observability_loading = true;
                    cx.notify();
                }
            });
            let observability_settings = settings.get_settings().observability;
            let snapshot = client
                .collect_observability(&observability_settings, namespace.as_deref())
                .await;
            let still_current = weak
                .update(cx, |app, cx| {
                    if app.context_generation != generation {
                        return false;
                    }
                    app.observability = snapshot;
                    app.observability_loading = false;
                    cx.notify();
                    true
                })
                .unwrap_or(false);
            if !still_current {
                break;
            }

            // Sleep in one-second slices so settings changes and watcher
            // cancellation are picked up promptly.
            for _ in 0..interval.max(1) {
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                let still_current = weak
                    .update(cx, |app, _| app.context_generation == generation)
                    .unwrap_or(false);
                if !still_current {
                    return;
                }
                if settings.get_settings().observability.refresh_seconds != interval {
                    break;
                }
            }
        });

        self.watch_streams.push(handle);
    }

    /// Periodically scrape Cilium agent Prometheus endpoints for eBPF dataplane
    /// metrics when Cilium is present. Hidden completely on non-Cilium clusters.
    fn start_ebpf_metrics_watcher(&mut self, cx: &mut Context<Self>) {
        if self.ebpf_watcher_running
            || !self
                .capability_registry
                .has(ClusterCapabilities::CILIUM_EBPF)
        {
            return;
        }
        self.ebpf_watcher_running = true;
        self.ebpf_metrics = EbpfMetricsSnapshot {
            detected: true,
            ..Default::default()
        };
        self.ebpf_metrics_loading = true;
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let settings = self.settings_manager.clone();
        let weak = cx.entity().downgrade();

        let handle = cx.spawn(async move |_this, cx| {
            let mut collector = EbpfCollector::new();
            loop {
                let interval = settings.get_settings().observability.refresh_seconds;
                if interval == 0 {
                    let _ = weak.update(cx, |app, cx| {
                        if app.context_generation == generation && app.ebpf_metrics_loading {
                            app.ebpf_metrics_loading = false;
                            cx.notify();
                        }
                    });
                    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                    continue;
                }

                let snapshot = client.collect_ebpf_metrics(&mut collector).await;
                let still_current = weak
                    .update(cx, |app, cx| {
                        if app.context_generation != generation {
                            return false;
                        }
                        app.ebpf_metrics = snapshot;
                        app.ebpf_metrics_loading = false;
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !still_current {
                    break;
                }

                for _ in 0..interval.max(1) {
                    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                    let still_current = weak
                        .update(cx, |app, _| app.context_generation == generation)
                        .unwrap_or(false);
                    if !still_current {
                        return;
                    }
                    if settings.get_settings().observability.refresh_seconds != interval {
                        break;
                    }
                }
            }
        });

        self.watch_streams.push(handle);
    }

    fn refresh_observability_once(&mut self, cx: &mut Context<Self>) {
        let generation = self.context_generation;
        let namespace = self.selected_namespace.clone();
        let client = self.kube_client.clone();
        let settings = self.settings_manager.get_settings().observability;
        let weak = cx.entity().downgrade();
        self.observability_loading = true;
        cx.notify();
        cx.spawn(async move |_this, cx| {
            let snapshot = client
                .collect_observability(&settings, namespace.as_deref())
                .await;
            let _ = weak.update(cx, |app, cx| {
                if app.context_generation != generation {
                    return;
                }
                app.observability = snapshot;
                app.observability_loading = false;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn manual_refresh(&mut self, cx: &mut Context<Self>) {
        self.refresh(cx);
        self.refresh_observability_once(cx);
        self.start_capability_discovery(cx);
        if let Some(kind) = self.active_view.extension_kind() {
            self.start_extension_watcher(kind, cx);
        }
    }

    pub fn close_detail(&mut self, cx: &mut Context<Self>) {
        self.show_detail = false;
        self.selected_resource = None;
        self.multi_selected.clear();
        self.multi_anchor = None;
        self.pending_delete = None;
        self.pending_force_delete = false;
        self.is_deleting = false;
        self.stop_hubble_flows();
        if self.inspector_tab == InspectorTab::NetworkFlows {
            self.inspector_tab = InspectorTab::Summary;
        }
        self.resource_table.update(cx, |state, cx| {
            state.delegate_mut().set_selected_key(None);
            if state.selected_row().is_some() {
                state.clear_selection(cx);
            }
        });
        self.save_active_tab_state();
    }

    fn toggle_cost_lens(&mut self, cx: &mut Context<Self>) {
        self.finops_enabled = !self.finops_enabled;
        if self.finops_enabled {
            self.start_finops_watcher(cx);
        } else {
            self.finops_task = None;
            self.finops_loading = false;
            self.finops_error = None;
            self.finops_breakdown = None;
        }
        self.sync_resource_table(cx);
        cx.notify();
    }

    fn start_finops_watcher(&mut self, cx: &mut Context<Self>) {
        self.finops_task = None;
        if !self.finops_enabled {
            return;
        }
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let settings = self.settings_manager.get_settings();
        let finops_settings = settings.finops.clone();
        let settings_manager = self.settings_manager.clone();
        let idle = self.finops_idle_detector.clone();
        let weak = cx.entity().downgrade();
        self.finops_loading = true;
        self.finops_error = None;
        let task = cx.spawn(async move |_this, cx| {
            let mut engine = FinOpsEngine::new(PricingCatalog::load_embedded(), finops_settings.clone());
            let mut last_catalog_attempt: Option<std::time::Instant> = None;
            loop {
                // Optional once-per-7-days list-price refresh. Never sends any
                // cluster data outbound; falls back silently to the embedded
                // catalog when offline.
                let current = settings_manager.get_settings().finops;
                let week_ms = 7 * 24 * 60 * 60 * 1000i64;
                let due = current.catalog_refresh_enabled
                    && now_ms().saturating_sub(current.catalog_last_checked_ms) >= week_ms;
                let retry_ok = last_catalog_attempt
                    .map(|attempt| attempt.elapsed() >= std::time::Duration::from_secs(3600))
                    .unwrap_or(true);
                if due && retry_ok {
                    last_catalog_attempt = Some(std::time::Instant::now());
                    if let Ok(refreshed) = crate::modules::finops::refresh_catalog_from_manager(
                        "https://raw.githubusercontent.com/anuragambuj/kubespark/master/assets/pricing_catalog.json",
                        std::time::Duration::from_secs(4),
                    )
                    .await
                    {
                        if !refreshed.entries.is_empty() {
                            engine = FinOpsEngine::new(refreshed, current.clone());
                            let checked = now_ms();
                            let _ = settings_manager.update_settings(move |settings| {
                                settings.finops.catalog_last_checked_ms = checked;
                            });
                        }
                    }
                }
                let result = collect_finops_snapshot(&client, &engine, idle.clone()).await;
                let still_current = weak
                    .update(cx, |app, cx| {
                        if app.context_generation != generation || !app.finops_enabled {
                            return false;
                        }
                        app.finops_loading = false;
                        match result {
                            Ok(snapshot) => {
                                app.finops_error = None;
                                app.apply_finops_snapshot(snapshot, cx);
                            }
                            Err(error) => {
                                app.finops_error = Some(error);
                                cx.notify();
                            }
                        }
                        true
                    })
                    .unwrap_or(false);
                if !still_current {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_secs(10)).await;
            }
        });
        self.finops_task = Some(task);
    }

    fn apply_finops_snapshot(&mut self, snapshot: FinOpsSnapshot, cx: &mut Context<Self>) {
        if let Ok(mut gpu) = self.dvr_gpu_map.write() {
            gpu.clear();
            for node in &snapshot.nodes {
                if let Some(util) = node.gpu_util_pct {
                    gpu.insert(node.node_name.clone(), (util, None));
                }
            }
            for pod in &snapshot.pods {
                if let Some(util) = pod.gpu_util_pct {
                    gpu.insert(pod.key(), (util, None));
                }
            }
        }
        self.finops_snapshot = Arc::new(snapshot);
        if let Some(breakdown) = self.finops_breakdown.clone() {
            // Keep the open popover's numbers fresh without discarding a DVR
            // P95 right-sizing hint that already resolved for this subject.
            let subject = breakdown.title.clone();
            if let Some(rest) = subject.strip_prefix("Pod · ") {
                if let Some((ns, name)) = rest.split_once('/') {
                    if let Some(pod) = self.finops_snapshot.pod_cost(ns, name).cloned() {
                        let fresh = self.pod_breakdown(&pod, false);
                        if let Some(open) = self.finops_breakdown.as_mut() {
                            open.subtitle = fresh.subtitle;
                            open.reserved_hr = fresh.reserved_hr;
                            open.active_hr = fresh.active_hr;
                            open.waste_hr = fresh.waste_hr;
                            open.idle_gpu_waste_hr = fresh.idle_gpu_waste_hr;
                            open.cpu_hr = fresh.cpu_hr;
                            open.ram_hr = fresh.ram_hr;
                            open.gpu_hr = fresh.gpu_hr;
                            open.pvc_hr = fresh.pvc_hr;
                            open.unpriced = fresh.unpriced;
                            if !open.hint_detail.contains("DVR") {
                                open.hint = fresh.hint;
                                open.hint_detail = fresh.hint_detail;
                            }
                        }
                    }
                }
            }
        }
        self.sync_resource_table(cx);
        cx.notify();
    }

    fn pod_breakdown(&self, pod: &PodCost, include_dvr_hint: bool) -> FinOpsBreakdown {
        let (hint, mut hint_detail) = if pod.unpriced {
            (
                "Unpriced (Local/On-Prem)".to_string(),
                "Open Settings → FinOps to enter custom unit rates or apply a preset.".to_string(),
            )
        } else if pod.running && pod.active_hr.is_none() {
            (
                "Active metrics unavailable".to_string(),
                "Install metrics-server / DCGM for waste calculation.".to_string(),
            )
        } else if pod.idle_gpu {
            (
                "Idle GPU — reclaim full GPU reservation".to_string(),
                format!(
                    "GPU util {:.0}% is below threshold. Idle GPU waste is $ {:.0}/mo.",
                    pod.gpu_util_pct.unwrap_or(0.0),
                    pod.idle_gpu_waste_hr * 730.0
                ),
            )
        } else if pod.req_cpu_cores > 0.0 && pod.waste_hr.is_some() {
            (
                "Right-sizing candidate".to_string(),
                format!(
                    "Requested {:.2} vCPU / {:.1} GiB. Enable DVR history for 2-hour Peak/P95 right-sizing hints.",
                    pod.req_cpu_cores, pod.req_ram_gib
                ),
            )
        } else {
            (
                "Reserved cost based on requests".to_string(),
                "No sustained waste detected in the live snapshot.".to_string(),
            )
        };
        if include_dvr_hint {
            hint_detail.push_str(" (Live 2h DVR P95 available.)");
        }
        FinOpsBreakdown {
            title: format!("Pod · {}/{}", pod.namespace, pod.name),
            subtitle: format!(
                "Node {} · {}",
                pod.node_name.as_deref().unwrap_or("unscheduled"),
                pod.pricing_source.label()
            ),
            reserved_hr: pod.reserved_hr,
            active_hr: pod.active_hr,
            waste_hr: pod.waste_hr,
            idle_gpu_waste_hr: pod.idle_gpu_waste_hr,
            cpu_hr: pod.cpu_reserved_hr,
            ram_hr: pod.ram_reserved_hr,
            gpu_hr: pod.gpu_reserved_hr,
            pvc_hr: pod.pvc_reserved_hr,
            unpriced: pod.unpriced,
            hint,
            hint_detail,
        }
    }

    fn open_pod_cost_breakdown(&mut self, namespace: &str, name: &str, cx: &mut Context<Self>) {
        let Some(pod) = self.finops_snapshot.pod_cost(namespace, name).cloned() else {
            return;
        };
        let breakdown = self.pod_breakdown(&pod, false);
        self.finops_breakdown = Some(breakdown);
        cx.notify();
        let Some(reader) = self.dvr_reader.clone() else {
            return;
        };
        let uid = pod.uid.clone();
        let weak = cx.entity().downgrade();
        let title = format!("Pod · {}/{}", pod.namespace, pod.name);
        let namespace = namespace.to_string();
        let name = name.to_string();
        cx.spawn(async move |_this, cx| {
            let now = now_ms();
            let stats = tokio::task::spawn_blocking(move || {
                reader.usage_stats(&uid, 2 * 60 * 60 * 1000, now)
            })
            .await;
            let _ = weak.update(cx, |app, cx| {
                let Ok(Ok(stats)) = stats else {
                    return;
                };
                if stats.samples == 0 {
                    return;
                }
                let Some(current) = app.finops_snapshot.pod_cost(&namespace, &name).cloned() else {
                    return;
                };
                let Some(open) = app.finops_breakdown.as_mut() else {
                    return;
                };
                if open.title != title {
                    return;
                }
                let p_cpu = if current.req_cpu_cores > 0.0 {
                    current.cpu_reserved_hr / current.req_cpu_cores
                } else {
                    0.0
                };
                if let Some(peak_cpu) = stats.peak_cpu_m {
                    let peak_cores = peak_cpu as f64 / 1000.0;
                    let p95_cores = stats.p95_cpu_m.unwrap_or(peak_cpu) as f64 / 1000.0;
                    let right = ((p95_cores * 1.25 * 4.0).ceil() / 4.0).max(0.25);
                    if current.req_cpu_cores > right && current.req_cpu_cores > 0.0 {
                        let saving_mo = (current.req_cpu_cores - right) * p_cpu * 730.0;
                        open.hint = "Right-sizing opportunity (2h DVR)".to_string();
                        open.hint_detail = format!(
                            "Requested {:.2} vCPU, Peak {:.2} vCPU (2h DVR), P95 {:.2} vCPU. Right-sizing to {:.2} vCPU saves ~$ {:.0}/mo.",
                            current.req_cpu_cores, peak_cores, p95_cores, right, saving_mo
                        );
                    } else {
                        open.hint = "Right-sized on 2h DVR P95".to_string();
                        open.hint_detail = format!(
                            "Requested {:.2} vCPU, Peak {:.2} vCPU, P95 {:.2} vCPU across {} samples.",
                            current.req_cpu_cores, peak_cores, p95_cores, stats.samples
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn open_node_cost_breakdown(&mut self, node_name: &str, cx: &mut Context<Self>) {
        let Some(node) = self.finops_snapshot.node_cost(node_name).cloned() else {
            return;
        };
        let (w_cpu, w_ram, w_gpu) = if node.alloc_gpu_units > 0.0 {
            (0.14, 0.06, 0.80)
        } else {
            (0.65, 0.35, 0.0)
        };
        let reserved_frac = if node.net_rate_hr > 0.0 {
            (node.reserved_pods_hr / node.net_rate_hr).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let hint = if node.unpriced {
            "Unpriced (Local/On-Prem)"
        } else if node.active_pods_hr.is_none() {
            "Active metrics unavailable"
        } else if node.efficiency_pct.unwrap_or(100.0) < 30.0 {
            "Low node efficiency"
        } else if node.efficiency_pct.unwrap_or(100.0) < 60.0 {
            "Moderate node efficiency"
        } else {
            "Healthy node efficiency"
        };
        self.finops_breakdown = Some(FinOpsBreakdown {
            title: format!("Node · {}", node.node_name),
            subtitle: format!(
                "{} {} · {} · {}",
                node.provider.label(),
                node.region,
                node.instance_type.as_deref().unwrap_or("unknown instance"),
                node.pricing_tier
            ),
            reserved_hr: node.reserved_pods_hr,
            active_hr: node.active_pods_hr,
            waste_hr: node
                .active_pods_hr
                .map(|active| (node.net_rate_hr - active).max(0.0)),
            idle_gpu_waste_hr: 0.0,
            cpu_hr: node.net_rate_hr * w_cpu * reserved_frac,
            ram_hr: node.net_rate_hr * w_ram * reserved_frac,
            gpu_hr: node.net_rate_hr * w_gpu * reserved_frac,
            pvc_hr: 0.0,
            unpriced: node.unpriced,
            hint: hint.to_string(),
            hint_detail: format!(
                "Node rate $ {:.2}/hr (~$ {:.0}/mo); pod reservations $ {:.2}/hr; unscheduled slack $ {:.2}/hr. Efficiency {}.",
                node.net_rate_hr,
                node.net_rate_hr * 730.0,
                node.reserved_pods_hr,
                node.slack_hr,
                node.efficiency_pct
                    .map(|pct| format!("{pct:.0}%"))
                    .unwrap_or_else(|| "—".to_string())
            ),
        });
        cx.notify();
    }

    fn open_namespace_cost_breakdown(&mut self, namespace: &str, cx: &mut Context<Self>) {
        let Some(cost) = self
            .finops_snapshot
            .namespaces
            .iter()
            .find(|entry| entry.namespace == namespace)
            .cloned()
        else {
            return;
        };
        self.finops_breakdown = Some(FinOpsBreakdown {
            title: format!("Namespace · {}", cost.namespace),
            subtitle: format!("{} pods · 730 hrs/month", cost.pod_count),
            reserved_hr: cost.reserved_hr,
            active_hr: cost.active_hr,
            waste_hr: cost.waste_hr,
            idle_gpu_waste_hr: 0.0,
            cpu_hr: cost.reserved_hr,
            ram_hr: 0.0,
            gpu_hr: 0.0,
            pvc_hr: 0.0,
            unpriced: false,
            hint: "Namespace reserved cost".to_string(),
            hint_detail: cost
                .waste_hr
                .map(|waste| format!("Estimated waste $ {:.0}/mo.", waste * 730.0))
                .unwrap_or_else(|| {
                    "Install metrics-server / DCGM for waste calculation.".to_string()
                }),
        });
        cx.notify();
    }

    fn open_workload_cost_breakdown(
        &mut self,
        namespace: &str,
        workload: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(cost) = self.lookup_workload_cost(namespace, workload) else {
            return;
        };
        self.finops_breakdown = Some(FinOpsBreakdown {
            title: format!("Workload · {namespace}/{workload}"),
            subtitle: format!("{} pods · 730 hrs/month", cost.pod_names.len()),
            reserved_hr: cost.reserved_hr,
            active_hr: cost.active_hr,
            waste_hr: cost.waste_hr,
            idle_gpu_waste_hr: cost.idle_gpu_waste_hr,
            cpu_hr: cost.reserved_hr,
            ram_hr: 0.0,
            gpu_hr: cost.idle_gpu_waste_hr,
            pvc_hr: 0.0,
            unpriced: false,
            hint: if cost.idle_gpu_waste_hr > 0.0 {
                "Idle GPU workload"
            } else if cost.waste_hr.is_some() {
                "Highest-waste candidate"
            } else {
                "Workload reserved cost"
            }
            .to_string(),
            hint_detail: cost
                .monthly_waste_usd
                .map(|waste| format!("Estimated waste $ {waste:.0}/mo across request-based cost."))
                .unwrap_or_else(|| {
                    "Install metrics-server / DCGM for waste calculation.".to_string()
                }),
        });
        cx.notify();
    }

    fn lookup_workload_cost(&self, namespace: &str, workload: &str) -> Option<WorkloadCost> {
        if let Some(cost) = self
            .finops_snapshot
            .workloads
            .iter()
            .find(|entry| entry.namespace == namespace && entry.workload == workload)
        {
            return Some(cost.clone());
        }
        let matching: Vec<&WorkloadCost> =
            self.finops_snapshot
                .workloads
                .iter()
                .filter(|entry| {
                    entry.namespace == namespace
                        && (entry.workload == workload
                            || entry.pod_names.iter().any(|pod| {
                                pod == workload || pod.starts_with(&format!("{workload}-"))
                            }))
                })
                .collect();
        if matching.is_empty() {
            return None;
        }
        let mut merged = WorkloadCost {
            namespace: namespace.to_string(),
            workload: workload.to_string(),
            reserved_hr: 0.0,
            active_hr: Some(0.0),
            waste_hr: Some(0.0),
            monthly_reserved_usd: 0.0,
            monthly_waste_usd: Some(0.0),
            idle_gpu_waste_hr: 0.0,
            pod_names: Vec::new(),
        };
        for entry in matching {
            merged.reserved_hr += entry.reserved_hr;
            merged.monthly_reserved_usd += entry.monthly_reserved_usd;
            merged.idle_gpu_waste_hr += entry.idle_gpu_waste_hr;
            merged.pod_names.extend(entry.pod_names.clone());
            merged.active_hr = match (merged.active_hr, entry.active_hr) {
                (Some(a), Some(b)) => Some(a + b),
                _ => None,
            };
            merged.waste_hr = match (merged.waste_hr, entry.waste_hr) {
                (Some(a), Some(b)) => Some(a + b),
                _ => None,
            };
        }
        merged.monthly_waste_usd = merged.waste_hr.map(|waste| waste * 730.0);
        Some(merged)
    }

    fn open_finops_breakdown_for_resource(
        &mut self,
        resource: &ResourceItem,
        cx: &mut Context<Self>,
    ) {
        let namespace = resource.namespace.clone().unwrap_or_default();
        match resource.kind {
            ResourceKind::Pod => self.open_pod_cost_breakdown(&namespace, &resource.name, cx),
            ResourceKind::Node => self.open_node_cost_breakdown(&resource.name, cx),
            ResourceKind::Namespace => self.open_namespace_cost_breakdown(&resource.name, cx),
            ResourceKind::Deployment
            | ResourceKind::StatefulSet
            | ResourceKind::DaemonSet
            | ResourceKind::ReplicaSet
            | ResourceKind::Job => {
                if let Some(workload) = self.lookup_workload_cost(&namespace, &resource.name) {
                    self.open_workload_cost_breakdown(&namespace, &workload.workload, cx);
                } else {
                    self.open_workload_cost_breakdown(&namespace, &resource.name, cx);
                }
            }
            _ => {}
        }
    }

    fn close_finops_breakdown(&mut self, cx: &mut Context<Self>) {
        self.finops_breakdown = None;
        cx.notify();
    }

    fn open_pricing_config(&mut self, cx: &mut Context<Self>) {
        self.finops_show_drawer = false;
        self.finops_breakdown = None;
        self.toggle_settings(cx);
        cx.notify();
    }

    fn toggle_finops_drawer(&mut self, cx: &mut Context<Self>) {
        self.finops_show_drawer = !self.finops_show_drawer;
        if self.finops_show_drawer {
            self.start_finops_watcher(cx);
        }
        cx.notify();
    }

    fn stop_dvr(&mut self) {
        self.dvr_timeline_task = None;
        self.dvr_tasks.clear();
        if let Some(handle) = self.dvr.take() {
            handle.shutdown();
        }
        self.dvr_reader = None;
        self.dvr_time_travel_ms = None;
        self.dvr_replay_resources.clear();
        self.dvr_replay_extension = None;
        self.dvr_oldest_ms = None;
        self.dvr_newest_ms = None;
        self.dvr_incidents.clear();
        self.dvr_gaps.clear();
        self.dvr_scrub_seq = self.dvr_scrub_seq.wrapping_add(1);
        self.dvr_export_message = None;
        self.dvr_config = None;
    }

    fn is_time_traveling(&self) -> bool {
        self.dvr_time_travel_ms.is_some()
    }

    fn is_mutation_blocked(&self) -> bool {
        self.is_read_only() || self.is_time_traveling()
    }

    fn mutation_block_reason(&self) -> Option<String> {
        mutation_block_reason_for(self.is_time_traveling(), self.is_read_only())
    }

    fn dvr_retention_ms(&self) -> i64 {
        self.settings_manager
            .get_settings()
            .dvr
            .retention_minutes
            .clamp(1, 24 * 60 * 7) as i64
            * 60_000
    }

    fn dvr_display_bounds(&self) -> (i64, i64, i64) {
        let now = now_ms();
        let retention_ms = self.dvr_retention_ms();
        let oldest = self
            .dvr_oldest_ms
            .map(|oldest| oldest.max(now - retention_ms))
            .unwrap_or(now - retention_ms);
        let newest = now;
        (oldest, newest, now)
    }

    fn start_dvr(&mut self, cx: &mut Context<Self>) {
        let context = self.current_context.clone();
        if context.is_empty() || context == "Loading..." || context == "No Context" {
            return;
        }
        self.stop_dvr();
        let settings = self.settings_manager.get_settings().dvr;
        match DvrHandle::open(&context, &settings) {
            Ok(handle) => {
                let reader = handle.reader().ok();
                self.dvr_config = Some(settings);
                self.dvr = Some(handle.clone());
                self.dvr_reader = reader;
                self.start_dvr_timeline_watcher(cx);
                let kinds = [
                    ResourceKind::Pod,
                    ResourceKind::Node,
                    ResourceKind::Deployment,
                    ResourceKind::ReplicaSet,
                    ResourceKind::StatefulSet,
                    ResourceKind::DaemonSet,
                    ResourceKind::HorizontalPodAutoscaler,
                    ResourceKind::Event,
                ];
                for kind in kinds {
                    self.spawn_dvr_kind_watch(kind, handle.clone(), cx);
                }
                self.spawn_dvr_metrics_task(handle, cx);
                self.refresh_dvr_timeline_once(cx);
            }
            Err(error) => {
                error!("Failed to open DVR database: {error:#}");
                self.dvr = None;
                self.dvr_reader = None;
            }
        }
    }

    fn spawn_dvr_kind_watch(
        &mut self,
        kind: ResourceKind,
        handle: DvrHandle,
        cx: &mut Context<Self>,
    ) {
        let client = self.kube_client.clone();
        let task = cx.spawn(async move |_this, _cx| {
            use futures::StreamExt;
            'watch: loop {
                match client.watch_resources(kind.clone(), None).await {
                    Ok(mut stream) => {
                        while let Some(event_result) = stream.next().await {
                            let event = match event_result {
                                Ok(event) => event,
                                Err(error) => {
                                    if is_permission_or_missing_error_text(&format!("{error:#}")) {
                                        break 'watch;
                                    }
                                    error!("DVR watch error for {kind:?}: {error}");
                                    break;
                                }
                            };
                            match event {
                                crate::kubernetes::WatchEvent::Added(item)
                                | crate::kubernetes::WatchEvent::Modified(item) => {
                                    if kind == ResourceKind::Event {
                                        if let Some(event) =
                                            DvrEvent::from_resource(&item, now_ms())
                                        {
                                            handle.record_event(event);
                                        }
                                    } else {
                                        handle.record_resource(item);
                                    }
                                }
                                crate::kubernetes::WatchEvent::Deleted(item) => {
                                    if kind != ResourceKind::Event {
                                        handle.record_deletion(item);
                                    }
                                }
                            }
                        }
                    }
                    Err(error) => {
                        if is_permission_or_missing_error_text(&format!("{error:#}")) {
                            break 'watch;
                        }
                        error!("Failed to start DVR watcher for {kind:?}: {error}");
                    }
                }
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            }
        });
        self.dvr_tasks.push(task);
    }

    fn spawn_dvr_metrics_task(&mut self, handle: DvrHandle, cx: &mut Context<Self>) {
        let client = self.kube_client.clone();
        let settings_manager = self.settings_manager.clone();
        let gpu_map = self.dvr_gpu_map.clone();
        let task = cx.spawn(async move |_this, _cx| loop {
            handle.record_tick();
            let Ok(kube) = client.get_client().await else {
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                continue;
            };
            let pods = kube::Api::<k8s_openapi::api::core::v1::Pod>::all(kube.clone())
                .list(&kube::api::ListParams::default())
                .await
                .map(|list| list.items)
                .unwrap_or_default();
            let nodes = kube::Api::<k8s_openapi::api::core::v1::Node>::all(kube.clone())
                .list(&kube::api::ListParams::default())
                .await
                .map(|list| list.items)
                .unwrap_or_default();
            let pod_metrics = client.top_pods(None).await.unwrap_or_default();
            let node_metrics = client.top_nodes().await.unwrap_or_default();
            // Always estimate hourly cost for DVR samples, even when the Cost
            // Lens overlay is closed.
            let engine = FinOpsEngine::new(
                PricingCatalog::load_embedded(),
                settings_manager.get_settings().finops,
            );
            let snapshot = engine.compute(&nodes, &pods, &[], None);
            let mut costs: std::collections::HashMap<String, i64> =
                std::collections::HashMap::new();
            for node in &snapshot.nodes {
                costs.insert(
                    node.node_name.clone(),
                    (node.net_rate_hr * 100.0).round() as i64,
                );
            }
            for pod in &snapshot.pods {
                costs.insert(pod.key(), (pod.reserved_hr * 100.0).round() as i64);
            }
            let gpu = gpu_map.read().map(|map| map.clone()).unwrap_or_default();
            let pod_uids: std::collections::HashMap<String, String> = pods
                .iter()
                .filter_map(|pod| {
                    let uid = pod.metadata.uid.clone()?;
                    let namespace = pod.metadata.namespace.clone().unwrap_or_default();
                    let name = pod.metadata.name.clone()?;
                    let key = if namespace.is_empty() {
                        name
                    } else {
                        format!("{namespace}/{name}")
                    };
                    Some((key, uid))
                })
                .collect();
            let node_uids: std::collections::HashMap<String, String> = nodes
                .iter()
                .filter_map(|node| {
                    let uid = node.metadata.uid.clone()?;
                    let name = node.metadata.name.clone()?;
                    Some((name, uid))
                })
                .collect();
            let now = now_ms();
            let mut samples = Vec::new();
            for metric in pod_metrics {
                let key = metric.key();
                let Some(uid) = pod_uids.get(&key).cloned() else {
                    continue;
                };
                let gpu_entry = gpu.get(&key).copied();
                samples.push(MetricSample {
                    ts_ms: now,
                    uid,
                    cpu_m: Some(metric.cpu_millicores as i64),
                    mem_bytes: Some(metric.memory_bytes as i64),
                    gpu_util_pct: gpu_entry.map(|entry| entry.0),
                    vram_bytes: gpu_entry.and_then(|entry| entry.1),
                    cost_cents_hr: costs.get(&key).copied(),
                });
            }
            for metric in node_metrics {
                let Some(uid) = node_uids.get(&metric.name).cloned() else {
                    continue;
                };
                let gpu_entry = gpu.get(&metric.name).copied();
                samples.push(MetricSample {
                    ts_ms: now,
                    uid,
                    cpu_m: Some(metric.cpu_millicores as i64),
                    mem_bytes: Some(metric.memory_bytes as i64),
                    gpu_util_pct: gpu_entry.map(|entry| entry.0),
                    vram_bytes: gpu_entry.and_then(|entry| entry.1),
                    cost_cents_hr: costs.get(&metric.name).copied(),
                });
            }
            handle.record_metrics_at(samples);
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        });
        self.dvr_tasks.push(task);
    }

    fn start_dvr_timeline_watcher(&mut self, cx: &mut Context<Self>) {
        let generation = self.context_generation;
        let reader = self.dvr_reader.clone();
        let retention_ms = self.dvr_retention_ms();
        let weak = cx.entity().downgrade();
        let task = cx.spawn(async move |_this, cx| loop {
            tokio::time::sleep(std::time::Duration::from_millis(2000)).await;
            let Some(reader) = reader.clone() else {
                break;
            };
            let now = now_ms();
            let query = async move {
                tokio::task::spawn_blocking(move || -> anyhow::Result<_> {
                    let bounds = reader.bounds()?;
                    let oldest = bounds
                        .oldest_ms
                        .map(|oldest| oldest.max(now - retention_ms))
                        .unwrap_or(now - retention_ms);
                    let incidents = reader.events_between(oldest, now + 1000, 1)?;
                    let gaps = reader.gaps_between(oldest, now + 1000)?;
                    Ok((bounds, incidents, gaps))
                })
                .await
            }
            .await;
            let still_current = weak
                .update(cx, |app, cx| {
                    if app.context_generation != generation {
                        return false;
                    }
                    if let Ok(Ok((bounds, incidents, gaps))) = query {
                        app.dvr_oldest_ms = bounds.oldest_ms;
                        app.dvr_newest_ms = bounds.newest_ms.map(|newest| newest.max(now));
                        app.dvr_incidents = incidents;
                        app.dvr_gaps = gaps;
                        cx.notify();
                    }
                    true
                })
                .unwrap_or(false);
            if !still_current {
                break;
            }
        });
        self.dvr_timeline_task = Some(task);
    }

    fn refresh_dvr_timeline_once(&mut self, cx: &mut Context<Self>) {
        let Some(reader) = self.dvr_reader.clone() else {
            return;
        };
        let generation = self.context_generation;
        let retention_ms = self.dvr_retention_ms();
        let weak = cx.entity().downgrade();
        cx.spawn(async move |_this, cx| {
            let now = now_ms();
            let query = tokio::task::spawn_blocking(move || -> anyhow::Result<_> {
                let bounds = reader.bounds()?;
                let oldest = bounds
                    .oldest_ms
                    .map(|oldest| oldest.max(now - retention_ms))
                    .unwrap_or(now - retention_ms);
                let incidents = reader.events_between(oldest, now + 1000, 1)?;
                let gaps = reader.gaps_between(oldest, now + 1000)?;
                Ok((bounds, incidents, gaps))
            })
            .await;
            let _ = weak.update(cx, |app, cx| {
                if app.context_generation != generation {
                    return;
                }
                if let Ok(Ok((bounds, incidents, gaps))) = query {
                    app.dvr_oldest_ms = bounds.oldest_ms;
                    app.dvr_newest_ms = bounds.newest_ms.map(|newest| newest.max(now));
                    app.dvr_incidents = incidents;
                    app.dvr_gaps = gaps;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn scrub_dvr_to(&mut self, ts_ms: i64, cx: &mut Context<Self>) {
        let Some(reader) = self.dvr_reader.clone() else {
            return;
        };
        if let Some(last) = self.dvr_last_scrub_at {
            if last.elapsed() < std::time::Duration::from_millis(33) {
                return;
            }
        }
        self.dvr_last_scrub_at = Some(std::time::Instant::now());
        let (oldest, newest, _now) = self.dvr_display_bounds();
        let target = ts_ms.clamp(oldest, newest.max(oldest));
        let replay_namespace = self.selected_namespace.clone();
        self.dvr_time_travel_ms = Some(target);
        if !matches!(self.overlay, Overlay::None) {
            self.overlay = Overlay::None;
        }
        if !matches!(self.active_view, ActiveView::Logs(_)) {
            self.stop_hubble_flows();
        }
        self.dvr_scrub_seq = self.dvr_scrub_seq.wrapping_add(1);
        let seq = self.dvr_scrub_seq;
        let generation = self.context_generation;
        let weak = cx.entity().downgrade();
        let event_start = target.saturating_sub(24 * 60 * 60 * 1000);
        cx.spawn(async move |_this, cx| {
            let result = tokio::task::spawn_blocking(
                move || -> anyhow::Result<(Vec<ResourceItem>, ExtensionSnapshot)> {
                    let mut items: Vec<ResourceItem> = reader
                        .state_at(None, None, target)?
                        .into_iter()
                        .map(|stored| stored.item)
                        .collect();
                    let events = reader.events_between(event_start, target, 0)?;
                    let replay =
                        replay_extension_snapshot(None, &items, replay_namespace.as_deref());
                    items.extend(events.into_iter().map(dvr_event_to_resource_item));
                    Ok((items, replay))
                },
            )
            .await;
            let _ = weak.update(cx, |app, cx| {
                if app.context_generation != generation || app.dvr_scrub_seq != seq {
                    return;
                }
                if let Ok(Ok((items, replay))) = result {
                    app.dvr_replay_extension = Some(replay);
                    app.dvr_replay_resources = items;
                    if let Some(selected) = app.selected_resource.clone() {
                        let found = app
                            .dvr_replay_resources
                            .iter()
                            .find(|candidate| {
                                candidate.kind == selected.kind
                                    && candidate.name == selected.name
                                    && candidate.namespace == selected.namespace
                            })
                            .cloned();
                        if let Some(found) = found {
                            app.selected_resource = Some(found);
                        } else {
                            app.selected_resource = None;
                            app.show_detail = false;
                        }
                    }
                    app.sync_resource_table(cx);
                    cx.notify();
                }
            });
        })
        .detach();
        self.sync_resource_table(cx);
        cx.notify();
    }

    fn return_to_live(&mut self, cx: &mut Context<Self>) {
        if self.dvr_time_travel_ms.is_none() {
            return;
        }
        self.dvr_time_travel_ms = None;
        self.dvr_scrub_seq = self.dvr_scrub_seq.wrapping_add(1);
        self.dvr_replay_resources.clear();
        self.dvr_replay_extension = None;
        if let Some(selected) = self.selected_resource.clone() {
            let live = self
                .resources
                .iter()
                .find(|candidate| {
                    candidate.kind == selected.kind
                        && candidate.name == selected.name
                        && candidate.namespace == selected.namespace
                })
                .cloned();
            self.selected_resource = live;
        }
        self.sync_resource_table(cx);
        cx.notify();
    }

    fn step_dvr(&mut self, delta_ms: i64, cx: &mut Context<Self>) {
        let (oldest, newest, _now) = self.dvr_display_bounds();
        let current = self.dvr_time_travel_ms.unwrap_or(newest);
        let target = (current + delta_ms).clamp(oldest, newest.max(oldest));
        // Force the step past the 30Hz drag throttle.
        self.dvr_last_scrub_at = None;
        self.scrub_dvr_to(target, cx);
    }

    fn jump_dvr_incident(&mut self, forward: bool, cx: &mut Context<Self>) {
        let (oldest, newest, _now) = self.dvr_display_bounds();
        let current = self.dvr_time_travel_ms.unwrap_or(newest);
        let mut candidates: Vec<(i64, i64)> = self
            .dvr_incidents
            .iter()
            .map(|event| (event.ts_ms.saturating_sub(5_000), event.ts_ms))
            .collect();
        candidates.sort_by_key(|(snap, _)| *snap);
        let target = if forward {
            candidates
                .iter()
                .map(|(snap, _)| *snap)
                .find(|snap| *snap > current)
                .unwrap_or(newest)
        } else {
            candidates
                .iter()
                .rev()
                .map(|(snap, _)| *snap)
                .find(|snap| *snap < current)
                .unwrap_or(oldest)
        };
        self.dvr_last_scrub_at = None;
        self.scrub_dvr_to(target, cx);
    }

    fn toggle_dvr_pause(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = self.dvr.clone() {
            let currently_paused = handle.status().paused;
            handle.set_paused(!currently_paused);
            cx.notify();
        }
    }

    fn clear_dvr_history(&mut self, cx: &mut Context<Self>) {
        let Some(handle) = self.dvr.clone() else {
            return;
        };
        let result = handle.clear_history();
        match result {
            Ok(()) => {
                self.dvr_export_message = Some(("DVR history cleared.".to_string(), false));
                if self.dvr_time_travel_ms.is_some() {
                    self.return_to_live(cx);
                }
                self.refresh_dvr_timeline_once(cx);
            }
            Err(error) => {
                self.dvr_export_message =
                    Some((format!("Could not clear DVR history: {error:#}"), true));
            }
        }
        cx.notify();
    }

    fn export_dvr_snapshot(&mut self, cx: &mut Context<Self>) {
        let (Some(reader), Some(handle)) = (self.dvr_reader.clone(), self.dvr.clone()) else {
            return;
        };
        let target = self.dvr_time_travel_ms.unwrap_or_else(now_ms);
        let context = self.current_context.clone();
        let export_dir = handle
            .path()
            .parent()
            .map(|parent| parent.join("exports"))
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let weak = cx.entity().downgrade();
        cx.spawn(async move |_this, cx| {
            let result = tokio::task::spawn_blocking(move || -> anyhow::Result<std::path::PathBuf> {
                use std::fmt::Write as _;
                let stored = reader.state_at(None, None, target)?;
                let events = reader
                    .events_between(target.saturating_sub(2 * 60 * 60 * 1000), target, 0)?;
                std::fs::create_dir_all(&export_dir)?;
                let timestamp = chrono::DateTime::<chrono::Utc>::from_timestamp_millis(target)
                    .map(|time| time.format("%Y%m%dT%H%M%SZ").to_string())
                    .unwrap_or_else(|| target.to_string());
                let path = export_dir.join(format!("snapshot-{timestamp}.md"));
                let mut markdown = String::new();
                let _ = writeln!(
                    markdown,
                    "# KubeSpark Incident DVR Snapshot\n\n- Context: {}\n- Captured state at: {} UTC ({} ms)\n- Resources: {}\n- Events in prior 2h: {}\n\n> Secrets and container environment values are excluded from DVR snapshots.\n",
                    context,
                    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(target)
                        .map(|time| time.to_rfc3339())
                        .unwrap_or_else(|| target.to_string()),
                    target,
                    stored.len(),
                    events.len()
                );
                let mut by_kind: std::collections::BTreeMap<String, Vec<_>> =
                    std::collections::BTreeMap::new();
                for resource in stored {
                    by_kind
                        .entry(format!("{:?}", resource.item.kind))
                        .or_default()
                        .push(resource);
                }
                for (kind, resources) in by_kind {
                    let _ = writeln!(markdown, "## {kind} ({})\n", resources.len());
                    let _ = writeln!(markdown, "| Namespace | Name | Status |");
                    let _ = writeln!(markdown, "| --- | --- | --- |");
                    for resource in resources {
                        let _ = writeln!(
                            markdown,
                            "| {} | {} | {} |",
                            if resource.item.namespace.as_deref().unwrap_or("").is_empty() {
                                "—"
                            } else {
                                resource.item.namespace.as_deref().unwrap_or("")
                            },
                            resource.item.name.replace('|', "\\|"),
                            resource.item.status.replace('|', "\\|")
                        );
                    }
                    markdown.push('\n');
                }
                if !events.is_empty() {
                    let _ = writeln!(markdown, "## Incidents & Events\n");
                    for event in events {
                        let _ = writeln!(
                            markdown,
                            "- {} [{}/{}] {}/{} — **{}**: {}",
                            chrono::DateTime::<chrono::Utc>::from_timestamp_millis(event.ts_ms)
                                .map(|time| time.format("%H:%M:%S").to_string())
                                .unwrap_or_default(),
                            event.kind,
                            event.namespace,
                            event.name,
                            event.reason,
                            event.reason,
                            event.message
                        );
                    }
                }
                std::fs::write(&path, markdown)?;
                Ok(path)
            })
            .await;
            let _ = weak.update(cx, |app, cx| {
                app.dvr_export_message = Some(match result {
                    Ok(Ok(path)) => (format!("Snapshot exported to {}", path.display()), false),
                    Ok(Err(error)) => (format!("Could not export snapshot: {error:#}"), true),
                    Err(error) => (format!("Could not export snapshot: {error}"), true),
                });
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_dvr_bar(&mut self, cx: &mut Context<Self>) {
        self.dvr_bar_collapsed = !self.dvr_bar_collapsed;
        cx.notify();
    }

    fn stop_watchers(&mut self) {
        self.watch_streams.clear();
        self.log_follow_handles.clear();
        self.ebpf_watcher_running = false;
        self.ebpf_metrics_loading = false;
        self.extension_view_task = None;
        self.hubble_flow_task = None;
        self.hubble_status = None;
        self.hubble_error = None;
        self.hubble_flows.clear();
    }

    fn start_resource_watcher(&mut self, kind: ResourceKind, cx: &mut Context<Self>) {
        let generation = self.context_generation;
        let namespace = self.selected_namespace.clone();
        let client = self.kube_client.clone();
        let weak = cx.entity().downgrade();
        let is_metrics_kind = matches!(kind, ResourceKind::Pod | ResourceKind::Node);
        let is_pod = kind == ResourceKind::Pod;

        let handle = cx.spawn(async move |_this, cx| {
            use futures::StreamExt;
            // A watch ends whenever the API server closes the connection (for
            // example after a timeout), so re-establish it until the view is
            // replaced or the context changes.
            loop {
                match client
                    .watch_resources(kind.clone(), namespace.as_deref())
                    .await
                {
                    Ok(mut stream) => {
                        while let Some(event_result) = stream.next().await {
                            let event = match event_result {
                                Ok(event) => event,
                                Err(error) => {
                                    error!("Watch error: {error}");
                                    break;
                                }
                            };
                            let _ = weak.update(cx, |app, cx| {
                                if app.context_generation != generation {
                                    return;
                                }
                                app.apply_watch_event(event, cx);
                                cx.notify();
                            });
                        }
                    }
                    Err(error) => error!("Failed to start watcher: {error}"),
                }

                let still_current = weak
                    .update(cx, |app, _| app.context_generation == generation)
                    .unwrap_or(false);
                if !still_current {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            }
        });

        self.watch_streams.push(handle);

        if is_metrics_kind {
            let generation = self.context_generation;
            let client = self.kube_client.clone();
            let settings = self.settings_manager.clone();
            let namespace = self.selected_namespace.clone();
            let weak = cx.entity().downgrade();
            let handle = cx.spawn(async move |_this, cx| loop {
                if is_pod {
                    if let Ok(metrics) = client.top_pods(namespace.as_deref()).await {
                        let still_current = weak
                            .update(cx, |app, cx| {
                                if app.context_generation != generation {
                                    return false;
                                }
                                app.record_row_samples(&metrics, &[]);
                                app.pod_metrics = metrics;
                                app.sync_resource_table(cx);
                                cx.notify();
                                true
                            })
                            .unwrap_or(false);
                        if !still_current {
                            break;
                        }
                    }
                } else if let Ok(metrics) = client.top_nodes().await {
                    let still_current = weak
                        .update(cx, |app, cx| {
                            if app.context_generation != generation {
                                return false;
                            }
                            app.record_row_samples(&[], &metrics);
                            app.node_metrics = metrics;
                            app.sync_resource_table(cx);
                            cx.notify();
                            true
                        })
                        .unwrap_or(false);
                    if !still_current {
                        break;
                    }
                }
                let interval = settings
                    .get_settings()
                    .kubernetes
                    .auto_refresh_interval
                    .max(5);
                tokio::time::sleep(std::time::Duration::from_secs(interval)).await;
            });
            self.watch_streams.push(handle);
        }
    }

    fn start_overview_watcher(&mut self, cx: &mut Context<Self>) {
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let settings = self.settings_manager.clone();
        let weak = cx.entity().downgrade();

        let handle = cx.spawn(async move |_this, cx| loop {
            // The refresh interval can be changed from Settings, so read it
            // before every cycle instead of capturing it once.
            let interval = settings.get_settings().kubernetes.auto_refresh_interval;
            if interval == 0 {
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                continue;
            }
            tokio::time::sleep(std::time::Duration::from_secs(interval)).await;

            let Ok(overview) = client.get_cluster_overview().await else {
                continue;
            };
            let pod_metrics = client.top_pods(None).await.unwrap_or_default();
            let node_metrics = client.top_nodes().await.unwrap_or_default();
            let still_current = weak
                .update(cx, |app, cx| {
                    if app.context_generation != generation {
                        return false;
                    }
                    app.overview = Some(overview);
                    app.record_row_samples(&pod_metrics, &node_metrics);
                    app.pod_metrics = pod_metrics;
                    app.node_metrics = node_metrics;
                    app.record_usage_sample();
                    app.sync_resource_table(cx);
                    cx.notify();
                    true
                })
                .unwrap_or(false);
            if !still_current {
                break;
            }
        });

        self.watch_streams.push(handle);
    }

    fn apply_watch_event(&mut self, event: crate::kubernetes::WatchEvent, cx: &mut Context<Self>) {
        use crate::kubernetes::WatchEvent;
        match event {
            WatchEvent::Added(item) | WatchEvent::Modified(item) => {
                self.remember_resource(item.clone());
                let matches = |resource: &ResourceItem| {
                    resource.name == item.name
                        && resource.namespace == item.namespace
                        && resource.kind == item.kind
                };
                if let Some(existing) = self.resources.iter().position(matches) {
                    self.resources[existing] = item.clone();
                } else {
                    self.resources.push(item.clone());
                }
                if item.kind == ResourceKind::Event {
                    sort_event_items(&mut self.resources);
                    for resource in &mut self.resources {
                        if resource.kind == ResourceKind::Event {
                            resource.age = event_age_ms(event_timestamp_ms(&resource.metadata));
                        }
                    }
                    if let Some(cluster_event) = cluster_event_from_item(&item) {
                        self.upsert_recent_event(cluster_event);
                    }
                }
                // Keep the inspector in sync with the list so status, age and
                // YAML reflect live cluster state (unless inspecting history).
                if self.dvr_time_travel_ms.is_none()
                    && self.selected_resource.as_ref().is_some_and(matches)
                {
                    self.selected_resource = Some(item);
                }
            }
            WatchEvent::Deleted(item) => {
                self.forget_resource(&item);
                self.resources.retain(|resource| {
                    !(resource.name == item.name
                        && resource.namespace == item.namespace
                        && resource.kind == item.kind)
                });
                if item.kind == ResourceKind::Event {
                    self.remove_event_from_overview(&item);
                }
                if self.selected_resource.as_ref().is_some_and(|resource| {
                    resource.name == item.name
                        && resource.namespace == item.namespace
                        && resource.kind == item.kind
                }) {
                    self.selected_resource = None;
                    self.show_detail = false;
                }
            }
        }
        self.sync_resource_table(cx);
    }

    fn start_log_follow(
        &mut self,
        pod_name: String,
        namespace: String,
        container: Option<String>,
        previous: bool,
        timestamps: bool,
        cx: &mut Context<Self>,
    ) {
        self.log_follow_handles.clear();
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let weak = cx.entity().downgrade();

        let handle = cx.spawn(async move |_this, cx| {
            match client
                .follow_pod_logs_with_options(
                    &namespace,
                    &pod_name,
                    container.as_deref(),
                    previous,
                    timestamps,
                )
                .await
            {
                Ok(mut stream) => {
                    use futures::StreamExt;
                    while let Some(line_result) = stream.next().await {
                        let line = match line_result {
                            Ok(l) => l,
                            Err(e) => {
                                error!("Log stream error: {}", e);
                                let _ = weak.update(cx, |app, cx| {
                                    if app.context_generation != generation {
                                        return;
                                    }
                                    if let ActiveView::Logs(view) = &mut app.active_view {
                                        if view.pod_name == pod_name && view.namespace == namespace
                                        {
                                            view.set_following(false);
                                            view.set_message(Some(format!(
                                                "Log stream stopped: {e}"
                                            )));
                                            cx.notify();
                                        }
                                    }
                                });
                                break;
                            }
                        };
                        let _ = weak.update(cx, |app, cx| {
                            if app.context_generation != generation {
                                return;
                            }
                            if let ActiveView::Logs(view) = &mut app.active_view {
                                if view.pod_name == pod_name && view.namespace == namespace {
                                    view.append_log(line);
                                    cx.notify();
                                }
                            }
                        });
                    }
                }
                Err(e) => {
                    error!("Failed to start log follow: {}", e);
                    let _ = weak.update(cx, |app, cx| {
                        if app.context_generation != generation {
                            return;
                        }
                        if let ActiveView::Logs(view) = &mut app.active_view {
                            if view.pod_name == pod_name && view.namespace == namespace {
                                view.set_following(false);
                                view.set_message(Some(format!("Failed to follow logs: {e:#}")));
                                cx.notify();
                            }
                        }
                    });
                }
            }
        });

        self.log_follow_handles.push(handle);
    }

    /// Append a cluster utilization reading for the dashboard trend chart.
    fn record_usage_sample(&mut self) {
        let Some(overview) = self.overview.as_ref() else {
            return;
        };
        let timestamp_ms = chrono::Utc::now().timestamp_millis();
        let Some(sample) = UsageSample::capture(timestamp_ms, overview, &self.node_metrics) else {
            return;
        };
        self.usage_history.push(sample);
        if self.usage_history.len() > MAX_USAGE_SAMPLES {
            let excess = self.usage_history.len() - MAX_USAGE_SAMPLES;
            self.usage_history.drain(..excess);
        }
    }

    fn record_row_samples(&mut self, pods: &[PodMetric], nodes: &[NodeMetric]) {
        for metric in pods {
            let history = self.pod_metric_history.entry(metric.key()).or_default();
            push_row_sample(
                history,
                RowSample {
                    cpu_millicores: metric.cpu_millicores,
                    memory_bytes: metric.memory_bytes,
                },
            );
        }
        for metric in nodes {
            let history = self
                .node_metric_history
                .entry(metric.name.clone())
                .or_default();
            push_row_sample(
                history,
                RowSample {
                    cpu_millicores: metric.cpu_millicores,
                    memory_bytes: metric.memory_bytes,
                },
            );
        }
    }

    fn resource_row_metrics(&self) -> ResourceRowMetrics {
        let show = self.settings_manager.get_settings().kubernetes.show_metrics;
        let pods = self
            .pod_metrics
            .iter()
            .map(|metric| {
                let key = metric.key();
                (
                    key.clone(),
                    PodRowMetrics {
                        metric: metric.clone(),
                        history: self
                            .pod_metric_history
                            .get(&key)
                            .cloned()
                            .unwrap_or_default(),
                    },
                )
            })
            .collect();
        let nodes = self
            .node_metrics
            .iter()
            .map(|metric| {
                (
                    metric.name.clone(),
                    NodeRowMetrics {
                        metric: metric.clone(),
                        history: self
                            .node_metric_history
                            .get(&metric.name)
                            .cloned()
                            .unwrap_or_default(),
                    },
                )
            })
            .collect();
        ResourceRowMetrics { show, pods, nodes }
    }

    fn sync_multi_selection(&mut self, cx: &mut Context<Self>) {
        let keys = self.multi_selected.clone();
        self.resource_table.update(cx, |state, cx| {
            state.delegate_mut().set_selected_keys(keys);
            cx.notify();
        });
    }

    fn find_resource_by_key(&self, key: &ResourceKey) -> Option<ResourceItem> {
        self.resources
            .iter()
            .chain(self.resource_cache.iter())
            .find(|resource| ResourceKey::from_resource(resource) == *key)
            .cloned()
    }

    fn handle_modifier_selection(
        &mut self,
        key: ResourceKey,
        secondary: bool,
        shift: bool,
        cx: &mut Context<Self>,
    ) {
        let visible_keys = self.resource_table.read(cx).delegate().resource_keys();
        if shift {
            if let Some(anchor) = self.multi_anchor.clone() {
                let a = visible_keys.iter().position(|k| k == &anchor);
                let b = visible_keys.iter().position(|k| k == &key);
                if let (Some(a), Some(b)) = (a, b) {
                    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                    self.multi_selected = visible_keys[lo..=hi].to_vec();
                } else {
                    self.multi_selected = vec![key.clone()];
                    self.multi_anchor = Some(key.clone());
                }
            } else {
                self.multi_selected = vec![key.clone()];
                self.multi_anchor = Some(key.clone());
            }
        } else if secondary {
            if let Some(index) = self.multi_selected.iter().position(|entry| entry == &key) {
                self.multi_selected.remove(index);
            } else {
                self.multi_selected.push(key.clone());
            }
            if self.multi_selected.is_empty() {
                self.multi_anchor = None;
            } else {
                self.multi_anchor = Some(key.clone());
            }
        } else {
            self.multi_selected = vec![key.clone()];
            self.multi_anchor = Some(key.clone());
        }

        if self.multi_selected.is_empty() {
            self.close_detail(cx);
            self.sync_multi_selection(cx);
            return;
        }
        if !self.multi_selected.iter().any(|entry| entry == &key) {
            if let Some(first) = self.multi_selected.first().cloned() {
                if let Some(resource) = self.find_resource_by_key(&first) {
                    self.inspect_resource(resource, cx);
                }
            }
        } else if let Some(resource) = self.find_resource_by_key(&key) {
            self.inspect_resource(resource, cx);
        }
        self.sync_multi_selection(cx);
        self.save_active_tab_state();
        cx.notify();
    }

    fn selected_resources(&self, primary: &ResourceItem) -> Vec<ResourceItem> {
        let primary_key = ResourceKey::from_resource(primary);
        if self.multi_selected.len() > 1 && self.multi_selected.contains(&primary_key) {
            let mut out: Vec<ResourceItem> = self
                .multi_selected
                .iter()
                .filter_map(|key| self.find_resource_by_key(key))
                .collect();
            if out.is_empty() {
                out.push(primary.clone());
            }
            out
        } else {
            vec![primary.clone()]
        }
    }

    fn next_resource_after_keys(
        &self,
        keys: &[ResourceKey],
        cx: &Context<Self>,
    ) -> Option<ResourceItem> {
        let table = self.resource_table.read(cx);
        let delegate = table.delegate();
        let count = delegate.visible_row_count();
        let mut last_index: Option<usize> = None;
        for i in 0..count {
            if let Some(row) = delegate.row(i) {
                if keys.contains(&ResourceKey::from_resource(row)) {
                    last_index = Some(i);
                }
            }
        }
        let start = last_index.unwrap_or(0);
        for offset in 1..=count {
            let i = (start + offset) % count.max(1);
            if let Some(row) = delegate.row(i) {
                if !keys.contains(&ResourceKey::from_resource(row)) {
                    return Some(row.clone());
                }
            }
        }
        None
    }

    fn copy_bulk_yaml(&mut self, resources: Vec<ResourceItem>, cx: &mut Context<Self>) {
        let mut docs = Vec::new();
        for resource in resources {
            match clean_resource_yaml(&resource) {
                Ok(yaml) => docs.push(yaml.trim_end().to_string()),
                Err(error) => {
                    self.last_error = Some(format!("Could not render YAML: {error}"));
                    cx.notify();
                    return;
                }
            }
        }
        self.copy_text(docs.join("\n---\n"), "clean YAML", cx);
    }

    fn copy_bulk_kubectl(&mut self, resources: Vec<ResourceItem>, cx: &mut Context<Self>) {
        let commands: Vec<String> = resources.iter().map(kubectl::kubectl_resource).collect();
        self.copy_text(commands.join("\n"), "kubectl commands", cx);
    }

    fn confirm_bulk_delete(
        &mut self,
        resources: Vec<ResourceItem>,
        force: bool,
        cx: &mut Context<Self>,
    ) {
        let count = resources.len();
        let message = format!(
            "Delete {count} selected resources? {}This cannot be undone.",
            if force {
                "Grace period 0 will be used. "
            } else {
                ""
            }
        );
        let confirm_label = if force {
            format!("Force Delete {count}")
        } else {
            format!("Delete {count}")
        };
        self.open_command_confirm(
            format!("Delete {count} Resources"),
            message,
            confirm_label,
            PendingCommand::BulkDelete { resources, force },
            cx,
        );
    }

    fn inspect_resource(&mut self, resource: ResourceItem, cx: &mut Context<Self>) {
        let key = ResourceKey::from_resource(&resource);
        self.selected_resource = Some(resource);
        self.pending_delete = None;
        self.pending_force_delete = false;
        self.is_deleting = false;
        self.show_detail = true;
        self.suppress_table_select_event = true;
        self.resource_table.update(cx, |state, cx| {
            let desired = state.delegate().row_index_by_key(&key);
            state.delegate_mut().set_selected_key(Some(key));
            if let Some(index) = desired {
                if state.selected_row() != Some(index) {
                    state.set_selected_row(index, cx);
                }
            }
        });
        self.suppress_table_select_event = false;
        if self.inspector_tab == InspectorTab::NetworkFlows {
            if let Some(resource) = self.selected_resource.clone() {
                if resource.kind == ResourceKind::Pod
                    && self
                        .capability_registry
                        .has(ClusterCapabilities::CILIUM_HUBBLE)
                {
                    self.start_hubble_flows(&resource, cx);
                } else {
                    self.stop_hubble_flows();
                }
            }
        }
        self.sync_active_tab_title();
        self.save_active_tab_state();
        cx.notify();
    }

    /// Recompute the filtered rows and push them plus the current selection
    /// into the DataTable delegate. Called whenever resources, the filter,
    /// metrics or the active kind change.
    fn sync_resource_table(&mut self, cx: &mut Context<Self>) {
        let kind = match &self.active_view {
            ActiveView::Resources(kind) => kind.clone(),
            _ => return,
        };
        let query = self.filter.read(cx).value().trim().to_lowercase();
        let source_resources: &[ResourceItem] = if self.is_time_traveling() {
            &self.dvr_replay_resources
        } else {
            &self.resources
        };
        let total = source_resources
            .iter()
            .filter(|resource| resource.kind == kind)
            .count();
        let mut filtered: Vec<ResourceItem> = source_resources
            .iter()
            .filter(|resource| resource.kind == kind)
            .filter(|resource| {
                query.is_empty()
                    || resource.name.to_lowercase().contains(&query)
                    || resource
                        .namespace
                        .as_deref()
                        .unwrap_or_default()
                        .to_lowercase()
                        .contains(&query)
                    || resource.status.to_lowercase().contains(&query)
            })
            .cloned()
            .collect();
        if kind == ResourceKind::Event {
            sort_event_items(&mut filtered);
            for resource in &mut filtered {
                resource.age = event_age_ms(event_timestamp_ms(&resource.metadata));
            }
        }
        let show_metric_columns = self.settings_manager.get_settings().kubernetes.show_metrics
            && matches!(&kind, ResourceKind::Pod | ResourceKind::Node);
        let metrics = self.resource_row_metrics();
        let colors = self
            .settings_manager
            .get_settings()
            .appearance
            .theme
            .colors();
        let selected_key = self
            .selected_resource
            .as_ref()
            .map(ResourceKey::from_resource);
        let is_loading = self.is_loading;
        let has_query = !query.is_empty();
        let gpu_snapshot = self.gpu_table_snapshot.clone();
        let finops_enabled = self.finops_enabled;
        let finops_snapshot = if finops_enabled {
            Some(self.finops_snapshot.clone())
        } else {
            None
        };
        let mutation_blocked = self.is_mutation_blocked();
        let replay_playhead = self.dvr_time_travel_ms.map(|target| {
            let (oldest, newest, _) = self.dvr_display_bounds();
            let span = (newest - oldest).max(1) as f32;
            ((target - oldest) as f32 / span).clamp(0.0, 1.0)
        });
        let multi_keys = self.multi_selected.clone();
        self.suppress_table_select_event = true;
        self.resource_table.update(cx, |state, cx| {
            state.delegate_mut().set_selected_key(selected_key.clone());
            state.delegate_mut().set_selected_keys(multi_keys);
            state.delegate_mut().set_gpu_snapshot(gpu_snapshot);
            state.delegate_mut().set_mutation_blocked(mutation_blocked);
            state.delegate_mut().set_replay_playhead(replay_playhead);
            state
                .delegate_mut()
                .set_finops(finops_snapshot, finops_enabled);
            let columns_changed = state.delegate_mut().sync_data(
                Some(kind),
                show_metric_columns,
                filtered,
                total,
                has_query,
                is_loading,
                metrics,
                colors,
            );
            if columns_changed {
                state.refresh(cx);
            }
            let desired = selected_key
                .as_ref()
                .and_then(|key| state.delegate().row_index_by_key(key));
            match desired {
                Some(index) => {
                    if state.selected_row() != Some(index) {
                        state.set_selected_row(index, cx);
                    }
                }
                None => {
                    if state.selected_row().is_some() {
                        state.clear_selection(cx);
                    }
                }
            }
            cx.notify();
        });
        self.suppress_table_select_event = false;
    }

    fn update_resource_table_width(&mut self, available: Pixels, cx: &mut Context<Self>) {
        self.resource_table.update(cx, |state, cx| {
            if state.delegate_mut().set_available_width(available) {
                state.refresh(cx);
                cx.notify();
            }
        });
    }

    fn handle_resource_table_event(&mut self, event: &TableEvent, cx: &mut Context<Self>) {
        if self.suppress_table_select_event {
            if matches!(event, TableEvent::SelectRow(_)) {
                self.suppress_table_select_event = false;
                return;
            }
        }
        match event {
            TableEvent::SelectRow(index) | TableEvent::DoubleClickedRow(index) => {
                let resource = self.resource_table.read(cx).delegate().row(*index).cloned();
                if let Some(resource) = resource {
                    let same = self.selected_resource.as_ref().is_some_and(|selected| {
                        ResourceKey::from_resource(selected)
                            == ResourceKey::from_resource(&resource)
                    });
                    if !(same && self.show_detail) || self.multi_selected.len() > 1 {
                        self.multi_selected = vec![ResourceKey::from_resource(&resource)];
                        self.multi_anchor = Some(ResourceKey::from_resource(&resource));
                        self.inspect_resource(resource, cx);
                        self.sync_multi_selection(cx);
                    }
                }
            }
            TableEvent::ColumnWidthsChanged(widths) => {
                self.handle_column_widths_changed(widths, cx);
            }
            TableEvent::MoveColumn(_, _) => {
                self.persist_table_column_order(cx);
            }
            TableEvent::ClearSelection => {
                self.resource_table
                    .update(cx, |state, _| state.delegate_mut().set_selected_key(None));
            }
            _ => {}
        }
    }

    fn handle_column_widths_changed(&mut self, widths: &[Pixels], cx: &mut Context<Self>) {
        let table = self.resource_table.clone();
        let mut changed = Vec::new();
        table.update(cx, |state, cx| {
            let (changes, refresh) = state.delegate_mut().record_column_widths(widths);
            changed = changes;
            if refresh {
                state.refresh(cx);
            }
            cx.notify();
        });
        if !changed.is_empty() {
            self.settings_manager
                .update_settings(move |settings| {
                    for (key, width) in changed {
                        settings.resources_table.column_widths.insert(key, width);
                    }
                })
                .ok();
        }
    }

    fn persist_table_column_order(&mut self, cx: &mut Context<Self>) {
        let order = self.resource_table.read(cx).delegate().active_keys();
        self.settings_manager
            .update_settings(move |settings| {
                settings.resources_table.column_order = order;
            })
            .ok();
    }

    fn glass_style_for(&self, appearance: &crate::settings::AppearanceSettings) -> GlassStyle {
        GlassStyle::new(
            appearance.glassomorphism_enabled && !self.system_reduce_transparency,
            appearance.blur_intensity,
            appearance.glass_opacity,
        )
    }

    fn apply_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        sync_component_theme(theme, &mut *cx);
        let colors = theme.colors();
        self.resource_table.update(cx, |state, cx| {
            state.delegate_mut().set_colors(colors);
            cx.notify();
        });
    }

    fn open_pod_logs(&mut self, pod_name: String, namespace: String, cx: &mut Context<Self>) {
        if let Some(location) = self.current_location() {
            self.nav_history.record(location);
        }
        let appearance = self.settings_manager.get_settings().appearance;
        let glass_style = self.glass_style_for(&appearance);
        let mut log_view = LogView::new(pod_name.clone(), namespace.clone(), glass_style);
        let containers: Vec<String> = self
            .selected_resource
            .as_ref()
            .filter(|resource| {
                resource.kind == ResourceKind::Pod
                    && resource.name == pod_name
                    && resource.namespace.as_deref() == Some(namespace.as_str())
            })
            .and_then(|resource| {
                resource
                    .metadata
                    .get("spec")
                    .and_then(|spec| spec.get("containers"))
                    .and_then(|containers| containers.as_array())
            })
            .map(|containers| {
                containers
                    .iter()
                    .filter_map(|container| {
                        container
                            .get("name")
                            .and_then(|name| name.as_str())
                            .map(str::to_string)
                    })
                    .collect()
            })
            .unwrap_or_default();
        if containers.len() > 1 {
            if let Some(first) = containers.first().cloned() {
                log_view.set_container(Some(first));
            }
        }
        log_view.set_containers(containers);
        if let Some(id) = self
            .tabs
            .entries()
            .iter()
            .find(|entry| Self::tab_matches_log(&entry.state, &pod_name, &namespace))
            .map(|entry| entry.id)
        {
            if Some(id) == self.tabs.active_id() {
                self.pending_log_filter_clear = true;
                self.reload_logs(cx);
            } else {
                self.save_active_tab_state();
                if self.tabs.activate(id) {
                    self.load_active_tab(cx);
                }
            }
            return;
        }
        self.save_active_tab_state();
        let title = format!("Logs · {pod_name}");
        let state = TabState {
            view: ActiveView::Logs(log_view),
            selected_namespace: self.selected_namespace.clone(),
            selected_resource: self.selected_resource.clone(),
            show_detail: false,
            inspector_tab: self.inspector_tab,
        };
        self.tabs.add(title, state);
        self.load_active_tab(cx);
    }

    fn reload_logs(&mut self, cx: &mut Context<Self>) {
        let (pod_name, namespace, container, previous, timestamps, expected_message) =
            match &self.active_view {
                ActiveView::Logs(view) => (
                    view.pod_name.clone(),
                    view.namespace.clone(),
                    view.selected_container.clone(),
                    view.previous,
                    view.show_timestamps,
                    "Loading logs…".to_string(),
                ),
                _ => return,
            };
        if let ActiveView::Logs(view) = &mut self.active_view {
            view.set_message(Some(expected_message));
        }
        let client = self.kube_client.clone();
        let generation = self.context_generation;
        let weak = cx.entity().downgrade();
        cx.spawn(async move |_this, cx| {
            let result = client
                .get_pod_logs_with_options(
                    &namespace,
                    &pod_name,
                    container.as_deref(),
                    previous,
                    timestamps,
                )
                .await;
            let _ = weak.update(cx, |app, cx| {
                if app.context_generation != generation {
                    return;
                }
                if let ActiveView::Logs(view) = &mut app.active_view {
                    if view.pod_name != pod_name || view.namespace != namespace {
                        return;
                    }
                    if view.selected_container != container
                        || view.previous != previous
                        || view.show_timestamps != timestamps
                    {
                        return;
                    }
                    match result {
                        Ok(logs) => {
                            let mut lines: Vec<String> = logs.lines().map(str::to_string).collect();
                            if lines.len() > crate::core::log_tools::MAX_LOG_LINES {
                                let drain = lines.len() - crate::core::log_tools::MAX_LOG_LINES;
                                lines.drain(0..drain);
                            }
                            view.set_logs(lines);
                        }
                        Err(error) => {
                            view.set_message(Some(format!("Failed to load logs: {error:#}")));
                        }
                    }
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn download_logs(&mut self, cx: &mut Context<Self>) {
        let ActiveView::Logs(view) = &self.active_view else {
            return;
        };
        let text = view.download_text();
        let filename = view.suggested_filename();
        let dir = dirs::download_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let path = dir.join(filename);
        let target = path.clone();
        let weak = cx.entity().downgrade();
        let generation = self.context_generation;
        cx.spawn(async move |_this, cx| {
            if let Some(parent) = target.parent() {
                let _ = tokio::fs::create_dir_all(parent).await;
            }
            let result = tokio::fs::write(&target, text).await;
            let _ = weak.update(cx, |app, cx| {
                if app.context_generation != generation {
                    return;
                }
                let message = match result {
                    Ok(()) => format!("Downloaded logs to {}", target.display()),
                    Err(error) => format!("Failed to download logs: {error}"),
                };
                if let ActiveView::Logs(view) = &mut app.active_view {
                    view.set_message(Some(message));
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn handle_log_cycle_container(&mut self, cx: &mut Context<Self>) {
        let next = match &mut self.active_view {
            ActiveView::Logs(view) => {
                let next = view.next_container();
                view.set_container(next.clone());
                next
            }
            _ => return,
        };
        let _ = next;
        self.log_follow_handles.clear();
        if let ActiveView::Logs(view) = &mut self.active_view {
            view.set_following(false);
        }
        self.reload_logs(cx);
    }

    fn is_read_only(&self) -> bool {
        self.settings_manager.get_settings().kubernetes.read_only
    }

    fn read_only_guard(&mut self, cx: &mut Context<Self>) -> bool {
        if let Some(reason) = self.mutation_block_reason() {
            self.last_error = Some(reason);
            cx.notify();
            true
        } else {
            false
        }
    }

    fn refresh_gpu_table_snapshot(&mut self, cx: &mut Context<Self>) {
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let weak = cx.entity().downgrade();
        cx.spawn(async move |_this, cx| {
            let Ok(client) = client.get_client().await else {
                return;
            };
            let snapshot = collect_gpu_table_snapshot(&client).await;
            let _ = weak.update(cx, |app, cx| {
                if app.context_generation != generation {
                    return;
                }
                if !matches!(
                    app.active_view,
                    ActiveView::Resources(ResourceKind::Node)
                        | ActiveView::Resources(ResourceKind::Pod)
                ) {
                    return;
                }
                update_gpu_map_from_dcgm(&snapshot.dcgm, &app.dvr_gpu_map);
                app.gpu_table_snapshot = snapshot;
                app.sync_resource_table(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn ensure_background_gpu_watcher(&mut self, cx: &mut Context<Self>) {
        self.background_gpu_task = None;
        let settings = self.settings_manager.get_settings().kubernetes;
        if !settings.background_gpu_watcher {
            return;
        }
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let registry = self.capability_registry.clone();
        let waste_config = crate::modules::gpu::waste::WasteConfig {
            idle_threshold_pct: settings.gpu_idle_threshold_pct.clamp(0.0, 100.0),
            idle_duration: std::time::Duration::from_secs(
                settings.gpu_idle_duration_minutes.max(1).saturating_mul(60),
            ),
        };
        let weak = cx.entity().downgrade();
        let task = cx.spawn(async move |_this, cx| {
            let Ok(client) = client.get_client().await else {
                return;
            };
            let mut collector = ExtensionCollector::new(client, registry, None, waste_config);
            loop {
                if !weak
                    .update(cx, |app, _| {
                        app.context_generation == generation
                            && app
                                .settings_manager
                                .get_settings()
                                .kubernetes
                                .background_gpu_watcher
                    })
                    .unwrap_or(false)
                {
                    break;
                }
                let snapshot = collector.collect(ExtensionViewKind::Accelerators).await;
                let keep_going = weak
                    .update(cx, |app, cx| {
                        if app.context_generation != generation
                            || !app
                                .settings_manager
                                .get_settings()
                                .kubernetes
                                .background_gpu_watcher
                        {
                            return false;
                        }
                        update_gpu_map_from_dcgm(&snapshot.accelerator.dcgm, &app.dvr_gpu_map);
                        if app.active_view.extension_kind() != Some(ExtensionViewKind::Accelerators)
                        {
                            let kind = app.extension_snapshot.kind;
                            app.extension_snapshot.accelerator = snapshot.accelerator;
                            app.extension_snapshot.kind = kind;
                            cx.notify();
                        }
                        true
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_secs(30)).await;
            }
        });
        self.background_gpu_task = Some(task);
    }

    fn start_capability_discovery(&mut self, cx: &mut Context<Self>) {
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let namespace = self.selected_namespace.clone();
        let weak = cx.entity().downgrade();
        cx.spawn(async move |_this, cx| {
            let registry = match client.get_client().await {
                Ok(client) => CapabilityRegistry::discover(&client, namespace.as_deref()).await,
                Err(error) => {
                    let mut registry = CapabilityRegistry::empty();
                    registry.last_error = Some(error.to_string());
                    registry
                }
            };
            let _ = weak.update(cx, |app, cx| {
                if app.context_generation != generation {
                    return;
                }
                app.capability_registry = registry;
                if app
                    .capability_registry
                    .has(ClusterCapabilities::CILIUM_EBPF)
                {
                    if matches!(app.active_view, ActiveView::Dashboard) {
                        app.start_ebpf_metrics_watcher(cx);
                    }
                } else {
                    app.ebpf_metrics = EbpfMetricsSnapshot::default();
                    app.ebpf_metrics_loading = false;
                }
                if let Some(kind) = app.active_view.extension_kind() {
                    app.start_extension_watcher(kind, cx);
                }
                app.ensure_background_gpu_watcher(cx);
                app.refresh_gitops_index(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn refresh_gitops_index(&mut self, cx: &mut Context<Self>) {
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let registry = self.capability_registry.clone();
        let weak = cx.entity().downgrade();
        cx.spawn(async move |_this, cx| {
            if let Ok(client) = client.get_client().await {
                let index = fetch_gitops_index(&client, &registry).await;
                let _ = weak.update(cx, |app, cx| {
                    if app.context_generation != generation {
                        return;
                    }
                    app.gitops_index = index;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn select_extension_view(&mut self, view: ActiveView, cx: &mut Context<Self>) {
        let Some(kind) = view.extension_kind() else {
            return;
        };
        self.active_view = view;
        self.close_detail(cx);
        self.close_overlay();
        self.stop_watchers();
        self.extension_snapshot = ExtensionSnapshot::default();
        self.extension_snapshot.kind = Some(kind);
        self.extension_snapshot_loading = true;
        self.extension_tab = 0;
        self.sync_active_tab_title();
        cx.notify();
        self.start_extension_watcher(kind, cx);
    }

    fn start_extension_watcher(&mut self, kind: ExtensionViewKind, cx: &mut Context<Self>) {
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let registry = self.capability_registry.clone();
        let namespace = self.selected_namespace.clone();
        let settings = self.settings_manager.get_settings().kubernetes;
        let waste_config = crate::modules::gpu::waste::WasteConfig {
            idle_threshold_pct: settings.gpu_idle_threshold_pct.clamp(0.0, 100.0),
            idle_duration: std::time::Duration::from_secs(
                settings.gpu_idle_duration_minutes.max(1).saturating_mul(60),
            ),
        };
        let weak = cx.entity().downgrade();
        let task = cx.spawn(async move |_this, cx| {
            let Ok(client) = client.get_client().await else {
                let _ = weak.update(cx, |app, cx| {
                    if app.context_generation == generation {
                        app.extension_snapshot_loading = false;
                        app.extension_snapshot
                            .errors
                            .push("Not connected to Kubernetes".into());
                        cx.notify();
                    }
                });
                return;
            };
            let mut collector = ExtensionCollector::new(client, registry, namespace, waste_config);
            loop {
                let snapshot = collector.collect(kind).await;
                let updated = weak
                    .update(cx, |app, cx| {
                        if app.context_generation != generation
                            || app.active_view.extension_kind() != Some(kind)
                        {
                            return false;
                        }
                        app.extension_snapshot = snapshot;
                        app.extension_snapshot_loading = false;
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !updated {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            }
        });
        self.extension_view_task = Some(task);
    }

    fn render_extension_screen(
        &mut self,
        kind: ExtensionViewKind,
        colors: &ThemeColors,
        glass_style: GlassStyle,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let actions = self.extension_actions(cx);
        let replay_snapshot = if self.is_time_traveling() {
            self.dvr_replay_extension.clone().map(|mut snapshot| {
                snapshot.kind = Some(kind);
                snapshot
            })
        } else {
            None
        };
        let snapshot = if let Some(snapshot) = replay_snapshot.as_ref() {
            Some(snapshot)
        } else if self.extension_snapshot.kind == Some(kind) {
            Some(&self.extension_snapshot)
        } else {
            None
        };
        let view = render_extension_view(
            kind,
            self.capability_registry.capabilities,
            self.extension_tab,
            snapshot,
            self.extension_snapshot_loading,
            self.is_mutation_blocked(),
            colors,
            glass_style,
            &actions,
        );
        if !self.finops_enabled {
            return view;
        }
        let gpu_burn_hr: f64 = self
            .finops_snapshot
            .pods
            .iter()
            .filter(|pod| pod.req_gpu_units > 0.0)
            .map(|pod| pod.gpu_reserved_hr)
            .sum();
        let idle_gpu_monthly = self.finops_snapshot.cluster.total_idle_gpu_waste_hourly_usd * 730.0;
        let strip = div()
            .id("extension-finops-strip")
            .h(px(30.0))
            .px_4()
            .flex()
            .items_center()
            .gap_4()
            .bg(Hsla::from(colors.accent).alpha(0.08))
            .border_b_1()
            .border_color(colors.border_subtle)
            .text_xs()
            .cursor(CursorStyle::PointingHand)
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_finops_drawer(cx);
            }))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.accent)
                    .child(format!("GPU Burn: $ {gpu_burn_hr:.2}/hr")),
            )
            .child(
                div()
                    .text_color(if idle_gpu_monthly > 0.0 {
                        colors.status_error
                    } else {
                        colors.text_secondary
                    })
                    .child(format!("Idle GPU Waste: $ {idle_gpu_monthly:.0}/mo")),
            )
            .child(
                div()
                    .text_color(colors.text_muted)
                    .child("Click any $ cell for breakdown · Cmd+$ toggles Cost Lens"),
            );
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(strip)
            .child(div().flex_1().min_h_0().child(view))
            .into_any_element()
    }

    fn apply_finops_preset(
        &mut self,
        discount_pct: Option<f32>,
        aws_simulate: bool,
        cx: &mut Context<Self>,
    ) {
        let _ = self.settings_manager.update_settings(|settings| {
            if let Some(discount) = discount_pct {
                settings.finops.discount_pct = discount;
            }
            if aws_simulate {
                // Approximate blended AWS us-east-1 unit rates for local/on-prem dev testing.
                settings.finops.fallback_vcpu_hr = 0.048;
                settings.finops.fallback_gib_hr = 0.012;
                settings.finops.fallback_gpu_hr = 3.50;
            }
            if discount_pct == Some(-1.0) {
                settings.finops.discount_pct = 0.0;
                settings.finops.fallback_vcpu_hr = 0.0;
                settings.finops.fallback_gib_hr = 0.0;
                settings.finops.fallback_gpu_hr = 0.0;
            }
        });
        if self.finops_enabled {
            self.start_finops_watcher(cx);
        }
        cx.notify();
    }

    fn jump_to_workload(&mut self, namespace: &str, _workload: &str, cx: &mut Context<Self>) {
        self.selected_namespace = Some(namespace.to_string());
        self.finops_show_drawer = false;
        self.finops_breakdown = None;
        self.open_view_tab(ActiveView::Resources(ResourceKind::Deployment), cx);
        cx.notify();
    }

    fn render_finops_surfaces(
        &self,
        colors: &ThemeColors,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut surfaces = Vec::new();
        if self.finops_breakdown.is_some() {
            surfaces.push(self.render_finops_breakdown(colors, cx));
        }
        if self.finops_show_drawer {
            surfaces.push(self.render_finops_drawer(colors, cx));
        }
        surfaces
    }

    fn render_finops_breakdown(&self, colors: &ThemeColors, cx: &mut Context<Self>) -> AnyElement {
        let Some(breakdown) = self.finops_breakdown.as_ref() else {
            return div().into_any_element();
        };
        let weak = cx.entity().downgrade();
        let close = {
            let weak = weak.clone();
            move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| this.close_finops_breakdown(cx));
            }
        };
        let pill = |label: &str, value: String, color: Rgba| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .flex_1()
                .p_2()
                .rounded_md()
                .bg(colors.bg_element)
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.text_muted)
                        .child(label.to_string()),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color)
                        .child(value),
                )
        };
        let row = |label: &str, value: String| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .text_xs()
                .child(
                    div()
                        .text_color(colors.text_secondary)
                        .child(label.to_string()),
                )
                .child(div().text_color(colors.text_primary).child(value))
        };
        let clean = |value: f64| if value.abs() < 0.0005 { 0.0 } else { value };
        let idle_row = if breakdown.idle_gpu_waste_hr > 0.0 {
            Some(row(
                "Idle GPU waste",
                format!(
                    "${:.2}/hr | ${:.0}/mo",
                    breakdown.idle_gpu_waste_hr,
                    breakdown.idle_gpu_waste_hr * 730.0
                ),
            ))
        } else {
            None
        };
        div()
            .id("finops-breakdown")
            .absolute()
            .top(px(84.0))
            .right(px(24.0))
            .w(px(372.0))
            .p_4()
            .rounded_lg()
            .bg(colors.bg_panel)
            .border_1()
            .border_color(colors.border)
            .shadow_lg()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(|_, _, cx| cx.stop_propagation())
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.text_primary)
                                    .child(breakdown.title.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(colors.text_muted)
                                    .child(breakdown.subtitle.clone()),
                            ),
                    )
                    .child(
                        div()
                            .id("finops-breakdown-close")
                            .w(px(22.0))
                            .h(px(22.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_md()
                            .cursor(CursorStyle::PointingHand)
                            .text_color(colors.text_muted)
                            .hover({
                                let hover = colors.bg_element_hover;
                                move |style| style.bg(hover)
                            })
                            .on_click(close)
                            .child(icons::icon(icons::CLOSE, 12.0, colors.text_muted)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(pill(
                        "Reserved",
                        format!("${:.2}/hr", clean(breakdown.reserved_hr)),
                        colors.text_primary,
                    ))
                    .child(pill(
                        "Active",
                        breakdown
                            .active_hr
                            .map(|value| format!("${:.2}/hr", clean(value)))
                            .unwrap_or_else(|| "—".to_string()),
                        colors.text_primary,
                    ))
                    .child(pill(
                        "Waste",
                        breakdown
                            .waste_hr
                            .map(|value| format!("${:.0}/mo", value * 730.0))
                            .unwrap_or_else(|| "—".to_string()),
                        if breakdown.waste_hr.is_some_and(|waste| waste > 0.0) {
                            colors.status_warning
                        } else {
                            colors.status_ok
                        },
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_2()
                    .rounded_md()
                    .bg(colors.bg_element)
                    .child(row("CPU", format!("${:.2}/hr", clean(breakdown.cpu_hr))))
                    .child(row("RAM", format!("${:.2}/hr", clean(breakdown.ram_hr))))
                    .child(row("GPU", format!("${:.2}/hr", clean(breakdown.gpu_hr))))
                    .child(row(
                        "PVC storage",
                        format!("${:.2}/hr", clean(breakdown.pvc_hr)),
                    ))
                    .children(idle_row),
            )
            .when(breakdown.unpriced, |el| {
                el.child(
                    div()
                        .p_2()
                        .rounded_md()
                        .bg(Hsla::from(colors.status_warning).alpha(0.12))
                        .text_xs()
                        .text_color(colors.status_warning)
                        .child("Unpriced (Local/On-Prem)"),
                )
            })
            .child(
                div()
                    .p_2()
                    .rounded_md()
                    .bg(Hsla::from(colors.accent).alpha(0.10))
                    .border_1()
                    .border_color(Hsla::from(colors.accent).alpha(0.35))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.accent)
                            .child(breakdown.hint.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_secondary)
                            .child(breakdown.hint_detail.clone()),
                    ),
            )
            .into_any_element()
    }

    fn render_finops_drawer(&self, colors: &ThemeColors, cx: &mut Context<Self>) -> AnyElement {
        let weak = cx.entity().downgrade();
        let snapshot = self.finops_snapshot.clone();
        let cluster = &snapshot.cluster;
        let close = {
            let weak = weak.clone();
            move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| {
                    this.finops_show_drawer = false;
                    cx.notify();
                });
            }
        };
        let refresh = {
            let weak = weak.clone();
            move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| {
                    this.start_finops_watcher(cx);
                });
            }
        };
        let pricing = {
            let weak = weak.clone();
            move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| this.open_pricing_config(cx));
            }
        };
        let simulate_aws = {
            let weak = weak.clone();
            move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| this.apply_finops_preset(None, true, cx));
            }
        };

        let summary_line = if cluster.all_unpriced() {
            "Unpriced (Local/On-Prem)".to_string()
        } else {
            format!(
                "Cluster Burn: ${:.2}/hr (~${:.1}k/mo) | Est. Waste: {}",
                cluster.total_node_hourly_usd,
                cluster.monthly_usd / 1000.0,
                cluster
                    .estimated_waste_monthly_usd
                    .map(|waste| format!(
                        "${:.1}k/mo ({:.0}%)",
                        waste / 1000.0,
                        cluster.waste_pct.unwrap_or(0.0)
                    ))
                    .unwrap_or_else(|| "—".to_string())
            )
        };

        let stat = |label: &str, value: String, color: Rgba| {
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .p_2p5()
                .rounded_md()
                .bg(colors.bg_element)
                .min_w(px(120.0))
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.text_muted)
                        .child(label.to_string()),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color)
                        .child(value),
                )
        };

        let max_namespace = snapshot
            .namespaces
            .iter()
            .map(|ns| ns.reserved_hr)
            .fold(0.0f64, f64::max)
            .max(0.0001);
        let namespace_rows: Vec<AnyElement> = snapshot
            .namespaces
            .iter()
            .take(5)
            .map(|entry| {
                let weak = weak.clone();
                let namespace = entry.namespace.clone();
                let width = ((entry.reserved_hr / max_namespace) * 180.0).clamp(4.0, 180.0) as f32;
                div()
                    .id(SharedString::from(format!("finops-ns-{}", entry.namespace)))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_1p5()
                    .rounded_md()
                    .cursor(CursorStyle::PointingHand)
                    .hover({
                        let hover = colors.bg_element_hover;
                        move |style| style.bg(hover)
                    })
                    .on_click(move |_, _window, cx| {
                        let namespace = namespace.clone();
                        let _ = weak.update(cx, |this, cx| {
                            this.open_namespace_cost_breakdown(&namespace, cx);
                        });
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_xs()
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(colors.text_primary)
                                    .child(entry.namespace.clone()),
                            )
                            .child(div().text_color(colors.text_secondary).child(format!(
                                "${:.2}/hr · ${:.0}/mo",
                                entry.reserved_hr, entry.monthly_reserved_usd
                            ))),
                    )
                    .child(
                        div()
                            .w(px(180.0))
                            .h(px(5.0))
                            .rounded_full()
                            .bg(colors.bg_element)
                            .child(
                                div()
                                    .w(px(width))
                                    .h(px(5.0))
                                    .rounded_full()
                                    .bg(colors.accent),
                            ),
                    )
                    .into_any_element()
            })
            .collect();

        let waste_rows: Vec<AnyElement> = snapshot
            .top_waste_workloads(5)
            .into_iter()
            .map(|entry| {
                let weak = weak.clone();
                let namespace = entry.namespace.clone();
                let workload = entry.workload.clone();
                let weak_jump = weak.clone();
                let namespace_jump = namespace.clone();
                let workload_jump = workload.clone();
                let namespace_click = namespace.clone();
                let workload_click = workload.clone();
                let waste_month = entry.monthly_waste_usd.unwrap_or(0.0);
                let color = if entry.idle_gpu_waste_hr > 0.0 || waste_month > 0.0 {
                    colors.status_error
                } else {
                    colors.text_muted
                };
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .p_1p5()
                    .rounded_md()
                    .hover({
                        let hover = colors.bg_element_hover;
                        move |style| style.bg(hover)
                    })
                    .child(
                        div()
                            .id(SharedString::from(format!(
                                "finops-workload-{namespace}-{workload}"
                            )))
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .flex_1()
                            .min_w_0()
                            .cursor(CursorStyle::PointingHand)
                            .on_click(move |_, _window, cx| {
                                let namespace = namespace_click.clone();
                                let workload = workload_click.clone();
                                let _ = weak.update(cx, |this, cx| {
                                    this.open_workload_cost_breakdown(&namespace, &workload, cx);
                                });
                            })
                            .child(
                                div()
                                    .truncate()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(colors.text_primary)
                                    .child(format!("{namespace} / {workload}")),
                            )
                            .child(div().text_xs().text_color(colors.text_muted).child(format!(
                                "Reserved ${:.2}/hr · {} pod(s)",
                                entry.reserved_hr,
                                entry.pod_names.len()
                            ))),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(color)
                            .child(format!("−${waste_month:.0}/mo")),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!(
                                "finops-jump-{namespace}-{workload}"
                            )))
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(colors.border)
                            .text_xs()
                            .cursor(CursorStyle::PointingHand)
                            .text_color(colors.text_secondary)
                            .hover({
                                let hover = colors.bg_element_hover;
                                move |style| style.bg(hover)
                            })
                            .on_click(move |_, _window, cx| {
                                let namespace = namespace_jump.clone();
                                let workload = workload_jump.clone();
                                let _ = weak_jump.update(cx, |this, cx| {
                                    this.jump_to_workload(&namespace, &workload, cx);
                                });
                            })
                            .child("Jump"),
                    )
                    .into_any_element()
            })
            .collect();

        let pvc_rows: Vec<AnyElement> = snapshot
            .orphaned_pvcs
            .iter()
            .take(8)
            .map(|pvc| {
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .p_1p5()
                    .rounded_md()
                    .bg(colors.bg_element)
                    .text_xs()
                    .child(
                        div()
                            .text_color(colors.text_primary)
                            .child(format!("{}/{}", pvc.namespace, pvc.name)),
                    )
                    .child(div().text_color(colors.text_secondary).child(format!(
                        "{:.0} GiB · ${:.2}/mo",
                        pvc.storage_gib, pvc.monthly_usd
                    )))
                    .into_any_element()
            })
            .collect();

        let pricing_button = div()
            .id("finops-pricing-config")
            .flex_1()
            .h(px(30.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded_md()
            .border_1()
            .border_color(colors.border)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.text_secondary)
            .cursor(CursorStyle::PointingHand)
            .hover({
                let hover = colors.bg_element_hover;
                move |style| style.bg(hover)
            })
            .on_click(pricing)
            .child("Pricing Config");

        let refresh_button = div()
            .id("finops-refresh")
            .h(px(30.0))
            .px_3()
            .flex()
            .items_center()
            .justify_center()
            .rounded_md()
            .border_1()
            .border_color(colors.border)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.text_secondary)
            .cursor(CursorStyle::PointingHand)
            .hover({
                let hover = colors.bg_element_hover;
                move |style| style.bg(hover)
            })
            .on_click(refresh)
            .child(if self.finops_loading {
                "Refreshing…"
            } else {
                "Refresh"
            });

        div()
            .id("finops-drawer")
            .absolute()
            .top(px(44.0))
            .right_0()
            .bottom_0()
            .w(px(440.0))
            .bg(colors.bg_panel)
            .border_l_1()
            .border_color(colors.border)
            .shadow_lg()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(|_, _, cx| cx.stop_propagation())
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .p_4()
                    .border_b_1()
                    .border_color(colors.border)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.text_primary)
                                    .child("FinOps · Cost Lens"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(colors.text_muted)
                                    .child(format!(
                                        "Catalog {} · EDP discount {:.0}% · 730 hrs/mo",
                                        if snapshot.catalog_updated.is_empty() {
                                            "embedded"
                                        } else {
                                            snapshot.catalog_updated.as_str()
                                        },
                                        snapshot.discount_pct
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .id("finops-drawer-close")
                            .w(px(26.0))
                            .h(px(26.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_md()
                            .cursor(CursorStyle::PointingHand)
                            .text_color(colors.text_muted)
                            .hover({
                                let hover = colors.bg_element_hover;
                                move |style| style.bg(hover)
                            })
                            .on_click(close)
                            .child(icons::icon(icons::CLOSE, 13.0, colors.text_muted)),
                    ),
            )
            .child(
                div()
                    .id("finops-drawer-scroll")
                    .flex()
                    .flex_col()
                    .gap_4()
                    .p_4()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .p_3()
                            .rounded_lg()
                            .bg(colors.bg_element)
                            .border_1()
                            .border_color(colors.border)
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.text_primary)
                                    .child(summary_line),
                            )
                            .when(!cluster.all_unpriced(), |el| {
                                el.child(
                                    div()
                                        .mt_2()
                                        .flex()
                                        .flex_wrap()
                                        .gap_2()
                                        .child(stat(
                                            "Node spend",
                                            format!("${:.2}/hr", cluster.total_node_hourly_usd),
                                            colors.text_primary,
                                        ))
                                        .child(stat(
                                            "Pods reserved",
                                            format!("${:.2}/hr", cluster.total_reserved_hourly_usd),
                                            colors.text_primary,
                                        ))
                                        .child(stat(
                                            "Active",
                                            if cluster.active_metrics_complete {
                                                format!("${:.2}/hr", cluster.total_active_hourly_usd)
                                            } else {
                                                "—".to_string()
                                            },
                                            colors.text_primary,
                                        ))
                                        .child(stat(
                                            "Unscheduled slack",
                                            format!("${:.2}/hr", cluster.unscheduled_slack_hourly_usd),
                                            colors.status_warning,
                                        ))
                                        .child(stat(
                                            "Idle GPU waste",
                                            format!(
                                                "${:.0}/mo",
                                                cluster.total_idle_gpu_waste_hourly_usd * 730.0
                                            ),
                                            colors.status_error,
                                        ))
                                        .child(stat(
                                            "Priced / Unpriced nodes",
                                            format!("{} / {}", cluster.priced_nodes, cluster.unpriced_nodes),
                                            colors.text_secondary,
                                        )),
                                )
                            })
                            .when(cluster.all_unpriced(), |el| {
                                let simulate_aws = simulate_aws.clone();
                                el.child(
                                    div()
                                        .mt_2()
                                        .flex()
                                        .flex_col()
                                        .gap_2()
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(colors.text_secondary)
                                                .child("This cluster looks like Kind, Minikube, or on-prem bare-metal. KubeSpark will never invent cloud prices — enter custom unit rates or load a simulation preset."),
                                        )
                                        .child(
                                            div()
                                                .id("finops-simulate-aws")
                                                .h(px(28.0))
                                                .px_3()
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .rounded_md()
                                                .bg(colors.accent)
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(colors.text_inverse)
                                                .cursor(CursorStyle::PointingHand)
                                                .on_click(simulate_aws)
                                                .child("Simulate AWS us-east-1 rates"),
                                        ),
                                )
                            }),
                    )
                    .when_some(
                        self.finops_error.clone().or_else(|| {
                            (self.finops_loading && snapshot.nodes.is_empty())
                                .then(|| "Loading live cluster cost data…".to_string())
                        }),
                        |el, message| {
                            el.child(
                                div()
                                    .text_xs()
                                    .text_color(colors.status_warning)
                                    .child(message),
                            )
                        },
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.text_muted)
                                    .child("TOP 5 MOST EXPENSIVE NAMESPACES"),
                            )
                            .when(namespace_rows.is_empty(), |el| {
                                el.child(div().text_xs().text_color(colors.text_muted).child("No namespace cost data yet."))
                            })
                            .children(namespace_rows),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.text_muted)
                                    .child("TOP 5 HIGHEST-WASTE WORKLOADS"),
                            )
                            .when(waste_rows.is_empty(), |el| {
                                el.child(div().text_xs().text_color(colors.text_muted).child("No workload waste data yet."))
                            })
                            .children(waste_rows),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.text_muted)
                                    .child("ORPHANED BOUND PVCS"),
                            )
                            .when(pvc_rows.is_empty(), |el| {
                                el.child(div().text_xs().text_color(colors.text_muted).child("No orphaned bound PVCs detected."))
                            })
                            .children(pvc_rows),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .p_4()
                    .border_t_1()
                    .border_color(colors.border)
                    .child(pricing_button)
                    .child(refresh_button),
            )
            .into_any_element()
    }

    fn render_dvr_surface(&self, colors: &ThemeColors, cx: &mut Context<Self>) -> AnyElement {
        let status = self
            .dvr
            .as_ref()
            .map(|handle| handle.status())
            .unwrap_or_else(|| DvrStatus {
                paused: true,
                disk_error: false,
                last_error: None,
                path: std::path::PathBuf::new(),
                context_key: String::new(),
            });
        let (oldest_ms, newest_ms, _now) = self.dvr_display_bounds();
        let view = DvrBarView {
            colors,
            status,
            time_travel_ms: self.dvr_time_travel_ms,
            oldest_ms,
            newest_ms,
            incidents: &self.dvr_incidents,
            gaps: &self.dvr_gaps,
            collapsed: self.dvr_bar_collapsed,
            export_message: self.dvr_export_message.as_ref(),
        };
        let weak = cx.entity().downgrade();
        let on_scrub = {
            let weak = weak.clone();
            Rc::new(move |ts: i64, _window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| {
                    this.scrub_dvr_to(ts, cx);
                });
            })
        };
        let on_toggle_pause = {
            let weak = weak.clone();
            Rc::new(move |_window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| {
                    this.toggle_dvr_pause(cx);
                });
            })
        };
        let on_clear = {
            let weak = weak.clone();
            Rc::new(move |_window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| {
                    this.clear_dvr_history(cx);
                });
            })
        };
        let on_prev = {
            let weak = weak.clone();
            Rc::new(move |_window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| {
                    this.jump_dvr_incident(false, cx);
                });
            })
        };
        let on_next = {
            let weak = weak.clone();
            Rc::new(move |_window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| {
                    this.jump_dvr_incident(true, cx);
                });
            })
        };
        let on_live = {
            let weak = weak.clone();
            Rc::new(move |_window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| {
                    this.return_to_live(cx);
                });
            })
        };
        let on_export = {
            let weak = weak.clone();
            Rc::new(move |_window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| {
                    this.export_dvr_snapshot(cx);
                });
            })
        };
        let on_toggle_collapsed = {
            let weak = weak.clone();
            Rc::new(move |_window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| {
                    this.toggle_dvr_bar(cx);
                });
            })
        };
        crate::ui::dvr_bar::render_dvr_bar(
            view,
            DvrBarActions {
                on_scrub,
                on_toggle_pause,
                on_clear,
                on_prev,
                on_next,
                on_live,
                on_export,
                on_toggle_collapsed,
            },
        )
    }

    fn gitops_owner_for_resource(&self, resource: &ResourceItem) -> Option<GitOpsOwner> {
        let meta = resource.metadata.get("metadata")?;
        let meta = serde_json::from_value::<
            k8s_openapi::apimachinery::pkg::apis::meta::v1::ObjectMeta,
        >(meta.clone())
        .ok()?;
        self.gitops_index.lookup(&meta)
    }

    fn gitops_owner_for_selected(&self) -> Option<GitOpsOwner> {
        self.selected_resource
            .as_ref()
            .and_then(|resource| self.gitops_owner_for_resource(resource))
    }

    fn extension_actions(&self, cx: &mut Context<Self>) -> ExtensionViewActions {
        let weak = cx.entity().downgrade();
        let on_select_tab = {
            let weak = weak.clone();
            Rc::new(move |tab: usize, _window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| {
                    this.extension_tab = tab;
                    cx.notify();
                });
            })
        };
        let on_smoke_test = {
            let weak = weak.clone();
            Rc::new(
                move |workload: InferenceWorkload, _window: &mut Window, cx: &mut App| {
                    let _ = weak.update(cx, |this, cx| {
                        this.open_smoke_test(workload, cx);
                    });
                },
            )
        };
        let on_rank_logs = {
            let weak = weak.clone();
            Rc::new(
                move |group: TrainingJobGroup, _window: &mut Window, cx: &mut App| {
                    let _ = weak.update(cx, |this, cx| {
                        this.open_rank_logs(group, cx);
                    });
                },
            )
        };
        let on_cnpg_backup = {
            let weak = weak.clone();
            Rc::new(
                move |cluster: CnpgClusterInfo, _window: &mut Window, cx: &mut App| {
                    let _ = weak.update(cx, |this, cx| {
                        this.request_cnpg_backup(cluster, cx);
                    });
                },
            )
        };
        let on_cnpg_reload = {
            let weak = weak.clone();
            Rc::new(
                move |cluster: CnpgClusterInfo, _window: &mut Window, cx: &mut App| {
                    let _ = weak.update(cx, |this, cx| {
                        this.request_cnpg_reload(cluster, cx);
                    });
                },
            )
        };
        let on_vm_action = {
            let weak = weak.clone();
            Rc::new(
                move |vm: VirtualMachineInfo,
                      action: VmAction,
                      _window: &mut Window,
                      cx: &mut App| {
                    let _ = weak.update(cx, |this, cx| {
                        this.request_vm_action(vm, action, cx);
                    });
                },
            )
        };
        let on_vm_serial = {
            let weak = weak.clone();
            Rc::new(
                move |vm: VirtualMachineInfo, _window: &mut Window, cx: &mut App| {
                    let _ = weak.update(cx, |this, cx| {
                        this.open_serial_console(vm, cx);
                    });
                },
            )
        };
        let on_vm_vnc = {
            let weak = weak.clone();
            Rc::new(
                move |vm: VirtualMachineInfo, _window: &mut Window, cx: &mut App| {
                    let _ = weak.update(cx, |this, cx| {
                        this.open_vnc_bridge(vm, cx);
                    });
                },
            )
        };
        ExtensionViewActions {
            on_select_tab,
            on_smoke_test,
            on_rank_logs,
            on_cnpg_backup,
            on_cnpg_reload,
            on_vm_action,
            on_vm_serial,
            on_vm_vnc,
        }
    }

    fn open_smoke_test(&mut self, workload: InferenceWorkload, cx: &mut Context<Self>) {
        let id = self.next_overlay_id();
        self.overlay = Overlay::SmokeTest(SmokeTestPanel {
            id,
            workload: workload.clone(),
            status: "Connecting via ephemeral port-forward…".to_string(),
            session: None,
            models: Vec::new(),
            selected_model: 0,
            mode_chat: true,
            is_busy: false,
            result: None,
            error: None,
        });
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let weak = cx.entity().downgrade();
        cx.spawn(async move |_this, cx| {
            let result = match client.get_client().await {
                Ok(client) => {
                    open_smoke_session(
                        client,
                        &workload.namespace,
                        &workload.pod,
                        workload.api_port,
                        std::time::Duration::from_secs(5),
                    )
                    .await
                }
                Err(error) => Err(error),
            };
            let _ = weak.update(cx, |app, cx| {
                if app.context_generation != generation {
                    return;
                }
                if let Overlay::SmokeTest(panel) = &mut app.overlay {
                    if panel.id != id {
                        return;
                    }
                    match result {
                        Ok(session) => {
                            panel.models = session.models.clone();
                            panel.session = Some(session);
                            panel.selected_model = 0;
                            panel.status = "Connected".to_string();
                            panel.error = None;
                        }
                        Err(error) => {
                            panel.status = "Connection failed".to_string();
                            panel.error = Some(format!("{error:#}"));
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn cycle_smoke_model(&mut self, cx: &mut Context<Self>) {
        if let Overlay::SmokeTest(panel) = &mut self.overlay {
            if !panel.models.is_empty() {
                panel.selected_model = (panel.selected_model + 1) % panel.models.len();
            }
            cx.notify();
        }
    }

    fn toggle_smoke_mode(&mut self, cx: &mut Context<Self>) {
        if let Overlay::SmokeTest(panel) = &mut self.overlay {
            panel.mode_chat = !panel.mode_chat;
            panel.result = None;
            panel.error = None;
            cx.notify();
        }
    }

    fn run_smoke_test(&mut self, cx: &mut Context<Self>) {
        let prompt = self.smoke_prompt_input.read(cx).value().to_string();
        let generation = self.context_generation;
        let (id, base_url, model, mode_chat) = match &mut self.overlay {
            Overlay::SmokeTest(panel) => {
                if panel.is_busy {
                    return;
                }
                let Some(session) = panel.session.as_ref() else {
                    panel.error = Some("Not connected to the inference endpoint yet.".into());
                    cx.notify();
                    return;
                };
                let model = panel
                    .models
                    .get(panel.selected_model)
                    .cloned()
                    .or_else(|| panel.workload.model.clone())
                    .unwrap_or_else(|| "default".to_string());
                panel.is_busy = true;
                panel.error = None;
                panel.result = None;
                panel.status = "Running request…".to_string();
                (panel.id, session.base_url.clone(), model, panel.mode_chat)
            }
            _ => return,
        };
        let weak = cx.entity().downgrade();
        cx.spawn(async move |_this, cx| {
            let result = if mode_chat {
                run_chat_smoke_test(
                    &base_url,
                    &model,
                    &prompt,
                    Some(256),
                    std::time::Duration::from_secs(30),
                )
                .await
                .map_err(|error| format!("{error:#}"))
            } else {
                run_embeddings_smoke_test(
                    &base_url,
                    &model,
                    &prompt,
                    std::time::Duration::from_secs(30),
                )
                .await
                .map_err(|error| format!("{error:#}"))
            };
            let _ = weak.update(cx, |app, cx| {
                if app.context_generation != generation {
                    return;
                }
                if let Overlay::SmokeTest(panel) = &mut app.overlay {
                    if panel.id != id {
                        return;
                    }
                    panel.is_busy = false;
                    match result {
                        Ok(result) => {
                            panel.status = "Completed".to_string();
                            panel.result = Some(result);
                        }
                        Err(error) => {
                            panel.status = "Request failed".to_string();
                            panel.error = Some(error);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn open_rank_logs(&mut self, group: TrainingJobGroup, cx: &mut Context<Self>) {
        let id = self.next_overlay_id();
        self.overlay = Overlay::RankLogs(RankLogsPanel {
            id,
            group: group.clone(),
            status: "Loading logs…".to_string(),
            coordinator_pod: group.rank0_pod.clone(),
            coordinator_lines: Vec::new(),
            worker_lines: Vec::new(),
            errors_only: true,
            banner: None,
            is_loading: true,
            error: None,
        });
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let weak = cx.entity().downgrade();
        cx.spawn(async move |_this, cx| {
            let Ok(client) = client.get_client().await else {
                let _ = weak.update(cx, |app, cx| {
                    if let Overlay::RankLogs(panel) = &mut app.overlay {
                        if panel.id == id {
                            panel.is_loading = false;
                            panel.error = Some("Not connected to Kubernetes".into());
                        }
                    }
                    cx.notify();
                });
                return;
            };
            let pods_api: kube::Api<k8s_openapi::api::core::v1::Pod> =
                kube::Api::namespaced(client.clone(), &group.namespace);
            let pods = pods_api
                .list(&kube::api::ListParams::default())
                .await
                .map(|list| list.items)
                .unwrap_or_default();
            let status_map: std::collections::HashMap<
                String,
                (Option<String>, Option<String>, i32),
            > = pods
                .iter()
                .filter_map(|pod| {
                    let name = pod.metadata.name.clone()?;
                    let status = pod.status.as_ref();
                    let phase = status.and_then(|status| status.phase.clone());
                    let waiting = status
                        .and_then(|status| status.container_statuses.as_ref())
                        .and_then(|containers| {
                            containers.iter().find_map(|container| {
                                container.state.as_ref()?.waiting.as_ref()?.reason.clone()
                            })
                        });
                    let restarts = status
                        .and_then(|status| status.container_statuses.as_ref())
                        .map(|containers| containers.iter().map(|c| c.restart_count).sum())
                        .unwrap_or(0);
                    Some((name, (phase, waiting, restarts)))
                })
                .collect();
            let rank0 = group
                .rank0_pod
                .clone()
                .or_else(|| group.pod_names.first().cloned());
            let mut candidates = Vec::new();
            for (index, pod_name) in group.pod_names.iter().enumerate() {
                if Some(pod_name) == rank0.as_ref() {
                    continue;
                }
                let (phase, waiting_reason, restarts) =
                    status_map.get(pod_name).cloned().unwrap_or((None, None, 0));
                candidates.push(WorkerCandidate {
                    rank: index,
                    pod_name: pod_name.clone(),
                    phase,
                    waiting_reason,
                    restarts,
                });
            }
            let selection = select_worker_streams(&candidates, MAX_WORKER_STREAMS);
            let selection_banner = selection.banner.clone();
            let coordinator_pod = rank0.clone();
            let coordinator_lines = if let Some(pod) = &rank0 {
                pods_api
                    .logs(
                        pod,
                        &kube::api::LogParams {
                            tail_lines: Some(500),
                            ..Default::default()
                        },
                    )
                    .await
                    .map(|text| text.lines().map(str::to_string).collect())
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            let log_futures = selection.selected.into_iter().map(|worker| {
                let api = pods_api.clone();
                async move {
                    let lines = api
                        .logs(
                            &worker.pod_name,
                            &kube::api::LogParams {
                                tail_lines: Some(500),
                                ..Default::default()
                            },
                        )
                        .await
                        .map(|text| text.lines().map(str::to_string).collect::<Vec<_>>())
                        .unwrap_or_default();
                    (worker.rank, worker.pod_name, lines)
                }
            });
            let results = futures::future::join_all(log_futures).await;
            let mut worker_lines = Vec::new();
            for (rank, pod, lines) in results {
                for line in lines {
                    worker_lines.push((rank, pod.clone(), line));
                }
            }
            let _ = weak.update(cx, |app, cx| {
                if app.context_generation != generation {
                    return;
                }
                if let Overlay::RankLogs(panel) = &mut app.overlay {
                    if panel.id != id {
                        return;
                    }
                    panel.is_loading = false;
                    panel.coordinator_pod = coordinator_pod;
                    panel.coordinator_lines = coordinator_lines;
                    panel.worker_lines = worker_lines;
                    panel.banner = selection_banner;
                    panel.status = format!(
                        "{} coordinator lines · {} worker lines",
                        panel.coordinator_lines.len(),
                        panel.worker_lines.len()
                    );
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn request_api_mutation(
        &mut self,
        title: String,
        confirm_label: String,
        mutation: ApiMutation,
        cx: &mut Context<Self>,
    ) {
        if let Some(reason) = self.mutation_block_reason() {
            self.last_error = Some(reason);
            cx.notify();
            return;
        }
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let mut cx_async = cx.to_async();
        let summary = mutation.summary.clone();
        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                let dry_run = send_kube_request(
                    &client,
                    &mutation.method,
                    &mutation.path,
                    mutation.body.as_ref(),
                    &mutation.content_type,
                    true,
                )
                .await;
                let _ = this.update(&mut cx_async, |app, cx| {
                    if app.context_generation != generation {
                        return;
                    }
                    if let Some(reason) = app.mutation_block_reason() {
                        app.last_error = Some(reason);
                        cx.notify();
                        return;
                    }
                    match dry_run {
                        Ok(response) => {
                            let message = if response.trim().is_empty() {
                                summary.clone()
                            } else {
                                format!("{summary}\n\nDry-run response: {}", response.trim())
                            };
                            app.open_api_confirmation(title.clone(), confirm_label.clone(), message, mutation.clone(), cx);
                        }
                        Err(error) if dry_run_unsupported(&error) => {
                            let message = format!(
                                "{summary}\n\nServer-side dry-run is not supported by this endpoint; the confirmation above still applies."
                            );
                            app.open_api_confirmation(title.clone(), confirm_label.clone(), message, mutation.clone(), cx);
                        }
                        Err(error) => {
                            app.last_error = Some(format!("Dry-run failed: {error}"));
                            cx.notify();
                        }
                    }
                });
            },
        )
        .detach();
    }

    fn open_api_confirmation(
        &mut self,
        title: String,
        confirm_label: String,
        message: String,
        mutation: ApiMutation,
        cx: &mut Context<Self>,
    ) {
        let id = self.next_overlay_id();
        self.overlay = Overlay::Confirm(ConfirmDialog {
            id,
            focus: self.overlay_focus.clone(),
            title,
            message,
            confirm_label,
            command: PendingCommand::Api(mutation),
            is_busy: false,
            error: None,
        });
        cx.notify();
    }

    fn request_cnpg_backup(&mut self, cluster: CnpgClusterInfo, cx: &mut Context<Self>) {
        let manifest = cnpg_backup_manifest(&cluster.name, &cluster.namespace);
        let mutation = ApiMutation {
            summary: format!(
                "Create an on-demand CloudNativePG Backup for cluster {}/{}.",
                cluster.namespace, cluster.name
            ),
            method: "POST".to_string(),
            path: format!(
                "/apis/postgresql.cnpg.io/v1/namespaces/{}/backups",
                cluster.namespace
            ),
            body: Some(manifest),
            content_type: "application/json".to_string(),
        };
        self.request_api_mutation(
            format!("Backup {}", cluster.name),
            "Create Backup".to_string(),
            mutation,
            cx,
        );
    }

    fn request_cnpg_reload(&mut self, cluster: CnpgClusterInfo, cx: &mut Context<Self>) {
        let timestamp = chrono::Utc::now().to_rfc3339();
        let mutation = ApiMutation {
            summary: format!(
                "Annotate CloudNativePG cluster {}/{} with cnpg.io/reloadedAt={timestamp} to reload configuration.",
                cluster.namespace, cluster.name
            ),
            method: "PATCH".to_string(),
            path: format!(
                "/apis/postgresql.cnpg.io/v1/namespaces/{}/clusters/{}",
                cluster.namespace, cluster.name
            ),
            body: Some(cnpg_reload_patch(&timestamp)),
            content_type: "application/merge-patch+json".to_string(),
        };
        self.request_api_mutation(
            format!("Reload {}", cluster.name),
            "Reload Config".to_string(),
            mutation,
            cx,
        );
    }

    fn request_gitops_reconcile(&mut self, owner: GitOpsOwner, cx: &mut Context<Self>) {
        let Some(namespace) = owner.namespace.clone() else {
            self.last_error = Some("GitOps owner has no namespace.".into());
            cx.notify();
            return;
        };
        let timestamp = chrono::Utc::now().to_rfc3339();
        let (title, path, body) = match owner.tool {
            GitOpsTool::ArgoCD => (
                format!("Hard Refresh {}", owner.name),
                format!(
                    "/apis/argoproj.io/v1alpha1/namespaces/{namespace}/applications/{}",
                    owner.name
                ),
                argocd_hard_refresh_patch(),
            ),
            GitOpsTool::Flux => {
                let kind = owner.resource_kind.unwrap_or(FluxKind::Kustomization);
                let (group, version, plural) = match kind {
                    FluxKind::Kustomization => {
                        ("kustomize.toolkit.fluxcd.io", "v1", "kustomizations")
                    }
                    FluxKind::HelmRelease => ("helm.toolkit.fluxcd.io", "v2", "helmreleases"),
                };
                (
                    format!("Reconcile {} {}", kind.label(), owner.name),
                    format!(
                        "/apis/{group}/{version}/namespaces/{namespace}/{plural}/{}",
                        owner.name
                    ),
                    flux_reconcile_patch(&timestamp),
                )
            }
        };
        let mutation = ApiMutation {
            summary: format!(
                "Request {} for {} '{}' in namespace {}. This only asks the GitOps controller to reconcile sooner; it does not modify the application spec.",
                if owner.tool == GitOpsTool::ArgoCD { "a hard refresh" } else { "reconciliation" },
                owner.tool.label(),
                owner.name,
                namespace
            ),
            method: "PATCH".into(),
            path,
            body: Some(body),
            content_type: "application/merge-patch+json".into(),
        };
        self.request_api_mutation(title, "Confirm".into(), mutation, cx);
    }

    fn request_vm_action(
        &mut self,
        vm: VirtualMachineInfo,
        action: VmAction,
        cx: &mut Context<Self>,
    ) {
        if let Some(reason) = self.mutation_block_reason() {
            self.last_error = Some(reason);
            cx.notify();
            return;
        }
        let request = vm_action_request(action, &vm.namespace, &vm.name, vm.vmi_name.as_deref());
        let summary = format!(
            "KubeVirt {} action on {}/{} ({}).",
            action.label(),
            vm.namespace,
            vm.name,
            vm.printable_status
        );
        let mutation = ApiMutation {
            summary,
            method: request.method,
            path: request.path,
            body: request.body,
            content_type: "application/json".into(),
        };
        self.request_api_mutation(
            format!("{} {}", action.label(), vm.name),
            format!("Confirm {}", action.label()),
            mutation,
            cx,
        );
    }

    fn open_serial_console(&mut self, vm: VirtualMachineInfo, cx: &mut Context<Self>) {
        let id = self.next_overlay_id();
        let namespace = vm.namespace.clone();
        let vmi_name = vm.vmi_name.clone().unwrap_or_else(|| vm.name.clone());
        self.overlay = Overlay::SerialConsole(SerialConsolePanel {
            id,
            vm_name: vm.name.clone(),
            namespace: namespace.clone(),
            lines: Vec::new(),
            status: "Opening serial console…".to_string(),
            error: None,
            task: None,
        });
        let client = self.kube_client.clone();
        let weak = cx.entity().downgrade();
        let task = cx.spawn(async move |_this, cx| {
            let client = match client.get_client().await {
                Ok(client) => client,
                Err(error) => {
                    let _ = weak.update(cx, |app, cx| {
                        if let Overlay::SerialConsole(panel) = &mut app.overlay {
                            if panel.id == id {
                                panel.status = "Failed".into();
                                panel.error = Some(format!("{error:#}"));
                            }
                        }
                        cx.notify();
                    });
                    return;
                }
            };
            let mut stream = match connect_serial_console(&client, &namespace, &vmi_name).await {
                Ok(stream) => stream,
                Err(error) => {
                    let _ = weak.update(cx, |app, cx| {
                        if let Overlay::SerialConsole(panel) = &mut app.overlay {
                            if panel.id == id {
                                panel.status = "Failed".into();
                                panel.error = Some(format!("{error:#}"));
                            }
                        }
                        cx.notify();
                    });
                    return;
                }
            };
            let _ = weak.update(cx, |app, cx| {
                if let Overlay::SerialConsole(panel) = &mut app.overlay {
                    if panel.id == id {
                        panel.status = "Connected".into();
                    }
                }
                cx.notify();
            });
            use futures::StreamExt;
            while let Some(frame) = stream.next().await {
                let bytes = match frame {
                    Ok(bytes) => bytes,
                    Err(error) => {
                        let _ = weak.update(cx, |app, cx| {
                            if let Overlay::SerialConsole(panel) = &mut app.overlay {
                                if panel.id == id {
                                    panel.error = Some(error);
                                    panel.status = "Disconnected".into();
                                }
                            }
                            cx.notify();
                        });
                        break;
                    }
                };
                let text = String::from_utf8_lossy(&bytes);
                let _ = weak.update(cx, |app, cx| {
                    if let Overlay::SerialConsole(panel) = &mut app.overlay {
                        if panel.id == id {
                            push_console_chunk(&mut panel.lines, &text, 10_000);
                        }
                    }
                    cx.notify();
                });
            }
        });
        if let Overlay::SerialConsole(panel) = &mut self.overlay {
            panel.task = Some(task);
        }
        cx.notify();
    }

    fn open_vnc_bridge(&mut self, vm: VirtualMachineInfo, cx: &mut Context<Self>) {
        let id = self.next_overlay_id();
        let namespace = vm.namespace.clone();
        let vmi_name = vm.vmi_name.clone().unwrap_or_else(|| vm.name.clone());
        self.overlay = Overlay::VncBridge(VncBridgePanel {
            id,
            vm_name: vm.name.clone(),
            namespace: namespace.clone(),
            url: None,
            error: None,
            guard: None,
            task: None,
        });
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let weak = cx.entity().downgrade();
        let task = cx.spawn(async move |_this, cx| {
            let result = match client.get_client().await {
                Ok(client) => start_vnc_bridge(client, &namespace, &vmi_name).await,
                Err(error) => Err(error),
            };
            let _ = weak.update(cx, |app, cx| {
                if app.context_generation != generation {
                    return;
                }
                if let Overlay::VncBridge(panel) = &mut app.overlay {
                    if panel.id != id {
                        return;
                    }
                    match result {
                        Ok(guard) => {
                            panel.url =
                                Some(format!("vnc://127.0.0.1:{}", guard.local_addr.port()));
                            panel.guard = Some(guard);
                            panel.error = None;
                        }
                        Err(error) => panel.error = Some(format!("{error:#}")),
                    }
                }
                cx.notify();
            });
        });
        if let Overlay::VncBridge(panel) = &mut self.overlay {
            panel.task = Some(task);
        }
        cx.notify();
    }

    fn start_hubble_flows(&mut self, resource: &ResourceItem, cx: &mut Context<Self>) {
        if !self
            .capability_registry
            .has(ClusterCapabilities::CILIUM_HUBBLE)
            || resource.kind != ResourceKind::Pod
        {
            self.hubble_error = Some("Hubble/Cilium is not available for this pod.".into());
            return;
        }
        self.hubble_flow_task = None;
        self.hubble_flows.clear();
        self.hubble_status = Some("Connecting to hubble-relay over port-forward…".into());
        self.hubble_error = None;
        let generation = self.context_generation;
        let namespace = resource.namespace.clone().unwrap_or_default();
        let pod = resource.name.clone();
        let client = self.kube_client.clone();
        let weak = cx.entity().downgrade();
        let task = cx.spawn(async move |_this, cx| {
            let client = match client.get_client().await {
                Ok(client) => client,
                Err(error) => {
                    let _ = weak.update(cx, |app, cx| {
                        app.hubble_error = Some(format!("{error:#}"));
                        app.hubble_status = Some("Unavailable".into());
                        cx.notify();
                    });
                    return;
                }
            };
            let mut session = match HubbleFlowSession::open(client, Some(&namespace)).await {
                Ok(session) => session,
                Err(error) => {
                    let _ = weak.update(cx, |app, cx| {
                        app.hubble_error = Some(format!("{error:#}"));
                        app.hubble_status = Some("Unavailable".into());
                        cx.notify();
                    });
                    return;
                }
            };
            let mut stream = match session.stream_pod_flows(&namespace, &pod).await {
                Ok(stream) => stream,
                Err(error) => {
                    let _ = weak.update(cx, |app, cx| {
                        app.hubble_error = Some(format!("{error:#}"));
                        app.hubble_status = Some("Unavailable".into());
                        cx.notify();
                    });
                    return;
                }
            };
            let _ = weak.update(cx, |app, cx| {
                app.hubble_status = Some("Streaming flows".into());
                cx.notify();
            });
            loop {
                match stream.message().await {
                    Ok(Some(response)) => {
                        if let Some(
                            crate::modules::extensions::hubble::observer_proto::ResponseTypes::Flow(
                                flow,
                            ),
                        ) = response.response_types
                        {
                            let row = flow_to_row(&flow);
                            let _ = weak.update(cx, |app, cx| {
                                if app.context_generation != generation {
                                    return;
                                }
                                app.hubble_flows.push(row);
                                cx.notify();
                            });
                        }
                    }
                    Ok(None) => break,
                    Err(error) => {
                        let _ = weak.update(cx, |app, cx| {
                            app.hubble_error = Some(format!("Flow stream ended: {error}"));
                            cx.notify();
                        });
                        break;
                    }
                }
            }
        });
        self.hubble_flow_task = Some(task);
    }

    fn stop_hubble_flows(&mut self) {
        self.hubble_flow_task = None;
        self.hubble_status = None;
        self.hubble_error = None;
    }

    fn toggle_hubble_dropped(&mut self, cx: &mut Context<Self>) {
        self.hubble_dropped_only = !self.hubble_dropped_only;
        cx.notify();
    }

    pub fn refresh_dashboard(&mut self, cx: &mut Context<Self>) {
        self.dashboard_request_id = self.dashboard_request_id.wrapping_add(1);
        let request_id = self.dashboard_request_id;
        let generation = self.context_generation;
        self.is_dashboard_loading = true;
        let client = self.kube_client.clone();
        let mut cx_async = cx.to_async();
        cx.notify();

        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                match client.get_cluster_overview().await {
                    Ok(overview) => {
                        let pod_metrics = client.top_pods(None).await.unwrap_or_default();
                        let node_metrics = client.top_nodes().await.unwrap_or_default();
                        this.update(&mut cx_async, |app, cx| {
                            if app.dashboard_request_id != request_id
                                || app.context_generation != generation
                            {
                                return;
                            }
                            app.overview = Some(overview);
                            app.record_row_samples(&pod_metrics, &node_metrics);
                            app.pod_metrics = pod_metrics;
                            app.node_metrics = node_metrics;
                            app.record_usage_sample();
                            app.sync_resource_table(cx);
                            app.is_dashboard_loading = false;
                            app.last_error = None;
                            app.connection_status = ConnectionStatus::Connected;
                            cx.notify();
                        })
                        .ok();
                    }
                    Err(error) => {
                        let msg = format!("Failed to load cluster overview: {error}");
                        error!("{}", msg);
                        this.update(&mut cx_async, |app, cx| {
                            if app.dashboard_request_id != request_id
                                || app.context_generation != generation
                            {
                                return;
                            }
                            app.is_dashboard_loading = false;
                            app.last_error = Some(msg.clone());
                            app.connection_status = ConnectionStatus::Error(msg);
                            cx.notify();
                        })
                        .ok();
                    }
                }
            },
        )
        .detach();
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let kind = match &self.active_view {
            ActiveView::Dashboard => {
                self.refresh_dashboard(cx);
                return;
            }
            ActiveView::Resources(kind) => kind.clone(),
            ActiveView::Logs(_)
            | ActiveView::CiCd
            | ActiveView::ObservabilityHub
            | ActiveView::AgentOps
            | ActiveView::DataPipelines
            | ActiveView::LlmOps
            | ActiveView::Plugins => return,
            ActiveView::Accelerators
            | ActiveView::Inference
            | ActiveView::Training
            | ActiveView::Data
            | ActiveView::VirtualMachines => {
                if let Some(kind) = self.active_view.extension_kind() {
                    self.start_extension_watcher(kind, cx);
                }
                return;
            }
        };

        info!("Refreshing resources: {:?}", kind);
        if matches!(kind, ResourceKind::Node | ResourceKind::Pod) {
            self.refresh_gpu_table_snapshot(cx);
        }
        self.request_id = self.request_id.wrapping_add(1);
        let request_id = self.request_id;
        let generation = self.context_generation;
        self.is_loading = true;
        self.resources.clear();
        self.close_detail(cx);
        self.sync_resource_table(cx);
        let namespace = self.selected_namespace.clone();
        let client = self.kube_client.clone();
        let mut cx_async = cx.to_async();
        cx.notify();

        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                match client.list_resources(kind, namespace.as_deref()).await {
                    Ok(items) => {
                        this.update(&mut cx_async, |app, cx| {
                            if app.request_id != request_id || app.context_generation != generation
                            {
                                return;
                            }
                            app.remember_resources(items.clone());
                            app.resources = items;
                            app.is_loading = false;
                            app.sync_resource_table(cx);
                            if let Some(target) = app.pending_focus.take() {
                                let found = app
                                    .resources
                                    .iter()
                                    .find(|resource| {
                                        resource.kind == target.kind
                                            && resource.name == target.name
                                            && resource.namespace == target.namespace
                                    })
                                    .cloned();
                                if let Some(found) = found {
                                    app.inspect_resource(found, cx);
                                }
                            }
                            app.last_error = None;
                            app.connection_status = ConnectionStatus::Connected;
                            cx.notify();
                        })
                        .ok();
                    }
                    Err(error) => {
                        let msg = format!("Failed to list resources: {error}");
                        error!("{}", msg);
                        this.update(&mut cx_async, |app, cx| {
                            if app.request_id != request_id || app.context_generation != generation
                            {
                                return;
                            }
                            app.is_loading = false;
                            app.resources.clear();
                            app.sync_resource_table(cx);
                            app.connection_status = ConnectionStatus::Error(msg.clone());
                            if auth::is_auth_error(&msg) {
                                app.spawn_auth_refresh(cx);
                            }
                            app.last_error = Some(msg);
                            cx.notify();
                        })
                        .ok();
                    }
                }
            },
        )
        .detach();
    }

    pub fn restart_resource(&mut self, resource: ResourceItem, cx: &mut Context<Self>) {
        if self.read_only_guard(cx) {
            return;
        }
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let mut cx_async = cx.to_async();
        let target = resource.clone();
        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                let dry_run = client
                    .restart_workload_with_options(
                        target.kind.clone(),
                        &target.name,
                        target.namespace.as_deref(),
                        true,
                    )
                    .await;
                let _ = this.update(&mut cx_async, |app, cx| {
                    if app.context_generation != generation {
                        return;
                    }
                    if let Some(reason) = app.mutation_block_reason() {
                        app.last_error = Some(reason);
                        cx.notify();
                        return;
                    }
                    match dry_run {
                        Ok(()) => {
                            let message = format!(
                                "Restart the rollout for {} '{}'? The server-side dry run succeeded; confirming updates the pod template annotation and triggers a rolling restart.",
                                target.kind.display_name(),
                                target.name
                            );
                            app.open_command_confirm(
                                format!("Restart {}", target.name),
                                message,
                                "Restart Rollout".to_string(),
                                PendingCommand::Restart(target.clone()),
                                cx,
                            );
                        }
                        Err(error) if dry_run_unsupported(&format!("{error:#}")) => {
                            let message = format!(
                                "Restart the rollout for {} '{}'? Server-side dry-run is not supported for this endpoint; confirming updates the pod template annotation and triggers a rolling restart.",
                                target.kind.display_name(),
                                target.name
                            );
                            app.open_command_confirm(
                                format!("Restart {}", target.name),
                                message,
                                "Restart Rollout".to_string(),
                                PendingCommand::Restart(target.clone()),
                                cx,
                            );
                        }
                        Err(error) => {
                            app.last_error = Some(format!("Dry-run failed: {error:#}"));
                            cx.notify();
                        }
                    }
                });
            },
        )
        .detach();
    }

    pub fn request_delete(&mut self, resource: ResourceItem) {
        self.pending_delete = Some(resource);
        self.pending_force_delete = false;
        self.is_deleting = false;
    }

    pub fn cancel_delete(&mut self) {
        self.pending_delete = None;
        self.pending_force_delete = false;
        self.is_deleting = false;
    }

    pub fn confirm_delete(&mut self, cx: &mut Context<Self>) {
        if self.read_only_guard(cx) {
            return;
        }
        if self.is_deleting {
            return;
        }
        let Some(resource) = self.pending_delete.clone() else {
            return;
        };
        self.is_deleting = true;
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let force = self.pending_force_delete;
        let delete_key = [ResourceKey::from_resource(&resource)];
        let next_focus = self.next_resource_after_keys(&delete_key, cx);
        let mut cx_async = cx.to_async();
        cx.notify();

        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                match client
                    .delete_resource_with_force(
                        resource.kind.clone(),
                        &resource.name,
                        resource.namespace.as_deref(),
                        force,
                    )
                    .await
                {
                    Ok(_) => {
                        let _ = this.update(&mut cx_async, |app, cx| {
                            if app.context_generation != generation {
                                return;
                            }
                            app.last_error = None;
                            app.is_deleting = false;
                            app.pending_force_delete = false;
                            app.forget_resource(&resource);
                            app.notice = Some(format!(
                                "Deleted {} '{}'",
                                resource.kind.display_name(),
                                resource.name
                            ));
                            app.pending_focus = next_focus;
                            app.close_detail(cx);
                            app.refresh(cx);
                        });
                    }
                    Err(error) => {
                        let msg = format!(
                            "Failed to {}delete {}: {}",
                            if force { "force " } else { "" },
                            resource.name,
                            error
                        );
                        let _ = this.update(&mut cx_async, |app, cx| {
                            if app.context_generation != generation {
                                return;
                            }
                            app.is_deleting = false;
                            app.last_error = Some(msg);
                            cx.notify();
                        });
                    }
                }
            },
        )
        .detach();
    }

    fn open_command_confirm(
        &mut self,
        title: String,
        message: String,
        confirm_label: String,
        command: PendingCommand,
        cx: &mut Context<Self>,
    ) {
        let id = self.next_overlay_id();
        self.overlay = Overlay::Confirm(ConfirmDialog {
            id,
            focus: self.overlay_focus.clone(),
            title,
            message,
            confirm_label,
            command,
            is_busy: false,
            error: None,
        });
        cx.notify();
    }

    fn cycle_theme(&mut self, cx: &mut Context<Self>) {
        let themes = Theme::all();
        let current = self.settings_manager.get_settings().appearance.theme;
        let idx = themes.iter().position(|t| *t == current).unwrap_or(0);
        let next = themes[(idx + 1) % themes.len()];
        let _ = self.settings_manager.update_settings(|s| {
            s.appearance.theme = next;
        });
        self.apply_theme(next, cx);
        cx.notify();
    }

    // ------------------------------------------------------------------
    // Administrative actions and modal surfaces
    // ------------------------------------------------------------------

    fn next_overlay_id(&mut self) -> u64 {
        self.overlay_seq = self.overlay_seq.wrapping_add(1);
        self.overlay_seq
    }

    fn close_overlay(&mut self) {
        self.initialized_overlay_id = None;
        self.overlay = Overlay::None;
    }

    fn stop_port_forward(&mut self, index: usize) {
        if index < self.port_forwards.len() {
            let session = self.port_forwards.remove(index);
            session.stop();
        }
    }

    fn open_manifest_editor(
        &mut self,
        title: String,
        subtitle: String,
        yaml: String,
        can_delete: bool,
        cx: &mut Context<Self>,
    ) {
        if self.read_only_guard(cx) {
            return;
        }
        let id = self.next_overlay_id();
        self.overlay = Overlay::Manifest(ManifestEditor {
            id,
            title,
            subtitle,
            initial_yaml: yaml,
            is_busy: false,
            can_delete,
            delete_armed: false,
            message: None,
            error: None,
            gitops_owner: None,
        });
        cx.notify();
    }

    fn open_create_manifest(&mut self, cx: &mut Context<Self>) {
        if self.read_only_guard(cx) {
            return;
        }
        let namespace = self
            .selected_namespace
            .clone()
            .unwrap_or_else(|| "default".to_string());
        let template = format!(
            "apiVersion: apps/v1\nkind: Deployment\nmetadata:\n  name: example\n  namespace: {namespace}\nspec:\n  replicas: 1\n  selector:\n    matchLabels:\n      app: example\n  template:\n    metadata:\n      labels:\n        app: example\n    spec:\n      containers:\n        - name: app\n          image: nginx:alpine\n          ports:\n            - containerPort: 80\n"
        );
        self.open_manifest_editor(
            "Create Resources".to_string(),
            "Apply any manifest the API server understands, including custom resources."
                .to_string(),
            template,
            false,
            cx,
        );
    }

    fn open_scale_editor(&mut self, resource: ResourceItem, cx: &mut Context<Self>) {
        if self.read_only_guard(cx) {
            return;
        }
        let replicas = resource
            .metadata
            .get("spec")
            .and_then(|spec| spec.get("replicas"))
            .and_then(|value| value.as_i64())
            .or_else(|| {
                resource
                    .metadata
                    .get("status")
                    .and_then(|status| status.get("replicas"))
                    .and_then(|value| value.as_i64())
            })
            .unwrap_or(1);
        let id = self.next_overlay_id();
        self.overlay = Overlay::Scale(ScaleEditor {
            id,
            resource,
            initial_value: replicas.to_string(),
            is_busy: false,
            message: None,
            error: None,
        });
        cx.notify();
    }

    fn open_exec_panel(&mut self, resource: ResourceItem, cx: &mut Context<Self>) {
        if let Some(reason) = self.mutation_block_reason() {
            self.last_error = Some(reason);
            cx.notify();
            return;
        }
        let containers: Vec<String> = resource
            .metadata
            .get("spec")
            .and_then(|spec| spec.get("containers"))
            .and_then(|containers| containers.as_array())
            .map(|containers| {
                containers
                    .iter()
                    .filter_map(|container| container.get("name")?.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let container = containers.first().cloned();
        let id = self.next_overlay_id();
        self.overlay = Overlay::Exec(ExecPanel {
            id,
            resource,
            containers,
            container,
            initial_command: String::new(),
            is_busy: false,
            output: None,
            error: None,
        });
        cx.notify();
    }

    fn open_port_forward_panel(&mut self, resource: ResourceItem, cx: &mut Context<Self>) {
        if let Some(reason) = self.mutation_block_reason() {
            self.last_error = Some(reason);
            cx.notify();
            return;
        }
        let port = match resource.kind {
            ResourceKind::Service => resource
                .metadata
                .get("spec")
                .and_then(|spec| spec.get("ports"))
                .and_then(|ports| ports.as_array())
                .and_then(|ports| ports.first())
                .and_then(|port| port.get("port").and_then(|value| value.as_u64()))
                .map(|port| port.to_string())
                .unwrap_or_else(|| "80".to_string()),
            _ => resource
                .metadata
                .get("spec")
                .and_then(|spec| spec.get("containers"))
                .and_then(|containers| containers.as_array())
                .and_then(|containers| containers.first())
                .and_then(|container| container.get("ports"))
                .and_then(|ports| ports.as_array())
                .and_then(|ports| ports.first())
                .and_then(|port| port.get("containerPort"))
                .and_then(|port| port.as_u64())
                .map(|port| port.to_string())
                .unwrap_or_else(|| "8080".to_string()),
        };
        let id = self.next_overlay_id();
        self.overlay = Overlay::PortForward(PortForwardPanel {
            id,
            resource,
            initial_port: port,
            is_busy: false,
            message: None,
            error: None,
        });
        cx.notify();
    }

    fn open_namespace_picker(&mut self, cx: &mut Context<Self>) {
        let show_system = self
            .settings_manager
            .get_settings()
            .kubernetes
            .show_system_namespaces;
        let namespaces = visible_namespaces(
            self.available_namespaces.clone(),
            show_system,
            self.selected_namespace.as_deref(),
        );
        let id = self.next_overlay_id();
        self.overlay = Overlay::Namespace(NamespacePicker {
            id,
            focus: self.overlay_focus.clone(),
            current: self.selected_namespace.clone(),
            namespaces,
        });
        cx.notify();
    }

    fn open_cloud_connect(&mut self, cx: &mut Context<Self>) {
        let id = self.next_overlay_id();
        self.show_context_menu = false;
        self.overlay = Overlay::CloudConnect(CloudConnect {
            id,
            provider: CloudProvider::AwsEks,
            clusters: Vec::new(),
            is_loading: false,
            is_busy: false,
            error: None,
            message: None,
            selected_cluster: None,
        });
        cx.notify();
    }

    fn connect_from_kubeconfig(&mut self, cx: &mut Context<Self>) {
        let path = self
            .settings_kubeconfig_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if path.is_empty() {
            if let Overlay::CloudConnect(dialog) = &mut self.overlay {
                dialog.error = Some("Enter a kubeconfig file path first".to_string());
            }
            cx.notify();
            return;
        }
        if let Overlay::CloudConnect(dialog) = &mut self.overlay {
            dialog.is_busy = true;
            dialog.error = None;
            dialog.message = None;
        }
        let settings_manager = self.settings_manager.clone();
        let client = self.kube_client.clone();
        let path_for_task = path.clone();
        let mut cx_async = cx.to_async();
        cx.notify();
        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                let path_option = Some(path_for_task.as_str());
                let result = async {
                    let context = KubeClient::get_current_context_with_path(path_option).await?;
                    client
                        .connect_with_context_and_path(&context, path_option)
                        .await?;
                    let contexts = KubeClient::list_context_infos(path_option).await?;
                    let namespaces = client.list_namespaces().await.unwrap_or_default();
                    Ok::<_, anyhow::Error>((context, contexts, namespaces))
                }
                .await;
                let _ = this.update(&mut cx_async, |app, cx| match result {
                    Ok((context, contexts, namespaces)) => {
                        settings_manager
                            .update_settings(move |settings| {
                                settings.kubernetes.kubeconfig_path = path;
                            })
                            .ok();
                        app.available_contexts = contexts;
                        app.available_namespaces = namespaces;
                        app.selected_namespace = None;
                        app.close_overlay();
                        app.switch_context(context, cx);
                    }
                    Err(error) => {
                        if let Overlay::CloudConnect(dialog) = &mut app.overlay {
                            dialog.is_busy = false;
                            dialog.error = Some(format!("Failed to load kubeconfig: {error:#}"));
                        }
                        cx.notify();
                    }
                });
            },
        )
        .detach();
    }

    fn load_cloud_clusters(&mut self, cx: &mut Context<Self>) {
        let (provider, options) = {
            let Overlay::CloudConnect(dialog) = &mut self.overlay else {
                return;
            };
            dialog.is_loading = true;
            dialog.error = None;
            dialog.message = None;
            (
                dialog.provider,
                CloudListOptions {
                    region: self.cloud_region_input.read(cx).value().to_string(),
                    profile: self.cloud_profile_input.read(cx).value().to_string(),
                    project: self.cloud_project_input.read(cx).value().to_string(),
                },
            )
        };
        let mut cx_async = cx.to_async();
        cx.notify();
        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                let result = cloud::list_clusters(provider, &options).await;
                let _ = this.update(&mut cx_async, |app, cx| {
                    if let Overlay::CloudConnect(dialog) = &mut app.overlay {
                        dialog.is_loading = false;
                        match result {
                            Ok(clusters) => {
                                dialog.error = None;
                                dialog.message =
                                    Some(format!("{} clusters available", clusters.len()));
                                dialog.clusters = clusters;
                                if dialog.selected_cluster.as_ref().is_some_and(|selected| {
                                    !dialog
                                        .clusters
                                        .iter()
                                        .any(|cluster| &cluster.name == selected)
                                }) {
                                    dialog.selected_cluster = None;
                                }
                            }
                            Err(error) => {
                                dialog.error = Some(format!("{error:#}"));
                                dialog.clusters.clear();
                            }
                        }
                    }
                    cx.notify();
                });
            },
        )
        .detach();
    }

    fn import_cloud_cluster(&mut self, cx: &mut Context<Self>) {
        let (provider, selected_cluster) = match &mut self.overlay {
            Overlay::CloudConnect(dialog) if !dialog.is_busy => {
                let selected = dialog.selected_cluster.clone();
                if selected.is_none() {
                    dialog.error = Some("Select a cluster to connect".to_string());
                    cx.notify();
                    return;
                }
                dialog.is_busy = true;
                dialog.error = None;
                (dialog.provider, selected.unwrap())
            }
            _ => return,
        };
        let settings = self.settings_manager.get_settings().kubernetes;
        let kubeconfig_path =
            (!settings.kubeconfig_path.trim().is_empty()).then_some(settings.kubeconfig_path);
        let request = CloudImportRequest {
            provider,
            cluster: selected_cluster,
            region: self.cloud_region_input.read(cx).value().to_string(),
            profile: self.cloud_profile_input.read(cx).value().to_string(),
            project: self.cloud_project_input.read(cx).value().to_string(),
            resource_group: self.cloud_resource_group_input.read(cx).value().to_string(),
        };
        let client = self.kube_client.clone();
        let mut cx_async = cx.to_async();
        cx.notify();
        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                let result = cloud::import_cluster(&request, kubeconfig_path.as_deref()).await;
                match result {
                    Ok(outcome) => {
                        let context_name = outcome.context_name;
                        match client
                            .connect_with_context_and_path(
                                &context_name,
                                kubeconfig_path.as_deref(),
                            )
                            .await
                        {
                            Ok(()) => {
                                let contexts =
                                    KubeClient::list_context_infos(kubeconfig_path.as_deref())
                                        .await
                                        .ok();
                                let namespaces = client.list_namespaces().await.unwrap_or_default();
                                let _ = this.update(&mut cx_async, |app, cx| {
                                    if let Some(contexts) = contexts {
                                        app.available_contexts = contexts;
                                    }
                                    app.current_context = context_name.clone();
                                    app.available_namespaces = namespaces;
                                    app.selected_namespace = None;
                                    let saved_context = context_name.clone();
                                    app.settings_manager
                                        .update_settings(move |settings| {
                                            settings.kubernetes.context = saved_context;
                                        })
                                        .ok();
                                    app.close_overlay();
                                    app.switch_context(context_name, cx);
                                    cx.notify();
                                });
                            }
                            Err(error) => {
                                let _ = this.update(&mut cx_async, |app, cx| {
                                    if let Overlay::CloudConnect(dialog) = &mut app.overlay {
                                        dialog.is_busy = false;
                                        dialog.error = Some(format!(
                                            "Imported kubeconfig, but connection failed: {error:#}"
                                        ));
                                    }
                                    cx.notify();
                                });
                            }
                        }
                    }
                    Err(error) => {
                        let _ = this.update(&mut cx_async, |app, cx| {
                            if let Overlay::CloudConnect(dialog) = &mut app.overlay {
                                dialog.is_busy = false;
                                dialog.error = Some(format!("{error:#}"));
                            }
                            cx.notify();
                        });
                    }
                }
            },
        )
        .detach();
    }

    fn select_namespace(&mut self, namespace: Option<String>, cx: &mut Context<Self>) {
        self.selected_namespace = namespace;
        self.pod_metrics.clear();
        self.node_metrics.clear();
        self.pod_metric_history.clear();
        self.node_metric_history.clear();
        self.close_overlay();
        self.stop_watchers();
        self.refresh(cx);
        match &self.active_view {
            ActiveView::Resources(kind) => {
                let kind = kind.clone();
                self.start_resource_watcher(kind, cx);
            }
            ActiveView::Dashboard => {
                self.start_overview_watcher(cx);
                self.start_cluster_events_watcher(cx);
                self.start_ebpf_metrics_watcher(cx);
            }
            ActiveView::Logs(_)
            | ActiveView::CiCd
            | ActiveView::ObservabilityHub
            | ActiveView::AgentOps
            | ActiveView::DataPipelines
            | ActiveView::LlmOps
            | ActiveView::Plugins => {}
            ActiveView::Accelerators
            | ActiveView::Inference
            | ActiveView::Training
            | ActiveView::Data
            | ActiveView::VirtualMachines => {
                if let Some(kind) = self.active_view.extension_kind() {
                    self.start_extension_watcher(kind, cx);
                }
            }
        }
        self.start_observability_watcher(cx);
        cx.notify();
    }

    fn open_drain_confirmation(&mut self, resource: ResourceItem, cx: &mut Context<Self>) {
        if self.read_only_guard(cx) {
            return;
        }
        let id = self.next_overlay_id();
        self.overlay = Overlay::Confirm(ConfirmDialog {
            id,
            focus: self.overlay_focus.clone(),
            title: format!("Drain {}", resource.name),
            message: "The node will be cordoned and every workload pod on it will be evicted. DaemonSet and mirror pods are left running.".to_string(),
            confirm_label: "Cordon & Drain".to_string(),
            command: PendingCommand::Drain(resource),
            is_busy: false,
            error: None,
        });
        cx.notify();
    }

    fn handle_admin_action(
        &mut self,
        action: AdminAction,
        resource: ResourceItem,
        cx: &mut Context<Self>,
    ) {
        if self.read_only_guard(cx) {
            return;
        }
        match action {
            AdminAction::EditYaml => {
                let yaml = KubeClient::editable_yaml(&resource).unwrap_or_else(|_| {
                    serde_yaml::to_string(&resource.metadata).unwrap_or_default()
                });
                let title = format!("Edit {}", resource.kind.display_name());
                let subtitle = match &resource.namespace {
                    Some(namespace) => format!(
                        "{namespace}/{} · applied with server-side apply",
                        resource.name
                    ),
                    None => format!("{} · applied with server-side apply", resource.name),
                };
                let owner = self.gitops_owner_for_resource(&resource);
                self.open_manifest_editor(title, subtitle, yaml, true, cx);
                if let Overlay::Manifest(editor) = &mut self.overlay {
                    editor.gitops_owner = owner;
                }
            }
            AdminAction::Scale => self.open_scale_editor(resource, cx),
            AdminAction::Exec => self.open_exec_panel(resource, cx),
            AdminAction::PortForward => self.open_port_forward_panel(resource, cx),
            AdminAction::Cordon => self.toggle_cordon(resource, cx),
            AdminAction::Drain => self.open_drain_confirmation(resource, cx),
            AdminAction::RolloutUndo => self.rollout_undo(resource, cx),
            AdminAction::EditKeys => self.open_kv_editor(resource, cx),
            AdminAction::UpdateImage => self.open_image_editor(resource, cx),
        }
    }

    fn toggle_cordon(&mut self, resource: ResourceItem, cx: &mut Context<Self>) {
        if self.read_only_guard(cx) {
            return;
        }
        let unschedulable = resource
            .metadata
            .get("spec")
            .and_then(|spec| spec.get("unschedulable"))
            .and_then(|value| value.as_bool())
            .unwrap_or(false);
        let schedulable = unschedulable;
        let name = resource.name.clone();
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let mut cx_async = cx.to_async();
        cx.notify();

        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                let result = client.set_node_schedulable(&name, schedulable).await;
                let _ = this.update(&mut cx_async, |app, cx| {
                    if app.context_generation != generation {
                        return;
                    }
                    match result {
                        Ok(()) => {
                            app.last_error = None;
                            app.refresh(cx);
                        }
                        Err(error) => {
                            app.last_error = Some(format!("Failed to update node: {error:#}"));
                            cx.notify();
                        }
                    }
                });
            },
        )
        .detach();
    }

    fn rollout_undo(&mut self, resource: ResourceItem, cx: &mut Context<Self>) {
        if self.read_only_guard(cx) {
            return;
        }
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let mut cx_async = cx.to_async();
        cx.notify();

        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                let result = client
                    .rollout_undo(resource.kind, &resource.name, resource.namespace.as_deref())
                    .await;
                let _ = this.update(&mut cx_async, |app, cx| {
                    if app.context_generation != generation {
                        return;
                    }
                    match result {
                        Ok(()) => {
                            app.last_error = None;
                            app.refresh(cx);
                        }
                        Err(error) => {
                            app.last_error = Some(format!("Rollback failed: {error:#}"));
                            cx.notify();
                        }
                    }
                });
            },
        )
        .detach();
    }

    fn submit_overlay(&mut self, cx: &mut Context<Self>) {
        match &self.overlay {
            Overlay::Manifest(_) => self.submit_manifest(cx),
            Overlay::Scale(_) => self.submit_scale(cx),
            Overlay::Exec(_) => self.submit_exec(cx),
            Overlay::PortForward(_) => self.submit_port_forward(cx),
            Overlay::Confirm(_) => self.submit_confirm(cx),
            Overlay::Namespace(_)
            | Overlay::Catalog(_)
            | Overlay::Palette(_)
            | Overlay::CloudConnect(_)
            | Overlay::SmokeTest(_)
            | Overlay::RankLogs(_)
            | Overlay::SerialConsole(_)
            | Overlay::VncBridge(_)
            | Overlay::ImageUpdate(_)
            | Overlay::About
            | Overlay::None => {}
            Overlay::KeyValues(_) => self.submit_kv_editor(cx),
        }
    }

    fn submit_manifest(&mut self, cx: &mut Context<Self>) {
        if self.read_only_guard(cx) {
            return;
        }
        let yaml = self.manifest_input.read(cx).value().to_string();
        let Overlay::Manifest(editor) = &mut self.overlay else {
            return;
        };
        if editor.is_busy {
            return;
        }
        if yaml.trim().is_empty() {
            editor.error = Some("Paste a manifest before applying.".to_string());
            cx.notify();
            return;
        }
        editor.is_busy = true;
        editor.delete_armed = false;
        editor.error = None;
        editor.message = None;
        let id = editor.id;
        let generation = self.context_generation;
        let default_namespace = self.selected_namespace.clone();
        let client = self.kube_client.clone();
        let mut cx_async = cx.to_async();
        cx.notify();

        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                let result = client.apply_yaml(&yaml, default_namespace.as_deref()).await;
                let _ = this.update(&mut cx_async, |app, cx| {
                    if app.context_generation != generation || app.overlay.id() != Some(id) {
                        return;
                    }
                    if let Overlay::Manifest(editor) = &mut app.overlay {
                        editor.is_busy = false;
                        match result {
                            Ok(applied) => {
                                let created =
                                    applied.iter().filter(|resource| resource.created).count();
                                let updated = applied.len().saturating_sub(created);
                                let names: Vec<String> = applied
                                    .iter()
                                    .map(|resource| {
                                        format!(
                                            "{}/{}",
                                            resource.summary.kind, resource.summary.name
                                        )
                                    })
                                    .collect();
                                editor.message = Some(format!(
                                    "Applied {} ({created} created, {updated} updated)",
                                    names.join(", ")
                                ));
                                editor.error = None;
                            }
                            Err(error) => {
                                editor.error = Some(format!("{error:#}"));
                                editor.message = None;
                            }
                        }
                    }
                    app.refresh(cx);
                    cx.notify();
                });
            },
        )
        .detach();
    }

    fn submit_manifest_delete(&mut self, cx: &mut Context<Self>) {
        if self.read_only_guard(cx) {
            return;
        }
        let yaml = self.manifest_input.read(cx).value().to_string();
        let Overlay::Manifest(editor) = &mut self.overlay else {
            return;
        };
        if editor.is_busy || !editor.can_delete {
            return;
        }
        if yaml.trim().is_empty() {
            editor.error = Some("The manifest is empty.".to_string());
            cx.notify();
            return;
        }
        editor.is_busy = true;
        editor.delete_armed = false;
        editor.error = None;
        editor.message = Some("Deleting…".to_string());
        let id = editor.id;
        let generation = self.context_generation;
        let default_namespace = self.selected_namespace.clone();
        let client = self.kube_client.clone();
        let mut cx_async = cx.to_async();
        cx.notify();

        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                let result = client
                    .delete_manifest(&yaml, default_namespace.as_deref())
                    .await;
                let _ = this.update(&mut cx_async, |app, cx| {
                    if app.context_generation != generation || app.overlay.id() != Some(id) {
                        return;
                    }
                    match result {
                        Ok(removed) => {
                            app.last_error = None;
                            app.close_overlay();
                            app.refresh(cx);
                            info!("Deleted {removed}");
                        }
                        Err(error) => {
                            if let Overlay::Manifest(editor) = &mut app.overlay {
                                editor.is_busy = false;
                                editor.message = None;
                                editor.error = Some(format!("{error:#}"));
                            }
                        }
                    }
                    cx.notify();
                });
            },
        )
        .detach();
    }

    fn submit_scale(&mut self, cx: &mut Context<Self>) {
        if self.read_only_guard(cx) {
            return;
        }
        let requested = self.scale_input.read(cx).value().trim().to_string();
        let Overlay::Scale(editor) = &mut self.overlay else {
            return;
        };
        if editor.is_busy {
            return;
        }
        let Ok(replicas) = requested.parse::<i32>() else {
            editor.error = Some("Replicas must be a whole number.".to_string());
            cx.notify();
            return;
        };
        if replicas < 0 {
            editor.error = Some("Replicas cannot be negative.".to_string());
            cx.notify();
            return;
        }
        editor.is_busy = true;
        editor.error = None;
        editor.message = None;
        let id = editor.id;
        let resource = editor.resource.clone();
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let mut cx_async = cx.to_async();
        cx.notify();

        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                let result = client
                    .scale_workload(
                        resource.kind,
                        &resource.name,
                        resource.namespace.as_deref(),
                        replicas,
                    )
                    .await;
                let _ = this.update(&mut cx_async, |app, cx| {
                    if app.context_generation != generation || app.overlay.id() != Some(id) {
                        return;
                    }
                    if let Overlay::Scale(editor) = &mut app.overlay {
                        editor.is_busy = false;
                        match result {
                            Ok(()) => {
                                editor.message = Some(format!("Scaled to {replicas} replicas"));
                                editor.error = None;
                            }
                            Err(error) => {
                                editor.error = Some(format!("{error:#}"));
                                editor.message = None;
                            }
                        }
                    }
                    app.refresh(cx);
                    cx.notify();
                });
            },
        )
        .detach();
    }

    fn submit_exec(&mut self, cx: &mut Context<Self>) {
        if self.read_only_guard(cx) {
            return;
        }
        let requested = self.exec_input.read(cx).value().to_string();
        let Overlay::Exec(editor) = &mut self.overlay else {
            return;
        };
        if editor.is_busy {
            return;
        }
        let command = crate::kubernetes::admin::split_command_line(&requested);
        if command.is_empty() {
            editor.error = Some("Enter a command to run.".to_string());
            cx.notify();
            return;
        }
        editor.is_busy = true;
        editor.error = None;
        let id = editor.id;
        let resource = editor.resource.clone();
        let container = editor.container.clone();
        let namespace = resource
            .namespace
            .clone()
            .unwrap_or_else(|| "default".to_string());
        let pod = resource.name.clone();
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let mut cx_async = cx.to_async();
        cx.notify();

        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                let result = client
                    .exec_command(&namespace, &pod, container.as_deref(), &command)
                    .await;
                let _ = this.update(&mut cx_async, |app, cx| {
                    if app.context_generation != generation || app.overlay.id() != Some(id) {
                        return;
                    }
                    if let Overlay::Exec(editor) = &mut app.overlay {
                        editor.is_busy = false;
                        match result {
                            Ok(output) => {
                                editor.output = Some(output);
                                editor.error = None;
                            }
                            Err(error) => {
                                editor.error = Some(format!("{error:#}"));
                            }
                        }
                    }
                    cx.notify();
                });
            },
        )
        .detach();
    }

    fn submit_port_forward(&mut self, cx: &mut Context<Self>) {
        let requested = self.port_input.read(cx).value().trim().to_string();
        let Overlay::PortForward(editor) = &mut self.overlay else {
            return;
        };
        if editor.is_busy {
            return;
        }
        let Ok(port) = requested.parse::<u16>() else {
            editor.error = Some("Enter a port between 1 and 65535.".to_string());
            cx.notify();
            return;
        };
        editor.is_busy = true;
        editor.error = None;
        editor.message = None;
        let id = editor.id;
        let resource = editor.resource.clone();
        let namespace = resource
            .namespace
            .clone()
            .unwrap_or_else(|| "default".to_string());
        let pod = resource.name.clone();
        let is_service = resource.kind == ResourceKind::Service;
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let mut cx_async = cx.to_async();
        cx.notify();

        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                let result = if is_service {
                    client
                        .start_service_port_forward(&namespace, &pod, port)
                        .await
                } else {
                    client.start_port_forward(&namespace, &pod, port).await
                };
                let _ = this.update(&mut cx_async, |app, cx| {
                    if app.context_generation != generation || app.overlay.id() != Some(id) {
                        return;
                    }
                    match result {
                        Ok(session) => {
                            let local_port = session.local_port;
                            app.port_forwards.push(session);
                            if let Overlay::PortForward(editor) = &mut app.overlay {
                                editor.is_busy = false;
                                editor.message =
                                    Some(format!("localhost:{local_port} → {pod}:{port}"));
                                editor.error = None;
                            }
                        }
                        Err(error) => {
                            if let Overlay::PortForward(editor) = &mut app.overlay {
                                editor.is_busy = false;
                                editor.error = Some(format!("{error:#}"));
                            }
                        }
                    }
                    cx.notify();
                });
            },
        )
        .detach();
    }

    fn submit_confirm(&mut self, cx: &mut Context<Self>) {
        if self.read_only_guard(cx) {
            return;
        }
        let Overlay::Confirm(dialog) = &mut self.overlay else {
            return;
        };
        if dialog.is_busy {
            return;
        }
        dialog.is_busy = true;
        dialog.error = None;
        let id = dialog.id;
        let command = dialog.command.clone();
        let bulk_after_keys = match &command {
            PendingCommand::BulkDelete { resources, .. } => Some(
                resources
                    .iter()
                    .map(ResourceKey::from_resource)
                    .collect::<Vec<_>>(),
            ),
            _ => None,
        };
        let bulk_focus_after = bulk_after_keys
            .as_ref()
            .and_then(|keys| self.next_resource_after_keys(keys, cx));
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let mut cx_async = cx.to_async();
        cx.notify();

        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                let mut success_notice: Option<String> = None;
                let mut focus_after: Option<ResourceItem> = None;
                let bulk_delete = matches!(&command, PendingCommand::BulkDelete { .. });
                let result: Result<(), String> = match command {
                    PendingCommand::Drain(resource) => {
                        match client.drain_node(&resource.name).await {
                            Ok(report) if report.failures.is_empty() => {
                                success_notice = Some(format!("Drained {}", resource.name));
                                Ok(())
                            }
                            Ok(report) => Err(describe_drain(&report)),
                            Err(error) => Err(format!("{error:#}")),
                        }
                    }
                    PendingCommand::Api(mutation) => send_kube_request(
                        &client,
                        &mutation.method,
                        &mutation.path,
                        mutation.body.as_ref(),
                        &mutation.content_type,
                        false,
                    )
                    .await
                    .map(|_| ()),
                    PendingCommand::BulkDelete { resources, force } => {
                        let count = resources.len();
                        let mut failures = Vec::new();
                        for resource in &resources {
                            if let Err(error) = client
                                .delete_resource_with_force(
                                    resource.kind.clone(),
                                    &resource.name,
                                    resource.namespace.as_deref(),
                                    force,
                                )
                                .await
                            {
                                failures.push(format!("{}: {error}", resource.name));
                            }
                        }
                        if failures.is_empty() {
                            success_notice = Some(format!("Deleted {count} resources"));
                            Ok(())
                        } else {
                            Err(format!(
                                "Failed to delete {} of {count} resources: {}",
                                failures.len(),
                                failures.join("; ")
                            ))
                        }
                    }
                    PendingCommand::Restart(resource) => client
                        .restart_workload_with_options(
                            resource.kind.clone(),
                            &resource.name,
                            resource.namespace.as_deref(),
                            false,
                        )
                        .await
                        .map_err(|error| format!("{error:#}"))
                        .map(|_| {
                            success_notice = Some(format!("Restarted {}", resource.name));
                            focus_after = Some(resource);
                        }),
                    PendingCommand::ImageUpdate {
                        resource,
                        container,
                        image,
                    } => client
                        .patch_container_image(
                            &resource.kind,
                            &resource.name,
                            resource.namespace.as_deref(),
                            &container,
                            &image,
                            false,
                        )
                        .await
                        .map_err(|error| format!("{error:#}"))
                        .map(|_| {
                            success_notice = Some(format!(
                                "Updated {}/{} image to {}",
                                resource.name, container, image
                            ));
                            focus_after = Some(resource);
                        }),
                    PendingCommand::ConfigData {
                        resource,
                        is_secret,
                        values,
                        removed,
                    } => client
                        .patch_config_data(
                            &resource.kind,
                            &resource.name,
                            resource.namespace.as_deref(),
                            is_secret,
                            &values,
                            &removed,
                            false,
                        )
                        .await
                        .map_err(|error| format!("{error:#}"))
                        .map(|_| {
                            success_notice = Some(format!(
                                "Updated {} keys on {}",
                                values.len(),
                                resource.name
                            ));
                            focus_after = Some(resource);
                        }),
                };
                let _ = this.update(&mut cx_async, |app, cx| {
                    if app.context_generation != generation || app.overlay.id() != Some(id) {
                        return;
                    }
                    match result {
                        Ok(()) => {
                            app.last_error = None;
                            if let Some(notice) = success_notice {
                                app.notice = Some(notice);
                            }
                            app.close_overlay();
                            if bulk_delete {
                                app.multi_selected.clear();
                                app.multi_anchor = None;
                                focus_after = bulk_focus_after;
                            }
                            if let Some(resource) = focus_after {
                                app.pending_focus = Some(resource);
                            }
                            if let Some(kind) = app.active_view.extension_kind() {
                                app.start_extension_watcher(kind, cx);
                            } else {
                                app.refresh(cx);
                            }
                            app.refresh_gitops_index(cx);
                        }
                        Err(error) => {
                            if let Overlay::Confirm(dialog) = &mut app.overlay {
                                dialog.is_busy = false;
                                dialog.error = Some(error);
                            }
                        }
                    }
                    cx.notify();
                });
            },
        )
        .detach();
    }

    fn open_catalog(&mut self, cx: &mut Context<Self>) {
        let id = self.next_overlay_id();
        self.overlay = Overlay::Catalog(CatalogBrowser {
            id,
            types: Vec::new(),
            is_loading: false,
            error: None,
            selected: None,
        });
        self.load_catalog_types(cx);
    }

    fn load_catalog_types(&mut self, cx: &mut Context<Self>) {
        let Overlay::Catalog(browser) = &mut self.overlay else {
            return;
        };
        if browser.is_loading {
            return;
        }
        browser.is_loading = true;
        browser.error = None;
        let id = browser.id;
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let mut cx_async = cx.to_async();
        cx.notify();

        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                let result = client.discover_api_types().await;
                let _ = this.update(&mut cx_async, |app, cx| {
                    if app.context_generation != generation || app.overlay.id() != Some(id) {
                        return;
                    }
                    if let Overlay::Catalog(browser) = &mut app.overlay {
                        browser.is_loading = false;
                        match result {
                            Ok(types) => {
                                browser.types = types;
                                browser.error = None;
                            }
                            Err(error) => browser.error = Some(format!("{error:#}")),
                        }
                    }
                    cx.notify();
                });
            },
        )
        .detach();
    }

    fn catalog_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Overlay::Catalog(browser) = &mut self.overlay {
            browser.selected = None;
        }
        let input = self.catalog_input.clone();
        input.update(cx, |state, cx| {
            state.set_value("", window, cx);
            state.focus(window, cx);
        });
        cx.notify();
    }

    fn open_catalog_type(
        &mut self,
        api_type: ApiType,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(self.overlay, Overlay::Catalog(_)) {
            return;
        }
        let token = self.next_overlay_id();
        let Overlay::Catalog(browser) = &mut self.overlay else {
            return;
        };
        let id = browser.id;
        let namespace = api_type
            .namespaced
            .then(|| self.selected_namespace.clone())
            .flatten();
        let input = self.catalog_input.clone();
        input.update(cx, |state, cx| {
            state.set_value("", window, cx);
            state.focus(window, cx);
        });
        browser.selected = Some(CatalogObjects {
            token,
            namespace: namespace.clone(),
            api_type,
            objects: Vec::new(),
            is_loading: true,
            error: None,
            busy: false,
        });
        let api_type = match &browser.selected {
            Some(selected) => selected.api_type.clone(),
            None => return,
        };
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let mut cx_async = cx.to_async();
        cx.notify();

        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                let result = client
                    .list_api_type_objects(&api_type, namespace.as_deref())
                    .await;
                let _ = this.update(&mut cx_async, |app, cx| {
                    if app.context_generation != generation || app.overlay.id() != Some(id) {
                        return;
                    }
                    if let Overlay::Catalog(browser) = &mut app.overlay {
                        if let Some(selected) = &mut browser.selected {
                            if selected.token != token {
                                return;
                            }
                            selected.is_loading = false;
                            match result {
                                Ok(objects) => selected.objects = objects,
                                Err(error) => selected.error = Some(format!("{error:#}")),
                            }
                        }
                    }
                    cx.notify();
                });
            },
        )
        .detach();
    }

    fn open_catalog_object(&mut self, object: DynamicSummary, cx: &mut Context<Self>) {
        let Overlay::Catalog(browser) = &mut self.overlay else {
            return;
        };
        let Some(selected) = &mut browser.selected else {
            return;
        };
        if selected.busy {
            return;
        }
        selected.busy = true;
        selected.error = None;
        let id = browser.id;
        let token = selected.token;
        let api_type = selected.api_type.clone();
        let namespace = object
            .namespace
            .clone()
            .or_else(|| selected.namespace.clone());
        let name = object.name.clone();
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let mut cx_async = cx.to_async();
        cx.notify();

        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                let result = client
                    .api_object_yaml(&api_type, namespace.as_deref(), &name)
                    .await;
                let _ = this.update(&mut cx_async, |app, cx| {
                    if app.context_generation != generation || app.overlay.id() != Some(id) {
                        return;
                    }
                    let still_current = matches!(
                        &app.overlay,
                        Overlay::Catalog(browser)
                            if browser.selected.as_ref().is_some_and(|selected| selected.token == token)
                    );
                    if !still_current {
                        return;
                    }
                    match result {
                        Ok(yaml) => {
                            let qualified = match &namespace {
                                Some(namespace) => format!("{namespace}/{name}"),
                                None => name.clone(),
                            };
                            app.open_manifest_editor(
                                format!("Edit {}", api_type.kind),
                                format!("{qualified} · applied with server-side apply"),
                                yaml,
                                true,
                                cx,
                            );
                        }
                        Err(error) => {
                            if let Overlay::Catalog(browser) = &mut app.overlay {
                                if let Some(selected) = &mut browser.selected {
                                    if selected.token != token {
                                        return;
                                    }
                                    selected.busy = false;
                                    selected.error = Some(format!("{error:#}"));
                                }
                            }
                            cx.notify();
                        }
                    }
                });
            },
        )
        .detach();
    }

    /// Double-tapping Shift opens the palette without closing it when it is
    /// already visible and without stacking on another modal.
    fn open_command_palette_shortcut(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.overlay, Overlay::None) {
            return;
        }
        self.show_settings = false;
        self.open_command_palette(cx);
    }

    fn toggle_command_palette(&mut self, cx: &mut Context<Self>) {
        if matches!(self.overlay, Overlay::Palette(_)) {
            self.close_overlay();
            cx.notify();
            return;
        }
        if !matches!(self.overlay, Overlay::None) {
            // A modal is already asking for attention; do not stack another one.
            return;
        }
        self.show_settings = false;
        self.open_command_palette(cx);
    }

    fn open_command_palette(&mut self, cx: &mut Context<Self>) {
        let entries = self.palette_entries();
        let id = self.next_overlay_id();
        self.overlay = Overlay::Palette(CommandPalette {
            id,
            entries,
            selected: 0,
        });
        cx.notify();
    }

    /// Everything the palette can jump to: screens, namespaces and contexts.
    /// Entries are built once when the palette opens so typing stays cheap.
    fn palette_entries(&self) -> Vec<PaletteEntry> {
        let mut entries = vec![PaletteEntry::new(
            "Cluster Overview".to_string(),
            "Dashboard",
            "dashboard overview cluster home health",
            PaletteAction::Dashboard,
        )];

        for kind in ResourceKind::all() {
            let label = kind.display_name().to_string();
            let category = kind.category().to_string();
            let search = format!("{label} {category}");
            entries.push(PaletteEntry::new(
                label,
                category,
                search,
                PaletteAction::Resource(kind),
            ));
        }

        // Every resource KubeSpark has seen in this context is globally
        // searchable with fuzzy matching.
        for resource in &self.resource_cache {
            let kind_label = resource.kind.display_name().trim_end_matches('s');
            let namespace = resource.namespace.clone().unwrap_or_default();
            let label = if namespace.is_empty() {
                resource.name.clone()
            } else {
                format!("{} · {}", resource.name, namespace)
            };
            let search = format!(
                "resource {} {} {} {} {} {}",
                kind_label,
                resource.kind.display_name(),
                resource.kind.plural(),
                resource.name,
                namespace,
                resource.status
            );
            entries.push(PaletteEntry::new(
                label,
                format!(
                    "{} · {}",
                    kind_label,
                    if namespace.is_empty() {
                        "cluster"
                    } else {
                        namespace.as_str()
                    }
                ),
                search,
                PaletteAction::OpenResource(resource.clone()),
            ));
        }

        entries.push(PaletteEntry::new(
            "API Catalog".to_string(),
            "Explore",
            "api catalog discovery custom resource generic",
            PaletteAction::Catalog,
        ));
        entries.push(PaletteEntry::new(
            "Settings".to_string(),
            "Preferences",
            "settings preferences appearance fonts",
            PaletteAction::Settings,
        ));
        entries.push(PaletteEntry::new(
            "Connect Cluster…".to_string(),
            "Cloud",
            "connect cluster cloud aws eks gke aks kubeconfig import",
            PaletteAction::CloudConnect,
        ));
        entries.push(PaletteEntry::new(
            "Reconnect / Refresh Credentials".to_string(),
            "Auth",
            "reconnect refresh login credentials auth kubeconfig expired reauthenticate",
            PaletteAction::Reconnect,
        ));

        let kubernetes = self.settings_manager.get_settings().kubernetes;
        if !self.current_context.is_empty()
            && self.current_context != "Loading..."
            && self.current_context != "No Context"
        {
            let context = self.current_context.clone();
            let pinned = kubernetes.pinned_contexts.contains(&context);
            entries.push(PaletteEntry::new(
                format!(
                    "{} cluster · {}",
                    if pinned { "Unpin" } else { "Pin" },
                    context
                ),
                "Pinned",
                format!("pin unpin star cluster context {context}"),
                PaletteAction::TogglePinContext(context),
            ));
        }
        if let Some(namespace) = self.selected_namespace.clone() {
            let pinned = kubernetes.pinned_namespaces.contains(&namespace);
            entries.push(PaletteEntry::new(
                format!(
                    "{} namespace · {}",
                    if pinned { "Unpin" } else { "Pin" },
                    namespace
                ),
                "Pinned",
                format!("pin unpin star namespace {namespace}"),
                PaletteAction::TogglePinNamespace(namespace),
            ));
        }

        entries.push(PaletteEntry::new(
            "All Namespaces".to_string(),
            "Namespace",
            "namespace all cluster wide",
            PaletteAction::Namespace(None),
        ));
        let mut namespaces = self.available_namespaces.clone();
        namespaces.sort_by_key(|namespace| {
            let pinned = kubernetes
                .pinned_namespaces
                .iter()
                .position(|n| n == namespace);
            (
                pinned.is_none(),
                pinned.unwrap_or(usize::MAX),
                namespace.clone(),
            )
        });
        for namespace in namespaces {
            entries.push(PaletteEntry::new(
                namespace.clone(),
                if kubernetes.pinned_namespaces.contains(&namespace) {
                    "Pinned Namespace"
                } else {
                    "Namespace"
                },
                format!("namespace {namespace}"),
                PaletteAction::Namespace(Some(namespace)),
            ));
        }

        let mut contexts = self.available_contexts.clone();
        contexts.sort_by_key(|context| {
            let pinned = kubernetes
                .pinned_contexts
                .iter()
                .position(|c| c == &context.name);
            (pinned.is_none(), pinned.unwrap_or(usize::MAX))
        });
        for context in contexts {
            if context.name == self.current_context {
                continue;
            }
            entries.push(PaletteEntry::new(
                context.name.clone(),
                context.provider.short_label(),
                format!(
                    "context cluster {} {}",
                    context.name,
                    context.provider.display_name()
                ),
                PaletteAction::Context(context.name.clone()),
            ));
        }

        entries
    }

    fn move_palette_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let query = self.palette_input.read(cx).value().to_string();
        if let Overlay::Palette(palette) = &mut self.overlay {
            let len = palette.visible(&query).len();
            if len == 0 {
                return;
            }
            let current = palette.selected.min(len - 1) as isize;
            palette.selected = (current + delta).rem_euclid(len as isize) as usize;
            cx.notify();
        }
    }

    fn run_palette_selection(&mut self, cx: &mut Context<Self>) {
        let query = self.palette_input.read(cx).value().to_string();
        let trimmed_query = query.trim().to_string();
        if !trimmed_query.is_empty() {
            self.recent_palette_queries
                .retain(|entry| !entry.eq_ignore_ascii_case(&trimmed_query));
            self.recent_palette_queries.insert(0, trimmed_query);
            self.recent_palette_queries.truncate(5);
        }
        let action = match &self.overlay {
            Overlay::Palette(palette) => palette
                .visible(&query)
                .get(palette.selected)
                .map(|entry| entry.action.clone()),
            _ => None,
        };
        match action {
            Some(action) => self.run_palette_action(action, cx),
            None => {
                self.close_overlay();
                cx.notify();
            }
        }
    }

    fn run_palette_action(&mut self, action: PaletteAction, cx: &mut Context<Self>) {
        self.close_overlay();
        match action {
            PaletteAction::Dashboard => self.open_view_tab(ActiveView::Dashboard, cx),
            PaletteAction::Resource(kind) => self.open_view_tab(ActiveView::Resources(kind), cx),
            PaletteAction::Catalog => self.open_catalog(cx),
            PaletteAction::Settings => self.toggle_settings(cx),
            PaletteAction::Namespace(namespace) => self.select_namespace(namespace, cx),
            PaletteAction::Context(context) => self.switch_context(context, cx),
            PaletteAction::CloudConnect => self.open_cloud_connect(cx),
            PaletteAction::OpenResource(resource) => self.navigate_to_resource_item(resource, cx),
            PaletteAction::Reconnect => self.reconnect_current_context(cx),
            PaletteAction::TogglePinContext(context) => self.toggle_pin_context(context, cx),
            PaletteAction::TogglePinNamespace(namespace) => {
                self.toggle_pin_namespace(namespace, cx)
            }
        }
        cx.notify();
    }
    // ------------------------------------------------------------------
    // Resource cache, workspace tabs, split panes and navigation history
    // ------------------------------------------------------------------

    fn remember_resource(&mut self, resource: ResourceItem) {
        if let Some(existing) = self.resource_cache.iter_mut().find(|existing| {
            existing.kind == resource.kind
                && existing.name == resource.name
                && existing.namespace == resource.namespace
        }) {
            *existing = resource;
            return;
        }
        self.resource_cache.push(resource);
        if self.resource_cache.len() > 5000 {
            self.resource_cache.remove(0);
        }
    }

    fn remember_resources(&mut self, resources: Vec<ResourceItem>) {
        for resource in resources {
            self.remember_resource(resource);
        }
    }

    fn forget_resource(&mut self, resource: &ResourceItem) {
        self.resource_cache.retain(|cached| {
            !(cached.kind == resource.kind
                && cached.name == resource.name
                && cached.namespace == resource.namespace)
        });
    }

    fn find_resource(&self, reference: &ResourceRef) -> Option<ResourceItem> {
        self.resources
            .iter()
            .chain(self.resource_cache.iter())
            .find(|resource| {
                resource.kind == reference.kind
                    && resource.name == reference.name
                    && (reference.namespace.is_none() || resource.namespace == reference.namespace)
            })
            .cloned()
    }

    fn reset_workspace_tabs(&mut self) {
        let mut tabs = Tabs::new();
        tabs.add(
            "Cluster Overview",
            TabState {
                view: ActiveView::Dashboard,
                selected_namespace: None,
                selected_resource: None,
                show_detail: false,
                inspector_tab: InspectorTab::Summary,
            },
        );
        self.tabs = tabs;
    }

    fn tab_matches_view(state: &TabState, view: &ActiveView) -> bool {
        match (&state.view, view) {
            (ActiveView::Dashboard, ActiveView::Dashboard) => true,
            (ActiveView::Resources(left), ActiveView::Resources(right)) => left == right,
            (ActiveView::Logs(left), ActiveView::Logs(right)) => {
                left.pod_name == right.pod_name && left.namespace == right.namespace
            }
            (ActiveView::CiCd, ActiveView::CiCd)
            | (ActiveView::ObservabilityHub, ActiveView::ObservabilityHub)
            | (ActiveView::AgentOps, ActiveView::AgentOps)
            | (ActiveView::DataPipelines, ActiveView::DataPipelines)
            | (ActiveView::LlmOps, ActiveView::LlmOps)
            | (ActiveView::Plugins, ActiveView::Plugins) => true,
            (left, right) => {
                left.extension_kind().is_some() && left.extension_kind() == right.extension_kind()
            }
        }
    }

    fn tab_matches_log(state: &TabState, pod_name: &str, namespace: &str) -> bool {
        matches!(
            &state.view,
            ActiveView::Logs(log) if log.pod_name == pod_name && log.namespace == namespace
        )
    }

    fn tab_matches_resource(state: &TabState, resource: &ResourceItem) -> bool {
        matches!(&state.view, ActiveView::Resources(kind) if *kind == resource.kind)
            && state.selected_resource.as_ref().is_some_and(|selected| {
                ResourceKey::from_resource(selected) == ResourceKey::from_resource(resource)
            })
    }

    fn persisted_view_name(view: &ActiveView) -> Option<String> {
        match view {
            ActiveView::Dashboard => Some("dashboard".to_string()),
            ActiveView::Resources(kind) => Some(format!("resource:{kind:?}")),
            ActiveView::Logs(log) => Some(format!("logs:{}:{}", log.pod_name, log.namespace)),
            ActiveView::Accelerators => Some("accelerators".to_string()),
            ActiveView::Inference => Some("inference".to_string()),
            ActiveView::Training => Some("training".to_string()),
            ActiveView::Data => Some("data".to_string()),
            ActiveView::VirtualMachines => Some("virtualmachines".to_string()),
            ActiveView::CiCd => Some("cicd".to_string()),
            ActiveView::ObservabilityHub => Some("observability_hub".to_string()),
            ActiveView::AgentOps => Some("agentops".to_string()),
            ActiveView::DataPipelines => Some("data_pipelines".to_string()),
            ActiveView::LlmOps => Some("llmops".to_string()),
            ActiveView::Plugins => Some("plugins".to_string()),
        }
    }

    fn parse_persisted_view(view: &str, glass: GlassStyle) -> Option<ActiveView> {
        if view == "dashboard" {
            return Some(ActiveView::Dashboard);
        }
        if let Some(kind_name) = view.strip_prefix("resource:") {
            return ResourceKind::all()
                .into_iter()
                .find(|kind| format!("{kind:?}") == kind_name)
                .map(ActiveView::Resources);
        }
        if let Some(rest) = view.strip_prefix("logs:") {
            let (pod, namespace) = rest.split_once(':')?;
            return Some(ActiveView::Logs(LogView::new(
                pod.to_string(),
                namespace.to_string(),
                glass,
            )));
        }
        match view {
            "accelerators" => Some(ActiveView::Accelerators),
            "inference" => Some(ActiveView::Inference),
            "training" => Some(ActiveView::Training),
            "data" => Some(ActiveView::Data),
            "virtualmachines" => Some(ActiveView::VirtualMachines),
            "cicd" => Some(ActiveView::CiCd),
            "observability_hub" => Some(ActiveView::ObservabilityHub),
            "agentops" => Some(ActiveView::AgentOps),
            "data_pipelines" => Some(ActiveView::DataPipelines),
            "llmops" => Some(ActiveView::LlmOps),
            "plugins" => Some(ActiveView::Plugins),
            _ => None,
        }
    }

    fn persisted_inspector_tab(tab: InspectorTab) -> &'static str {
        match tab {
            InspectorTab::Summary => "summary",
            InspectorTab::Yaml => "yaml",
            InspectorTab::Logs => "logs",
            InspectorTab::Telemetry => "telemetry",
            InspectorTab::NetworkFlows => "flows",
        }
    }

    fn parse_inspector_tab(name: &str) -> InspectorTab {
        match name {
            "yaml" => InspectorTab::Yaml,
            "logs" => InspectorTab::Logs,
            "telemetry" => InspectorTab::Telemetry,
            "flows" => InspectorTab::NetworkFlows,
            _ => InspectorTab::Summary,
        }
    }

    fn persisted_tab_from_state(
        state: &TabState,
    ) -> Option<crate::settings::PersistedWorkspaceTab> {
        let view = Self::persisted_view_name(&state.view)?;
        let (kind, name, namespace) = state
            .selected_resource
            .as_ref()
            .map(|resource| {
                (
                    format!("{:?}", resource.kind),
                    resource.name.clone(),
                    resource.namespace.clone(),
                )
            })
            .unwrap_or_default();
        Some(crate::settings::PersistedWorkspaceTab {
            view,
            selected_namespace: state.selected_namespace.clone(),
            selected_resource_kind: kind,
            selected_resource_name: name,
            selected_resource_namespace: namespace,
            show_detail: state.show_detail,
            inspector_tab: Self::persisted_inspector_tab(state.inspector_tab).to_string(),
        })
    }

    fn restore_persisted_tab(
        persisted: &crate::settings::PersistedWorkspaceTab,
        glass: GlassStyle,
    ) -> Option<TabState> {
        let view = Self::parse_persisted_view(&persisted.view, glass)?;
        let selected_resource = if !persisted.selected_resource_kind.is_empty()
            && !persisted.selected_resource_name.is_empty()
        {
            let kind = ResourceKind::all()
                .into_iter()
                .find(|kind| format!("{kind:?}") == persisted.selected_resource_kind)?;
            Some(ResourceItem {
                kind,
                name: persisted.selected_resource_name.clone(),
                namespace: persisted.selected_resource_namespace.clone(),
                status: String::new(),
                age: String::new(),
                restart_count: None,
                node_name: None,
                pod_ip: None,
                metadata: serde_json::Value::Null,
            })
        } else {
            None
        };
        Some(TabState {
            view,
            selected_namespace: persisted.selected_namespace.clone(),
            selected_resource,
            show_detail: persisted.show_detail,
            inspector_tab: Self::parse_inspector_tab(&persisted.inspector_tab),
        })
    }

    fn persist_ui_session(&self) {
        let active_id = self.tabs.active_id();
        let mut persisted_tabs = Vec::new();
        let mut active_index = 0;
        for (index, entry) in self.tabs.entries().iter().enumerate() {
            if Some(entry.id) == active_id {
                active_index = index;
            }
            if let Some(tab) = Self::persisted_tab_from_state(&entry.state) {
                persisted_tabs.push(tab);
            }
        }
        let _ = self.settings_manager.update_settings(|settings| {
            settings.ui.workspace_tabs = persisted_tabs;
            settings.ui.active_tab = active_index;
        });
    }

    fn tab_title_for_view(view: &ActiveView) -> String {
        match view {
            ActiveView::Dashboard => "Cluster Overview".to_string(),
            ActiveView::Resources(kind) => kind.display_name().to_string(),
            ActiveView::Logs(log) => format!("Logs · {}", log.pod_name),
            ActiveView::Accelerators => "Accelerators".to_string(),
            ActiveView::Inference => "Inference".to_string(),
            ActiveView::Training => "Training".to_string(),
            ActiveView::Data => "Data & Streaming".to_string(),
            ActiveView::VirtualMachines => "Virtual Machines".to_string(),
            ActiveView::CiCd => "CI/CD".to_string(),
            ActiveView::ObservabilityHub => "Observability Hub".to_string(),
            ActiveView::AgentOps => "AgentOps".to_string(),
            ActiveView::DataPipelines => "Data & MLOps".to_string(),
            ActiveView::LlmOps => "LLMOps".to_string(),
            ActiveView::Plugins => "Plugins".to_string(),
        }
    }

    fn tab_state_for_view(&self, view: ActiveView) -> TabState {
        let selected_resource = match &view {
            ActiveView::Logs(_) => self.selected_resource.clone(),
            _ => None,
        };
        TabState {
            view,
            selected_namespace: self.selected_namespace.clone(),
            selected_resource,
            show_detail: false,
            inspector_tab: InspectorTab::Summary,
        }
    }

    /// Open a workspace tab for a top-level view, or focus the existing one.
    fn open_view_tab(&mut self, view: ActiveView, cx: &mut Context<Self>) {
        self.save_active_tab_state();
        if let Some(id) = self
            .tabs
            .entries()
            .iter()
            .find(|entry| Self::tab_matches_view(&entry.state, &view))
            .map(|entry| entry.id)
        {
            if Some(id) == self.tabs.active_id() {
                let title = Self::tab_title_for_view(&view);
                let state = self.tab_state_for_view(view);
                if let Some(entry) = self.tabs.entry_mut(id) {
                    entry.title = title;
                    entry.state = state;
                }
                self.load_active_tab(cx);
            } else if self.tabs.activate(id) {
                self.load_active_tab(cx);
            }
            return;
        }
        let title = Self::tab_title_for_view(&view);
        let state = self.tab_state_for_view(view);
        self.tabs.add(title, state);
        self.load_active_tab(cx);
    }

    /// Open a tab focused on one resource, or focus an existing resource tab.
    fn open_resource_tab(
        &mut self,
        resource: ResourceItem,
        selected_namespace: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.save_active_tab_state();
        if let Some(id) = self
            .tabs
            .entries()
            .iter()
            .find(|entry| Self::tab_matches_resource(&entry.state, &resource))
            .map(|entry| entry.id)
        {
            if Some(id) != self.tabs.active_id() && self.tabs.activate(id) {
                self.load_active_tab(cx);
            }
            return;
        }
        let title = format!(
            "{} · {}",
            resource.kind.display_name().trim_end_matches('s'),
            resource.name
        );
        let state = TabState {
            view: ActiveView::Resources(resource.kind.clone()),
            selected_namespace,
            selected_resource: Some(resource),
            show_detail: true,
            inspector_tab: InspectorTab::Summary,
        };
        self.tabs.add(title, state);
        self.load_active_tab(cx);
    }

    fn current_tab_title(&self) -> String {
        match &self.active_view {
            ActiveView::Dashboard => "Cluster Overview".to_string(),
            ActiveView::Resources(kind) => {
                if self.show_detail {
                    if let Some(resource) = &self.selected_resource {
                        return format!(
                            "{} · {}",
                            kind.display_name().trim_end_matches('s'),
                            resource.name
                        );
                    }
                }
                kind.display_name().to_string()
            }
            ActiveView::Logs(log) => format!("Logs · {}", log.pod_name),
            ActiveView::Accelerators => "Accelerators".to_string(),
            ActiveView::Inference => "Inference".to_string(),
            ActiveView::Training => "Training".to_string(),
            ActiveView::Data => "Data & Streaming".to_string(),
            ActiveView::VirtualMachines => "Virtual Machines".to_string(),
            ActiveView::CiCd => "CI/CD".to_string(),
            ActiveView::ObservabilityHub => "Observability Hub".to_string(),
            ActiveView::AgentOps => "AgentOps".to_string(),
            ActiveView::DataPipelines => "Data & MLOps".to_string(),
            ActiveView::LlmOps => "LLMOps".to_string(),
            ActiveView::Plugins => "Plugins".to_string(),
        }
    }

    fn sync_active_tab_title(&mut self) {
        let title = self.current_tab_title();
        if let Some(id) = self.tabs.active_id() {
            self.tabs.set_title(id, title);
        }
    }

    fn capture_tab_state(&self) -> TabState {
        TabState {
            view: self.active_view.clone(),
            selected_namespace: self.selected_namespace.clone(),
            selected_resource: self.selected_resource.clone(),
            show_detail: self.show_detail,
            inspector_tab: self.inspector_tab,
        }
    }

    fn save_active_tab_state(&mut self) {
        let title = self.current_tab_title();
        let state = self.capture_tab_state();
        if let Some(entry) = self.tabs.active_entry_mut() {
            entry.title = title;
            entry.state = state;
        }
        self.persist_ui_session();
    }

    fn new_tab(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.overlay, Overlay::None) || self.show_settings {
            return;
        }
        self.save_active_tab_state();
        self.tabs.add(
            "Cluster Overview",
            TabState {
                view: ActiveView::Dashboard,
                selected_namespace: self.selected_namespace.clone(),
                selected_resource: None,
                show_detail: false,
                inspector_tab: InspectorTab::Summary,
            },
        );
        self.load_active_tab(cx);
    }

    fn close_active_tab(&mut self, cx: &mut Context<Self>) {
        if self.tabs.len() <= 1 {
            return;
        }
        self.save_active_tab_state();
        if let Some(id) = self.tabs.active_id() {
            self.tabs.remove(id);
        }
        self.load_active_tab(cx);
    }

    fn switch_tab(&mut self, id: u64, cx: &mut Context<Self>) {
        if Some(id) == self.tabs.active_id() {
            return;
        }
        self.save_active_tab_state();
        if self.tabs.activate(id) {
            self.load_active_tab(cx);
        }
    }

    fn next_tab(&mut self, cx: &mut Context<Self>) {
        self.save_active_tab_state();
        if self.tabs.activate_next().is_some() {
            self.load_active_tab(cx);
        }
    }

    fn previous_tab(&mut self, cx: &mut Context<Self>) {
        self.save_active_tab_state();
        if self.tabs.activate_previous().is_some() {
            self.load_active_tab(cx);
        }
    }

    fn load_active_tab(&mut self, cx: &mut Context<Self>) {
        let Some(entry) = self.tabs.active_entry() else {
            return;
        };
        let state = entry.state.clone();
        self.stop_watchers();
        self.pending_force_delete = false;
        self.pending_delete = None;
        self.selected_namespace = state.selected_namespace.clone();
        self.inspector_tab = state.inspector_tab;
        match state.view {
            ActiveView::Dashboard => {
                self.select_dashboard(cx);
            }
            ActiveView::Resources(kind) => {
                self.pending_focus = state.selected_resource.clone();
                self.show_detail = state.show_detail && state.selected_resource.is_some();
                self.select_resource_kind(kind, cx);
            }
            ActiveView::Logs(log_view) => {
                self.active_view = ActiveView::Logs(log_view);
                self.selected_resource = state.selected_resource;
                self.show_detail = state.show_detail;
                self.pending_log_filter_clear = true;
                self.sync_active_tab_title();
                self.reload_logs(cx);
            }
            view @ (ActiveView::Accelerators
            | ActiveView::Inference
            | ActiveView::Training
            | ActiveView::Data
            | ActiveView::VirtualMachines) => {
                self.select_extension_view(view, cx);
            }
            view @ (ActiveView::CiCd
            | ActiveView::ObservabilityHub
            | ActiveView::AgentOps
            | ActiveView::DataPipelines
            | ActiveView::LlmOps
            | ActiveView::Plugins) => {
                self.close_detail(cx);
                self.selected_resource = None;
                self.multi_selected.clear();
                self.active_view = view;
                self.sync_active_tab_title();
            }
        }
        self.persist_ui_session();
        cx.notify();
    }

    fn toggle_split(&mut self, cx: &mut Context<Self>) {
        if self.split_pane.is_some() {
            self.split_pane = None;
            cx.notify();
        } else {
            self.open_split(cx);
        }
    }

    fn open_split(&mut self, cx: &mut Context<Self>) {
        let view = self.active_view.clone();
        let resources = self.resources.clone();
        let selected_namespace = self.selected_namespace.clone();
        let selected_resource = self.selected_resource.clone();
        let is_loading = matches!(view, ActiveView::Resources(_)) && resources.is_empty();
        self.split_pane = Some(SplitPane {
            view,
            selected_namespace,
            selected_resource,
            resources,
            is_loading,
        });
        self.refresh_split_pane(cx);
        cx.notify();
    }

    fn close_split(&mut self, cx: &mut Context<Self>) {
        self.split_pane = None;
        cx.notify();
    }

    fn refresh_split_pane(&mut self, cx: &mut Context<Self>) {
        let Some(split) = &self.split_pane else {
            return;
        };
        let ActiveView::Resources(kind) = split.view.clone() else {
            cx.notify();
            return;
        };
        let namespace = split.selected_namespace.clone();
        if let Some(split) = &mut self.split_pane {
            split.is_loading = true;
        }
        self.split_request = self.split_request.wrapping_add(1);
        let request = self.split_request;
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let weak = cx.entity().downgrade();
        cx.spawn(async move |_this, cx| {
            let result = client
                .list_resources(kind.clone(), namespace.as_deref())
                .await;
            let _ = weak.update(cx, |app, cx| {
                if app.context_generation != generation || app.split_request != request {
                    return;
                }
                let still_current = app.split_pane.as_ref().is_some_and(
                    |split| matches!(&split.view, ActiveView::Resources(k) if *k == kind),
                );
                if !still_current {
                    return;
                }
                if let Some(split) = &mut app.split_pane {
                    split.is_loading = false;
                    match result {
                        Ok(items) => {
                            app.remember_resources(items.clone());
                            if let Some(split) = &mut app.split_pane {
                                split.resources = items;
                            }
                        }
                        Err(error) => {
                            app.notice = Some(format!("Split pane refresh failed: {error}"));
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn inspect_split_resource(&mut self, resource: ResourceItem, cx: &mut Context<Self>) {
        if let Some(split) = &mut self.split_pane {
            split.selected_resource = Some(resource);
            cx.notify();
        }
    }

    fn current_location(&self) -> Option<NavLocation> {
        match &self.active_view {
            ActiveView::Dashboard => Some(NavLocation::Dashboard),
            ActiveView::Resources(kind) => Some(NavLocation::Resources {
                kind: kind.clone(),
                namespace: self.selected_namespace.clone(),
                resource: self
                    .selected_resource
                    .clone()
                    .filter(|resource| resource.kind == *kind),
            }),
            ActiveView::Logs(_) => self
                .selected_resource
                .as_ref()
                .filter(|resource| resource.kind == ResourceKind::Pod)
                .map(|resource| NavLocation::Resources {
                    kind: ResourceKind::Pod,
                    namespace: self.selected_namespace.clone(),
                    resource: Some(resource.clone()),
                }),
            view => view.extension_kind().map(NavLocation::Extension),
        }
    }

    fn navigate_to(&mut self, location: NavLocation, cx: &mut Context<Self>) {
        match location {
            NavLocation::Dashboard => self.select_dashboard(cx),
            NavLocation::Resources {
                kind,
                namespace,
                resource,
            } => {
                self.selected_namespace = namespace;
                self.pending_focus = resource;
                self.select_resource_kind(kind, cx);
            }
            NavLocation::Extension(kind) => {
                let view = match kind {
                    ExtensionViewKind::Accelerators => ActiveView::Accelerators,
                    ExtensionViewKind::Inference => ActiveView::Inference,
                    ExtensionViewKind::Training => ActiveView::Training,
                    ExtensionViewKind::Data => ActiveView::Data,
                    ExtensionViewKind::VirtualMachines => ActiveView::VirtualMachines,
                };
                self.select_extension_view(view, cx);
            }
        }
    }

    fn navigate_back(&mut self, cx: &mut Context<Self>) {
        let Some(current) = self.current_location() else {
            return;
        };
        if let Some(target) = self.nav_history.back(current) {
            self.navigate_to(target, cx);
        }
    }

    fn navigate_forward(&mut self, cx: &mut Context<Self>) {
        let Some(current) = self.current_location() else {
            return;
        };
        if let Some(target) = self.nav_history.forward(current) {
            self.navigate_to(target, cx);
        }
    }

    fn navigate_to_resource_item(&mut self, resource: ResourceItem, cx: &mut Context<Self>) {
        if let Some(location) = self.current_location() {
            self.nav_history.record(location);
        }
        let target_namespace = if resource.kind.is_namespaced() {
            if self.selected_namespace.is_some() {
                resource.namespace.clone()
            } else {
                None
            }
        } else {
            self.selected_namespace.clone()
        };
        self.remember_resource(resource.clone());
        self.open_resource_tab(resource, target_namespace, cx);
    }

    fn navigate_to_reference(&mut self, reference: ResourceRef, cx: &mut Context<Self>) {
        if let Some(resource) = self.find_resource(&reference) {
            self.navigate_to_resource_item(resource, cx);
            return;
        }
        if let Some(location) = self.current_location() {
            self.nav_history.record(location);
        }
        let target_namespace = if reference.kind.is_namespaced() {
            if self.selected_namespace.is_some() {
                reference
                    .namespace
                    .clone()
                    .or_else(|| self.selected_namespace.clone())
            } else {
                None
            }
        } else {
            self.selected_namespace.clone()
        };
        let client = self.kube_client.clone();
        let generation = self.context_generation;
        let weak = cx.entity().downgrade();
        let reference_clone = reference.clone();
        cx.spawn(async move |_this, cx| {
            let result = client
                .get_resource(
                    &reference_clone.kind,
                    &reference_clone.name,
                    reference_clone.namespace.as_deref(),
                )
                .await;
            let _ = weak.update(cx, |app, cx| {
                if app.context_generation != generation {
                    return;
                }
                match result {
                    Ok(resource) => {
                        app.remember_resource(resource.clone());
                        app.navigate_to(
                            NavLocation::Resources {
                                kind: resource.kind.clone(),
                                namespace: target_namespace,
                                resource: Some(resource),
                            },
                            cx,
                        );
                    }
                    Err(error) => {
                        app.last_error = Some(format!(
                            "Could not open {} '{}': {error:#}",
                            reference_clone.kind.display_name().trim_end_matches('s'),
                            reference_clone.name
                        ));
                        cx.notify();
                    }
                }
            });
        })
        .detach();
        cx.notify();
    }

    // ------------------------------------------------------------------
    // Clipboard, clean YAML export and plain-English diagnostics
    // ------------------------------------------------------------------

    fn copy_text(&mut self, text: String, label: &str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.notice = Some(format!("Copied {label} to clipboard"));
        cx.notify();
    }

    fn copy_clean_yaml(&mut self, resource: ResourceItem, cx: &mut Context<Self>) {
        match clean_resource_yaml(&resource) {
            Ok(yaml) => self.copy_text(yaml, "clean YAML", cx),
            Err(error) => {
                self.last_error = Some(format!("Could not render YAML: {error}"));
                cx.notify();
            }
        }
    }

    fn export_yaml(&mut self, resource: ResourceItem, cx: &mut Context<Self>) {
        let yaml = match clean_resource_yaml(&resource) {
            Ok(yaml) => yaml,
            Err(error) => {
                self.last_error = Some(format!("Could not render YAML: {error}"));
                cx.notify();
                return;
            }
        };
        let filename = export_filename(&resource);
        let dir = dirs::download_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let path = dir.join(filename);
        let target = path.clone();
        let generation = self.context_generation;
        let weak = cx.entity().downgrade();
        cx.spawn(async move |_this, cx| {
            if let Some(parent) = target.parent() {
                let _ = tokio::fs::create_dir_all(parent).await;
            }
            let result = tokio::fs::write(&target, yaml).await;
            let _ = weak.update(cx, |app, cx| {
                if app.context_generation != generation {
                    return;
                }
                match result {
                    Ok(()) => {
                        app.notice = Some(format!("Exported manifest to {}", target.display()));
                        app.last_error = None;
                    }
                    Err(error) => {
                        app.last_error = Some(format!("Export failed: {error}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    // ------------------------------------------------------------------
    // Kubeconfig auto-watch, auth refresh and pinned clusters/namespaces
    // ------------------------------------------------------------------

    fn spawn_auth_refresh(&mut self, cx: &mut Context<Self>) {
        let path = self
            .settings_manager
            .get_settings()
            .kubernetes
            .kubeconfig_path;
        let context = if self.current_context.is_empty()
            || self.current_context == "Loading..."
            || self.current_context == "No Context"
        {
            None
        } else {
            Some(self.current_context.clone())
        };
        let weak = cx.entity().downgrade();
        cx.spawn(async move |_this, cx| {
            let result = tokio::task::spawn_blocking(move || -> Option<AuthReport> {
                let explicit = (!path.trim().is_empty()).then_some(path.as_str());
                let kubeconfig = crate::kubernetes::client::read_kubeconfig(explicit).ok()?;
                Some(auth::inspect_kubeconfig(
                    &kubeconfig,
                    context.as_deref(),
                    chrono::Utc::now().timestamp_millis(),
                ))
            })
            .await
            .ok()
            .flatten();
            if let Some(report) = result {
                let _ = weak.update(cx, |app, cx| {
                    if app.auth_report.as_ref() != Some(&report) {
                        app.auth_report = Some(report);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    fn start_kubeconfig_watcher(&mut self, cx: &mut Context<Self>) {
        if self.kubeconfig_task.is_some() {
            return;
        }
        let weak = cx.entity().downgrade();
        let task = cx.spawn(async move |_this, cx| {
            let mut last_stamp: Option<auth::FileStamp> = None;
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                let state = weak.update(cx, |app, _| {
                    if app.shutdown {
                        None
                    } else {
                        let settings = app.settings_manager.get_settings().kubernetes;
                        Some((
                            settings.auto_reload_kubeconfig,
                            settings.kubeconfig_path,
                            app.current_context.clone(),
                        ))
                    }
                });
                let Ok(Some((enabled, path, context))) = state else {
                    break;
                };
                let path_buf = auth::active_kubeconfig_path(&path);
                let stamp = path_buf.as_deref().and_then(auth::file_stamp);
                let stamp_changed = last_stamp != stamp;
                last_stamp = stamp.clone();
                let context_opt = if context.is_empty()
                    || context == "Loading..."
                    || context == "No Context"
                {
                    None
                } else {
                    Some(context)
                };
                let read_path = path.clone();
                let data = tokio::task::spawn_blocking(move || {
                    let explicit = (!read_path.trim().is_empty()).then_some(read_path.as_str());
                    let kubeconfig = crate::kubernetes::client::read_kubeconfig(explicit).ok()?;
                    let contexts =
                        crate::kubernetes::provider::build_context_infos(&kubeconfig);
                    let report = auth::inspect_kubeconfig(
                        &kubeconfig,
                        context_opt.as_deref(),
                        chrono::Utc::now().timestamp_millis(),
                    );
                    Some((contexts, report))
                })
                .await
                .ok()
                .flatten();
                if let Some((contexts, report)) = data {
                    let stamp_for_app = stamp.clone();
                    let _ = weak.update(cx, |app, cx| {
                        if app.shutdown {
                            return;
                        }
                        let report_changed = app.auth_report.as_ref() != Some(&report);
                        if report_changed {
                            app.auth_report = Some(report);
                        }
                        if stamp_changed {
                            app.kubeconfig_stamp = stamp_for_app;
                            let current_context = app.current_context.clone();
                            let current_still = current_context.is_empty()
                                || current_context == "Loading..."
                                || current_context == "No Context"
                                || contexts
                                    .iter()
                                    .any(|context| context.name == current_context);
                            if enabled {
                                app.available_contexts = contexts;
                                if !current_still {
                                    let message = format!(
                                        "Current context '{}' was removed from kubeconfig. Pick another cluster or update kubeconfig.",
                                        current_context
                                    );
                                    app.connection_status =
                                        ConnectionStatus::Error(message.clone());
                                    app.last_error = Some(message);
                                } else {
                                    app.notice = Some(
                                        "Kubeconfig changed — reloaded credentials".to_string(),
                                    );
                                    app.reconnect_credentials(cx);
                                }
                            } else {
                                app.available_contexts = contexts;
                            }
                        }
                        if report_changed || stamp_changed {
                            cx.notify();
                        }
                    });
                }
            }
        });
        self.kubeconfig_task = Some(task);
    }

    fn reconnect_current_context(&mut self, cx: &mut Context<Self>) {
        self.reconnect_credentials(cx);
    }

    fn reconnect_credentials(&mut self, cx: &mut Context<Self>) {
        let context_name = self.current_context.clone();
        if context_name.is_empty() || context_name == "Loading..." || context_name == "No Context" {
            return;
        }
        self.connection_status = ConnectionStatus::Connecting;
        let client = self.kube_client.clone();
        let settings = self.settings_manager.get_settings().kubernetes;
        let kubeconfig_path = (!settings.kubeconfig_path.trim().is_empty())
            .then_some(settings.kubeconfig_path.clone());
        let mut cx_async = cx.to_async();
        cx.notify();
        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                let result = client
                    .connect_with_context_and_path(&context_name, kubeconfig_path.as_deref())
                    .await;
                let namespaces = if result.is_ok() {
                    client.list_namespaces().await.ok()
                } else {
                    None
                };
                let _ = this.update(&mut cx_async, |app, cx| {
                    if app.shutdown || app.current_context != context_name {
                        return;
                    }
                    match result {
                        Ok(()) => {
                            app.connection_status = ConnectionStatus::Connected;
                            app.last_error = None;
                            if let Some(namespaces) = namespaces {
                                app.available_namespaces = namespaces;
                            }
                            if let Some(target) = app.selected_resource.clone() {
                                app.pending_focus = Some(target);
                            }
                            app.stop_watchers();
                            let active = app.active_view.clone();
                            match active {
                                ActiveView::Dashboard => {
                                    app.refresh_dashboard(cx);
                                    app.start_overview_watcher(cx);
                                    app.start_cluster_events_watcher(cx);
                                    app.start_ebpf_metrics_watcher(cx);
                                }
                                ActiveView::Resources(kind) => {
                                    app.refresh(cx);
                                    app.start_resource_watcher(kind, cx);
                                }
                                ActiveView::Logs(_) => {
                                    app.reload_logs(cx);
                                }
                                ActiveView::CiCd
                                | ActiveView::ObservabilityHub
                                | ActiveView::AgentOps
                                | ActiveView::DataPipelines
                                | ActiveView::LlmOps
                                | ActiveView::Plugins => {}
                                view @ (ActiveView::Accelerators
                                | ActiveView::Inference
                                | ActiveView::Training
                                | ActiveView::Data
                                | ActiveView::VirtualMachines) => {
                                    if let Some(kind) = view.extension_kind() {
                                        app.start_extension_watcher(kind, cx);
                                    }
                                }
                            }
                            app.start_observability_watcher(cx);
                            app.spawn_auth_refresh(cx);
                            cx.notify();
                        }
                        Err(error) => {
                            let msg = format!("Reconnect failed: {error:#}");
                            app.connection_status = ConnectionStatus::Error(msg.clone());
                            app.last_error = Some(msg);
                            cx.notify();
                        }
                    }
                });
            },
        )
        .detach();
    }

    fn toggle_pin_context(&mut self, context: String, cx: &mut Context<Self>) {
        let was_pinned = self
            .settings_manager
            .get_settings()
            .kubernetes
            .pinned_contexts
            .contains(&context);
        let target = context.clone();
        let _ = self.settings_manager.update_settings(move |settings| {
            if let Some(index) = settings
                .kubernetes
                .pinned_contexts
                .iter()
                .position(|name| name == &target)
            {
                settings.kubernetes.pinned_contexts.remove(index);
            } else {
                settings.kubernetes.pinned_contexts.push(target);
            }
        });
        self.notice = Some(if was_pinned {
            format!("Unpinned cluster '{context}'")
        } else {
            format!("Pinned cluster '{context}'")
        });
        cx.notify();
    }

    fn toggle_pin_namespace(&mut self, namespace: String, cx: &mut Context<Self>) {
        let was_pinned = self
            .settings_manager
            .get_settings()
            .kubernetes
            .pinned_namespaces
            .contains(&namespace);
        let target = namespace.clone();
        let _ = self.settings_manager.update_settings(move |settings| {
            if let Some(index) = settings
                .kubernetes
                .pinned_namespaces
                .iter()
                .position(|name| name == &target)
            {
                settings.kubernetes.pinned_namespaces.remove(index);
            } else {
                settings.kubernetes.pinned_namespaces.push(target);
            }
        });
        self.notice = Some(if was_pinned {
            format!("Unpinned namespace '{namespace}'")
        } else {
            format!("Pinned namespace '{namespace}'")
        });
        cx.notify();
    }

    // ------------------------------------------------------------------
    // ConfigMap/Secret key-value editor and container image updates
    // ------------------------------------------------------------------

    fn open_kv_editor(&mut self, resource: ResourceItem, cx: &mut Context<Self>) {
        if self.read_only_guard(cx) {
            return;
        }
        if !matches!(
            resource.kind,
            ResourceKind::ConfigMap | ResourceKind::Secret
        ) {
            self.last_error =
                Some("Key-value editing is available for ConfigMaps and Secrets.".to_string());
            cx.notify();
            return;
        }
        let is_secret = resource.kind == ResourceKind::Secret;
        let entries = data_for_resource(&resource);
        let original_keys: Vec<String> = entries.keys().cloned().collect();
        let id = self.next_overlay_id();
        self.overlay = Overlay::KeyValues(KvEditor {
            id,
            resource,
            is_secret,
            entries,
            original_keys,
            selected_key: None,
            is_busy: false,
            error: None,
            message: None,
        });
        cx.notify();
    }

    fn kv_commit_entry(&mut self, cx: &mut Context<Self>) {
        let key = self.kv_key_input.read(cx).value().trim().to_string();
        let value = self.kv_value_input.read(cx).value().to_string();
        let Overlay::KeyValues(editor) = &mut self.overlay else {
            return;
        };
        if key.is_empty() {
            editor.error = Some("Key cannot be empty.".to_string());
            cx.notify();
            return;
        }
        if key.chars().any(char::is_whitespace) {
            editor.error = Some("Keys cannot contain whitespace.".to_string());
            cx.notify();
            return;
        }
        editor.entries.insert(key.clone(), value);
        editor.selected_key = Some(key.clone());
        editor.error = None;
        editor.message = Some(format!("Staged key '{key}'. Click Apply Changes to save."));
        cx.notify();
    }

    fn kv_select_entry(&mut self, key: String, window: &mut Window, cx: &mut Context<Self>) {
        let value = match &mut self.overlay {
            Overlay::KeyValues(editor) => {
                editor.selected_key = Some(key.clone());
                editor.entries.get(&key).cloned().unwrap_or_default()
            }
            _ => return,
        };
        let key_input = self.kv_key_input.clone();
        key_input.update(cx, |state, cx| state.set_value(key.clone(), window, cx));
        let value_input = self.kv_value_input.clone();
        value_input.update(cx, |state, cx| state.set_value(value, window, cx));
        cx.notify();
    }

    fn kv_remove_selected(&mut self, cx: &mut Context<Self>) {
        let Overlay::KeyValues(editor) = &mut self.overlay else {
            return;
        };
        let Some(key) = editor.selected_key.take() else {
            editor.error = Some("Select a key row to remove it.".to_string());
            cx.notify();
            return;
        };
        editor.entries.remove(&key);
        editor.error = None;
        editor.message = Some(format!("Removed key '{key}'. Click Apply Changes to save."));
        cx.notify();
    }

    fn submit_kv_editor(&mut self, cx: &mut Context<Self>) {
        if self.read_only_guard(cx) {
            return;
        }
        // Auto-stage any in-progress edit in the key/value inputs so Save Keys
        // never silently discards changes when the user didn't click Add Key.
        let pending_key = self.kv_key_input.read(cx).value().trim().to_string();
        if !pending_key.is_empty() {
            let pending_val = self.kv_value_input.read(cx).value().to_string();
            if let Overlay::KeyValues(editor) = &mut self.overlay {
                if !editor.is_busy {
                    editor.entries.insert(pending_key.clone(), pending_val);
                    editor.selected_key = Some(pending_key);
                }
            }
        }
        let Overlay::KeyValues(editor) = &mut self.overlay else {
            return;
        };
        if editor.is_busy {
            return;
        }
        editor.is_busy = true;
        editor.error = None;
        editor.message = None;
        let id = editor.id;
        let resource = editor.resource.clone();
        let is_secret = editor.is_secret;
        let values = editor.entries.clone();
        let removed: Vec<String> = editor
            .original_keys
            .iter()
            .filter(|key| !editor.entries.contains_key(*key))
            .cloned()
            .collect();
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let mut cx_async = cx.to_async();
        cx.notify();

        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                let dry_run = client
                    .patch_config_data(
                        &resource.kind,
                        &resource.name,
                        resource.namespace.as_deref(),
                        is_secret,
                        &values,
                        &removed,
                        true,
                    )
                    .await;
                let _ = this.update(&mut cx_async, |app, cx| {
                    if app.context_generation != generation || app.overlay.id() != Some(id) {
                        return;
                    }
                    let unsupported = dry_run
                        .as_ref()
                        .err()
                        .map(|error| dry_run_unsupported(&format!("{error:#}")))
                        .unwrap_or(false);
                    if dry_run.is_ok() || unsupported {
                        let note = if unsupported {
                            " Server-side dry-run is not supported for this endpoint."
                        } else {
                            " The server-side dry run succeeded."
                        };
                        let message = format!(
                            "Apply {} key-value change(s) ({} keys total, {} removed) to {} '{}'?{}",
                            values.len(),
                            values.len(),
                            removed.len(),
                            resource.kind.display_name().trim_end_matches('s'),
                            resource.name,
                            note
                        );
                        app.open_command_confirm(
                            format!("Edit Keys · {}", resource.name),
                            message,
                            "Apply Keys".to_string(),
                            PendingCommand::ConfigData {
                                resource: resource.clone(),
                                is_secret,
                                values: values.clone(),
                                removed: removed.clone(),
                            },
                            cx,
                        );
                    } else {
                        if let Overlay::KeyValues(editor) = &mut app.overlay {
                            editor.is_busy = false;
                            editor.error = Some(
                                dry_run
                                    .err()
                                    .map(|error| format!("{error:#}"))
                                    .unwrap_or_default(),
                            );
                        }
                        cx.notify();
                    }
                });
            },
        )
        .detach();
    }

    fn open_image_editor(&mut self, resource: ResourceItem, cx: &mut Context<Self>) {
        if self.read_only_guard(cx) {
            return;
        }
        let containers = container_images(&resource);
        if containers.is_empty() {
            self.last_error = Some(format!(
                "No containers with images found on {} '{}'.",
                resource.kind.display_name().trim_end_matches('s'),
                resource.name
            ));
            cx.notify();
            return;
        }
        let id = self.next_overlay_id();
        self.overlay = Overlay::ImageUpdate(ImageEditor {
            id,
            resource,
            containers,
            selected: 0,
            is_busy: false,
            error: None,
            message: None,
        });
        cx.notify();
    }

    fn image_select_container(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let image = {
            let Overlay::ImageUpdate(editor) = &mut self.overlay else {
                return;
            };
            let Some(container) = editor.containers.get(index) else {
                return;
            };
            editor.selected = index;
            container.image.clone()
        };
        let input = self.image_input.clone();
        input.update(cx, |state, cx| state.set_value(image, window, cx));
        cx.notify();
    }

    fn submit_image_editor(&mut self, cx: &mut Context<Self>) {
        if self.read_only_guard(cx) {
            return;
        }
        let image = self.image_input.read(cx).value().trim().to_string();
        let Overlay::ImageUpdate(editor) = &mut self.overlay else {
            return;
        };
        if editor.is_busy {
            return;
        }
        if image.is_empty() {
            editor.error = Some("Enter a container image (for example nginx:1.27).".to_string());
            cx.notify();
            return;
        }
        let Some(container) = editor.containers.get(editor.selected).cloned() else {
            editor.error = Some("Select a container.".to_string());
            cx.notify();
            return;
        };
        if container.image == image {
            editor.error = Some("The new image is identical to the current image.".to_string());
            cx.notify();
            return;
        }
        editor.is_busy = true;
        editor.error = None;
        editor.message = None;
        let id = editor.id;
        let resource = editor.resource.clone();
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let mut cx_async = cx.to_async();
        cx.notify();

        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                let dry_run = client
                    .patch_container_image(
                        &resource.kind,
                        &resource.name,
                        resource.namespace.as_deref(),
                        &container.name,
                        &image,
                        true,
                    )
                    .await;
                let _ = this.update(&mut cx_async, |app, cx| {
                    if app.context_generation != generation || app.overlay.id() != Some(id) {
                        return;
                    }
                    let unsupported = dry_run
                        .as_ref()
                        .err()
                        .map(|error| dry_run_unsupported(&format!("{error:#}")))
                        .unwrap_or(false);
                    if dry_run.is_ok() || unsupported {
                        let message = format!(
                            "Update container '{}' image on {} '{}' from {} to {}?{}",
                            container.name,
                            resource.kind.display_name().trim_end_matches('s'),
                            resource.name,
                            container.image,
                            image,
                            if unsupported {
                                " Server-side dry-run is not supported for this endpoint."
                            } else {
                                " The server-side dry run succeeded."
                            }
                        );
                        app.open_command_confirm(
                            format!("Update Image · {}", resource.name),
                            message,
                            "Update Image".to_string(),
                            PendingCommand::ImageUpdate {
                                resource: resource.clone(),
                                container: container.name.clone(),
                                image: image.clone(),
                            },
                            cx,
                        );
                    } else {
                        if let Overlay::ImageUpdate(editor) = &mut app.overlay {
                            editor.is_busy = false;
                            editor.error = Some(
                                dry_run
                                    .err()
                                    .map(|error| format!("{error:#}"))
                                    .unwrap_or_default(),
                            );
                        }
                        cx.notify();
                    }
                });
            },
        )
        .detach();
    }

    fn render_overlay(&self, colors: &ThemeColors, cx: &mut Context<Self>) -> Option<AnyElement> {
        match &self.overlay {
            Overlay::None => None,
            Overlay::About => {
                let version = env!("CARGO_PKG_VERSION");
                let info_text = format!(
                    "KubeSpark {version} · {} / {} · Rust + GPUI",
                    std::env::consts::OS,
                    std::env::consts::ARCH
                );
                let link_chip = |id: &'static str,
                                 icon_path: &'static str,
                                 label: &'static str,
                                 fg: Rgba,
                                 bg: Rgba,
                                 url: &'static str| {
                    div()
                        .id(id)
                        .h(px(24.0))
                        .px_2p5()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .rounded(px(6.0))
                        .bg(bg)
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(fg)
                        .cursor(CursorStyle::PointingHand)
                        .on_click(move |_, _, cx| cx.open_url(url))
                        .child(icons::icon(icon_path, 12.0, fg))
                        .child(label)
                };
                let body = div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_3()
                    .w_full()
                    .p_5()
                    .rounded(px(8.0))
                    .bg(colors.bg_app)
                    .border_1()
                    .border_color(colors.border_subtle)
                    .child(
                        div()
                            .w(px(48.0))
                            .h(px(48.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(12.0))
                            .bg(colors.accent_subtle)
                            .border_1()
                            .border_color(Hsla::from(colors.accent).alpha(0.35))
                            .child(icons::icon(icons::DASHBOARD, 24.0, colors.accent)),
                    )
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.text_primary)
                            .child("KubeSpark"),
                    )
                    .child(
                        div()
                            .font_family(crate::theme::FONT_MONO)
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child(format!("Version {version} · MIT License")),
                    )
                    .child(
                        div()
                            .max_w(px(340.0))
                            .text_center()
                            .text_xs()
                            .text_color(colors.text_secondary)
                            .child("A fast, native Kubernetes desktop client built with Rust and GPUI. Zero agents in your cluster."),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .pt_1()
                            .child(link_chip(
                                "about-link-github",
                                icons::CODE,
                                "GitHub",
                                colors.text_secondary,
                                colors.bg_element,
                                "https://github.com/AnuragAmbuj/kubespark",
                            ))
                            .child(link_chip(
                                "about-link-docs",
                                icons::INFO,
                                "Docs",
                                colors.status_info,
                                Hsla::from(colors.status_info).alpha(0.14).into(),
                                "https://anuragambuj.github.io/kubespark/",
                            ))
                            .child(link_chip(
                                "about-link-releases",
                                icons::DOWNLOAD,
                                "Releases",
                                colors.status_ok,
                                colors.accent_subtle,
                                "https://github.com/AnuragAmbuj/kubespark/releases",
                            )),
                    );
                let footer = div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .w_full()
                    .child(ui_button_with_icon(
                        "about-copy-info",
                        icons::COPY,
                        "Copy System Info",
                        ButtonVariant::Ghost,
                        colors,
                        move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(info_text.clone()));
                        },
                    ))
                    .child(ui_button_with_icon(
                        "about-close",
                        icons::CLOSE,
                        "Close",
                        ButtonVariant::Secondary,
                        colors,
                        cx.listener(|this, _, _, cx| {
                            this.close_overlay();
                            cx.notify();
                        }),
                    ));
                Some(self.modal_shell(
                    icons::DASHBOARD,
                    "About KubeSpark".to_string(),
                    String::new(),
                    440.0,
                    None,
                    colors,
                    None,
                    body.into_any_element(),
                    footer,
                    cx.listener(|this, _, _, cx| {
                        this.close_overlay();
                        cx.notify();
                    }),
                ))
            }
            Overlay::Manifest(editor) => {
                let on_key = cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    if event.keystroke.key == "escape" {
                        this.close_overlay();
                        cx.notify();
                    }
                });
                let mut body_col = div().flex().flex_col().gap_2().flex_1().min_h_0().w_full();
                if let Some(owner) = &editor.gitops_owner {
                    let message = owner.drift_guard_message();
                    let mut banner = div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .p_3()
                        .rounded_md()
                        .bg(Hsla::from(colors.status_warning).alpha(0.14))
                        .border_1()
                        .border_color(Hsla::from(colors.status_warning).alpha(0.6))
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors.status_warning)
                                .child(message),
                        );
                    if !self.is_mutation_blocked() {
                        let owner = owner.clone();
                        let weak = cx.entity().downgrade();
                        banner = banner.child(ui_button_with_icon(
                            "drift-reconcile",
                            icons::REFRESH,
                            match owner.tool {
                                GitOpsTool::ArgoCD => "Hard Refresh",
                                GitOpsTool::Flux => "Reconcile now",
                            },
                            ButtonVariant::Secondary,
                            colors,
                            move |_, _window, cx| {
                                let owner = owner.clone();
                                let _ = weak.update(cx, |this, cx| {
                                    this.request_gitops_reconcile(owner, cx);
                                });
                            },
                        ));
                    }
                    body_col = body_col.child(banner);
                } else if self.is_mutation_blocked() {
                    body_col = body_col.child(
                        div()
                            .p_3()
                            .rounded_md()
                            .bg(colors.bg_element)
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child("Read-only mode enabled — applying and deleting are disabled."),
                    );
                }
                let body = body_col.child(
                    div().flex_1().min_h_0().w_full().on_key_down(on_key).child(
                        Editor::new(&self.manifest_input)
                            .h(px(380.0))
                            .w_full()
                            .bg(colors.bg_app)
                            .text_color(colors.text_primary)
                            .border_color(colors.border)
                            .font_family(crate::theme::FONT_MONO),
                    ),
                );
                let footer = div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child("⌘↵ to apply · Esc to close · Type for YAML suggestions"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .children(editor.can_delete.then(|| {
                                ui_button_with_icon(
                                    "manifest-delete",
                                    icons::TRASH,
                                    if editor.delete_armed {
                                        "Confirm Delete"
                                    } else {
                                        "Delete"
                                    },
                                    ButtonVariant::Danger,
                                    colors,
                                    cx.listener(|this, _, _, cx| {
                                        let armed = matches!(
                                            &this.overlay,
                                            Overlay::Manifest(editor) if editor.delete_armed
                                        );
                                        if armed {
                                            this.submit_manifest_delete(cx);
                                        } else if let Overlay::Manifest(editor) = &mut this.overlay
                                        {
                                            editor.delete_armed = true;
                                            editor.message = None;
                                            editor.error = None;
                                        }
                                        cx.notify();
                                    }),
                                )
                            }))
                            .child(ui_button_with_icon(
                                "manifest-close",
                                icons::CLOSE,
                                "Close",
                                ButtonVariant::Secondary,
                                colors,
                                cx.listener(|this, _, _, cx| {
                                    this.close_overlay();
                                    cx.notify();
                                }),
                            ))
                            .child(ui_button_with_icon(
                                "manifest-apply",
                                icons::CHECK,
                                if editor.is_busy {
                                    "Applying…"
                                } else {
                                    "Apply"
                                },
                                ButtonVariant::Primary,
                                colors,
                                cx.listener(|this, _, _, cx| this.submit_overlay(cx)),
                            )),
                    );
                Some(self.modal_shell(
                    icons::EDIT,
                    editor.title.clone(),
                    editor.subtitle.clone(),
                    820.0,
                    Some(560.0),
                    colors,
                    overlay_status(editor.message.as_deref(), editor.error.as_deref()),
                    body.into_any_element(),
                    footer,
                    cx.listener(|this, _, _, cx| {
                        this.close_overlay();
                        cx.notify();
                    }),
                ))
            }
            Overlay::Scale(editor) => {
                let on_key = cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    if event.keystroke.key == "escape" {
                        this.close_overlay();
                        cx.notify();
                    }
                });
                let body = div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w_full()
                    .on_key_down(on_key)
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child("Desired replicas"),
                    )
                    .child(
                        Input::new(&self.scale_input)
                            .id("overlay-scale-input")
                            .h(px(28.0))
                            .w_full()
                            .bg(colors.bg_app)
                            .text_color(colors.text_primary)
                            .border_color(colors.border),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_secondary)
                            .child(format!(
                                "{} · {}",
                                editor.resource.name,
                                editor
                                    .resource
                                    .namespace
                                    .clone()
                                    .unwrap_or_else(|| "cluster-scoped".to_string())
                            )),
                    );
                let footer = div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .w_full()
                    .child(ui_button_with_icon(
                        "scale-cancel",
                        icons::CLOSE,
                        "Cancel",
                        ButtonVariant::Secondary,
                        colors,
                        cx.listener(|this, _, _, cx| {
                            this.close_overlay();
                            cx.notify();
                        }),
                    ))
                    .child(ui_button_with_icon(
                        "scale-apply",
                        icons::SCALE,
                        if editor.is_busy {
                            "Scaling…"
                        } else {
                            "Scale"
                        },
                        ButtonVariant::Primary,
                        colors,
                        cx.listener(|this, _, _, cx| this.submit_overlay(cx)),
                    ));
                Some(self.modal_shell(
                    icons::SCALE,
                    format!("Scale {}", editor.resource.kind.display_name()),
                    "Pods are created or removed by the controller to match the requested count."
                        .to_string(),
                    460.0,
                    None,
                    colors,
                    overlay_status(editor.message.as_deref(), editor.error.as_deref()),
                    body.into_any_element(),
                    footer,
                    cx.listener(|this, _, _, cx| {
                        this.close_overlay();
                        cx.notify();
                    }),
                ))
            }
            Overlay::Exec(editor) => {
                let on_key = cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    if event.keystroke.key == "escape" {
                        this.close_overlay();
                        cx.notify();
                    }
                });
                let output_area = editor.output.as_ref().map(|output| {
                    div()
                        .id("exec-output")
                        .flex()
                        .flex_col()
                        .gap_1()
                        .w_full()
                        .max_h(px(260.0))
                        .p_3()
                        .rounded_md()
                        .bg(colors.bg_app)
                        .border_1()
                        .border_color(colors.border)
                        .overflow_y_scroll()
                        .font_family(crate::theme::FONT_MONO)
                        .text_xs()
                        .text_color(colors.text_secondary)
                        .child(format_exec_output(output))
                        .into_any_element()
                });
                let chips: Vec<AnyElement> = editor
                    .containers
                    .iter()
                    .enumerate()
                    .map(|(index, name)| {
                        let is_selected = editor.container.as_deref() == Some(name.as_str());
                        let selected_name = name.clone();
                        div()
                            .id(SharedString::from(format!("exec-container-{index}")))
                            .px_2p5()
                            .py_1()
                            .rounded_full()
                            .text_xs()
                            .cursor(CursorStyle::PointingHand)
                            .bg(if is_selected {
                                colors.accent_subtle
                            } else {
                                colors.bg_element
                            })
                            .text_color(if is_selected {
                                colors.accent
                            } else {
                                colors.text_secondary
                            })
                            .hover({
                                let hover = colors.bg_element_hover;
                                move |style| style.bg(hover)
                            })
                            .on_click(cx.listener(move |this, _, _window, cx| {
                                if let Overlay::Exec(editor) = &mut this.overlay {
                                    editor.container = Some(selected_name.clone());
                                }
                                cx.notify();
                            }))
                            .child(name.clone())
                            .into_any_element()
                    })
                    .collect();

                let body = div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .w_full()
                    .on_key_down(on_key)
                    .children(if chips.is_empty() {
                        None
                    } else {
                        Some(div().flex().items_center().gap_2().children(chips))
                    })
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child("Command (runs without a TTY; stdout and stderr are captured)"),
                    )
                    .child(
                        Input::new(&self.exec_input)
                            .id("overlay-exec-input")
                            .h(px(28.0))
                            .w_full()
                            .bg(colors.bg_app)
                            .text_color(colors.text_primary)
                            .border_color(colors.border),
                    )
                    .children(output_area);
                let footer = div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .w_full()
                    .child(ui_button_with_icon(
                        "exec-close",
                        icons::CLOSE,
                        "Close",
                        ButtonVariant::Secondary,
                        colors,
                        cx.listener(|this, _, _, cx| {
                            this.close_overlay();
                            cx.notify();
                        }),
                    ))
                    .child(ui_button_with_icon(
                        "exec-run",
                        icons::PLAY,
                        if editor.is_busy { "Running…" } else { "Run" },
                        ButtonVariant::Primary,
                        colors,
                        cx.listener(|this, _, _, cx| this.submit_overlay(cx)),
                    ));
                Some(
                    self.modal_shell(
                        icons::TERMINAL,
                        format!("Exec · {}", editor.resource.name),
                        editor
                            .resource
                            .namespace
                            .clone()
                            .unwrap_or_else(|| "default".to_string()),
                        560.0,
                        None,
                        colors,
                        overlay_status(None, editor.error.as_deref()),
                        body.into_any_element(),
                        footer,
                        cx.listener(|this, _, _, cx| {
                            this.close_overlay();
                            cx.notify();
                        }),
                    ),
                )
            }
            Overlay::PortForward(editor) => {
                let on_key = cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    if event.keystroke.key == "escape" {
                        this.close_overlay();
                        cx.notify();
                    }
                });
                let port_label = if editor.resource.kind == ResourceKind::Service {
                    "Service port (resolved to the pod's target port)"
                } else {
                    "Remote container port"
                };
                let mut body = div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .w_full()
                    .on_key_down(on_key)
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child(port_label),
                    )
                    .child(
                        Input::new(&self.port_input)
                            .id("overlay-port-input")
                            .h(px(28.0))
                            .w_full()
                            .bg(colors.bg_app)
                            .text_color(colors.text_primary)
                            .border_color(colors.border),
                    );
                if !self.port_forwards.is_empty() {
                    let rows: Vec<AnyElement> = self
                        .port_forwards
                        .iter()
                        .enumerate()
                        .map(|(index, session)| {
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .w_full()
                                .gap_3()
                                .py_1()
                                .text_xs()
                                .text_color(colors.text_secondary)
                                .child(format!(
                                    "localhost:{} → {}/{}:{}",
                                    session.local_port,
                                    session.namespace,
                                    session.pod,
                                    session.remote_port
                                ))
                                .child(
                                    div()
                                        .id(SharedString::from(format!("stop-forward-{index}")))
                                        .px_2()
                                        .py_1()
                                        .rounded_md()
                                        .text_color(colors.status_error)
                                        .cursor(CursorStyle::PointingHand)
                                        .hover({
                                            let hover = colors.bg_element_hover;
                                            move |style| style.bg(hover)
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.stop_port_forward(index);
                                            cx.notify();
                                        }))
                                        .child("Stop"),
                                )
                                .into_any_element()
                        })
                        .collect();
                    body = body.child(
                        div()
                            .flex()
                            .flex_col()
                            .w_full()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(colors.text_muted)
                                    .child("Active forwards"),
                            )
                            .children(rows),
                    );
                }
                let footer = div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .w_full()
                    .child(ui_button_with_icon(
                        "port-forward-close",
                        icons::CLOSE,
                        "Close",
                        ButtonVariant::Secondary,
                        colors,
                        cx.listener(|this, _, _, cx| {
                            this.close_overlay();
                            cx.notify();
                        }),
                    ))
                    .child(ui_button_with_icon(
                        "port-forward-start",
                        icons::PLAY,
                        if editor.is_busy {
                            "Starting…"
                        } else {
                            "Start Forward"
                        },
                        ButtonVariant::Primary,
                        colors,
                        cx.listener(|this, _, _, cx| this.submit_overlay(cx)),
                    ));
                Some(self.modal_shell(
                    icons::PORT_FORWARD,
                    format!("Port Forward · {}", editor.resource.name),
                    "Binds an ephemeral local port to the pod through the API server.".to_string(),
                    520.0,
                    None,
                    colors,
                    overlay_status(editor.message.as_deref(), editor.error.as_deref()),
                    body.into_any_element(),
                    footer,
                    cx.listener(|this, _, _, cx| {
                        this.close_overlay();
                        cx.notify();
                    }),
                ))
            }
            Overlay::Namespace(picker) => {
                let on_key = cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    if event.keystroke.key == "escape" {
                        this.close_overlay();
                        cx.notify();
                    }
                });

                let all_selected = picker.current.is_none();
                let mut rows: Vec<AnyElement> = Vec::with_capacity(picker.namespaces.len() + 1);
                rows.push(
                    div()
                        .id("namespace-row-all")
                        .flex()
                        .items_center()
                        .justify_between()
                        .px_2p5()
                        .py_2()
                        .rounded_md()
                        .text_sm()
                        .cursor(CursorStyle::PointingHand)
                        .text_color(if all_selected {
                            colors.accent
                        } else {
                            colors.text_primary
                        })
                        .when(all_selected, |element| element.bg(colors.accent_subtle))
                        .when(!all_selected, |element| {
                            let hover = colors.bg_element_hover;
                            element.hover(move |style| style.bg(hover))
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.select_namespace(None, cx);
                        }))
                        .child("All Namespaces")
                        .when(all_selected, |el| {
                            el.child(icons::icon(icons::CHECK, 14.0, colors.accent))
                        })
                        .into_any_element(),
                );

                let pinned_namespaces = self
                    .settings_manager
                    .get_settings()
                    .kubernetes
                    .pinned_namespaces;
                for (index, namespace) in picker.namespaces.iter().enumerate() {
                    let selected = picker.current.as_deref() == Some(namespace.as_str());
                    let pinned = pinned_namespaces.contains(namespace);
                    let target = namespace.clone();
                    let pin_target = namespace.clone();
                    rows.push(
                        div()
                            .id(SharedString::from(format!("namespace-row-{index}")))
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_2p5()
                            .py_2()
                            .rounded_md()
                            .text_sm()
                            .cursor(CursorStyle::PointingHand)
                            .text_color(if selected {
                                colors.accent
                            } else {
                                colors.text_primary
                            })
                            .when(selected, |element| element.bg(colors.accent_subtle))
                            .when(!selected, |element| {
                                let hover = colors.bg_element_hover;
                                element.hover(move |style| style.bg(hover))
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.select_namespace(Some(target.clone()), cx);
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(namespace.clone())
                                    .child(
                                        div()
                                            .id(SharedString::from(format!("pin-ns-{}", namespace)))
                                            .flex()
                                            .items_center()
                                            .px_1()
                                            .cursor(CursorStyle::PointingHand)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.toggle_pin_namespace(pin_target.clone(), cx);
                                            }))
                                            .child(icons::icon(
                                                if pinned {
                                                    icons::STAR_FILLED
                                                } else {
                                                    icons::STAR
                                                },
                                                13.0,
                                                if pinned {
                                                    colors.status_warning
                                                } else {
                                                    colors.text_muted
                                                },
                                            )),
                                    ),
                            )
                            .when(selected, |el| {
                                el.child(icons::icon(icons::CHECK, 14.0, colors.accent))
                            })
                            .into_any_element(),
                    );
                }

                let content = div()
                    .id("namespace-picker")
                    .track_focus(&picker.focus)
                    .on_key_down(on_key)
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .max_h(px(360.0))
                    .overflow_y_scroll()
                    .children(rows);

                let footer =
                    div()
                        .flex()
                        .items_center()
                        .justify_end()
                        .w_full()
                        .child(ui_button_with_icon(
                            "namespace-close",
                            icons::CLOSE,
                            "Close",
                            ButtonVariant::Secondary,
                            colors,
                            cx.listener(|this, _, _, cx| {
                                this.close_overlay();
                                cx.notify();
                            }),
                        ));

                Some(self.modal_shell(
                    icons::NAMESPACE,
                    "Switch Namespace".to_string(),
                    match &picker.current {
                        Some(namespace) => format!("Showing {namespace}"),
                        None => "Showing resources from every namespace".to_string(),
                    },
                    420.0,
                    None,
                    colors,
                    None,
                    content.into_any_element(),
                    footer,
                    cx.listener(|this, _, _, cx| {
                        this.close_overlay();
                        cx.notify();
                    }),
                ))
            }
            Overlay::Catalog(browser) => {
                let on_key = cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        let has_selection = matches!(
                            &this.overlay,
                            Overlay::Catalog(browser) if browser.selected.is_some()
                        );
                        if has_selection {
                            this.catalog_back(window, cx);
                        } else {
                            this.close_overlay();
                            cx.notify();
                        }
                    }
                });
                let catalog_query = self.catalog_input.read(cx).value().to_string();

                let hover_bg = colors.bg_element_hover;
                let mut body = div().flex().flex_col().gap_3().w_full().on_key_down(on_key);

                if let Some(selected) = &browser.selected {
                    let objects = browser.visible_objects(&catalog_query);
                    let total = selected.objects.len();
                    let rows: Vec<AnyElement> = objects
                        .iter()
                        .take(300)
                        .enumerate()
                        .map(|(index, object)| {
                            let target = object.clone();
                            div()
                                .id(SharedString::from(format!("catalog-object-{index}")))
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_3()
                                .px_2p5()
                                .py_2()
                                .rounded_md()
                                .cursor(CursorStyle::PointingHand)
                                .hover(move |style| style.bg(hover_bg))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_catalog_object(target.clone(), cx);
                                }))
                                .child(
                                    div()
                                        .flex_1()
                                        .truncate()
                                        .text_sm()
                                        .text_color(colors.text_primary)
                                        .child(object.qualified_name()),
                                )
                                .child(div().text_xs().text_color(colors.text_muted).child("Edit"))
                                .into_any_element()
                        })
                        .collect();

                    let mut hint = format!(
                        "{} · {}",
                        selected.api_type.api_version(),
                        if selected.api_type.namespaced {
                            selected
                                .namespace
                                .clone()
                                .unwrap_or_else(|| "all namespaces".to_string())
                        } else {
                            "cluster scoped".to_string()
                        }
                    );
                    if !objects.is_empty() {
                        hint.push_str(&format!(" · {} object(s)", objects.len()));
                        if objects.len() < total {
                            hint.push_str(&format!(" of {total}"));
                        }
                    }

                    let empty_message = if selected.is_loading {
                        "Loading objects…".to_string()
                    } else if let Some(error) = &selected.error {
                        error.clone()
                    } else if catalog_query.trim().is_empty() {
                        "This type has no objects in the current scope.".to_string()
                    } else {
                        "Nothing matches the current filter.".to_string()
                    };

                    let list = if rows.is_empty() {
                        div()
                            .py_6()
                            .flex()
                            .justify_center()
                            .text_sm()
                            .text_color(colors.text_muted)
                            .child(empty_message)
                            .into_any_element()
                    } else {
                        div()
                            .id("catalog-object-list")
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .max_h(px(420.0))
                            .overflow_y_scroll()
                            .children(rows)
                            .into_any_element()
                    };

                    body = body
                        .child(
                            Input::new(&self.catalog_input)
                                .id("catalog-search")
                                .h(px(28.0))
                                .w_full()
                                .bg(colors.bg_app)
                                .text_color(colors.text_primary)
                                .border_color(colors.border),
                        )
                        .child(div().text_xs().text_color(colors.text_muted).child(hint))
                        .child(list);
                } else {
                    let types = browser.visible_types(&catalog_query);
                    let total = browser.types.len();
                    let rows: Vec<AnyElement> = types
                        .iter()
                        .take(220)
                        .enumerate()
                        .map(|(index, api_type)| {
                            let target = api_type.clone();
                            let kind = api_type.kind.clone();
                            let group_line = if api_type.group.is_empty() {
                                format!("core/{} · {}", api_type.version, api_type.plural)
                            } else {
                                format!(
                                    "{}/{} · {}",
                                    api_type.group, api_type.version, api_type.plural
                                )
                            };
                            let scope = if api_type.namespaced {
                                "namespaced"
                            } else {
                                "cluster"
                            };
                            div()
                                .id(SharedString::from(format!("catalog-type-{index}")))
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_3()
                                .px_2p5()
                                .py_2()
                                .rounded_md()
                                .cursor(CursorStyle::PointingHand)
                                .hover(move |style| style.bg(hover_bg))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_catalog_type(target.clone(), window, cx);
                                }))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_0p5()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(colors.text_primary)
                                                .child(kind),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(colors.text_muted)
                                                .child(group_line),
                                        ),
                                )
                                .child(div().text_xs().text_color(colors.text_muted).child(scope))
                                .into_any_element()
                        })
                        .collect();

                    let empty_message = if browser.is_loading {
                        "Discovering API resources…".to_string()
                    } else if let Some(error) = &browser.error {
                        error.clone()
                    } else if total == 0 {
                        "The API server did not report any resource types.".to_string()
                    } else {
                        "Nothing matches the current filter.".to_string()
                    };

                    let list = if rows.is_empty() {
                        div()
                            .py_6()
                            .flex()
                            .justify_center()
                            .text_sm()
                            .text_color(colors.text_muted)
                            .child(empty_message)
                            .into_any_element()
                    } else {
                        div()
                            .id("catalog-type-list")
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .max_h(px(420.0))
                            .overflow_y_scroll()
                            .children(rows)
                            .into_any_element()
                    };

                    body = body
                        .child(
                            Input::new(&self.catalog_input)
                                .id("catalog-search")
                                .h(px(28.0))
                                .w_full()
                                .bg(colors.bg_app)
                                .text_color(colors.text_primary)
                                .border_color(colors.border),
                        )
                        .child(div().text_xs().text_color(colors.text_muted).child(format!(
                            "{total} resource types reported by the API server{}",
                            if types.len() > 220 {
                                " · showing the first 220, keep typing to narrow"
                            } else {
                                ""
                            }
                        )))
                        .child(list);
                }

                let footer = div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .when(browser.selected.is_some(), |element| {
                                element.child(ui_button_with_icon(
                                    "catalog-back",
                                    icons::CHEVRON_LEFT,
                                    "Back",
                                    ButtonVariant::Secondary,
                                    colors,
                                    cx.listener(|this, _, window, cx| {
                                        this.catalog_back(window, cx);
                                    }),
                                ))
                            })
                            .when(
                                browser.selected.is_none() && browser.error.is_some(),
                                |element| {
                                    element.child(ui_button_with_icon(
                                        "catalog-retry",
                                        icons::REFRESH,
                                        "Retry",
                                        ButtonVariant::Secondary,
                                        colors,
                                        cx.listener(|this, _, _, cx| {
                                            this.load_catalog_types(cx);
                                            cx.notify();
                                        }),
                                    ))
                                },
                            ),
                    )
                    .child(ui_button_with_icon(
                        "catalog-close",
                        icons::CLOSE,
                        "Close",
                        ButtonVariant::Secondary,
                        colors,
                        cx.listener(|this, _, _, cx| {
                            this.close_overlay();
                            cx.notify();
                        }),
                    ));

                let status = if let Some(selected) = &browser.selected {
                    overlay_status(
                        if selected.busy {
                            Some("Loading manifest…")
                        } else if selected.is_loading {
                            Some("Loading objects…")
                        } else {
                            None
                        },
                        selected.error.as_deref(),
                    )
                } else {
                    overlay_status(
                        if browser.is_loading {
                            Some("Discovering API resources…")
                        } else {
                            None
                        },
                        browser.error.as_deref(),
                    )
                };

                let subtitle = match &browser.selected {
                    Some(selected) => format!(
                        "{} · choose an object to edit its manifest",
                        selected.api_type.kind
                    ),
                    None => "Every resource type the cluster exposes, including custom resources."
                        .to_string(),
                };

                Some(self.modal_shell(
                    icons::CATALOG,
                    "API Catalog".to_string(),
                    subtitle,
                    720.0,
                    None,
                    colors,
                    status,
                    body.into_any_element(),
                    footer,
                    cx.listener(|this, _, _, cx| {
                        this.close_overlay();
                        cx.notify();
                    }),
                ))
            }
            Overlay::Palette(palette) => {
                let on_key = cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    match event.keystroke.key.as_str() {
                        "escape" => {
                            this.close_overlay();
                            cx.notify();
                        }
                        "up" => this.move_palette_selection(-1, cx),
                        "down" => this.move_palette_selection(1, cx),
                        _ => {}
                    }
                });
                let palette_query = self.palette_input.read(cx).value().to_string();
                let recent_queries = self.recent_palette_queries.clone();

                let hover_bg = colors.bg_element_hover;
                let visible = palette.visible(&palette_query);
                let rows: Vec<AnyElement> = visible
                    .iter()
                    .take(40)
                    .enumerate()
                    .map(|(index, entry)| {
                        let is_selected = index == palette.selected;
                        let action = entry.action.clone();
                        div()
                            .id(SharedString::from(format!("palette-row-{index}")))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .px_2p5()
                            .py_2()
                            .rounded_md()
                            .cursor(CursorStyle::PointingHand)
                            .when(is_selected, |element| element.bg(colors.bg_element_active))
                            .hover(move |style| style.bg(hover_bg))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.run_palette_action(action.clone(), cx);
                            }))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(colors.text_primary)
                                    .truncate()
                                    .child(entry.label.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(colors.text_muted)
                                    .child(entry.hint.clone()),
                            )
                            .into_any_element()
                    })
                    .collect();

                let empty_message = if palette_query.trim().is_empty() {
                    "Nothing to jump to yet. Connect to a cluster first.".to_string()
                } else {
                    format!("No command matches “{}”.", palette_query.trim())
                };

                let list = if rows.is_empty() {
                    div()
                        .py_6()
                        .flex()
                        .justify_center()
                        .text_sm()
                        .text_color(colors.text_muted)
                        .child(empty_message)
                        .into_any_element()
                } else {
                    div()
                        .id("palette-list")
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .max_h(px(360.0))
                        .overflow_y_scroll()
                        .children(rows)
                        .into_any_element()
                };

                let mut body = div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w_full()
                    .on_key_down(on_key)
                    .child(
                        Input::new(&self.palette_input)
                            .id("palette-search")
                            .h(px(28.0))
                            .w_full()
                            .bg(colors.bg_app)
                            .text_color(colors.text_primary)
                            .border_color(colors.border),
                    );
                if palette_query.trim().is_empty() && !recent_queries.is_empty() {
                    let chips: Vec<AnyElement> = recent_queries
                        .iter()
                        .take(5)
                        .map(|query| {
                            let query_value = query.clone();
                            let input = self.palette_input.clone();
                            div()
                                .id(SharedString::from(format!("palette-recent-{query}")))
                                .role(Role::Button)
                                .aria_label(format!("Recent search: {query}"))
                                .px_2()
                                .py_0p5()
                                .rounded_md()
                                .bg(colors.bg_element)
                                .text_xs()
                                .text_color(colors.text_secondary)
                                .cursor(CursorStyle::PointingHand)
                                .hover({
                                    let hover = colors.bg_element_hover;
                                    move |style| style.bg(hover)
                                })
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    input.update(cx, |state, cx| {
                                        state.set_value(query_value.clone(), window, cx)
                                    });
                                    if let Overlay::Palette(palette) = &mut this.overlay {
                                        palette.selected = 0;
                                    }
                                    cx.notify();
                                }))
                                .child(query.clone())
                                .into_any_element()
                        })
                        .collect();
                    body = body.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.text_muted)
                                    .child("Recent searches"),
                            )
                            .child(div().flex().flex_wrap().gap_1().children(chips)),
                    );
                }
                body = body.child(list);

                let result_count = visible.len();
                let footer = div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child(format!(
                                "{result_count} result{} · Scope: All · ↑↓ to move · ↵ to open · Esc to close",
                                if result_count == 1 { "" } else { "s" }
                            )),
                    )
                    .child(ui_button_with_icon(
                        "palette-close",
                        icons::CLOSE,
                        "Close",
                        ButtonVariant::Secondary,
                        colors,
                        cx.listener(|this, _, _, cx| {
                            this.close_overlay();
                            cx.notify();
                        }),
                    ));

                Some(self.modal_shell(
                    icons::SEARCH,
                    "Search".to_string(),
                    "Search all resources, views, namespaces and contexts.".to_string(),
                    560.0,
                    None,
                    colors,
                    None,
                    body.into_any_element(),
                    footer,
                    cx.listener(|this, _, _, cx| {
                        this.close_overlay();
                        cx.notify();
                    }),
                ))
            }
            Overlay::CloudConnect(dialog) => {
                let provider = dialog.provider;
                let mut body = div().flex().flex_col().gap_2().w_full();
                let mut provider_row = div().flex().items_center().gap_2();
                for option in CloudProvider::all() {
                    let selected = option == provider;
                    provider_row = provider_row.child(
                        div()
                            .id(SharedString::from(format!("cloud-provider-{:?}", option)))
                            .px_2p5()
                            .py_1p5()
                            .rounded_md()
                            .border_1()
                            .border_color(if selected {
                                colors.accent
                            } else {
                                colors.border
                            })
                            .bg(if selected {
                                colors.accent_subtle
                            } else {
                                colors.bg_app
                            })
                            .text_xs()
                            .text_color(if selected {
                                colors.text_primary
                            } else {
                                colors.text_secondary
                            })
                            .cursor(CursorStyle::PointingHand)
                            .on_click(cx.listener(move |this, _, _window, cx| {
                                if let Overlay::CloudConnect(dialog) = &mut this.overlay {
                                    dialog.provider = option;
                                    dialog.clusters.clear();
                                    dialog.selected_cluster = None;
                                    dialog.error = None;
                                    dialog.message = None;
                                }
                                cx.notify();
                            }))
                            .child(option.label()),
                    );
                }
                body = body.child(provider_row);
                if provider == CloudProvider::AwsEks || provider == CloudProvider::Gke {
                    body = body.child(
                        Input::new(&self.cloud_region_input)
                            .id("cloud-region")
                            .h(px(28.0))
                            .w_full()
                            .bg(colors.bg_app)
                            .text_color(colors.text_primary)
                            .border_color(colors.border),
                    );
                }
                if provider == CloudProvider::AwsEks {
                    body = body.child(
                        Input::new(&self.cloud_profile_input)
                            .id("cloud-profile")
                            .h(px(28.0))
                            .w_full()
                            .bg(colors.bg_app)
                            .text_color(colors.text_primary)
                            .border_color(colors.border),
                    );
                }
                if provider == CloudProvider::Gke {
                    body = body.child(
                        Input::new(&self.cloud_project_input)
                            .id("cloud-project")
                            .h(px(28.0))
                            .w_full()
                            .bg(colors.bg_app)
                            .text_color(colors.text_primary)
                            .border_color(colors.border),
                    );
                }
                if provider == CloudProvider::Aks {
                    body = body
                        .child(
                            Input::new(&self.cloud_resource_group_input)
                                .id("cloud-resource-group")
                                .h(px(28.0))
                                .w_full()
                                .bg(colors.bg_app)
                                .text_color(colors.text_primary)
                                .border_color(colors.border),
                        )
                        .child(div().text_xs().text_color(colors.text_muted).child(
                            "AKS clusters are listed using your current Azure subscription.",
                        ));
                }
                let cluster_input = div().flex().items_center().gap_2().child(
                    Input::new(&self.cloud_cluster_input)
                        .id("cloud-cluster-name")
                        .h(px(28.0))
                        .w_full()
                        .bg(colors.bg_app)
                        .text_color(colors.text_primary)
                        .border_color(colors.border),
                );
                body = body.child(cluster_input).child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors.text_muted)
                                .child("Choose a listed cluster or enter its exact name."),
                        )
                        .child(ui_button_with_icon(
                            "cloud-list-clusters",
                            icons::REFRESH,
                            if dialog.is_loading {
                                "Listing…"
                            } else {
                                "List clusters"
                            },
                            ButtonVariant::Secondary,
                            colors,
                            cx.listener(|this, _, _, cx| this.load_cloud_clusters(cx)),
                        )),
                );
                if !dialog.clusters.is_empty() {
                    let selected_cluster = dialog.selected_cluster.clone();
                    let rows: Vec<AnyElement> = dialog
                        .clusters
                        .iter()
                        .enumerate()
                        .map(|(index, cluster)| {
                            let name = cluster.name.clone();
                            let is_selected = selected_cluster.as_deref() == Some(name.as_str());
                            div()
                                .id(SharedString::from(format!("cloud-cluster-{index}")))
                                .flex()
                                .items_center()
                                .justify_between()
                                .px_2p5()
                                .py_2()
                                .rounded_md()
                                .cursor(CursorStyle::PointingHand)
                                .when(is_selected, |el| el.bg(colors.accent_subtle))
                                .when(!is_selected, |el| {
                                    let hover = colors.bg_element_hover;
                                    el.hover(move |s| s.bg(hover))
                                })
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    if let Overlay::CloudConnect(dialog) = &mut this.overlay {
                                        dialog.selected_cluster = Some(name.clone());
                                        let input = this.cloud_cluster_input.clone();
                                        input.update(cx, |state, cx| {
                                            state.set_value(name.clone(), window, cx)
                                        });
                                    }
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_0p5()
                                        .child(
                                            div()
                                                .text_sm()
                                                .text_color(colors.text_primary)
                                                .child(cluster.name.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(colors.text_muted)
                                                .child(cluster.detail()),
                                        ),
                                )
                                .when(is_selected, |el| {
                                    el.child(icons::icon(icons::CHECK, 14.0, colors.accent))
                                })
                                .into_any_element()
                        })
                        .collect();
                    body = body.child(
                        div()
                            .id("cloud-cluster-list")
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .max_h(px(180.0))
                            .overflow_y_scroll()
                            .children(rows),
                    );
                }
                body = body.child(
                    div()
                        .mt_2()
                        .pt_2p5()
                        .border_t_1()
                        .border_color(colors.border)
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors.text_secondary)
                                .child("Or connect an existing kubeconfig (local, other cloud, or custom path)"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    Input::new(&self.settings_kubeconfig_input)
                                        .id("cloud-kubeconfig-path")
                                        .h(px(28.0))
                                        .w_full()
                                        .bg(colors.bg_app)
                                        .text_color(colors.text_primary)
                                        .border_color(colors.border),
                                )
                                .child(ui_button_with_icon(
                                    "cloud-use-kubeconfig",
                                    icons::CONFIG,
                                    "Use kubeconfig",
                                    ButtonVariant::Secondary,
                                    colors,
                                    cx.listener(|this, _, _, cx| this.connect_from_kubeconfig(cx)),
                                )),
                        ),
                );
                let cli_note = format!("Requires {} installed, authenticated, and available in PATH. Kubeconfig paths support ~ expansion; leave empty to use KUBECONFIG or ~/.kube/config.", provider.cli_label());
                body = body.child(
                    div()
                        .text_xs()
                        .text_color(colors.text_muted)
                        .child(cli_note),
                );
                let footer = div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .child(ui_button_with_icon(
                        "cloud-connect-cancel",
                        icons::CLOSE,
                        "Cancel",
                        ButtonVariant::Secondary,
                        colors,
                        cx.listener(|this, _, _, cx| {
                            this.close_overlay();
                            cx.notify();
                        }),
                    ))
                    .child(ui_button_with_icon(
                        "cloud-connect-import",
                        icons::CLOUD,
                        if dialog.is_busy {
                            "Connecting…"
                        } else {
                            "Connect"
                        },
                        ButtonVariant::Primary,
                        colors,
                        cx.listener(|this, _, _, cx| this.import_cloud_cluster(cx)),
                    ));
                let status = overlay_status(dialog.message.as_deref(), dialog.error.as_deref());
                Some(self.modal_shell(
                    icons::CLOUD,
                    "Connect Cluster".to_string(),
                    "Add a cloud cluster to kubeconfig, then connect with its native exec credential plugin.".to_string(),
                    560.0,
                    None,
                    colors,
                    status,
                    body.into_any_element(),
                    footer,
                    cx.listener(|this, _, _, cx| { this.close_overlay(); cx.notify(); }),
                ))
            }
            Overlay::Confirm(dialog) => {
                let on_key = cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    if event.keystroke.key == "escape" {
                        this.close_overlay();
                        cx.notify();
                    } else if event.keystroke.key == "enter" {
                        this.submit_overlay(cx);
                    }
                });
                let body = div()
                    .id("confirm-body")
                    .track_focus(&self.overlay_focus)
                    .on_key_down(on_key)
                    .flex()
                    .flex_col()
                    .gap_3()
                    .w_full()
                    .child(
                        div()
                            .text_sm()
                            .text_color(colors.text_secondary)
                            .child(dialog.message.clone()),
                    );
                let footer = div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .w_full()
                    .child(ui_button_with_icon(
                        "confirm-cancel",
                        icons::CLOSE,
                        "Cancel",
                        ButtonVariant::Secondary,
                        colors,
                        cx.listener(|this, _, _, cx| {
                            this.close_overlay();
                            cx.notify();
                        }),
                    ))
                    .child(ui_button_with_icon(
                        "confirm-run",
                        icons::ALERT,
                        if dialog.is_busy {
                            "Working…".to_string()
                        } else {
                            dialog.confirm_label.clone()
                        },
                        ButtonVariant::Danger,
                        colors,
                        cx.listener(|this, _, _, cx| this.submit_overlay(cx)),
                    ));
                Some(self.modal_shell(
                    icons::ALERT,
                    dialog.title.clone(),
                    "This operation changes live cluster state.".to_string(),
                    520.0,
                    None,
                    colors,
                    overlay_status(None, dialog.error.as_deref()),
                    body.into_any_element(),
                    footer,
                    cx.listener(|this, _, _, cx| {
                        this.close_overlay();
                        cx.notify();
                    }),
                ))
            }
            Overlay::SmokeTest(panel) => {
                let mut body = div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .w_full()
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child(panel.status.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(ui_button_with_icon(
                                "smoke-cycle-model",
                                icons::REFRESH,
                                if panel.models.is_empty() {
                                    "Model: default"
                                } else {
                                    "Model"
                                },
                                ButtonVariant::Secondary,
                                colors,
                                cx.listener(|this, _, _, cx| this.cycle_smoke_model(cx)),
                            ))
                            .child(
                                div().text_sm().text_color(colors.text_primary).child(
                                    panel
                                        .models
                                        .get(panel.selected_model)
                                        .cloned()
                                        .or_else(|| panel.workload.model.clone())
                                        .unwrap_or_else(|| "default".to_string()),
                                ),
                            )
                            .child(ui_button_with_icon(
                                "smoke-toggle-mode",
                                icons::INFERENCE,
                                if panel.mode_chat {
                                    "Chat Completions"
                                } else {
                                    "Embeddings"
                                },
                                ButtonVariant::Secondary,
                                colors,
                                cx.listener(|this, _, _, cx| this.toggle_smoke_mode(cx)),
                            )),
                    )
                    .child(
                        Input::new(&self.smoke_prompt_input)
                            .id("smoke-test-prompt")
                            .h(px(28.0))
                            .w_full()
                            .bg(colors.bg_app)
                            .text_color(colors.text_primary)
                            .border_color(colors.border),
                    );
                if let Some(result) = &panel.result {
                    body = body.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .p_3()
                            .rounded_md()
                            .bg(colors.bg_element)
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(colors.text_primary)
                                    .child(format!(
                                        "TTFT {} · TPOT {} · {} tokens · total {:.0}ms",
                                        result
                                            .ttft_ms
                                            .map(|v| format!("{v:.0}ms"))
                                            .unwrap_or_else(|| "—".into()),
                                        result
                                            .tpot_ms
                                            .map(|v| format!("{v:.0}ms"))
                                            .unwrap_or_else(|| "—".into()),
                                        result.tokens,
                                        result.total_ms
                                    )),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(colors.text_secondary)
                                    .child(result.output_preview.clone()),
                            ),
                    );
                }
                let footer = div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .w_full()
                    .child(ui_button_with_icon(
                        "smoke-close",
                        icons::CLOSE,
                        "Close",
                        ButtonVariant::Secondary,
                        colors,
                        cx.listener(|this, _, _, cx| {
                            this.close_overlay();
                            cx.notify();
                        }),
                    ))
                    .child(ui_button_with_icon(
                        "smoke-run",
                        icons::ACTIVITY,
                        if panel.is_busy {
                            "Running…"
                        } else {
                            "Run Smoke Test"
                        },
                        ButtonVariant::Primary,
                        colors,
                        cx.listener(|this, _, _, cx| this.run_smoke_test(cx)),
                    ));
                Some(self.modal_shell(
                    icons::ACTIVITY,
                    format!("Smoke Test · {}", panel.workload.pod),
                    format!(
                            "{} · {} · local port-forward 127.0.0.1:{} → pod:{}",
                            panel.workload.namespace,
                            panel.workload.engine.label(),
                            panel
                                .session
                                .as_ref()
                                .map(|s| s.guard.local_port())
                                .unwrap_or(0),
                            panel.workload.api_port
                        ),
                    620.0,
                    None,
                    colors,
                    overlay_status(Some(&panel.status), panel.error.as_deref()),
                    body.into_any_element(),
                    footer,
                    cx.listener(|this, _, _, cx| {
                        this.close_overlay();
                        cx.notify();
                    }),
                ))
            }
            Overlay::RankLogs(panel) => {
                let errors_only = panel.errors_only;
                let matching_workers: Vec<_> = panel
                    .worker_lines
                    .iter()
                    .filter(|(_, _, line)| {
                        !errors_only
                            || crate::modules::training::rank_logs::line_matches_error_filter(line)
                    })
                    .collect();
                let start = matching_workers.len().saturating_sub(600);
                let worker_text = matching_workers[start..]
                    .iter()
                    .map(|(rank, pod, line)| {
                        format!(
                            "[rank-{rank} | {}] {line}",
                            crate::modules::training::rank_logs::pod_short_name(pod)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                let coordinator_text = panel
                    .coordinator_lines
                    .iter()
                    .rev()
                    .take(600)
                    .rev()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("\n");
                let body = div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w_full()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(colors.text_muted)
                                    .child(panel.status.clone()),
                            )
                            .child(ui_button_with_icon(
                                "rank-logs-filter",
                                icons::ALERT,
                                if panel.errors_only {
                                    "Errors only"
                                } else {
                                    "All lines"
                                },
                                ButtonVariant::Secondary,
                                colors,
                                cx.listener(|this, _, _, cx| {
                                    if let Overlay::RankLogs(panel) = &mut this.overlay {
                                        panel.errors_only = !panel.errors_only;
                                    }
                                    cx.notify();
                                }),
                            )),
                    )
                    .when_some(panel.banner.clone(), |body, banner| {
                        body.child(
                            div()
                                .text_xs()
                                .text_color(colors.status_warning)
                                .child(banner),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .gap_3()
                            .w_full()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(colors.text_primary)
                                            .child(format!(
                                                "Coordinator {}",
                                                panel
                                                    .coordinator_pod
                                                    .clone()
                                                    .unwrap_or_else(|| "—".into())
                                            )),
                                    )
                                    .child(
                                        div()
                                            .id("rank-logs-coordinator")
                                            .p_2()
                                            .h(px(320.0))
                                            .overflow_y_scroll()
                                            .rounded_md()
                                            .bg(colors.bg_app)
                                            .font_family(crate::theme::FONT_MONO)
                                            .text_xs()
                                            .text_color(colors.text_secondary)
                                            .child(if coordinator_text.is_empty() {
                                                "(no logs)".to_string()
                                            } else {
                                                coordinator_text
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(colors.text_primary)
                                            .child("Workers (errors multiplexer)"),
                                    )
                                    .child(
                                        div()
                                            .id("rank-logs-workers")
                                            .p_2()
                                            .h(px(320.0))
                                            .overflow_y_scroll()
                                            .rounded_md()
                                            .bg(colors.bg_app)
                                            .font_family(crate::theme::FONT_MONO)
                                            .text_xs()
                                            .text_color(colors.text_secondary)
                                            .child(if worker_text.is_empty() {
                                                "(no matching lines)".to_string()
                                            } else {
                                                worker_text
                                            }),
                                    ),
                            ),
                    );
                let footer =
                    div()
                        .flex()
                        .items_center()
                        .justify_end()
                        .w_full()
                        .child(ui_button_with_icon(
                            "rank-logs-close",
                            icons::CLOSE,
                            "Close",
                            ButtonVariant::Secondary,
                            colors,
                            cx.listener(|this, _, _, cx| {
                                this.close_overlay();
                                cx.notify();
                            }),
                        ));
                Some(self.modal_shell(
                    icons::LOGS,
                    format!("Rank Logs · {}", panel.group.job_name),
                    format!(
                        "{} · {}/{}",
                        panel.group.framework.label(),
                        panel.group.namespace,
                        panel.group.job_name
                    ),
                    1000.0,
                    None,
                    colors,
                    overlay_status(None, panel.error.as_deref()),
                    body.into_any_element(),
                    footer,
                    cx.listener(|this, _, _, cx| {
                        this.close_overlay();
                        cx.notify();
                    }),
                ))
            }
            Overlay::SerialConsole(panel) => {
                let text = panel.lines.join("\n");
                let body = div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w_full()
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child(panel.status.clone()),
                    )
                    .child(
                        div()
                            .id("serial-console-scroll")
                            .p_3()
                            .h(px(360.0))
                            .overflow_y_scroll()
                            .rounded_md()
                            .bg(colors.bg_app)
                            .border_1()
                            .border_color(colors.border)
                            .font_family(crate::theme::FONT_MONO)
                            .text_xs()
                            .text_color(colors.text_primary)
                            .child(if text.is_empty() {
                                "Waiting for serial console output…".to_string()
                            } else {
                                text
                            }),
                    );
                let footer =
                    div()
                        .flex()
                        .items_center()
                        .justify_end()
                        .w_full()
                        .child(ui_button_with_icon(
                            "serial-close",
                            icons::CLOSE,
                            "Close Console",
                            ButtonVariant::Secondary,
                            colors,
                            cx.listener(|this, _, _, cx| {
                                this.close_overlay();
                                cx.notify();
                            }),
                        ));
                Some(self.modal_shell(
                    icons::TERMINAL,
                    format!("Serial Console · {}", panel.vm_name),
                    panel.namespace.clone(),
                    760.0,
                    None,
                    colors,
                    overlay_status(Some(&panel.status), panel.error.as_deref()),
                    body.into_any_element(),
                    footer,
                    cx.listener(|this, _, _, cx| {
                        this.close_overlay();
                        cx.notify();
                    }),
                ))
            }
            Overlay::VncBridge(panel) => {
                let url = panel.url.clone();
                let copy_url = url.clone();
                let has_error = panel.error.is_some();
                let (badge_icon, badge_label, badge_fg, badge_bg): (&str, &str, Rgba, Hsla) =
                    if has_error {
                        (
                            icons::ALERT,
                            "RFB Error",
                            colors.status_error,
                            Hsla::from(colors.status_error).alpha(0.14),
                        )
                    } else if url.is_some() {
                        (
                            icons::CHECK,
                            "Loopback RFB Bridge Active",
                            colors.status_ok,
                            Hsla::from(colors.accent_subtle),
                        )
                    } else {
                        (
                            icons::REFRESH,
                            "Connecting…",
                            colors.status_info,
                            Hsla::from(colors.status_info).alpha(0.14),
                        )
                    };
                let body = div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .w_full()
                    .child(
                        div()
                            .font_family(crate::theme::FONT_MONO)
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child(format!(
                                "VM / {} · namespace: {}",
                                panel.vm_name, panel.namespace
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2p5()
                            .p_3()
                            .rounded(px(8.0))
                            .bg(colors.bg_panel)
                            .border_1()
                            .border_color(colors.border_subtle)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_1p5()
                                            .px_2()
                                            .py_0p5()
                                            .rounded(px(6.0))
                                            .bg(badge_bg)
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(badge_fg)
                                            .child(icons::icon(badge_icon, 12.0, badge_fg))
                                            .child(badge_label),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .px_3()
                                    .py_2()
                                    .rounded(px(6.0))
                                    .bg(colors.bg_app)
                                    .border_1()
                                    .border_color(colors.border_subtle)
                                    .child(
                                        div()
                                            .font_family(crate::theme::FONT_MONO)
                                            .text_xs()
                                            .text_color(colors.status_ok)
                                            .truncate()
                                            .child(
                                                url.clone().unwrap_or_else(|| {
                                                    "Starting local VNC bridge…".to_string()
                                                }),
                                            ),
                                    )
                                    .when_some(copy_url, |el, value| {
                                        el.child(
                                            div()
                                                .id("vnc-copy-url")
                                                .p_1()
                                                .rounded(px(4.0))
                                                .cursor(CursorStyle::PointingHand)
                                                .hover({
                                                    let hover = colors.bg_element_hover;
                                                    move |s| s.bg(hover)
                                                })
                                                .on_click(move |_, _, cx| {
                                                    cx.write_to_clipboard(
                                                        ClipboardItem::new_string(value.clone()),
                                                    );
                                                })
                                                .child(icons::icon(
                                                    icons::COPY,
                                                    13.0,
                                                    colors.text_muted,
                                                )),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(colors.text_muted)
                                    .child("Bound to localhost only (127.0.0.1). Automatically torn down when this dialog closes or on window exit."),
                            ),
                    );
                let mut footer = div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .w_full()
                    .child(ui_button_with_icon(
                        "vnc-close",
                        icons::STOP,
                        "Close Tunnel",
                        ButtonVariant::Destructive,
                        colors,
                        cx.listener(|this, _, _, cx| {
                            this.close_overlay();
                            cx.notify();
                        }),
                    ));
                if let Some(url) = url {
                    footer = footer.child(ui_button_with_icon(
                        "vnc-open-system",
                        icons::VIRTUAL_MACHINE,
                        "Open in VNC Viewer",
                        ButtonVariant::Primary,
                        colors,
                        move |_, _, cx| cx.open_url(&url),
                    ));
                }
                Some(self.modal_shell(
                    icons::VIRTUAL_MACHINE,
                    "KubeVirt VNC Bridge (RFB)".to_string(),
                    String::new(),
                    460.0,
                    None,
                    colors,
                    overlay_status(None, panel.error.as_deref()),
                    body.into_any_element(),
                    footer,
                    cx.listener(|this, _, _, cx| {
                        this.close_overlay();
                        cx.notify();
                    }),
                ))
            }
            Overlay::KeyValues(editor) => {
                let keys = editor.entries.keys().cloned().collect::<Vec<_>>();
                let selected_key = editor.selected_key.clone();
                let is_secret = editor.is_secret;
                let mut key_list = div().flex().flex_col().gap_0p5().w_full();
                if keys.is_empty() {
                    key_list = key_list.child(
                        div()
                            .p_2p5()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child("No keys yet"),
                    );
                }
                for key in keys {
                    let is_selected = selected_key.as_deref() == Some(key.as_str());
                    let key_for_click = key.clone();
                    key_list = key_list.child(
                        div()
                            .id(SharedString::from(format!("kv-row-{key}")))
                            .px_2p5()
                            .py_1p5()
                            .rounded(px(6.0))
                            .bg(if is_selected {
                                colors.accent_subtle
                            } else {
                                colors.bg_panel
                            })
                            .text_color(if is_selected {
                                colors.accent
                            } else {
                                colors.text_secondary
                            })
                            .font_family(crate::theme::FONT_MONO)
                            .font_weight(if is_selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_xs()
                            .truncate()
                            .cursor(CursorStyle::PointingHand)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.kv_select_entry(key_for_click.clone(), window, cx);
                            }))
                            .child(key),
                    );
                }
                let kind_label = if is_secret {
                    "Secret · Decoded"
                } else {
                    "ConfigMap · Plain"
                };
                let (kind_fg, kind_bg, kind_icon): (Rgba, Hsla, &str) = if is_secret {
                    (
                        colors.status_warning,
                        Hsla::from(colors.status_warning).alpha(0.14),
                        icons::SECRET,
                    )
                } else {
                    (
                        colors.status_info,
                        Hsla::from(colors.status_info).alpha(0.14),
                        icons::CONFIG,
                    )
                };
                let body = div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .w_full()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_1()
                                            .px_2()
                                            .py_0p5()
                                            .rounded(px(6.0))
                                            .bg(kind_bg)
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(kind_fg)
                                            .child(icons::icon(kind_icon, 11.0, kind_fg))
                                            .child(kind_label),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_1()
                                            .px_2()
                                            .py_0p5()
                                            .rounded(px(6.0))
                                            .bg(colors.bg_element)
                                            .text_xs()
                                            .text_color(colors.text_secondary)
                                            .child(icons::icon(
                                                icons::CONFIG,
                                                11.0,
                                                colors.text_muted,
                                            ))
                                            .child(format!("{} keys", editor.entries.len())),
                                    ),
                            )
                            .child(ui_button_with_icon(
                                "kv-stage-entry",
                                icons::PLUS,
                                "Add Key",
                                ButtonVariant::Secondary,
                                colors,
                                cx.listener(|this, _, _, cx| this.kv_commit_entry(cx)),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_stretch()
                            .gap_3()
                            .w_full()
                            .min_h(px(210.0))
                            .child(
                                div()
                                    .id("kv-entry-list")
                                    .w(px(190.0))
                                    .flex_none()
                                    .max_h(px(240.0))
                                    .overflow_y_scroll()
                                    .p_1p5()
                                    .rounded(px(8.0))
                                    .bg(colors.bg_panel)
                                    .border_1()
                                    .border_color(colors.border_subtle)
                                    .child(key_list),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .p_3()
                                    .rounded(px(8.0))
                                    .bg(colors.bg_panel)
                                    .border_1()
                                    .border_color(colors.border_subtle)
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .font_family(crate::theme::FONT_MONO)
                                                    .text_xs()
                                                    .text_color(colors.text_secondary)
                                                    .truncate()
                                                    .child(match &selected_key {
                                                        Some(k) if is_secret => {
                                                            format!("{k} (decoded UTF-8)")
                                                        }
                                                        Some(k) => k.clone(),
                                                        None => "New or selected key".to_string(),
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .id("kv-remove-entry")
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(colors.status_error)
                                                    .cursor(CursorStyle::PointingHand)
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.kv_remove_selected(cx);
                                                    }))
                                                    .child("Remove Key"),
                                            ),
                                    )
                                    .child(
                                        Input::new(&self.kv_key_input)
                                            .id("kv-key-input")
                                            .h(px(28.0))
                                            .w_full()
                                            .bg(colors.bg_app)
                                            .text_color(colors.text_primary)
                                            .border_color(colors.border_subtle),
                                    )
                                    .child(
                                        Input::new(&self.kv_value_input)
                                            .id("kv-value-input")
                                            .h(px(28.0))
                                            .w_full()
                                            .bg(colors.bg_app)
                                            .text_color(colors.text_primary)
                                            .border_color(colors.border_subtle),
                                    )
                                    .child(div().flex_1())
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(colors.text_muted)
                                            .child(if is_secret {
                                                "Omitted from local DVR snapshots · Base64 encoded on save"
                                            } else {
                                                "Saved as plain strings · Server-side dry run on save"
                                            }),
                                    ),
                            ),
                    );
                let footer = div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .w_full()
                    .child(ui_button_with_icon(
                        "kv-cancel",
                        icons::CLOSE,
                        "Cancel",
                        ButtonVariant::Secondary,
                        colors,
                        cx.listener(|this, _, _, cx| {
                            this.close_overlay();
                            cx.notify();
                        }),
                    ))
                    .child(ui_button_with_icon(
                        "kv-apply",
                        icons::CHECK,
                        if editor.is_busy {
                            "Previewing…".to_string()
                        } else {
                            "Save Keys (Dry-Run)".to_string()
                        },
                        ButtonVariant::Primary,
                        colors,
                        cx.listener(|this, _, _, cx| this.submit_kv_editor(cx)),
                    ));
                Some(self.modal_shell(
                    kind_icon,
                    format!(
                        "Edit Keys · {}/{}",
                        if is_secret { "secret" } else { "configmap" },
                        editor.resource.name
                    ),
                    String::new(),
                    640.0,
                    None,
                    colors,
                    overlay_status(editor.message.as_deref(), editor.error.as_deref()),
                    body.into_any_element(),
                    footer,
                    cx.listener(|this, _, _, cx| {
                        this.close_overlay();
                        cx.notify();
                    }),
                ))
            }
            Overlay::ImageUpdate(editor) => {
                let containers = editor.containers.clone();
                let selected = editor.selected;
                let current_image = containers
                    .get(selected)
                    .map(|c| c.image.clone())
                    .unwrap_or_default();
                let mut tab_strip = div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .p_1()
                    .rounded(px(6.0))
                    .bg(colors.bg_app)
                    .border_1()
                    .border_color(colors.border_subtle);
                for (index, container) in containers.iter().enumerate() {
                    let is_selected = index == selected;
                    let label = if is_selected {
                        format!("{} (selected)", container.name)
                    } else {
                        container.name.clone()
                    };
                    tab_strip = tab_strip.child(
                        div()
                            .id(SharedString::from(format!("image-row-{index}")))
                            .px_2p5()
                            .py_1()
                            .rounded(px(5.0))
                            .bg(if is_selected {
                                colors.bg_element
                            } else {
                                colors.bg_app
                            })
                            .text_color(if is_selected {
                                colors.text_primary
                            } else {
                                colors.text_muted
                            })
                            .font_family(crate::theme::FONT_MONO)
                            .font_weight(if is_selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_xs()
                            .cursor(CursorStyle::PointingHand)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.image_select_container(index, window, cx);
                            }))
                            .child(label),
                    );
                }
                let body = div()
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    .w_full()
                    .child(
                        div()
                            .font_family(crate::theme::FONT_MONO)
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child(format!(
                                "{} / {} · namespace: {}",
                                editor.resource.kind.display_name().trim_end_matches('s'),
                                editor.resource.name,
                                editor.resource.namespace.as_deref().unwrap_or("default")
                            )),
                    )
                    .child(tab_strip)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .p_2p5()
                            .rounded(px(6.0))
                            .bg(colors.bg_panel)
                            .border_1()
                            .border_color(colors.border_subtle)
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(colors.text_primary)
                                            .child("Current Image"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(colors.text_muted)
                                            .child("Currently deployed container image"),
                                    ),
                            )
                            .child(
                                div()
                                    .max_w(px(260.0))
                                    .truncate()
                                    .px_2()
                                    .py_1()
                                    .rounded(px(5.0))
                                    .bg(colors.bg_app)
                                    .border_1()
                                    .border_color(colors.border_subtle)
                                    .font_family(crate::theme::FONT_MONO)
                                    .text_xs()
                                    .text_color(colors.text_secondary)
                                    .child(current_image),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .p_2p5()
                            .rounded(px(6.0))
                            .bg(colors.bg_panel)
                            .border_1()
                            .border_color(colors.border_subtle)
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(colors.text_primary)
                                            .child("New Image Tag"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(colors.text_muted)
                                            .child("Editable image URI or digest"),
                                    ),
                            )
                            .child(
                                div().w(px(260.0)).child(
                                    Input::new(&self.image_input)
                                        .id("image-update-input")
                                        .h(px(28.0))
                                        .w_full()
                                        .bg(colors.bg_app)
                                        .text_color(colors.text_primary)
                                        .border_color(colors.border_subtle),
                                ),
                            ),
                    )
                    .child({
                        let strategy = editor
                            .resource
                            .metadata
                            .pointer("/spec/strategy/type")
                            .and_then(|v| v.as_str())
                            .map(str::to_string);
                        let dry_run_ok = editor.message.is_some() && editor.error.is_none();
                        let (dr_label, dr_fg, dr_bg, dr_icon): (&str, Rgba, Hsla, &str) =
                            if dry_run_ok {
                                (
                                    "Dry-run validated",
                                    colors.status_ok,
                                    Hsla::from(colors.accent_subtle),
                                    icons::CHECK,
                                )
                            } else {
                                (
                                    "Dry-run on save",
                                    colors.text_secondary,
                                    Hsla::from(colors.bg_element),
                                    icons::INFO,
                                )
                            };
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .pt_0p5()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .px_2()
                                    .py_0p5()
                                    .rounded(px(6.0))
                                    .bg(dr_bg)
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(dr_fg)
                                    .child(icons::icon(dr_icon, 11.0, dr_fg))
                                    .child(dr_label),
                            )
                            .when_some(strategy, |el, strat| {
                                el.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .px_2()
                                        .py_0p5()
                                        .rounded(px(6.0))
                                        .bg(Hsla::from(colors.status_info).alpha(0.14))
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(colors.status_info)
                                        .child(icons::icon(icons::INFO, 11.0, colors.status_info))
                                        .child(strat),
                                )
                            })
                    });
                let footer = div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .w_full()
                    .child(ui_button_with_icon(
                        "image-cancel",
                        icons::CLOSE,
                        "Cancel",
                        ButtonVariant::Secondary,
                        colors,
                        cx.listener(|this, _, _, cx| {
                            this.close_overlay();
                            cx.notify();
                        }),
                    ))
                    .child(ui_button_with_icon(
                        "image-apply",
                        icons::CHECK,
                        if editor.is_busy {
                            "Dry-running…".to_string()
                        } else {
                            "Update Image".to_string()
                        },
                        ButtonVariant::Primary,
                        colors,
                        cx.listener(|this, _, _, cx| this.submit_image_editor(cx)),
                    ));
                Some(self.modal_shell(
                    icons::DEPLOYMENT,
                    "Update Container Image".to_string(),
                    String::new(),
                    560.0,
                    None,
                    colors,
                    overlay_status(editor.message.as_deref(), editor.error.as_deref()),
                    body.into_any_element(),
                    footer,
                    cx.listener(|this, _, _, cx| {
                        this.close_overlay();
                        cx.notify();
                    }),
                ))
            }
        }
    }

    fn initialize_overlay_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.overlay {
            Overlay::Manifest(editor) => {
                let value = editor.initial_yaml.clone();
                let input = self.manifest_input.clone();
                input.update(cx, |state, cx| {
                    state.set_value(value, window, cx);
                    state.focus(window, cx);
                });
            }
            Overlay::Scale(editor) => {
                let value = editor.initial_value.clone();
                let input = self.scale_input.clone();
                input.update(cx, |state, cx| {
                    state.set_value(value, window, cx);
                    state.focus(window, cx);
                });
            }
            Overlay::Exec(editor) => {
                let value = editor.initial_command.clone();
                let input = self.exec_input.clone();
                input.update(cx, |state, cx| {
                    state.set_value(value, window, cx);
                    state.focus(window, cx);
                });
            }
            Overlay::PortForward(editor) => {
                let value = editor.initial_port.clone();
                let input = self.port_input.clone();
                input.update(cx, |state, cx| {
                    state.set_value(value, window, cx);
                    state.focus(window, cx);
                });
            }
            Overlay::Catalog(_) => {
                let input = self.catalog_input.clone();
                input.update(cx, |state, cx| {
                    state.set_value("", window, cx);
                    state.focus(window, cx);
                });
            }
            Overlay::Palette(_) => {
                let input = self.palette_input.clone();
                input.update(cx, |state, cx| {
                    state.set_value("", window, cx);
                    state.focus(window, cx);
                });
            }
            Overlay::CloudConnect(dialog) => {
                let provider = dialog.provider;
                self.cloud_cluster_input
                    .update(cx, |state, cx| state.set_value("", window, cx));
                self.cloud_region_input
                    .update(cx, |state, cx| state.set_value("", window, cx));
                self.cloud_profile_input
                    .update(cx, |state, cx| state.set_value("", window, cx));
                self.cloud_project_input
                    .update(cx, |state, cx| state.set_value("", window, cx));
                self.cloud_resource_group_input
                    .update(cx, |state, cx| state.set_value("", window, cx));
                let input = match provider {
                    CloudProvider::AwsEks => self.cloud_region_input.clone(),
                    CloudProvider::Gke => self.cloud_project_input.clone(),
                    CloudProvider::Aks => self.cloud_resource_group_input.clone(),
                };
                input.update(cx, |state, cx| state.focus(window, cx));
            }
            Overlay::Namespace(picker) => {
                window.focus(&picker.focus, cx);
            }
            Overlay::Confirm(dialog) => {
                window.focus(&dialog.focus, cx);
            }
            Overlay::SmokeTest(_) => {
                let input = self.smoke_prompt_input.clone();
                input.update(cx, |state, cx| state.focus(window, cx));
            }
            Overlay::KeyValues(_) => {
                let key_input = self.kv_key_input.clone();
                key_input.update(cx, |state, cx| {
                    state.set_value("", window, cx);
                    state.focus(window, cx);
                });
                let value_input = self.kv_value_input.clone();
                value_input.update(cx, |state, cx| state.set_value("", window, cx));
            }
            Overlay::ImageUpdate(editor) => {
                let image = editor
                    .containers
                    .get(editor.selected)
                    .map(|container| container.image.clone())
                    .unwrap_or_default();
                let input = self.image_input.clone();
                input.update(cx, |state, cx| {
                    state.set_value(image, window, cx);
                    state.focus(window, cx);
                });
            }
            Overlay::RankLogs(_)
            | Overlay::SerialConsole(_)
            | Overlay::VncBridge(_)
            | Overlay::About => {}
            Overlay::None => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn modal_shell(
        &self,
        icon_path: &'static str,
        title: String,
        subtitle: String,
        width: f32,
        height: Option<f32>,
        colors: &ThemeColors,
        status: Option<(String, bool)>,
        content: AnyElement,
        footer: impl IntoElement,
        dismiss: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        div()
            .id("overlay-backdrop")
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .size_full()
            .bg(colors.overlay)
            .flex()
            .items_center()
            .justify_center()
            .on_click(dismiss)
            .child(
                div()
                    .id("overlay-panel")
                    .w(px(width))
                    .when_some(height, |element, height| element.h(px(height)))
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_5()
                    .rounded_lg()
                    .bg(colors.bg_panel)
                    .border_1()
                    .border_color(colors.border)
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(icons::icon(icon_path, 18.0, colors.accent))
                                    .child(
                                        div()
                                            .text_lg()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(colors.text_primary)
                                            .child(title),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(colors.text_muted)
                                    .child(subtitle),
                            ),
                    )
                    .child(content)
                    .children(status.map(|(text, is_error)| {
                        div()
                            .text_xs()
                            .text_color(if is_error {
                                colors.status_error
                            } else {
                                colors.status_ok
                            })
                            .child(text)
                    }))
                    .child(footer),
            )
            .into_any_element()
    }
    fn module_available(&self, module: MenuModule) -> bool {
        let capabilities = self.capability_registry.capabilities;
        match module {
            MenuModule::Accelerators | MenuModule::Inference => true,
            MenuModule::Training => capabilities.intersects(
                ClusterCapabilities::KUEUE
                    | ClusterCapabilities::VOLCANO
                    | ClusterCapabilities::KUBEFLOW_TRAINING
                    | ClusterCapabilities::JOBSET
                    | ClusterCapabilities::KUBERAY,
            ),
            MenuModule::Data => {
                capabilities.intersects(ClusterCapabilities::CNPG | ClusterCapabilities::STRIMZI)
            }
            MenuModule::VirtualMachines => capabilities.contains(ClusterCapabilities::KUBEVIRT),
        }
    }

    fn menu_state(&self) -> MenuState {
        let active_view = match &self.active_view {
            ActiveView::Dashboard => ActiveMenuView::Dashboard,
            ActiveView::Resources(kind) => ActiveMenuView::Resource(kind.clone()),
            ActiveView::Accelerators => ActiveMenuView::Module(MenuModule::Accelerators),
            ActiveView::Inference => ActiveMenuView::Module(MenuModule::Inference),
            ActiveView::Training => ActiveMenuView::Module(MenuModule::Training),
            ActiveView::Data => ActiveMenuView::Module(MenuModule::Data),
            ActiveView::VirtualMachines => ActiveMenuView::Module(MenuModule::VirtualMachines),
            ActiveView::Logs(_)
            | ActiveView::CiCd
            | ActiveView::ObservabilityHub
            | ActiveView::AgentOps
            | ActiveView::DataPipelines
            | ActiveView::LlmOps
            | ActiveView::Plugins => ActiveMenuView::Other,
        };
        MenuState {
            active_view,
            finops_enabled: self.finops_enabled,
            finops_drawer_open: self.finops_show_drawer,
            sidebar_collapsed: self.is_sidebar_collapsed,
            split_active: self.split_pane.is_some(),
            dvr_available: self.dvr_reader.is_some(),
            time_traveling: self.is_time_traveling(),
            can_go_back: self.nav_history.can_go_back(),
            can_go_forward: self.nav_history.can_go_forward(),
            mutation_blocked: self.is_mutation_blocked(),
            training_available: self.module_available(MenuModule::Training),
            data_available: self.module_available(MenuModule::Data),
            virtual_machines_available: self.module_available(MenuModule::VirtualMachines),
            has_selection: self.selected_resource.is_some() || !self.multi_selected.is_empty(),
            selection_count: self
                .selected_resource
                .iter()
                .count()
                .max(self.multi_selected.len()),
            selected_kind: self
                .selected_resource
                .as_ref()
                .map(|resource| resource.kind.clone()),
            inspector_visible: self.show_detail,
            toolbar_visible: self.toolbar_visible,
        }
    }

    fn sync_menus(&mut self, cx: &mut Context<Self>) {
        let state = self.menu_state();
        if self.last_menu_state.as_ref() != Some(&state) {
            self.last_menu_state = Some(state.clone());
            cx.set_menus(crate::menu::menus(&state));
        }
    }

    fn begin_menu_command(&mut self) {
        self.show_settings = false;
        if !matches!(self.overlay, Overlay::None) {
            self.close_overlay();
        }
    }

    fn open_app_menu(&self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let menus = crate::menu::menus(&self.menu_state());
        crate::menu::native_menu(menus).show(position, window, &mut *cx);
    }

    fn app_menu_button(cx: &mut Context<Self>, colors: &ThemeColors) -> impl IntoElement {
        let hover_bg = colors.bg_element_hover;
        let text_color = colors.text_secondary;
        div()
            .id("app-menu-button")
            .w(px(28.0))
            .h(px(28.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded_md()
            .cursor(CursorStyle::PointingHand)
            .text_color(text_color)
            .hover(move |style| style.bg(hover_bg))
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                let position = point(event.position().x, TITLEBAR_HEIGHT);
                this.open_app_menu(position, window, cx);
            }))
            .tooltip_content("Application menu", "Open the KubeSpark menu bar", colors)
            .child(icons::icon(icons::MENU, 16.0, text_color))
    }

    fn render_title_bar(
        &self,
        sidebar_width: Pixels,
        window: &Window,
        cx: &mut Context<Self>,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let is_macos = cfg!(target_os = "macos");
        let bar_inset = if is_macos { px(80.0) } else { px(12.0) };
        let bar_width = (window.viewport_size().width - bar_inset).max(px(400.0));
        let _theme_name = self
            .settings_manager
            .get_settings()
            .appearance
            .theme
            .name()
            .to_string();
        let collapsed = self.is_sidebar_collapsed;
        // The kit title bar already pads past the macOS traffic lights (80px)
        // or the platform inset (12px). The sidebar zone fills the rest of the
        // way to the sidebar divider, so its border lines up with the real
        // sidebar below.
        let sidebar_zone = titlebar_sidebar_zone(sidebar_width, collapsed, is_macos);

        // On platforms without native traffic lights the leading zone carries
        // the brand so it never reads as dead space.
        let brand = div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .w(px(18.0))
                    .h(px(18.0))
                    .rounded_md()
                    .bg(colors.accent_subtle)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.accent)
                    .child("K"),
            )
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.text_primary)
                    .child("KubeSpark"),
            );

        TitleBar::new()
            .h(TITLEBAR_HEIGHT)
            .bg(colors.bg_app)
            .border_color(colors.border)
            .text_color(colors.text_primary)
            .child(
                div()
                    .flex()
                    .items_center()
                    .w(bar_width)
                    .max_w(bar_width)
                    .min_w_0()
                    .h_full()
                    .overflow_hidden()
                    .child(
                        div()
                            .id("titlebar-sidebar-zone")
                            .w(sidebar_zone)
                            .h_full()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap_2()
                            .when(sidebar_zone > px(0.0), |el| {
                                el.pr(px(10.0)).border_r_1().border_color(colors.border)
                            })
                            .when(!is_macos && sidebar_zone >= px(120.0), |el| el.child(brand))
                            // Keep the toggle anchored to the sidebar's trailing
                            // edge so it lines up with the sidebar content inset
                            // and the divider below, with or without a brand.
                            .child(div().flex_1())
                            .when(sidebar_zone >= px(36.0), |el| {
                                el.child(Self::sidebar_toggle_button(cx, colors))
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_5()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .when(!is_macos, |el| {
                                        el.child(Self::app_menu_button(cx, colors))
                                    })
                                    .child(self.render_titlebar_tabs(colors, cx)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap_1p5()
                                    .pl_2()
                                    .when(!self.toolbar_visible, |el| el.hidden())
                                    .child({
                                        let enabled = self.finops_enabled;
                                        let hover_bg = colors.bg_element_hover;
                                        let accent = colors.accent;
                                        let text_secondary = colors.text_secondary;
                                        let active_bg = colors.accent_subtle;
                                        div()
                                            .id("cost-lens-button")
                                            .w(px(28.0))
                                            .h(px(28.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .rounded_md()
                                            .cursor(CursorStyle::PointingHand)
                                            .when(enabled, |el| el.bg(active_bg).text_color(accent))
                                            .when(!enabled, |el| el.text_color(text_secondary))
                                            .hover(move |style| style.bg(hover_bg))
                                            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                                                window.prevent_default();
                                                cx.stop_propagation();
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.toggle_cost_lens(cx);
                                            }))
                                            .role(Role::Button)
                                            .aria_label("Cost Lens")
                                            .tooltip_content(
                                                if is_macos { "Cost Lens (⌘$)" } else { "Cost Lens (Ctrl+$)" },
                                                if is_macos {
                                                    "Toggle live $/hr & $/mo FinOps overlay (⌘$)"
                                                } else {
                                                    "Toggle live $/hr & $/mo FinOps overlay (Ctrl+$)"
                                                },
                                                colors,
                                            )
                                            .child(icons::icon(
                                                icons::COST,
                                                15.0,
                                                if enabled {
                                                    accent
                                                } else {
                                                    text_secondary
                                                },
                                            ))
                                    })
                                    .when(self.finops_enabled, |el| {
                                        let snapshot = self.finops_snapshot.clone();
                                        let cluster = &snapshot.cluster;
                                        let pill_text = if cluster.all_unpriced() {
                                            "Unpriced (Local/On-Prem)".to_string()
                                        } else {
                                            format!(
                                                "Cluster Burn: ${:.2}/hr (~${:.1}k/mo) | Est. Waste: {}",
                                                cluster.total_node_hourly_usd,
                                                cluster.monthly_usd / 1000.0,
                                                cluster
                                                    .estimated_waste_monthly_usd
                                                    .map(|waste| format!(
                                                        "${:.1}k/mo ({:.0}%)",
                                                        waste / 1000.0,
                                                        cluster.waste_pct.unwrap_or(0.0)
                                                    ))
                                                    .unwrap_or_else(|| "—".to_string())
                                            )
                                        };
                                        let hover_bg = colors.bg_element_hover;
                                        let bg = colors.bg_element;
                                        let border = colors.border;
                                        let text_color = if cluster.all_unpriced() {
                                            colors.status_warning
                                        } else {
                                            colors.text_primary
                                        };
                                        el.child(
                                        div()
                                            .id("finops-header-pill")
                                            .role(Role::Button)
                                            .aria_label("Open FinOps Summary")
                                            .h(px(26.0))
                                            .px_2p5()
                                            .flex()
                                            .items_center()
                                            .rounded_md()
                                            .bg(bg)
                                            .border_1()
                                            .border_color(border)
                                            .cursor(CursorStyle::PointingHand)
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(text_color)
                                            .hover(move |style| style.bg(hover_bg))
                                            .tooltip_content(
                                                "Open FinOps Summary",
                                                "Top namespaces, highest-waste workloads, orphaned PVCs and pricing config",
                                                colors,
                                            )
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.toggle_finops_drawer(cx);
                                            }))
                                            .child(pill_text),
                                        )
                                    })
                                    .child(
                                        div()
                                            .id("command-palette-button")
                                            .w(px(28.0))
                                            .h(px(28.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .rounded_md()
                                            .cursor(CursorStyle::PointingHand)
                                            .text_color(colors.text_secondary)
                                            .hover({
                                                let cloned = colors.clone();
                                                move |style| style.bg(cloned.bg_element_hover)
                                            })
                                            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                                                window.prevent_default();
                                                cx.stop_propagation();
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.toggle_command_palette(cx);
                                            }))
                                            .role(Role::Button)
                                            .aria_label("Command palette")
                                            .tooltip_content(
                                                "Command palette",
                                                if is_macos {
                                                    "Search resources and run actions (⇧⇧, ⌘K, or ⌥⌘F)"
                                                } else {
                                                    "Search resources and run actions (⇧⇧, Ctrl+K, or Ctrl+F)"
                                                },
                                                colors,
                                            )
                                            .child(icons::icon(
                                                icons::SEARCH,
                                                14.0,
                                                colors.text_secondary,
                                            )),
                                    )
                                    .child(
                                        div()
                                            .id("create-button")
                                            .w(px(28.0))
                                            .h(px(28.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .rounded_md()
                                            .cursor(CursorStyle::PointingHand)
                                            .bg(colors.accent_subtle)
                                            .text_color(colors.accent)
                                            .hover({
                                                let hover_bg = colors.bg_element_hover;
                                                move |style| style.bg(hover_bg)
                                            })
                                            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                                                window.prevent_default();
                                                cx.stop_propagation();
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.open_create_manifest(cx);
                                            }))
                                            .role(Role::Button)
                                            .aria_label("Create resource")
                                            .tooltip_content(
                                                "Create",
                                                if is_macos {
                                                    "Apply a new Kubernetes manifest (⌘N)"
                                                } else {
                                                    "Apply a new Kubernetes manifest (Ctrl+N)"
                                                },
                                                colors,
                                            )
                                            .child(icons::icon(icons::PLUS, 14.0, colors.accent)),
                                    )
                                    .child(
                                        div()
                                            .id("namespace-cycle-button")
                                            .w(px(28.0))
                                            .h(px(28.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .rounded_md()
                                            .cursor(CursorStyle::PointingHand)
                                            .hover({
                                                let cloned = colors.clone();
                                                move |style| style.bg(cloned.bg_element_hover)
                                            })
                                            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                                                window.prevent_default();
                                                cx.stop_propagation();
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.open_namespace_picker(cx);
                                            }))
                                            .role(Role::Button)
                                            .aria_label(format!(
                                                "Namespace: {}",
                                                self.selected_namespace
                                                    .as_deref()
                                                    .unwrap_or("All Namespaces")
                                            ))
                                            .tooltip_content(
                                                format!(
                                                    "Namespace: {}",
                                                    self.selected_namespace
                                                        .as_deref()
                                                        .unwrap_or("All Namespaces")
                                                ),
                                                if is_macos {
                                                    "Switch the namespace filter (⇧⌘N)"
                                                } else {
                                                    "Switch the namespace filter (Ctrl+Shift+N)"
                                                },
                                                colors,
                                            )
                                            .child(icons::icon(
                                                icons::NAMESPACE,
                                                14.0,
                                                colors.text_secondary,
                                            )),
                                    )
                                    .child(
                                        div()
                                            .id("refresh-button")
                                            .w(px(28.0))
                                            .h(px(28.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .rounded_md()
                                            .cursor(CursorStyle::PointingHand)
                                            .hover({
                                                let cloned = colors.clone();
                                                move |style| style.bg(cloned.bg_element_hover)
                                            })
                                            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                                                window.prevent_default();
                                                cx.stop_propagation();
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.refresh(cx);
                                            }))
                                            .role(Role::Button)
                                            .aria_label("Refresh")
                                            .tooltip_content(
                                                "Refresh",
                                                if is_macos {
                                                    "Reload the current view from the cluster (⌘R)"
                                                } else {
                                                    "Reload the current view from the cluster (Ctrl+R)"
                                                },
                                                colors,
                                            )
                                            .child(icons::icon(
                                                icons::REFRESH,
                                                14.0,
                                                colors.text_secondary,
                                            )),
                                    )
                                    .child(
                                        div()
                                            .id("inspector-toggle-button")
                                            .w(px(28.0))
                                            .h(px(28.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .rounded_md()
                                            .cursor(CursorStyle::PointingHand)
                                            .when(self.show_detail, |el| {
                                                el.bg(colors.accent_subtle).text_color(colors.accent)
                                            })
                                            .when(!self.show_detail, |el| el.text_color(colors.text_secondary))
                                            .hover({
                                                let hover_bg = colors.bg_element_hover;
                                                move |style| style.bg(hover_bg)
                                            })
                                            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                                                window.prevent_default();
                                                cx.stop_propagation();
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.toggle_inspector(cx);
                                            }))
                                            .role(Role::Button)
                                            .aria_label("Inspector")
                                            .tooltip_content(
                                                "Inspector",
                                                if is_macos {
                                                    "Show or hide the inspector (⌃⌘I)"
                                                } else {
                                                    "Show or hide the inspector (Ctrl+Shift+I)"
                                                },
                                                colors,
                                            )
                                            .child(icons::icon(
                                                icons::INFO,
                                                15.0,
                                                if self.show_detail {
                                                    colors.accent
                                                } else {
                                                    colors.text_secondary
                                                },
                                            )),
                                    ),
                            ),
                    ),
            )
    }
    fn render_error_banner(
        &self,
        cx: &mut Context<Self>,
        colors: &ThemeColors,
    ) -> Option<impl IntoElement> {
        let err = self.last_error.clone()?;
        let diagnosis = diagnose_error(&err);
        let err_tint: Hsla = colors.status_error.into();
        let is_auth = auth::is_auth_error(&err);
        let steps = diagnosis.steps.join(" · ");
        let copy_text = format!(
            "{}\n{}\n{}\n\nRaw error:\n{}",
            diagnosis.title, diagnosis.explanation, steps, err
        );

        Some(
            div()
                .w_full()
                .px_5()
                .py_2p5()
                .bg(Hsla {
                    a: 0.12,
                    ..err_tint
                })
                .border_b_1()
                .border_color(Hsla {
                    a: 0.35,
                    ..err_tint
                })
                .flex()
                .items_start()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap_2p5()
                        .flex_1()
                        .min_w_0()
                        .child(icons::icon(icons::ALERT, 13.0, colors.status_error))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(colors.text_primary)
                                        .child(diagnosis.title.clone()),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(colors.text_secondary)
                                        .child(diagnosis.explanation.clone()),
                                )
                                .when(!steps.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .text_xs()
                                            .text_color(colors.text_muted)
                                            .child(format!("Try: {steps}")),
                                    )
                                })
                                .when(diagnosis.detail.is_some(), |el| {
                                    el.child(
                                        div()
                                            .font_family(crate::theme::FONT_MONO)
                                            .text_xs()
                                            .text_color(colors.text_muted)
                                            .child(err.clone()),
                                    )
                                }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_end()
                        .gap_1p5()
                        .when(is_auth, |el| {
                            el.child(
                                div()
                                    .id("reauth-btn")
                                    .h(px(24.0))
                                    .px_2p5()
                                    .flex()
                                    .items_center()
                                    .rounded_md()
                                    .bg(colors.accent_subtle)
                                    .border_1()
                                    .border_color(colors.accent)
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.accent)
                                    .cursor(CursorStyle::PointingHand)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.last_error = None;
                                        this.reconnect_current_context(cx);
                                        cx.notify();
                                    }))
                                    .child("Re-authenticate"),
                            )
                        })
                        .child(
                            div()
                                .id("copy-error-btn")
                                .h(px(24.0))
                                .px_2p5()
                                .flex()
                                .items_center()
                                .rounded_md()
                                .bg(colors.bg_panel)
                                .border_1()
                                .border_color(colors.border)
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors.text_primary)
                                .cursor(CursorStyle::PointingHand)
                                .hover({
                                    let hover_bg = colors.bg_element_hover;
                                    move |s| s.bg(hover_bg)
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.copy_text(copy_text.clone(), "error diagnosis", cx);
                                }))
                                .child("Copy"),
                        )
                        .child(
                            div()
                                .id("retry-error-btn")
                                .h(px(24.0))
                                .px_2p5()
                                .flex()
                                .items_center()
                                .rounded_md()
                                .bg(colors.bg_panel)
                                .border_1()
                                .border_color(colors.border)
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors.text_primary)
                                .cursor(CursorStyle::PointingHand)
                                .hover({
                                    let hover_bg = colors.bg_element_hover;
                                    move |s| s.bg(hover_bg)
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.last_error = None;
                                    this.connection_status = ConnectionStatus::Connecting;
                                    this.refresh(cx);
                                    cx.notify();
                                }))
                                .child("Retry"),
                        )
                        .child(
                            div()
                                .id("dismiss-error-btn")
                                .w(px(24.0))
                                .h(px(24.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_md()
                                .cursor(CursorStyle::PointingHand)
                                .hover({
                                    let hover_bg = colors.bg_element_hover;
                                    move |s| s.bg(hover_bg)
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.last_error = None;
                                    cx.notify();
                                }))
                                .child(icons::icon(icons::CLOSE, 12.0, colors.text_secondary)),
                        ),
                ),
        )
    }

    fn render_notice_banner(
        &self,
        colors: &ThemeColors,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        let notice = self.notice.clone()?;
        let tint: Hsla = colors.status_ok.into();
        Some(
            div()
                .w_full()
                .px_5()
                .py_1p5()
                .bg(Hsla { a: 0.10, ..tint })
                .border_b_1()
                .border_color(Hsla { a: 0.25, ..tint })
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .min_w_0()
                        .child(icons::icon(icons::CHECK, 13.0, colors.status_ok))
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors.text_primary)
                                .truncate()
                                .child(notice),
                        ),
                )
                .child(
                    div()
                        .id("dismiss-notice-btn")
                        .role(Role::Button)
                        .aria_label("Dismiss notice")
                        .w(px(20.0))
                        .h(px(20.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_md()
                        .cursor(CursorStyle::PointingHand)
                        .hover({
                            let hover_bg = colors.bg_element_hover;
                            move |s| s.bg(hover_bg)
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.notice = None;
                            cx.notify();
                        }))
                        .child(icons::icon(icons::CLOSE, 10.0, colors.text_secondary)),
                ),
        )
    }

    fn tab_icon_for_view(view: &ActiveView) -> &'static str {
        match view {
            ActiveView::Dashboard => icons::DASHBOARD,
            ActiveView::Resources(kind) => match kind {
                ResourceKind::Namespace => icons::NAMESPACE,
                ResourceKind::Pod => icons::POD,
                ResourceKind::Deployment => icons::DEPLOYMENT,
                ResourceKind::StatefulSet => icons::STATEFULSET,
                ResourceKind::DaemonSet => icons::DAEMONSET,
                ResourceKind::ReplicaSet => icons::REPLICASET,
                ResourceKind::Service => icons::SERVICE,
                ResourceKind::Job => icons::JOB,
                ResourceKind::CronJob => icons::CRONJOB,
                ResourceKind::ConfigMap => icons::CONFIG,
                ResourceKind::Secret => icons::SECRET,
                ResourceKind::Ingress => icons::INGRESS,
                ResourceKind::PersistentVolume => icons::PERSISTENT_VOLUME,
                ResourceKind::PersistentVolumeClaim => icons::PERSISTENT_VOLUME_CLAIM,
                ResourceKind::Node => icons::NODE,
                ResourceKind::ServiceAccount => icons::SERVICE_ACCOUNT,
                ResourceKind::Role => icons::ROLE,
                ResourceKind::RoleBinding => icons::ROLE_BINDING,
                ResourceKind::ClusterRole => icons::CLUSTER_ROLE,
                ResourceKind::ClusterRoleBinding => icons::CLUSTER_ROLE_BINDING,
                ResourceKind::NetworkPolicy => icons::NETWORK_POLICY,
                ResourceKind::StorageClass => icons::STORAGE_CLASS,
                ResourceKind::HorizontalPodAutoscaler => icons::HPA,
                ResourceKind::PodDisruptionBudget => icons::PDB,
                ResourceKind::Event => icons::EVENT,
                ResourceKind::CustomResourceDefinition => icons::CRD,
            },
            ActiveView::Logs(_) => icons::LOGS,
            ActiveView::Accelerators => icons::ACCELERATORS,
            ActiveView::Inference => icons::INFERENCE,
            ActiveView::Training => icons::TRAINING,
            ActiveView::Data => icons::STORAGE,
            ActiveView::VirtualMachines => icons::VIRTUAL_MACHINE,
            ActiveView::CiCd => icons::DEPLOYMENT,
            ActiveView::ObservabilityHub => icons::ACTIVITY,
            ActiveView::AgentOps => icons::TELEMETRY,
            ActiveView::DataPipelines => icons::TRAINING,
            ActiveView::LlmOps => icons::INFERENCE,
            ActiveView::Plugins => icons::CATALOG,
        }
    }

    fn render_titlebar_nav_button(
        &self,
        id: &'static str,
        icon_path: &'static str,
        enabled: bool,
        back: bool,
        colors: &ThemeColors,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let icon_color = if enabled {
            colors.text_secondary
        } else {
            colors.text_muted.opacity(0.38)
        };
        let hover_bg = Hsla::from(colors.bg_element).alpha(0.55);
        let button = div()
            .id(id)
            .role(Role::Button)
            .aria_label(if back { "Back" } else { "Forward" })
            .w(px(28.0))
            .h(px(28.0))
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .rounded(px(6.0))
            .text_color(icon_color)
            .tooltip_content(
                if back { "Back" } else { "Forward" },
                if back {
                    "Go back (⌘[)"
                } else {
                    "Go forward (⌘])"
                },
                colors,
            )
            .child(icons::icon(icon_path, 12.0, icon_color));
        if enabled {
            button
                .cursor(CursorStyle::PointingHand)
                .hover(move |style| style.bg(hover_bg))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if back {
                        this.navigate_back(cx);
                    } else {
                        this.navigate_forward(cx);
                    }
                }))
        } else {
            button
        }
    }

    fn render_titlebar_tabs(
        &self,
        colors: &ThemeColors,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active_id = self.tabs.active_id();
        let mut active_title = self.current_tab_title();
        if let Some(timestamp) = self.dvr_time_travel_ms {
            let stamp = chrono::DateTime::<chrono::Utc>::from_timestamp_millis(timestamp)
                .map(|time| {
                    time.with_timezone(&chrono::Local)
                        .format("%H:%M:%S")
                        .to_string()
                })
                .unwrap_or_else(|| timestamp.to_string());
            active_title.push_str(&format!(" · REPLAY {stamp}"));
        }
        let entries: Vec<(u64, String, bool, &'static str)> = self
            .tabs
            .entries()
            .iter()
            .map(|entry| {
                let is_active = Some(entry.id) == active_id;
                (
                    entry.id,
                    if is_active {
                        active_title.clone()
                    } else {
                        entry.title.clone()
                    },
                    is_active,
                    Self::tab_icon_for_view(&entry.state.view),
                )
            })
            .collect();
        let can_back = self.nav_history.can_go_back();
        let can_forward = self.nav_history.can_go_forward();
        let can_close = self.tabs.len() > 1;
        let split_active = self.split_pane.is_some();

        let nav_controls = div()
            .flex()
            .items_center()
            .gap_0p5()
            .child(self.render_titlebar_nav_button(
                "nav-back-btn",
                icons::CHEVRON_LEFT,
                can_back,
                true,
                colors,
                cx,
            ))
            .child(self.render_titlebar_nav_button(
                "nav-forward-btn",
                icons::CHEVRON_RIGHT,
                can_forward,
                false,
                colors,
                cx,
            ));

        let mut tabs_row = div()
            .id("workspace-tabs-scroll")
            .flex()
            .flex_1()
            .items_center()
            .gap_1()
            .min_w_0()
            .h_full()
            .overflow_x_scroll();
        for (id, title, is_active, icon_path) in entries {
            let hover_bg = Hsla::from(colors.bg_element).alpha(0.38);
            let icon_color = if is_active {
                colors.text_secondary
            } else {
                colors.text_muted
            };
            let close_color = colors.text_muted;
            let close_hover_bg = Hsla::from(colors.bg_element_hover).alpha(0.45);
            let matte_shadow = vec![BoxShadow::new(px(0.0), px(1.0), hsla(0.0, 0.0, 0.0, 0.14))
                .blur_radius(px(4.0))
                .spread_radius(px(-1.0))];
            let mut tab = div()
                .id(SharedString::from(format!("workspace-tab-{id}")))
                .role(Role::Tab)
                .aria_label(format!("Workspace tab: {title}"))
                .when(is_active, |el| el.aria_selected(true))
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap_1p5()
                .h(px(28.0))
                .px_2p5()
                .rounded(px(6.0))
                .when(is_active, |el| {
                    el.bg(colors.bg_panel)
                        .shadow(matte_shadow)
                        .text_color(colors.text_primary)
                })
                .when(!is_active, |el| {
                    el.text_color(colors.text_secondary)
                        .hover(move |style| style.bg(hover_bg))
                })
                .cursor(CursorStyle::PointingHand)
                .font_weight(FontWeight::MEDIUM)
                .text_xs()
                .tooltip_content(
                    title.clone(),
                    if is_active {
                        "Active workspace tab"
                    } else {
                        "Switch to this workspace tab"
                    },
                    colors,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.switch_tab(id, cx)))
                .child(icons::icon(icon_path, 13.0, icon_color))
                .child(
                    div()
                        .max_w(px(176.0))
                        .line_height(relative(1.0))
                        .truncate()
                        .child(title.clone()),
                );
            if can_close {
                let close_title = format!("Close tab {id}");
                tab = tab.child(
                    div()
                        .id(SharedString::from(format!("close-tab-{id}")))
                        .role(Role::Button)
                        .aria_label(format!("Close tab {title}"))
                        .w(px(18.0))
                        .h(px(18.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_md()
                        .text_color(close_color)
                        .hover(move |style| style.bg(close_hover_bg))
                        .tooltip_content("Close tab", close_title, colors)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.save_active_tab_state();
                            if Some(id) == this.tabs.active_id() {
                                this.close_active_tab(cx);
                            } else {
                                this.tabs.remove(id);
                                cx.notify();
                            }
                        }))
                        .child(icons::icon(icons::CLOSE, 9.0, close_color)),
                );
            }
            tabs_row = tabs_row.child(tab);
        }

        let new_tab_button = div()
            .id("new-tab-btn")
            .role(Role::Button)
            .aria_label("New tab")
            .w(px(28.0))
            .h(px(28.0))
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .rounded(px(6.0))
            .cursor(CursorStyle::PointingHand)
            .text_color(colors.text_muted)
            .hover(move |style| style.bg(Hsla::from(colors.bg_element).alpha(0.55)))
            .tooltip_content("New tab", "Open a new workspace tab (⌘T)", colors)
            .on_click(cx.listener(|this, _, _, cx| this.new_tab(cx)))
            .child(icons::icon(icons::PLUS, 12.0, colors.text_muted));

        let split_fg = if split_active {
            colors.text_primary
        } else {
            colors.text_muted
        };
        let split_button = div()
            .id("toggle-split-btn")
            .role(Role::Button)
            .aria_label(if split_active {
                "Close split pane"
            } else {
                "Split view side by side"
            })
            .h(px(28.0))
            .px(px(8.0))
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_1p5()
            .rounded(px(6.0))
            .cursor(CursorStyle::PointingHand)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .when(split_active, |el| {
                el.bg(Hsla::from(colors.bg_element).alpha(0.55))
                    .text_color(colors.text_primary)
            })
            .when(!split_active, |el| el.text_color(colors.text_muted))
            .hover(move |style| style.bg(Hsla::from(colors.bg_element).alpha(0.55)))
            .tooltip_content(
                if split_active {
                    "Close split pane"
                } else {
                    "Split view side by side"
                },
                "Keep a second copy of this view visible while you navigate (⌘\\)",
                colors,
            )
            .on_click(cx.listener(|this, _, _, cx| this.toggle_split(cx)))
            .child(icons::icon(icons::SPLIT, 12.0, split_fg))
            .child(div().line_height(relative(1.0)).child(if split_active {
                "Unsplit"
            } else {
                "Split"
            }));

        div()
            .flex()
            .items_center()
            .gap_2()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .h_full()
            .child(nav_controls)
            .child(tabs_row)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .flex_shrink_0()
                    .child(new_tab_button)
                    .child(split_button),
            )
    }

    fn render_split_pane(
        &self,
        split: &SplitPane,
        glass_style: GlassStyle,
        colors: &ThemeColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let title = match &split.view {
            ActiveView::Dashboard => "Cluster Overview".to_string(),
            ActiveView::Resources(kind) => kind.display_name().to_string(),
            ActiveView::Logs(log) => format!("Logs · {}", log.pod_name),
            ActiveView::Accelerators => "Accelerators".to_string(),
            ActiveView::Inference => "Inference".to_string(),
            ActiveView::Training => "Training".to_string(),
            ActiveView::Data => "Data & Streaming".to_string(),
            ActiveView::VirtualMachines => "Virtual Machines".to_string(),
            ActiveView::CiCd => "CI/CD".to_string(),
            ActiveView::ObservabilityHub => "Observability Hub".to_string(),
            ActiveView::AgentOps => "AgentOps".to_string(),
            ActiveView::DataPipelines => "Data & MLOps".to_string(),
            ActiveView::LlmOps => "LLMOps".to_string(),
            ActiveView::Plugins => "Plugins".to_string(),
        };
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .h(px(28.0))
            .px_3()
            .gap_2()
            .border_b_1()
            .border_color(colors.border)
            .bg(colors.bg_panel)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.text_primary)
                            .truncate()
                            .child(format!("Split · {title}")),
                    )
                    .when(split.is_loading, |el| {
                        el.child(
                            div()
                                .text_xs()
                                .text_color(colors.text_muted)
                                .child("Loading…"),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .id("split-reload-btn")
                            .h(px(24.0))
                            .px_2()
                            .flex()
                            .items_center()
                            .rounded_md()
                            .text_xs()
                            .text_color(colors.text_secondary)
                            .cursor(CursorStyle::PointingHand)
                            .hover({
                                let hover_bg = colors.bg_element_hover;
                                move |s| s.bg(hover_bg)
                            })
                            .on_click(cx.listener(|this, _, _, cx| this.refresh_split_pane(cx)))
                            .child("Reload"),
                    )
                    .child(
                        div()
                            .id("split-close-btn")
                            .w(px(24.0))
                            .h(px(24.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_md()
                            .cursor(CursorStyle::PointingHand)
                            .hover({
                                let hover_bg = colors.bg_element_hover;
                                move |s| s.bg(hover_bg)
                            })
                            .on_click(cx.listener(|this, _, _, cx| this.close_split(cx)))
                            .child(icons::icon(icons::CLOSE, 11.0, colors.text_secondary)),
                    ),
            );

        let body: AnyElement = match &split.view {
            ActiveView::Dashboard => DashboardView::new(
                glass_style,
                colors,
                self.current_context.clone(),
                self.overview.clone(),
                self.is_dashboard_loading,
                self.pod_metrics.clone(),
                self.node_metrics.clone(),
                self.usage_history.clone(),
                self.observability.clone(),
                self.observability_loading,
                self.ebpf_metrics.clone(),
            )
            .render()
            .into_any_element(),
            ActiveView::Resources(kind) => {
                let mut list = div()
                    .id("split-resource-list")
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .p_2()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .w_full();
                if split.resources.is_empty() {
                    list = list.child(div().p_3().text_xs().text_color(colors.text_muted).child(
                        if split.is_loading {
                            "Loading resources…"
                        } else {
                            "No resources in this pane yet."
                        },
                    ));
                }
                for resource in split.resources.iter().take(300) {
                    let is_selected = split.selected_resource.as_ref().is_some_and(|selected| {
                        selected.kind == resource.kind
                            && selected.name == resource.name
                            && selected.namespace == resource.namespace
                    });
                    let click_resource = resource.clone();
                    list = list.child(
                        div()
                            .id(SharedString::from(format!(
                                "split-row-{}-{}",
                                resource.name,
                                resource.namespace.as_deref().unwrap_or("")
                            )))
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_2()
                            .py_1p5()
                            .rounded_md()
                            .cursor(CursorStyle::PointingHand)
                            .text_xs()
                            .when(is_selected, |el| el.bg(colors.accent_subtle))
                            .when(!is_selected, |el| {
                                let hover_bg = colors.bg_element_hover;
                                el.hover(move |s| s.bg(hover_bg))
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.inspect_split_resource(click_resource.clone(), cx);
                            }))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(colors.text_primary)
                                    .child(resource.name.clone()),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .max_w(px(90.0))
                                    .truncate()
                                    .text_color(colors.text_muted)
                                    .child(
                                        resource
                                            .namespace
                                            .clone()
                                            .unwrap_or_else(|| "—".to_string()),
                                    ),
                            )
                            .child(
                                div()
                                    .max_w(px(90.0))
                                    .truncate()
                                    .text_color(colors.text_secondary)
                                    .child(resource.status.clone()),
                            ),
                    );
                }
                let mut pane = div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(list);
                if let Some(selected) = &split.selected_resource {
                    let yaml = clean_resource_yaml(selected)
                        .unwrap_or_else(|error| format!("Unable to render YAML: {error}"));
                    pane = pane.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .p_3()
                            .max_h(px(240.0))
                            .border_t_1()
                            .border_color(colors.border)
                            .bg(colors.bg_app)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(colors.text_primary)
                                            .truncate()
                                            .child(selected.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(colors.text_muted)
                                            .child(selected.status.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .id("split-preview")
                                    .flex_1()
                                    .min_h_0()
                                    .overflow_y_scroll()
                                    .font_family(crate::theme::FONT_MONO)
                                    .text_xs()
                                    .text_color(colors.text_secondary)
                                    .whitespace_normal()
                                    .child(yaml),
                            ),
                    );
                }
                let _ = kind;
                pane.into_any_element()
            }
            ActiveView::Logs(log_view) => {
                let visible = crate::core::log_tools::filtered_indices(
                    &log_view.parsed,
                    &log_view.query,
                    log_view.errors_only,
                );
                let mut lines = div()
                    .id("split-logs")
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .p_3()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .font_family(crate::theme::FONT_MONO)
                    .text_xs()
                    .text_color(colors.text_secondary);
                for index in visible
                    .into_iter()
                    .rev()
                    .take(500)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                {
                    lines = lines.child(
                        div()
                            .whitespace_normal()
                            .child(log_view.parsed[index].display_text(log_view.show_timestamps)),
                    );
                }
                lines.into_any_element()
            }
            _ => div()
                .p_4()
                .text_xs()
                .text_color(colors.text_muted)
                .child("Open this extension view in the active tab.")
                .into_any_element(),
        };

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .border_l_1()
            .border_color(colors.border)
            .child(header)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(body),
            )
            .into_any_element()
    }
}

impl Render for KubeSparkApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_menus(cx);
        let overlay_id = self.overlay.id();
        if overlay_id.is_some() && overlay_id != self.initialized_overlay_id {
            self.initialized_overlay_id = overlay_id;
            cx.defer_in(window, |this, window, cx| {
                this.initialize_overlay_inputs(window, cx);
            });
        } else if overlay_id.is_none() {
            self.initialized_overlay_id = None;
        }
        if self.pending_filter_clear {
            self.pending_filter_clear = false;
            cx.defer_in(window, |this, window, cx| {
                let input = this.filter.clone();
                input.update(cx, |state, cx| state.set_value("", window, cx));
            });
        }
        if self.pending_log_filter_clear {
            self.pending_log_filter_clear = false;
            cx.defer_in(window, |this, window, cx| {
                let input = this.log_filter_input.clone();
                input.update(cx, |state, cx| state.set_value("", window, cx));
            });
        }

        // Get current settings for styling
        let settings = self.settings_manager.get_settings();
        let glass_style = self.glass_style_for(&settings.appearance);

        let live_sidebar_width = if self.is_sidebar_collapsed {
            COLLAPSED_SIDEBAR_WIDTH
        } else {
            self.resizable_state
                .read(cx)
                .sizes()
                .first()
                .copied()
                .filter(|width| *width >= px(120.0))
                .unwrap_or(self.sidebar_width)
        };

        let sidebar_width = live_sidebar_width;
        let detail_width = self.detail_width;
        let show_detail = self.show_detail;
        let selected_resource = self.selected_resource.clone();

        let active_view = self.active_view.clone();
        let is_sidebar_collapsed = self.is_sidebar_collapsed;

        // Get theme colors
        let colors = settings.appearance.theme.colors();

        // The window and every content surface stay opaque. Liquid Glass is
        // reserved for the optional sidebar navigation material only.
        let root_bg: Hsla = colors.bg_app.into();
        let window_active = window.is_window_active();
        // Nonessential app animations are gated by the preference and respect
        // the platform Reduce Motion flag through GPUI's reduce_motion().
        let _reduce_motion = cx.reduce_motion()
            || self.force_reduce_motion
            || !settings.appearance.animations_enabled;

        let sidebar_column = div()
            .w(sidebar_width)
            .h_full()
            .min_h_0()
            .overflow_hidden()
            .when(!window_active, |el| el.opacity(0.72))
            .child({
                let weak = cx.entity().downgrade();
                let weak_catalog = weak.clone();
                let weak_ctx_menu = weak.clone();
                let weak_cloud_connect = weak.clone();
                let weak_switch = weak.clone();

                let connection_label = match &self.connection_status {
                    ConnectionStatus::Connected => "Connected".to_string(),
                    ConnectionStatus::Connecting => "Connecting…".to_string(),
                    ConnectionStatus::Error(_) => "Connection issue".to_string(),
                };
                let weak_refresh = weak.clone();
                let weak_settings = weak.clone();
                let weak_sidebar_pref = weak.clone();
                let manager_sidebar = self.settings_manager.clone();
                Sidebar::new(
                    glass_style,
                    &settings.appearance,
                    &active_view,
                    self.capability_registry.capabilities,
                    is_sidebar_collapsed,
                    self.current_context.clone(),
                    self.available_contexts.clone(),
                    settings.kubernetes.pinned_contexts.clone(),
                    settings.kubernetes.pinned_namespaces.clone(),
                    settings.ui.sidebar_collapsed_groups.clone(),
                    settings.ui.sidebar_hidden_items.clone(),
                    settings.ui.sidebar_item_order.clone(),
                    move |pref: crate::ui::sidebar::SidebarPref, _win, cx| {
                        let _ = manager_sidebar.update_settings(|settings| match pref.clone() {
                            crate::ui::sidebar::SidebarPref::ToggleGroup(group) => {
                                if let Some(index) = settings
                                    .ui
                                    .sidebar_collapsed_groups
                                    .iter()
                                    .position(|entry| entry == &group)
                                {
                                    settings.ui.sidebar_collapsed_groups.remove(index);
                                } else {
                                    settings.ui.sidebar_collapsed_groups.push(group);
                                }
                            }
                            crate::ui::sidebar::SidebarPref::ToggleHidden(id) => {
                                if let Some(index) = settings
                                    .ui
                                    .sidebar_hidden_items
                                    .iter()
                                    .position(|entry| entry == &id)
                                {
                                    settings.ui.sidebar_hidden_items.remove(index);
                                } else {
                                    settings.ui.sidebar_hidden_items.push(id);
                                }
                            }
                            crate::ui::sidebar::SidebarPref::ShowAllHidden => {
                                settings.ui.sidebar_hidden_items.clear();
                            }
                            crate::ui::sidebar::SidebarPref::Reorder(ordered) => {
                                settings
                                    .ui
                                    .sidebar_item_order
                                    .retain(|id| !ordered.iter().any(|entry| entry == id));
                                settings.ui.sidebar_item_order.extend(ordered);
                            }
                        });
                        let _ = weak_sidebar_pref.update(cx, |_this, cx| cx.notify());
                    },
                    self.show_context_menu,
                    match self.connection_status {
                        ConnectionStatus::Connected => colors.status_ok,
                        ConnectionStatus::Connecting => colors.status_warning,
                        ConnectionStatus::Error(_) => colors.status_error,
                    },
                    connection_label,
                    self.auth_report
                        .as_ref()
                        .filter(|report| report.needs_attention())
                        .map(|report| {
                            (report.summary(chrono::Utc::now().timestamp_millis()), true)
                        }),
                    move |_win, cx| {
                        let _ = weak_refresh.update(cx, |this, cx| {
                            this.manual_refresh(cx);
                        });
                    },
                    move |_win, cx| {
                        let _ = weak_settings.update(cx, |this, cx| {
                            this.toggle_settings(cx);
                            cx.notify();
                        });
                    },
                    move |view, _win, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            if !matches!(view, ActiveView::Logs(_)) {
                                this.open_view_tab(view, cx);
                            }
                        });
                    },
                    move |_win, cx| {
                        let _ = weak_catalog.update(cx, |this, cx| {
                            this.open_catalog(cx);
                            cx.notify();
                        });
                    },
                    move |_win, cx| {
                        let _ = weak_ctx_menu.update(cx, |this, cx| {
                            this.toggle_context_menu();
                            cx.notify();
                        });
                    },
                    move |ctx, _win, cx| {
                        let _ = weak_switch.update(cx, |this, cx| {
                            this.switch_context(ctx, cx);
                            this.show_context_menu = false;
                            cx.notify();
                        });
                    },
                    move |_win, cx| {
                        let _ = weak_cloud_connect.update(cx, |this, cx| {
                            this.open_cloud_connect(cx);
                        });
                    },
                    {
                        let weak_pin = cx.entity().downgrade();
                        move |context, _win, cx| {
                            let _ = weak_pin.update(cx, |this, cx| {
                                this.toggle_pin_context(context, cx);
                            });
                        }
                    },
                    {
                        let weak_pin = cx.entity().downgrade();
                        move |namespace, _win, cx| {
                            let _ = weak_pin.update(cx, |this, cx| {
                                this.toggle_pin_namespace(namespace, cx);
                            });
                        }
                    },
                    {
                        let weak_ns = cx.entity().downgrade();
                        move |namespace, _win, cx| {
                            let _ = weak_ns.update(cx, |this, cx| {
                                this.select_namespace(namespace, cx);
                            });
                        }
                    },
                )
            });
        let split_element: Option<AnyElement> = self
            .split_pane
            .clone()
            .map(|split| self.render_split_pane(&split, glass_style, &colors, cx));
        let view_element: AnyElement = match active_view {
            ActiveView::Dashboard => DashboardView::new(
                glass_style,
                &colors,
                self.current_context.clone(),
                self.overview.clone(),
                self.is_dashboard_loading,
                self.pod_metrics.clone(),
                self.node_metrics.clone(),
                self.usage_history.clone(),
                self.observability.clone(),
                self.observability_loading,
                self.ebpf_metrics.clone(),
            )
            .render()
            .into_any_element(),
            ActiveView::Accelerators => self.render_extension_screen(
                ExtensionViewKind::Accelerators,
                &colors,
                glass_style,
                cx,
            ),
            ActiveView::Inference => {
                self.render_extension_screen(ExtensionViewKind::Inference, &colors, glass_style, cx)
            }
            ActiveView::Training => {
                self.render_extension_screen(ExtensionViewKind::Training, &colors, glass_style, cx)
            }
            ActiveView::Data => {
                self.render_extension_screen(ExtensionViewKind::Data, &colors, glass_style, cx)
            }
            ActiveView::VirtualMachines => self.render_extension_screen(
                ExtensionViewKind::VirtualMachines,
                &colors,
                glass_style,
                cx,
            ),
            ActiveView::CiCd => crate::ui::views::quiet_modules::render_cicd_view(&colors),
            ActiveView::ObservabilityHub => {
                crate::ui::views::quiet_modules::render_observability_hub_view(&colors)
            }
            ActiveView::AgentOps => crate::ui::views::quiet_modules::render_agentops_view(&colors),
            ActiveView::DataPipelines => {
                crate::ui::views::quiet_modules::render_data_mlops_view(&colors)
            }
            ActiveView::LlmOps => crate::ui::views::quiet_modules::render_llmops_view(&colors),
            ActiveView::Plugins => crate::ui::views::quiet_modules::render_plugins_view(&colors),
            ActiveView::Resources(kind) => {
                let detail_width = if show_detail { detail_width } else { px(0.0) };
                let available =
                    (window.viewport_size().width - sidebar_width - detail_width).max(px(420.0));
                self.update_resource_table_width(available, cx);
                let count_label = {
                    let table = self.resource_table.read(cx);
                    let delegate = table.delegate();
                    let base = if delegate.has_query() {
                        format!("{} of {}", delegate.visible_row_count(), delegate.total())
                    } else {
                        format!("{}", delegate.total())
                    };
                    if self.multi_selected.len() > 1 {
                        format!("{base} · {} selected", self.multi_selected.len())
                    } else {
                        base
                    }
                };
                ResourceListView::new(
                    kind,
                    &self.resource_table,
                    count_label,
                    glass_style,
                    &self.filter,
                    &colors,
                )
                .into_any_element()
            }
            ActiveView::Logs(log_view) => {
                let weak_close = cx.entity().downgrade();
                let weak_toggle = cx.entity().downgrade();
                let weak_cycle = cx.entity().downgrade();
                let weak_previous = cx.entity().downgrade();
                let weak_timestamps = cx.entity().downgrade();
                let weak_wrap = cx.entity().downgrade();
                let weak_errors = cx.entity().downgrade();
                let weak_download = cx.entity().downgrade();
                let weak_copy = cx.entity().downgrade();
                let filter_input = self.log_filter_input.clone();

                log_view
                    .render(
                        move |_event, _win, cx| {
                            let _ = weak_close.update(cx, |this, cx| {
                                this.log_follow_handles.clear();
                                this.active_view = ActiveView::Resources(ResourceKind::Pod);
                                this.sync_active_tab_title();
                                cx.notify();
                            });
                        },
                        move |_event, _win, cx| {
                            let _ = weak_toggle.update(cx, |this, cx| {
                                let mut start_follow = None;
                                let mut stop_follow = false;
                                if let ActiveView::Logs(view) = &mut this.active_view {
                                    let new_following = !view.is_following;
                                    if new_following && view.previous {
                                        view.set_previous(false);
                                    }
                                    view.set_following(new_following);
                                    view.set_message(None);
                                    if new_following {
                                        start_follow = Some((
                                            view.pod_name.clone(),
                                            view.namespace.clone(),
                                            view.selected_container.clone(),
                                            view.previous,
                                            view.show_timestamps,
                                        ));
                                    } else {
                                        stop_follow = true;
                                    }
                                }
                                if stop_follow {
                                    this.log_follow_handles.clear();
                                }
                                if let Some((pod, ns, container, previous, timestamps)) =
                                    start_follow
                                {
                                    this.start_log_follow(
                                        pod, ns, container, previous, timestamps, cx,
                                    );
                                }
                                cx.notify();
                            });
                        },
                        move |_event, _win, cx| {
                            let _ = weak_cycle.update(cx, |this, cx| {
                                this.handle_log_cycle_container(cx);
                            });
                        },
                        move |_event, _win, cx| {
                            let _ = weak_previous.update(cx, |this, cx| {
                                if let ActiveView::Logs(view) = &mut this.active_view {
                                    let next = !view.previous;
                                    view.set_previous(next);
                                    if next {
                                        view.set_following(false);
                                        if view.selected_container.is_none() {
                                            if let Some(container) =
                                                view.containers.first().cloned()
                                            {
                                                view.set_container(Some(container));
                                            }
                                        }
                                    }
                                }
                                this.log_follow_handles.clear();
                                this.reload_logs(cx);
                                cx.notify();
                            });
                        },
                        move |_event, _win, cx| {
                            let _ = weak_timestamps.update(cx, |this, cx| {
                                let mut restart_follow = None;
                                if let ActiveView::Logs(view) = &mut this.active_view {
                                    let next = !view.show_timestamps;
                                    view.set_timestamps(next);
                                    if view.is_following {
                                        restart_follow = Some((
                                            view.pod_name.clone(),
                                            view.namespace.clone(),
                                            view.selected_container.clone(),
                                            view.previous,
                                            view.show_timestamps,
                                        ));
                                    }
                                }
                                if let Some((pod, ns, container, previous, timestamps)) =
                                    restart_follow
                                {
                                    this.start_log_follow(
                                        pod, ns, container, previous, timestamps, cx,
                                    );
                                } else {
                                    this.log_follow_handles.clear();
                                    this.reload_logs(cx);
                                }
                                cx.notify();
                            });
                        },
                        move |_event, _win, cx| {
                            let _ = weak_wrap.update(cx, |this, cx| {
                                if let ActiveView::Logs(view) = &mut this.active_view {
                                    let next = !view.wrap;
                                    view.set_wrap(next);
                                }
                                cx.notify();
                            });
                        },
                        move |_event, _win, cx| {
                            let _ = weak_errors.update(cx, |this, cx| {
                                if let ActiveView::Logs(view) = &mut this.active_view {
                                    let next = !view.errors_only;
                                    view.set_errors_only(next);
                                }
                                cx.notify();
                            });
                        },
                        move |_event, _win, cx| {
                            let _ = weak_download.update(cx, |this, cx| {
                                this.download_logs(cx);
                            });
                        },
                        move |_event, _win, cx| {
                            let _ = weak_copy.update(cx, |this, cx| {
                                let command = match &this.active_view {
                                    ActiveView::Logs(view) => kubectl::kubectl_logs(
                                        &view.namespace,
                                        &view.pod_name,
                                        view.selected_container.as_deref(),
                                        view.previous,
                                    ),
                                    _ => return,
                                };
                                this.copy_text(command, "kubectl logs command", cx);
                            });
                        },
                        filter_input,
                        &colors,
                    )
                    .into_any_element()
            }
        };
        let main_content = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .when(self.is_time_traveling(), |el| {
                el.border_2().border_color(colors.status_warning)
            })
            .children(self.render_error_banner(cx, &colors))
            .children(self.render_notice_banner(&colors, cx))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .overflow_hidden()
                            .child(view_element),
                    )
                    .children(split_element),
            );
        let detail = if show_detail {
            let weak = cx.entity().downgrade();
            let selected = selected_resource.clone();
            let namespace = selected
                .as_ref()
                .and_then(|r| r.namespace.clone())
                .unwrap_or_default();
            let show_flows_tab = self
                .capability_registry
                .has(ClusterCapabilities::CILIUM_HUBBLE)
                && selected
                    .as_ref()
                    .is_some_and(|r| r.kind == ResourceKind::Pod);
            let flow_rows = self.hubble_flows.filtered(if self.hubble_dropped_only {
                HubbleFilter::DroppedOnly
            } else {
                HubbleFilter::All
            });
            let inspector_extras = crate::ui::detail_view::InspectorExtras {
                gitops_owner: self.gitops_owner_for_selected(),
                read_only: self.is_mutation_blocked(),
                show_flows_tab,
                flows: flow_rows,
                flow_dropped_only: self.hubble_dropped_only,
                flow_status: self.hubble_status.clone(),
                flow_error: self.hubble_error.clone(),
                events: self
                    .overview
                    .as_ref()
                    .map(|overview| overview.recent_events.clone())
                    .unwrap_or_default(),
            };

            let weak_close = weak.clone();
            let weak_tab = weak.clone();
            let weak_restart = weak.clone();
            let weak_delete = weak.clone();
            let weak_force_delete = weak.clone();
            let weak_confirm_delete = weak.clone();
            let weak_cancel_delete = weak.clone();
            let weak_admin = weak.clone();
            let weak_ref = weak.clone();
            let weak_copy_kubectl = weak.clone();
            let weak_copy_yaml = weak.clone();
            let weak_export_yaml = weak.clone();
            div().w(detail_width).h_full().child(DetailView::new(
                selected_resource.clone(),
                self.inspector_tab,
                glass_style,
                move |tab, _win, cx| {
                    let _ = weak_tab.update(cx, |this, cx| {
                        this.inspector_tab = tab;
                        if tab == InspectorTab::NetworkFlows {
                            if let Some(resource) = this.selected_resource.clone() {
                                this.start_hubble_flows(&resource, cx);
                            }
                        } else {
                            this.stop_hubble_flows();
                        }
                        this.save_active_tab_state();
                        cx.notify();
                    });
                },
                move |pod_name, _win, cx| {
                    let ns = namespace.clone();
                    let _ = weak.clone().update(cx, |this, cx| {
                        this.open_pod_logs(pod_name.clone(), ns.clone(), cx);
                    });
                },
                move |res, _win, cx| {
                    let _ = weak_restart.update(cx, |this, cx| {
                        this.restart_resource(res, cx);
                    });
                },
                move |res, _win, cx| {
                    let _ = weak_delete.update(cx, |this, cx| {
                        this.request_delete(res);
                        cx.notify();
                    });
                },
                move |res, _win, cx| {
                    let _ = weak_force_delete.update(cx, |this, cx| {
                        this.request_delete(res);
                        this.pending_force_delete = true;
                        cx.notify();
                    });
                },
                move |action, res, _win, cx| {
                    let _ = weak_admin.update(cx, |this, cx| {
                        this.handle_admin_action(action, res, cx);
                        cx.notify();
                    });
                },
                move |reference, _win, cx| {
                    let _ = weak_ref.update(cx, |this, cx| {
                        this.navigate_to_reference(reference, cx);
                    });
                },
                move |res, _win, cx| {
                    let _ = weak_copy_kubectl.update(cx, |this, cx| {
                        let command = kubectl::kubectl_resource(&res);
                        this.copy_text(command, "kubectl command", cx);
                    });
                },
                move |res, _win, cx| {
                    let _ = weak_copy_yaml.update(cx, |this, cx| {
                        this.copy_clean_yaml(res, cx);
                    });
                },
                move |res, _win, cx| {
                    let _ = weak_export_yaml.update(cx, |this, cx| {
                        this.export_yaml(res, cx);
                    });
                },
                self.pending_delete.clone(),
                self.is_deleting,
                self.pending_force_delete,
                move |_, _win, cx| {
                    let _ = weak_confirm_delete.update(cx, |this, cx| {
                        this.confirm_delete(cx);
                    });
                },
                move |_, _win, cx| {
                    let _ = weak_cancel_delete.update(cx, |this, cx| {
                        this.cancel_delete();
                        cx.notify();
                    });
                },
                move |_, _win, cx| {
                    let _ = weak_close.update(cx, |this, cx| {
                        this.close_detail(cx);
                        cx.notify();
                    });
                },
                {
                    let weak_toggle_flow = cx.entity().downgrade();
                    move |_, _win, cx| {
                        let _ = weak_toggle_flow.update(cx, |this, cx| {
                            this.toggle_hubble_dropped(cx);
                        });
                    }
                },
                inspector_extras,
                self.observability.clone(),
                self.observability_loading,
                window_active,
                &colors,
            ))
        } else {
            div()
        };
        let main_area = div()
            .flex()
            .flex_row()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .child(main_content)
            .child(detail);

        let workspace = if is_sidebar_collapsed {
            div()
                .flex()
                .flex_row()
                .flex_1()
                .min_h_0()
                .h_full()
                .w_full()
                .child(sidebar_column)
                .child(main_area)
                .into_any_element()
        } else {
            let persist_weak = cx.entity().downgrade();
            h_resizable("workspace-split")
                .with_state(&self.resizable_state)
                .on_resize(move |state, _window, cx| {
                    let width = state.read(cx).sizes().first().copied().unwrap_or(px(220.0));
                    let _ = persist_weak.update(cx, |this, cx| {
                        this.sidebar_width = width;
                        let saved = width / px(1.0);
                        this.settings_manager
                            .update_settings(move |settings| {
                                settings.appearance.sidebar_width = saved;
                            })
                            .ok();
                        cx.notify();
                    });
                })
                .child(
                    resizable_panel()
                        .size(sidebar_width)
                        .size_range(px(180.0)..px(420.0))
                        .fixed()
                        .child(sidebar_column),
                )
                .child(
                    resizable_panel()
                        .size_range(px(360.0)..Pixels::MAX)
                        .child(main_area),
                )
                .into_any_element()
        };

        let content = div()
            .flex()
            .flex_col()
            .size_full()
            .bg(root_bg)
            .text_color(colors.text_primary)
            .font_family(crate::theme::FONT_SANS)
            .child(
                div()
                    .w_full()
                    .when(!window_active, |el| el.opacity(0.68))
                    .child(self.render_title_bar(sidebar_width, window, cx, &colors)),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(workspace),
            )
            .when(self.dvr.is_some(), |el| {
                el.child(self.render_dvr_surface(&colors, cx))
            });

        let overlay = self.render_overlay(&colors, cx);

        let finops_surfaces = self.render_finops_surfaces(&colors, cx);

        div()
            .relative()
            .size_full()
            .child(content)
            .children(finops_surfaces)
            .children(overlay)
            .into_any_element()
    }
}

/// Namespace options shown in the picker. System namespaces are hidden unless
/// the preference is enabled, but the currently selected one is always kept so
/// the picker never loses track of the active scope.
fn visible_namespaces(
    mut namespaces: Vec<String>,
    show_system: bool,
    selected: Option<&str>,
) -> Vec<String> {
    if !show_system {
        namespaces.retain(|namespace| {
            !matches!(
                namespace.as_str(),
                "kube-system" | "kube-public" | "kube-node-lease"
            )
        });
    }
    if let Some(selected) = selected {
        if !namespaces.iter().any(|namespace| namespace == selected) {
            namespaces.push(selected.to_string());
            namespaces.sort();
        }
    }
    namespaces
}

/// Width of the sidebar zone inside the title bar. The kit title bar already
/// reserves space for the macOS traffic lights (80px) or the platform inset
/// (12px); the sidebar zone is whatever remains up to the sidebar divider.
/// When the sidebar is collapsed on macOS the traffic lights cover the zone
/// entirely, so the rail toggle moves into the content toolbar instead.
fn titlebar_sidebar_zone(sidebar_width: Pixels, collapsed: bool, is_macos: bool) -> Pixels {
    let reserved = if is_macos {
        if collapsed {
            px(56.0)
        } else {
            px(80.0)
        }
    } else {
        px(12.0)
    };
    (sidebar_width - reserved).max(px(0.0))
}

/// Collapse a modal's message and error into a single status line.
fn overlay_status(message: Option<&str>, error: Option<&str>) -> Option<(String, bool)> {
    if let Some(error) = error {
        return Some((error.to_string(), true));
    }
    message.map(|message| (message.to_string(), false))
}

fn describe_drain(report: &DrainReport) -> String {
    let mut text = format!("Evicted {} pods", report.evicted);
    if !report.skipped.is_empty() {
        text.push_str(&format!(
            " · {} skipped (DaemonSet, mirror or terminating)",
            report.skipped.len()
        ));
    }
    if !report.failures.is_empty() {
        text.push_str(&format!(". Failures: {}", report.failures.join("; ")));
    }
    text
}

fn mutation_block_reason_for(time_traveling: bool, read_only: bool) -> Option<String> {
    if time_traveling {
        Some("Read-only in Time-Travel Mode. Click 'Return to Live' to act.".to_string())
    } else if read_only {
        Some("Read-only mode enabled.".to_string())
    } else {
        None
    }
}

fn update_gpu_map_from_dcgm(dcgm: &[crate::modules::gpu::dcgm::DcgmGpuMetrics], map: &DvrGpuMap) {
    let mib = 1024.0 * 1024.0;
    let mut util_by_key: std::collections::HashMap<String, f64> = std::collections::HashMap::new();
    let mut vram_by_key: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
    for row in dcgm {
        let mut keys = vec![row.key.node.clone()];
        if let (Some(namespace), Some(pod)) = (
            row.key.pod_namespace.as_deref(),
            row.key.pod_name.as_deref(),
        ) {
            keys.push(format!("{namespace}/{pod}"));
        }
        for key in keys {
            if key.is_empty() {
                continue;
            }
            if let Some(util) = row.gpu_util_pct {
                let entry = util_by_key.entry(key.clone()).or_insert(f64::MIN);
                if f64::from(util) > *entry {
                    *entry = f64::from(util);
                }
            }
            if let Some(used) = row.fb_used_mib {
                *vram_by_key.entry(key).or_default() += (used as f64 * mib) as i64;
            }
        }
    }
    if let Ok(mut guard) = map.write() {
        guard.clear();
        for (key, util) in util_by_key {
            let vram = vram_by_key.get(&key).copied();
            guard.insert(key, (util, vram));
        }
    }
}

fn is_permission_or_missing_error_text(error: &str) -> bool {
    let lower = error.to_lowercase();
    lower.contains("403")
        || lower.contains("forbidden")
        || lower.contains("404")
        || lower.contains("not found")
}

fn dvr_event_to_resource_item(event: DvrEvent) -> ResourceItem {
    let status = if event.severity > 0 {
        "Warning".to_string()
    } else {
        "Normal".to_string()
    };
    let timestamp = chrono::DateTime::<chrono::Utc>::from_timestamp_millis(event.ts_ms)
        .map(|time| time.to_rfc3339())
        .unwrap_or_default();
    let metadata = serde_json::json!({
        "kind": "Event",
        "metadata": {
            "name": format!("{}.{}", event.name, event.ts_ms),
            "namespace": event.namespace,
        },
        "involvedObject": {
            "kind": event.kind,
            "namespace": event.namespace,
            "name": event.name,
            "uid": event.uid,
        },
        "reason": event.reason,
        "message": event.message,
        "type": status,
        "lastTimestamp": timestamp,
    });
    ResourceItem {
        kind: ResourceKind::Event,
        name: format!("{}.{}", event.name, event.reason),
        namespace: if event.namespace.is_empty() {
            None
        } else {
            Some(event.namespace)
        },
        status,
        age: event_age_ms(event.ts_ms),
        restart_count: None,
        node_name: None,
        pod_ip: None,
        metadata,
    }
}

fn format_exec_output(output: &ExecOutput) -> String {
    let mut text = String::new();
    if !output.stdout.trim().is_empty() {
        text.push_str(output.stdout.trim_end());
    }
    if !output.stderr.trim().is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str("stderr:\n");
        text.push_str(output.stderr.trim_end());
    }
    if text.is_empty() {
        text.push_str("(no output)");
    }
    text
}

async fn send_kube_request(
    client: &KubeClient,
    method: &str,
    path: &str,
    body: Option<&serde_json::Value>,
    content_type: &str,
    dry_run: bool,
) -> Result<String, String> {
    let kube = client
        .get_client()
        .await
        .map_err(|error| format!("{error:#}"))?;
    let uri = if dry_run {
        if path.contains('?') {
            format!("{path}&dryRun=All")
        } else {
            format!("{path}?dryRun=All")
        }
    } else {
        path.to_string()
    };
    let payload = match body {
        Some(body) => serde_json::to_vec(body).map_err(|error| error.to_string())?,
        None => Vec::new(),
    };
    let mut builder = http::Request::builder().method(method).uri(&uri);
    if body.is_some()
        || method.eq_ignore_ascii_case("PATCH")
        || method.eq_ignore_ascii_case("POST")
        || method.eq_ignore_ascii_case("PUT")
    {
        builder = builder.header("content-type", content_type);
    }
    let request = builder.body(payload).map_err(|error| error.to_string())?;
    kube.request_text(request)
        .await
        .map_err(|error| format!("{error:#}"))
}

fn dry_run_unsupported(error: &str) -> bool {
    let lower = error.to_lowercase();
    lower.contains("dryrun")
        || lower.contains("dry run")
        || lower.contains("unsupported")
        || lower.contains(" 400")
        || lower.contains(" 405")
        || lower.contains("bad request")
}

fn push_console_chunk(lines: &mut Vec<String>, chunk: &str, cap: usize) {
    if lines.is_empty() {
        lines.push(String::new());
    }
    let normalized = chunk.replace("\r\n", "\n").replace('\r', "");
    let mut pieces = normalized.split('\n');
    let first = pieces.next().unwrap_or("");
    if let Some(last) = lines.last_mut() {
        last.push_str(first);
    }
    for piece in pieces {
        lines.push(piece.to_string());
    }
    if lines.len() > cap {
        let excess = lines.len() - cap;
        lines.drain(..excess);
    }
}

#[cfg(test)]
mod tests {
    use super::{
        describe_drain, filter_palette_entries, format_exec_output, mutation_block_reason_for,
        overlay_status, visible_namespaces, PaletteAction, PaletteEntry,
    };
    use crate::kubernetes::admin::{DrainReport, ExecOutput};
    use crate::settings::Theme;
    use crate::theme::ThemeExt;
    use gpui::px;

    #[::core::prelude::v1::test]
    fn traffic_lights_center_in_the_titlebar() {
        // Native macOS traffic-light buttons are 14px tall.
        assert_eq!(
            super::TRAFFIC_LIGHT_Y + px(7.0),
            super::TITLEBAR_HEIGHT / 2.0
        );
    }

    #[::core::prelude::v1::test]
    fn titlebar_sidebar_zone_aligns_with_the_sidebar_divider() {
        // macOS expanded: 80px traffic-light inset comes out of the 220px sidebar.
        assert_eq!(
            super::titlebar_sidebar_zone(px(220.0), false, true),
            px(140.0)
        );
        // macOS collapsed: the traffic lights own the leading area.
        assert_eq!(
            super::titlebar_sidebar_zone(super::COLLAPSED_SIDEBAR_WIDTH, true, true),
            px(40.0)
        );
        // Linux/Windows: only the 12px platform inset comes out.
        assert_eq!(
            super::titlebar_sidebar_zone(px(220.0), false, false),
            px(208.0)
        );
        assert_eq!(
            super::titlebar_sidebar_zone(px(52.0), true, false),
            px(40.0)
        );
        // Never negative, even if a tiny sidebar is configured.
        assert_eq!(super::titlebar_sidebar_zone(px(20.0), false, true), px(0.0));
    }

    #[test]
    fn workspace_tabs_match_views_by_identity() {
        use super::TabState;
        use crate::kubernetes::ResourceKind;
        use crate::ui::{ActiveView, InspectorTab};

        let tab = |view| TabState {
            view,
            selected_namespace: None,
            selected_resource: None,
            show_detail: false,
            inspector_tab: InspectorTab::Summary,
        };
        let dashboard = tab(ActiveView::Dashboard);
        let pods = tab(ActiveView::Resources(ResourceKind::Pod));
        let accelerators = tab(ActiveView::Accelerators);

        assert!(super::KubeSparkApp::tab_matches_view(
            &dashboard,
            &ActiveView::Dashboard
        ));
        assert!(!super::KubeSparkApp::tab_matches_view(
            &dashboard,
            &ActiveView::Resources(ResourceKind::Pod)
        ));
        assert!(super::KubeSparkApp::tab_matches_view(
            &pods,
            &ActiveView::Resources(ResourceKind::Pod)
        ));
        assert!(!super::KubeSparkApp::tab_matches_view(
            &pods,
            &ActiveView::Resources(ResourceKind::Service)
        ));
        assert!(super::KubeSparkApp::tab_matches_view(
            &accelerators,
            &ActiveView::Accelerators
        ));
        assert!(!super::KubeSparkApp::tab_matches_view(
            &accelerators,
            &ActiveView::Inference
        ));

        assert_eq!(
            super::KubeSparkApp::tab_icon_for_view(&ActiveView::Dashboard),
            super::icons::DASHBOARD
        );
        for kind in ResourceKind::all() {
            let view = ActiveView::Resources(kind.clone());
            assert!(
                !super::KubeSparkApp::tab_icon_for_view(&view).is_empty(),
                "missing tab icon for {kind:?}"
            );
        }
        assert_eq!(
            super::KubeSparkApp::tab_icon_for_view(&ActiveView::Accelerators),
            super::icons::ACCELERATORS
        );
        assert_eq!(
            super::KubeSparkApp::tab_icon_for_view(&ActiveView::Inference),
            super::icons::INFERENCE
        );
        assert_eq!(
            super::KubeSparkApp::tab_icon_for_view(&ActiveView::Training),
            super::icons::TRAINING
        );
        assert_eq!(
            super::KubeSparkApp::tab_icon_for_view(&ActiveView::Data),
            super::icons::STORAGE
        );
        assert_eq!(
            super::KubeSparkApp::tab_icon_for_view(&ActiveView::VirtualMachines),
            super::icons::VIRTUAL_MACHINE
        );
    }

    #[test]
    fn palette_filters_by_label_and_keywords() {
        let entries = vec![
            PaletteEntry::new(
                "Pods".to_string(),
                "Workloads",
                "pods workloads",
                PaletteAction::Dashboard,
            ),
            PaletteEntry::new(
                "Namespace: chesster".to_string(),
                "Namespace",
                "namespace chesster",
                PaletteAction::Dashboard,
            ),
            PaletteEntry::new(
                "Logs".to_string(),
                "View",
                "logs view follow",
                PaletteAction::Dashboard,
            ),
        ];

        assert_eq!(filter_palette_entries("", &entries).len(), 3);
        assert_eq!(filter_palette_entries("pod", &entries).len(), 1);
        assert_eq!(
            filter_palette_entries("  CHESS  ", &entries)
                .first()
                .map(|entry| entry.label.clone()),
            Some("Namespace: chesster".to_string())
        );
        assert_eq!(
            filter_palette_entries("workloads", &entries)
                .first()
                .map(|entry| entry.label.clone()),
            Some("Pods".to_string())
        );
        assert!(filter_palette_entries("nosuchthing", &entries).is_empty());
    }

    #[test]
    fn namespaces_respect_the_system_namespace_preference() {
        let all = vec![
            "default".to_string(),
            "kube-system".to_string(),
            "kube-public".to_string(),
            "kube-node-lease".to_string(),
            "chesster".to_string(),
        ];
        assert_eq!(visible_namespaces(all.clone(), true, None).len(), 5);
        assert_eq!(
            visible_namespaces(all.clone(), false, None),
            vec!["default".to_string(), "chesster".to_string()]
        );
        assert_eq!(
            visible_namespaces(all, false, Some("kube-system")),
            vec![
                "chesster".to_string(),
                "default".to_string(),
                "kube-system".to_string()
            ]
        );
    }

    #[test]
    fn drain_reports_summarise_skips_and_failures() {
        let clean = DrainReport {
            evicted: 3,
            skipped: Vec::new(),
            failures: Vec::new(),
        };
        assert_eq!(describe_drain(&clean), "Evicted 3 pods");

        let partial = DrainReport {
            evicted: 2,
            skipped: vec!["kube-system/coredns".to_string()],
            failures: vec!["default/stuck: timeout".to_string()],
        };
        let summary = describe_drain(&partial);
        assert!(summary.contains("1 skipped"));
        assert!(summary.contains("default/stuck: timeout"));
    }

    #[test]
    fn exec_output_marks_stderr_and_empty_results() {
        let empty = ExecOutput {
            stdout: String::new(),
            stderr: String::new(),
            success: true,
        };
        assert_eq!(format_exec_output(&empty), "(no output)");

        let both = ExecOutput {
            stdout: "hello\n".to_string(),
            stderr: "oops\n".to_string(),
            success: false,
        };
        let rendered = format_exec_output(&both);
        assert!(rendered.starts_with("hello"));
        assert!(rendered.contains("stderr:\noops"));
    }

    #[test]
    fn time_travel_blocks_every_mutating_action() {
        let reason = mutation_block_reason_for(true, false).unwrap();
        assert_eq!(
            reason,
            "Read-only in Time-Travel Mode. Click 'Return to Live' to act."
        );
        assert_eq!(
            mutation_block_reason_for(false, true).as_deref(),
            Some("Read-only mode enabled.")
        );
        assert!(mutation_block_reason_for(false, false).is_none());
    }

    #[test]
    fn overlay_status_prefers_errors_over_messages() {
        assert_eq!(overlay_status(None, None), None);
        assert_eq!(
            overlay_status(Some("done"), None),
            Some(("done".to_string(), false))
        );
        assert_eq!(
            overlay_status(Some("done"), Some("failed")),
            Some(("failed".to_string(), true))
        );
    }

    #[::core::prelude::v1::test]
    fn all_themes_have_distinct_backgrounds_and_text() {
        for theme in Theme::all() {
            let colors = theme.colors();
            assert_ne!(
                colors.bg_app, colors.text_primary,
                "Theme {:?} must contrast app background with primary text",
                theme
            );
            assert_ne!(
                colors.bg_panel, colors.accent,
                "Theme {:?} must contrast panel background with accent",
                theme
            );
        }
    }
}

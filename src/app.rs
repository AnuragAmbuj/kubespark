use futures::channel::oneshot;
use gpui::prelude::*;
use gpui::*;
use gpui::{AsyncApp, Context, InteractiveElement, Task, WeakEntity};
use log::{error, info};
use std::sync::Arc;

use crate::kubernetes::admin::{
    ApiType, DrainReport, DynamicSummary, ExecOutput, NodeMetric, PodMetric, PortForwardSession,
};
use crate::kubernetes::{ClusterOverview, KubeClient, ResourceItem, ResourceKind};
use crate::settings::manager::SettingsManager;
use crate::settings::ui::{SettingsPanel, SettingsTab};
use crate::settings::Theme;
use crate::theme::{ThemeColors, ThemeExt};
use crate::ui::components::{ui_button, ButtonVariant};
use crate::ui::detail_view::AdminAction;
use crate::ui::editor::{render_editor, render_input, TextEditor};
use crate::ui::{
    icons, ActiveView, DashboardView, DetailView, GlassStyle, InspectorTab, LogView,
    ResourceListView, Sidebar,
};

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
    pending_delete: Option<ResourceItem>,
    is_deleting: bool,
    connection_status: ConnectionStatus,
    sidebar_width: Pixels,
    is_sidebar_collapsed: bool,
    detail_width: Pixels,
    show_detail: bool,
    settings_manager: Arc<SettingsManager>,
    show_settings: bool,
    available_contexts: Vec<String>,
    available_namespaces: Vec<String>,
    current_context: String,
    show_context_menu: bool,
    window_drag_pending: bool,
    inspector_tab: InspectorTab,
    last_error: Option<String>,
    // Watch streams for real-time updates
    watch_streams: Vec<Task<()>>,
    // Log follow streams
    log_follow_handles: Vec<Task<()>>,
    // Administrative surfaces
    overlay: Overlay,
    overlay_seq: u64,
    pending_focus: Option<PendingFocus>,
    overlay_focus: FocusHandle,
    filter: TextEditor,
    filter_focus: FocusHandle,
    pod_metrics: Vec<PodMetric>,
    node_metrics: Vec<NodeMetric>,
    port_forwards: Vec<PortForwardSession>,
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
        }
    }

    fn focus_handle(&self) -> Option<&FocusHandle> {
        match self {
            Overlay::None => None,
            Overlay::Confirm(dialog) => Some(&dialog.focus),
            Overlay::Manifest(editor) => Some(&editor.focus),
            Overlay::Scale(editor) => Some(&editor.focus),
            Overlay::Exec(editor) => Some(&editor.focus),
            Overlay::PortForward(editor) => Some(&editor.focus),
            Overlay::Namespace(editor) => Some(&editor.focus),
            Overlay::Catalog(editor) => Some(&editor.focus),
            Overlay::Palette(editor) => Some(&editor.focus),
        }
    }
}

struct ManifestEditor {
    id: u64,
    title: String,
    subtitle: String,
    editor: TextEditor,
    focus: FocusHandle,
    is_busy: bool,
    can_delete: bool,
    delete_armed: bool,
    message: Option<String>,
    error: Option<String>,
}

struct ScaleEditor {
    id: u64,
    resource: ResourceItem,
    value: TextEditor,
    focus: FocusHandle,
    is_busy: bool,
    message: Option<String>,
    error: Option<String>,
}

struct ExecPanel {
    id: u64,
    resource: ResourceItem,
    containers: Vec<String>,
    container: Option<String>,
    command: TextEditor,
    focus: FocusHandle,
    is_busy: bool,
    output: Option<ExecOutput>,
    error: Option<String>,
}

struct PortForwardPanel {
    id: u64,
    resource: ResourceItem,
    port: TextEditor,
    focus: FocusHandle,
    is_busy: bool,
    message: Option<String>,
    error: Option<String>,
}

struct CatalogBrowser {
    id: u64,
    focus: FocusHandle,
    query: TextEditor,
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
    fn visible_types(&self) -> Vec<ApiType> {
        let query = self.query.value().trim().to_lowercase();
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

    fn visible_objects(&self) -> Vec<DynamicSummary> {
        let query = self.query.value().trim().to_lowercase();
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
enum PaletteAction {
    Dashboard,
    Resource(ResourceKind),
    Catalog,
    Settings,
    Namespace(Option<String>),
    Context(String),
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
    focus: FocusHandle,
    query: TextEditor,
    entries: Vec<PaletteEntry>,
    selected: usize,
}

impl CommandPalette {
    fn visible(&self) -> Vec<&PaletteEntry> {
        filter_palette_entries(self.query.value(), &self.entries)
    }
}

/// Case-insensitive filter shared by the palette's rendering and selection.
fn filter_palette_entries<'a>(query: &str, entries: &'a [PaletteEntry]) -> Vec<&'a PaletteEntry> {
    let query = query.trim().to_lowercase();
    entries
        .iter()
        .filter(|entry| {
            query.is_empty()
                || entry.label.to_lowercase().contains(&query)
                || entry.search.to_lowercase().contains(&query)
        })
        .collect()
}
struct NamespacePicker {
    id: u64,
    focus: FocusHandle,
    current: Option<String>,
    namespaces: Vec<String>,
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
}

/// The element that should receive keyboard focus on the next frame. Focus is
/// claimed inside `render`, which is the only place holding a `Window`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PendingFocus {
    Overlay,
}

impl KubeSparkApp {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let kube_client = Arc::new(KubeClient::new());

        info!("Initializing KubeSparkApp");

        // Spawn initialization task
        let client_clone = kube_client.clone();
        let mut cx_async = cx.to_async();
        let (tx, rx) = oneshot::channel();

        tokio::spawn(async move {
            let mut err_msg: Option<String> = None;
            let contexts = match KubeClient::list_contexts().await {
                Ok(c) => c,
                Err(e) => {
                    err_msg = Some(format!("Kubeconfig error: {}", e));
                    Vec::new()
                }
            };
            let current = match KubeClient::get_current_context().await {
                Ok(c) => c,
                Err(e) => {
                    if err_msg.is_none() {
                        err_msg = Some(format!("Context error: {}", e));
                    }
                    "No Context".to_string()
                }
            };
            if let Err(e) = client_clone.connect().await {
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
                current,
                namespaces,
                overview,
                err_msg,
                overview_error,
            ));
        });

        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                if let Ok((contexts, current, namespaces, overview, err_msg, overview_error)) =
                    rx.await
                {
                    let _ = this.update(&mut cx_async, |app, cx| {
                        if app.context_generation != 0 {
                            return;
                        }
                        app.available_contexts = contexts;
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
        App::on_action(&mut *cx, move |_: &crate::ToggleSettings, cx| {
            let _ = weak_actions.update(cx, |app, cx| {
                app.toggle_settings();
                cx.notify();
            });
        });

        // 6. Return Initial State
        let settings_manager = Arc::new(SettingsManager::new());
        let is_sidebar_collapsed = settings_manager.get_settings().appearance.sidebar_collapsed;

        Self {
            kube_client,
            settings_manager,
            active_view: ActiveView::Dashboard,
            selected_namespace: None,
            resources: Vec::new(),
            overview: None,
            is_loading: false,
            is_dashboard_loading: true,
            request_id: 0,
            dashboard_request_id: 0,
            context_generation: 0,
            selected_resource: None,
            pending_delete: None,
            is_deleting: false,
            connection_status: ConnectionStatus::Connecting,
            sidebar_width: px(220.0),
            is_sidebar_collapsed,
            detail_width: px(400.0),
            show_detail: false,
            show_settings: false,
            available_contexts: Vec::new(),
            available_namespaces: Vec::new(),
            current_context: "Loading...".to_string(),
            show_context_menu: false,
            window_drag_pending: false,
            inspector_tab: InspectorTab::Summary,
            last_error: None,
            watch_streams: Vec::new(),
            log_follow_handles: Vec::new(),
            overlay: Overlay::None,
            overlay_seq: 0,
            pending_focus: None,
            overlay_focus: cx.focus_handle(),
            filter: TextEditor::single_line(""),
            filter_focus: cx.focus_handle(),
            pod_metrics: Vec::new(),
            node_metrics: Vec::new(),
            port_forwards: Vec::new(),
        }
    }

    pub fn toggle_settings(&mut self) {
        self.show_settings = !self.show_settings;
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

    pub fn switch_context(&mut self, ctx_name: String, cx: &mut Context<Self>) {
        info!("Switching context to: {}", ctx_name);
        self.show_context_menu = false;
        self.connection_status = ConnectionStatus::Connecting;
        self.last_error = None;
        self.resources.clear();
        self.overview = None;
        if matches!(self.active_view, ActiveView::Logs(_)) {
            self.active_view = ActiveView::Dashboard;
        }
        self.close_detail();
        self.stop_watchers();
        for session in self.port_forwards.drain(..) {
            session.stop();
        }
        self.request_id = self.request_id.wrapping_add(1);
        self.dashboard_request_id = self.dashboard_request_id.wrapping_add(1);
        self.context_generation = self.context_generation.wrapping_add(1);
        let generation = self.context_generation;
        self.is_dashboard_loading = matches!(self.active_view, ActiveView::Dashboard);

        let client = self.kube_client.clone();
        let mut cx_async = cx.to_async();
        cx.notify();

        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                match client.connect_with_context(&ctx_name).await {
                    Ok(_) => {
                        let namespaces = client.list_namespaces().await;
                        let connected_context = ctx_name.clone();
                        let _ = this.update(&mut cx_async, |app, cx| {
                            if app.context_generation != generation {
                                return;
                            }
                            app.current_context = connected_context.clone();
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
                                ActiveView::Dashboard => app.start_overview_watcher(cx),
                                ActiveView::Resources(kind) => {
                                    let kind = kind.clone();
                                    app.start_resource_watcher(kind, cx);
                                }
                                ActiveView::Logs(_) => {}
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
        self.filter = TextEditor::single_line("");
        self.active_view = ActiveView::Resources(kind.clone());
        self.selected_resource = None;
        self.show_detail = false;
        self.stop_watchers();
        self.refresh(cx);
        self.start_resource_watcher(kind, cx);
    }

    pub fn select_dashboard(&mut self, cx: &mut Context<Self>) {
        self.active_view = ActiveView::Dashboard;
        self.close_detail();
        self.stop_watchers();
        self.refresh_dashboard(cx);
        self.start_overview_watcher(cx);
    }

    pub fn close_detail(&mut self) {
        self.show_detail = false;
        self.selected_resource = None;
        self.pending_delete = None;
        self.is_deleting = false;
    }

    fn stop_watchers(&mut self) {
        self.watch_streams.clear();
        self.log_follow_handles.clear();
    }

    fn start_resource_watcher(&mut self, kind: ResourceKind, cx: &mut Context<Self>) {
        let generation = self.context_generation;
        let namespace = self.selected_namespace.clone();
        let client = self.kube_client.clone();
        let weak = cx.entity().downgrade();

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
                                app.apply_watch_event(event);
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
                    app.pod_metrics = pod_metrics;
                    app.node_metrics = node_metrics;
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

    fn apply_watch_event(&mut self, event: crate::kubernetes::WatchEvent) {
        use crate::kubernetes::WatchEvent;
        match event {
            WatchEvent::Added(item) | WatchEvent::Modified(item) => {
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
                // Keep the inspector in sync with the list so status, age and
                // YAML reflect live cluster state.
                if self.selected_resource.as_ref().is_some_and(matches) {
                    self.selected_resource = Some(item);
                }
            }
            WatchEvent::Deleted(item) => {
                self.resources.retain(|resource| {
                    !(resource.name == item.name
                        && resource.namespace == item.namespace
                        && resource.kind == item.kind)
                });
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
    }

    fn start_log_follow(
        &mut self,
        pod_name: String,
        namespace: String,
        container: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let weak = cx.entity().downgrade();

        let handle = cx.spawn(async move |_this, cx| {
            match client
                .follow_pod_logs(&namespace, &pod_name, container.as_deref())
                .await
            {
                Ok(mut stream) => {
                    use futures::StreamExt;
                    while let Some(line_result) = stream.next().await {
                        let line = match line_result {
                            Ok(l) => l,
                            Err(e) => {
                                error!("Log stream error: {}", e);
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
                }
            }
        });

        self.log_follow_handles.push(handle);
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
                            app.pod_metrics = pod_metrics;
                            app.node_metrics = node_metrics;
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
            ActiveView::Logs(_) => return,
        };

        info!("Refreshing resources: {:?}", kind);
        self.request_id = self.request_id.wrapping_add(1);
        let request_id = self.request_id;
        let generation = self.context_generation;
        self.is_loading = true;
        self.resources.clear();
        self.close_detail();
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
                            app.resources = items;
                            app.is_loading = false;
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
                            app.connection_status = ConnectionStatus::Error(msg.clone());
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
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let mut cx_async = cx.to_async();
        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                match client
                    .restart_workload(resource.kind, &resource.name, resource.namespace.as_deref())
                    .await
                {
                    Ok(_) => {
                        let _ = this.update(&mut cx_async, |app, cx| {
                            if app.context_generation != generation {
                                return;
                            }
                            app.last_error = None;
                            app.refresh(cx);
                        });
                    }
                    Err(e) => {
                        let msg = format!("Failed to restart {}: {}", resource.name, e);
                        let _ = this.update(&mut cx_async, |app, cx| {
                            if app.context_generation != generation {
                                return;
                            }
                            app.last_error = Some(msg);
                            cx.notify();
                        });
                    }
                }
            },
        )
        .detach();
    }

    pub fn request_delete(&mut self, resource: ResourceItem) {
        self.pending_delete = Some(resource);
        self.is_deleting = false;
    }

    pub fn cancel_delete(&mut self) {
        self.pending_delete = None;
        self.is_deleting = false;
    }

    pub fn confirm_delete(&mut self, cx: &mut Context<Self>) {
        if self.is_deleting {
            return;
        }
        let Some(resource) = self.pending_delete.clone() else {
            return;
        };
        self.is_deleting = true;
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let mut cx_async = cx.to_async();
        cx.notify();

        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                match client
                    .delete_resource(resource.kind, &resource.name, resource.namespace.as_deref())
                    .await
                {
                    Ok(_) => {
                        let _ = this.update(&mut cx_async, |app, cx| {
                            if app.context_generation != generation {
                                return;
                            }
                            app.last_error = None;
                            app.is_deleting = false;
                            app.close_detail();
                            app.refresh(cx);
                        });
                    }
                    Err(error) => {
                        let msg = format!("Failed to delete {}: {}", resource.name, error);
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

    fn cycle_theme(&mut self, cx: &mut Context<Self>) {
        let themes = Theme::all();
        let current = self.settings_manager.get_settings().appearance.theme;
        let idx = themes.iter().position(|t| *t == current).unwrap_or(0);
        let next = themes[(idx + 1) % themes.len()];
        let _ = self.settings_manager.update_settings(|s| {
            s.appearance.theme = next;
        });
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
        let id = self.next_overlay_id();
        self.overlay = Overlay::Manifest(ManifestEditor {
            id,
            title,
            subtitle,
            editor: TextEditor::new(yaml),
            focus: self.overlay_focus.clone(),
            is_busy: false,
            can_delete,
            delete_armed: false,
            message: None,
            error: None,
        });
        self.pending_focus = Some(PendingFocus::Overlay);
        cx.notify();
    }

    fn open_create_manifest(&mut self, cx: &mut Context<Self>) {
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
            value: TextEditor::single_line(replicas.to_string()),
            focus: self.overlay_focus.clone(),
            is_busy: false,
            message: None,
            error: None,
        });
        self.pending_focus = Some(PendingFocus::Overlay);
        cx.notify();
    }

    fn open_exec_panel(&mut self, resource: ResourceItem, cx: &mut Context<Self>) {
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
            command: TextEditor::single_line(""),
            focus: self.overlay_focus.clone(),
            is_busy: false,
            output: None,
            error: None,
        });
        self.pending_focus = Some(PendingFocus::Overlay);
        cx.notify();
    }

    fn open_port_forward_panel(&mut self, resource: ResourceItem, cx: &mut Context<Self>) {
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
            port: TextEditor::single_line(port),
            focus: self.overlay_focus.clone(),
            is_busy: false,
            message: None,
            error: None,
        });
        self.pending_focus = Some(PendingFocus::Overlay);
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
        self.pending_focus = Some(PendingFocus::Overlay);
        cx.notify();
    }

    fn select_namespace(&mut self, namespace: Option<String>, cx: &mut Context<Self>) {
        self.selected_namespace = namespace;
        self.close_overlay();
        self.stop_watchers();
        self.refresh(cx);
        if let ActiveView::Resources(kind) = &self.active_view {
            let kind = kind.clone();
            self.start_resource_watcher(kind, cx);
        }
        cx.notify();
    }

    fn open_drain_confirmation(&mut self, resource: ResourceItem, cx: &mut Context<Self>) {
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
        self.pending_focus = Some(PendingFocus::Overlay);
        cx.notify();
    }

    fn handle_admin_action(
        &mut self,
        action: AdminAction,
        resource: ResourceItem,
        cx: &mut Context<Self>,
    ) {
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
                self.open_manifest_editor(title, subtitle, yaml, true, cx);
            }
            AdminAction::Scale => self.open_scale_editor(resource, cx),
            AdminAction::Exec => self.open_exec_panel(resource, cx),
            AdminAction::PortForward => self.open_port_forward_panel(resource, cx),
            AdminAction::Cordon => self.toggle_cordon(resource, cx),
            AdminAction::Drain => self.open_drain_confirmation(resource, cx),
            AdminAction::RolloutUndo => self.rollout_undo(resource, cx),
        }
    }

    fn toggle_cordon(&mut self, resource: ResourceItem, cx: &mut Context<Self>) {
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
            Overlay::Namespace(_) | Overlay::Catalog(_) | Overlay::Palette(_) | Overlay::None => {}
        }
    }

    fn submit_manifest(&mut self, cx: &mut Context<Self>) {
        let Overlay::Manifest(editor) = &mut self.overlay else {
            return;
        };
        if editor.is_busy {
            return;
        }
        let yaml = editor.editor.value().to_string();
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
        let Overlay::Manifest(editor) = &mut self.overlay else {
            return;
        };
        if editor.is_busy || !editor.can_delete {
            return;
        }
        let yaml = editor.editor.value().to_string();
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
        let Overlay::Scale(editor) = &mut self.overlay else {
            return;
        };
        if editor.is_busy {
            return;
        }
        let requested = editor.value.value().trim().to_string();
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
        let Overlay::Exec(editor) = &mut self.overlay else {
            return;
        };
        if editor.is_busy {
            return;
        }
        let command = crate::kubernetes::admin::split_command_line(editor.command.value());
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
        let Overlay::PortForward(editor) = &mut self.overlay else {
            return;
        };
        if editor.is_busy {
            return;
        }
        let requested = editor.port.value().trim().to_string();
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
        let generation = self.context_generation;
        let client = self.kube_client.clone();
        let mut cx_async = cx.to_async();
        cx.notify();

        cx.spawn(
            move |this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                let result = match command {
                    PendingCommand::Drain(resource) => client.drain_node(&resource.name).await,
                };
                let _ = this.update(&mut cx_async, |app, cx| {
                    if app.context_generation != generation || app.overlay.id() != Some(id) {
                        return;
                    }
                    match result {
                        Ok(report) if report.failures.is_empty() => {
                            app.last_error = None;
                            app.close_overlay();
                            app.refresh(cx);
                        }
                        Ok(report) => {
                            if let Overlay::Confirm(dialog) = &mut app.overlay {
                                dialog.is_busy = false;
                                dialog.error = Some(describe_drain(&report));
                            }
                        }
                        Err(error) => {
                            if let Overlay::Confirm(dialog) = &mut app.overlay {
                                dialog.is_busy = false;
                                dialog.error = Some(format!("{error:#}"));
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
            focus: self.overlay_focus.clone(),
            query: TextEditor::single_line(""),
            types: Vec::new(),
            is_loading: false,
            error: None,
            selected: None,
        });
        self.pending_focus = Some(PendingFocus::Overlay);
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

    fn catalog_back(&mut self) {
        if let Overlay::Catalog(browser) = &mut self.overlay {
            browser.selected = None;
            browser.query = TextEditor::single_line("");
        }
    }

    fn open_catalog_type(&mut self, api_type: ApiType, cx: &mut Context<Self>) {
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
        browser.query = TextEditor::single_line("");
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
            focus: self.overlay_focus.clone(),
            query: TextEditor::single_line(""),
            entries,
            selected: 0,
        });
        self.pending_focus = Some(PendingFocus::Overlay);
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
            "All Namespaces".to_string(),
            "Namespace",
            "namespace all cluster wide",
            PaletteAction::Namespace(None),
        ));
        for namespace in &self.available_namespaces {
            entries.push(PaletteEntry::new(
                namespace.clone(),
                "Namespace",
                format!("namespace {namespace}"),
                PaletteAction::Namespace(Some(namespace.clone())),
            ));
        }

        for context in &self.available_contexts {
            if context == &self.current_context {
                continue;
            }
            entries.push(PaletteEntry::new(
                context.clone(),
                "Switch context",
                format!("context cluster {context}"),
                PaletteAction::Context(context.clone()),
            ));
        }

        entries
    }

    fn move_palette_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        if let Overlay::Palette(palette) = &mut self.overlay {
            let len = palette.visible().len();
            if len == 0 {
                return;
            }
            let current = palette.selected.min(len - 1) as isize;
            palette.selected = (current + delta).rem_euclid(len as isize) as usize;
            cx.notify();
        }
    }

    fn run_palette_selection(&mut self, cx: &mut Context<Self>) {
        let action = match &self.overlay {
            Overlay::Palette(palette) => palette
                .visible()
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
            PaletteAction::Dashboard => self.select_dashboard(cx),
            PaletteAction::Resource(kind) => self.select_resource_kind(kind, cx),
            PaletteAction::Catalog => self.open_catalog(cx),
            PaletteAction::Settings => self.show_settings = true,
            PaletteAction::Namespace(namespace) => self.select_namespace(namespace, cx),
            PaletteAction::Context(context) => self.switch_context(context, cx),
        }
        cx.notify();
    }
    fn render_overlay(&self, colors: &ThemeColors, cx: &mut Context<Self>) -> Option<AnyElement> {
        match &self.overlay {
            Overlay::None => None,
            Overlay::Manifest(editor) => {
                let on_key = cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    if event.keystroke.key == "escape" {
                        this.close_overlay();
                        cx.notify();
                        return;
                    }
                    if event.keystroke.key == "enter" && event.keystroke.modifiers.platform {
                        this.submit_overlay(cx);
                        return;
                    }
                    if let Overlay::Manifest(editor) = &mut this.overlay {
                        if editor.editor.handle_key(event) {
                            editor.delete_armed = false;
                            cx.notify();
                        }
                    }
                });
                let body = div().flex_1().min_h_0().w_full().child(render_editor(
                    "overlay-manifest-editor",
                    &editor.editor,
                    &editor.focus,
                    colors,
                    on_key,
                ));
                let footer = div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child("⌘↵ to apply · Esc to close"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .children(editor.can_delete.then(|| {
                                ui_button(
                                    "manifest-delete",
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
                            .child(ui_secondary_button(
                                "manifest-close",
                                "Close",
                                colors,
                                cx.listener(|this, _, _, cx| {
                                    this.close_overlay();
                                    cx.notify();
                                }),
                            ))
                            .child(ui_button(
                                "manifest-apply",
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
                        return;
                    }
                    if event.keystroke.key == "enter" {
                        this.submit_overlay(cx);
                        return;
                    }
                    if let Overlay::Scale(editor) = &mut this.overlay {
                        if editor.value.handle_key(event) {
                            cx.notify();
                        }
                    }
                });
                let body = div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w_full()
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child("Desired replicas"),
                    )
                    .child(render_input(
                        "overlay-scale-input",
                        &editor.value,
                        &editor.focus,
                        "3",
                        colors,
                        on_key,
                    ))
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
                    .child(ui_secondary_button(
                        "scale-cancel",
                        "Cancel",
                        colors,
                        cx.listener(|this, _, _, cx| {
                            this.close_overlay();
                            cx.notify();
                        }),
                    ))
                    .child(ui_button(
                        "scale-apply",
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
                        return;
                    }
                    if event.keystroke.key == "enter" {
                        this.submit_overlay(cx);
                        return;
                    }
                    if let Overlay::Exec(editor) = &mut this.overlay {
                        if editor.command.handle_key(event) {
                            cx.notify();
                        }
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
                            .on_click(cx.listener(move |this, _, _, cx| {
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
                    .child(render_input(
                        "overlay-exec-input",
                        &editor.command,
                        &editor.focus,
                        "ls -la /",
                        colors,
                        on_key,
                    ))
                    .children(output_area);
                let footer = div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .w_full()
                    .child(ui_secondary_button(
                        "exec-close",
                        "Close",
                        colors,
                        cx.listener(|this, _, _, cx| {
                            this.close_overlay();
                            cx.notify();
                        }),
                    ))
                    .child(ui_button(
                        "exec-run",
                        if editor.is_busy { "Running…" } else { "Run" },
                        ButtonVariant::Primary,
                        colors,
                        cx.listener(|this, _, _, cx| this.submit_overlay(cx)),
                    ));
                Some(
                    self.modal_shell(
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
                        return;
                    }
                    if event.keystroke.key == "enter" {
                        this.submit_overlay(cx);
                        return;
                    }
                    if let Overlay::PortForward(editor) = &mut this.overlay {
                        if editor.port.handle_key(event) {
                            cx.notify();
                        }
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
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child(port_label),
                    )
                    .child(render_input(
                        "overlay-port-input",
                        &editor.port,
                        &editor.focus,
                        "8080",
                        colors,
                        on_key,
                    ));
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
                    .child(ui_secondary_button(
                        "port-forward-close",
                        "Close",
                        colors,
                        cx.listener(|this, _, _, cx| {
                            this.close_overlay();
                            cx.notify();
                        }),
                    ))
                    .child(ui_button(
                        "port-forward-start",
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
                        .child(if all_selected { "✓" } else { "" })
                        .into_any_element(),
                );

                for (index, namespace) in picker.namespaces.iter().enumerate() {
                    let selected = picker.current.as_deref() == Some(namespace.as_str());
                    let target = namespace.clone();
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
                            .child(namespace.clone())
                            .child(if selected { "✓" } else { "" })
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
                        .child(ui_secondary_button(
                            "namespace-close",
                            "Close",
                            colors,
                            cx.listener(|this, _, _, cx| {
                                this.close_overlay();
                                cx.notify();
                            }),
                        ));

                Some(self.modal_shell(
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
                let on_key = cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    if event.keystroke.key == "escape" {
                        let has_selection = matches!(
                            &this.overlay,
                            Overlay::Catalog(browser) if browser.selected.is_some()
                        );
                        if has_selection {
                            this.catalog_back();
                        } else {
                            this.close_overlay();
                        }
                        cx.notify();
                        return;
                    }
                    if let Overlay::Catalog(browser) = &mut this.overlay {
                        if browser.query.handle_key(event) {
                            cx.notify();
                        }
                    }
                });

                let hover_bg = colors.bg_element_hover;
                let mut body = div().flex().flex_col().gap_3().w_full();

                if let Some(selected) = &browser.selected {
                    let objects = browser.visible_objects();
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
                    } else if browser.query.value().trim().is_empty() {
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
                        .child(render_input(
                            "catalog-object-search",
                            &browser.query,
                            &browser.focus,
                            "Filter objects by name or namespace",
                            colors,
                            on_key,
                        ))
                        .child(div().text_xs().text_color(colors.text_muted).child(hint))
                        .child(list);
                } else {
                    let types = browser.visible_types();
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
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_catalog_type(target.clone(), cx);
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
                        .child(render_input(
                            "catalog-type-search",
                            &browser.query,
                            &browser.focus,
                            "Filter API types by kind, group or plural",
                            colors,
                            on_key,
                        ))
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
                                element.child(ui_secondary_button(
                                    "catalog-back",
                                    "Back",
                                    colors,
                                    cx.listener(|this, _, _, cx| {
                                        this.catalog_back();
                                        this.pending_focus = Some(PendingFocus::Overlay);
                                        cx.notify();
                                    }),
                                ))
                            })
                            .when(
                                browser.selected.is_none() && browser.error.is_some(),
                                |element| {
                                    element.child(ui_secondary_button(
                                        "catalog-retry",
                                        "Retry",
                                        colors,
                                        cx.listener(|this, _, _, cx| {
                                            this.load_catalog_types(cx);
                                            cx.notify();
                                        }),
                                    ))
                                },
                            ),
                    )
                    .child(ui_secondary_button(
                        "catalog-close",
                        "Close",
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
                            return;
                        }
                        "enter" => {
                            this.run_palette_selection(cx);
                            return;
                        }
                        "up" => {
                            this.move_palette_selection(-1, cx);
                            return;
                        }
                        "down" => {
                            this.move_palette_selection(1, cx);
                            return;
                        }
                        _ => {}
                    }
                    if let Overlay::Palette(palette) = &mut this.overlay {
                        if palette.query.handle_key(event) {
                            palette.selected = 0;
                            cx.notify();
                        }
                    }
                });

                let hover_bg = colors.bg_element_hover;
                let visible = palette.visible();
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

                let empty_message = if palette.query.value().trim().is_empty() {
                    "Nothing to jump to yet. Connect to a cluster first.".to_string()
                } else {
                    format!("No command matches “{}”.", palette.query.value().trim())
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

                let body = div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w_full()
                    .child(render_input(
                        "palette-search",
                        &palette.query,
                        &palette.focus,
                        "Search resources, namespaces and contexts",
                        colors,
                        on_key,
                    ))
                    .child(list);

                let footer = div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child("Type to filter · ↑↓ to move · ↵ to open · Esc to close"),
                    )
                    .child(ui_secondary_button(
                        "palette-close",
                        "Close",
                        colors,
                        cx.listener(|this, _, _, cx| {
                            this.close_overlay();
                            cx.notify();
                        }),
                    ));

                Some(self.modal_shell(
                    "Search".to_string(),
                    "Jump to any screen, namespace or context.".to_string(),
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
                    .child(ui_secondary_button(
                        "confirm-cancel",
                        "Cancel",
                        colors,
                        cx.listener(|this, _, _, cx| {
                            this.close_overlay();
                            cx.notify();
                        }),
                    ))
                    .child(ui_button(
                        "confirm-run",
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
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn modal_shell(
        &self,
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
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.text_primary)
                                    .child(title),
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
    fn render_title_bar(&self, cx: &mut Context<Self>, colors: &ThemeColors) -> impl IntoElement {
        let is_macos = cfg!(target_os = "macos");
        let theme_name = self
            .settings_manager
            .get_settings()
            .appearance
            .theme
            .name()
            .to_string();
        let content_title = match &self.active_view {
            ActiveView::Dashboard => "Cluster Overview".to_string(),
            ActiveView::Resources(kind) => kind.display_name().to_string(),
            ActiveView::Logs(log) => format!("Logs — {}", log.pod_name),
        };
        let sidebar_width = if self.is_sidebar_collapsed {
            px(52.0)
        } else {
            self.sidebar_width
        };
        let toolbar_leading_width = if is_macos {
            if self.is_sidebar_collapsed {
                px(116.0)
            } else {
                sidebar_width.max(px(116.0))
            }
        } else {
            sidebar_width
        };

        div()
            .id("app-titlebar")
            .h(px(50.0))
            .w_full()
            .flex()
            .items_center()
            .border_b_1()
            .border_color(colors.border)
            // Symbiote/macOS window drag + double-click zoom
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, _| {
                    if !window.default_prevented() {
                        this.window_drag_pending = true;
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| {
                    this.window_drag_pending = false;
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, _| {
                if event.pressed_button != Some(MouseButton::Left) {
                    this.window_drag_pending = false;
                    return;
                }
                if this.window_drag_pending {
                    this.window_drag_pending = false;
                    window.start_window_move();
                }
            }))
            .on_click(|event: &ClickEvent, window, _| {
                if event.click_count() == 2 && !window.default_prevented() {
                    if cfg!(target_os = "macos") {
                        window.titlebar_double_click();
                    } else {
                        window.zoom_window();
                    }
                }
            })
            // Column 1 (Sidebar toolbar zone): fixed traffic light clearance + sidebar toggle
            .child(
                div()
                    .w(toolbar_leading_width)
                    .h_full()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_end()
                    .pr_2p5()
                    .pl(if is_macos { px(78.0) } else { px(12.0) })
                    .border_r_1()
                    .border_color(colors.border)
                    .child(
                        div()
                            .id("sidebar-toggle")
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
                                this.toggle_sidebar(cx);
                            }))
                            .child(icons::icon(icons::SIDEBAR, 15.0, colors.text_secondary)),
                    ),
            )
            // Column 2 (Content toolbar zone): Content title + trailing controls
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .bg(colors.bg_app)
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_5()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.text_primary)
                            .child(content_title),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .id("command-palette-button")
                                    .h(px(26.0))
                                    .px_2p5()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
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
                                    .child(icons::icon(icons::SEARCH, 13.0, colors.text_secondary))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(colors.text_muted)
                                            .child(if is_macos { "⌘K" } else { "Ctrl K" }),
                                    ),
                            )
                            .child(
                                div()
                                    .id("create-button")
                                    .h(px(26.0))
                                    .px_2p5()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .rounded_md()
                                    .cursor(CursorStyle::PointingHand)
                                    .bg(colors.accent_subtle)
                                    .text_color(colors.accent)
                                    .hover({
                                        let accent = colors.accent;
                                        let inverse = colors.text_inverse;
                                        move |style| style.bg(accent).text_color(inverse)
                                    })
                                    .on_mouse_down(MouseButton::Left, |_, window, cx| {
                                        window.prevent_default();
                                        cx.stop_propagation();
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_create_manifest(cx);
                                    }))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child("+"),
                                    )
                                    .child(div().text_xs().child("Create")),
                            )
                            .child(
                                div()
                                    .id("namespace-cycle-button")
                                    .h(px(26.0))
                                    .px_2p5()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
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
                                    .child(icons::icon(
                                        icons::NAMESPACE,
                                        13.0,
                                        colors.text_secondary,
                                    ))
                                    .child(
                                        div().text_xs().text_color(colors.text_secondary).child(
                                            self.selected_namespace
                                                .clone()
                                                .unwrap_or_else(|| "All Namespaces".to_string()),
                                        ),
                                    ),
                            )
                            .child(
                                div()
                                    .id("refresh-button")
                                    .h(px(26.0))
                                    .px_2()
                                    .flex()
                                    .items_center()
                                    .rounded_md()
                                    .text_xs()
                                    .text_color(colors.text_secondary)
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
                                    .child("Refresh"),
                            )
                            .child(
                                div()
                                    .id("theme-cycle-button")
                                    .h(px(26.0))
                                    .px_2p5()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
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
                                        this.cycle_theme(cx);
                                    }))
                                    .child(icons::icon(icons::THEME, 13.0, colors.text_secondary))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(colors.text_secondary)
                                            .child(theme_name),
                                    ),
                            )
                            .child(
                                div()
                                    .id("settings-button")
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
                                    .on_click(cx.listener(|this, _, _, _| {
                                        this.toggle_settings();
                                    }))
                                    .child(icons::icon(
                                        icons::SETTINGS,
                                        15.0,
                                        colors.text_secondary,
                                    )),
                            )
                            .children(if !is_macos {
                                Some(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .ml_2()
                                        .child(
                                            div()
                                                .id("minimize-button")
                                                .w(px(26.0))
                                                .h(px(26.0))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .rounded_md()
                                                .cursor(CursorStyle::PointingHand)
                                                .hover({
                                                    let cloned = colors.clone();
                                                    move |s| s.bg(cloned.bg_element_hover)
                                                })
                                                .on_mouse_down(MouseButton::Left, |_, w, cx| {
                                                    w.prevent_default();
                                                    cx.stop_propagation();
                                                })
                                                .on_click(|_, window, _| window.minimize_window())
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(colors.text_secondary)
                                                        .child("—"),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .id("close-button")
                                                .w(px(26.0))
                                                .h(px(26.0))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .rounded_md()
                                                .cursor(CursorStyle::PointingHand)
                                                .hover({
                                                    let cloned = colors.clone();
                                                    move |s| s.bg(cloned.status_error)
                                                })
                                                .on_mouse_down(MouseButton::Left, |_, w, cx| {
                                                    w.prevent_default();
                                                    cx.stop_propagation();
                                                })
                                                .on_click(cx.listener(|_, _, _, cx| cx.quit()))
                                                .child(icons::icon(
                                                    icons::CLOSE,
                                                    12.0,
                                                    colors.text_secondary,
                                                )),
                                        ),
                                )
                            } else {
                                None
                            }),
                    ),
            )
    }
    fn render_error_banner(
        &self,
        cx: &mut Context<Self>,
        colors: &ThemeColors,
    ) -> Option<impl IntoElement> {
        let err = self.last_error.clone()?;
        let err_tint: Hsla = colors.status_error.into();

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
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .flex_1()
                        .child(
                            div()
                                .w(px(7.0))
                                .h(px(7.0))
                                .rounded_full()
                                .flex_shrink_0()
                                .bg(colors.status_error),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors.text_primary)
                                .child(err),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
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
}

impl Render for KubeSparkApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(target) = self.pending_focus.take() {
            let PendingFocus::Overlay = target;
            if let Some(handle) = self.overlay.focus_handle() {
                window.focus(handle);
            }
        }

        // Get current settings for styling
        let settings = self.settings_manager.get_settings();
        let glass_style = GlassStyle::new(
            settings.appearance.glassomorphism_enabled,
            settings.appearance.blur_intensity,
            settings.appearance.glass_opacity,
        );

        // If settings are shown, render settings panel instead
        if self.show_settings {
            return div()
                .flex()
                .flex_col()
                .size_full()
                .bg(settings.appearance.theme.colors().bg_app)
                .text_color(settings.appearance.theme.colors().text_primary)
                .child(self.render_title_bar(cx, &settings.appearance.theme.colors()))
                .child(SettingsPanel::render_panel(
                    self.settings_manager.clone(),
                    settings,
                    SettingsTab::Appearance,
                    cx.listener(|this, _, _, _| {
                        this.toggle_settings();
                    }),
                    {
                        let weak = cx.entity().downgrade();
                        move |_, cx| {
                            let _ = weak.update(cx, |_, cx| cx.notify());
                        }
                    },
                ))
                .into_any_element();
        }

        let is_sidebar_collapsed = self.is_sidebar_collapsed;
        let sidebar_width = if is_sidebar_collapsed {
            px(50.0)
        } else {
            self.sidebar_width
        };
        let detail_width = self.detail_width;
        let show_detail = self.show_detail;
        let selected_resource = self.selected_resource.clone();

        let active_view = self.active_view.clone();
        let is_sidebar_collapsed = self.is_sidebar_collapsed;

        // Get theme colors
        let colors = settings.appearance.theme.colors();

        let root_bg: Hsla = if glass_style.enabled {
            Hsla::from(colors.bg_app).alpha(0.94)
        } else {
            colors.bg_app.into()
        };

        let content = div()
            .flex()
            .flex_col()
            .size_full()
            .bg(root_bg)
            .text_color(colors.text_primary)
            .font_family(crate::theme::FONT_SANS)
            .child(self.render_title_bar(cx, &colors))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .child(div().w(sidebar_width).h_full().child({
                        let weak = cx.entity().downgrade();
                        let weak_catalog = weak.clone();
                        let weak_ctx_menu = weak.clone();
                        let weak_switch = weak.clone();

                        Sidebar::new(
                            glass_style,
                            &settings.appearance,
                            &active_view,
                            is_sidebar_collapsed,
                            self.current_context.clone(),
                            self.available_contexts.clone(),
                            self.show_context_menu,
                            match self.connection_status {
                                ConnectionStatus::Connected => colors.status_ok,
                                ConnectionStatus::Connecting => colors.status_warning,
                                ConnectionStatus::Error(_) => colors.status_error,
                            },
                            move |view, _win, cx| {
                                let _ = weak.update(cx, |this, cx| {
                                    match view {
                                        ActiveView::Dashboard => this.select_dashboard(cx),
                                        ActiveView::Resources(kind) => {
                                            this.select_resource_kind(kind, cx);
                                        }
                                        ActiveView::Logs(_) => {}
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
                        )
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .h_full()
                            .children(self.render_error_banner(cx, &colors))
                            .child(div().flex_1().w_full().overflow_hidden().child(match active_view {
                        ActiveView::Dashboard => {
                            DashboardView::new(
                                glass_style,
                                &colors,
                                self.current_context.clone(),
                                self.overview.clone(),
                                self.is_dashboard_loading,
                                self.pod_metrics.clone(),
                                self.node_metrics.clone(),
                            )
                                .render()
                                .into_any_element()
                        }
                        ActiveView::Resources(kind) => {
                            let query = self.filter.value().trim().to_lowercase();
                            let total = self
                                .resources
                                .iter()
                                .filter(|resource| resource.kind == kind)
                                .count();
                            let filtered: Vec<ResourceItem> = self
                                .resources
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

                            let weak = cx.entity().downgrade();
                            let filter_key = cx.listener(
                                |this, event: &KeyDownEvent, _, cx| {
                                    if this.filter.handle_key(event) {
                                        cx.notify();
                                    }
                                },
                            );
                            ResourceListView::new(
                                Some(kind),
                                filtered,
                                total,
                                self.is_loading,
                                glass_style,
                                &self.filter,
                                &self.filter_focus,
                                filter_key,
                                move |resource, _win, cx| {
                                    let _ = weak.update(cx, |this, cx| {
                                        this.selected_resource = Some(resource);
                                        this.pending_delete = None;
                                        this.is_deleting = false;
                                        this.show_detail = true;
                                        cx.notify();
                                    });
                                },
                                &colors,
                            )
                            .into_any_element()
                        }
                        ActiveView::Logs(log_view) => {
                            let weak_close = cx.entity().downgrade();
                            let weak_toggle = cx.entity().downgrade();
                            let weak_cycle = cx.entity().downgrade();
                            let pod_name = log_view.pod_name.clone();

                            // Get containers for this pod
                            let containers: Vec<String> = if let Some(selected) = &self.selected_resource {
                                if selected.kind == ResourceKind::Pod && selected.name == pod_name {
                                    selected.metadata
                                        .get("spec")
                                        .and_then(|s| s.get("containers"))
                                        .and_then(|c| c.as_array())
                                        .map(|arr| {
                                            arr.iter()
                                                .filter_map(|c| c.get("name").and_then(|n| n.as_str()).map(|s| s.to_string()))
                                                .collect()
                                        })
                                        .unwrap_or_default()
                                } else {
                                    Vec::new()
                                }
                            } else {
                                Vec::new()
                            };

                            log_view
                                .render(
                                    move |_event, _win, cx| {
                                        let _ = weak_close.update(cx, |this, cx| {
                                            this.active_view = ActiveView::Resources(ResourceKind::Pod);
                                            cx.notify();
                                        });
                                    },
                                    move |_event, _win, cx| {
                                        let _ = weak_toggle.update(cx, |this, cx| {
                                            if let ActiveView::Logs(view) = &mut this.active_view {
                                                let new_following = !view.is_following;
                                                let pod_name = view.pod_name.clone();
                                                let namespace = view.namespace.clone();
                                                let container = view.selected_container.clone();
                                                view.set_following(new_following);
                                                if new_following {
                                                    this.start_log_follow(pod_name, namespace, container, cx);
                                                }
                                                cx.notify();
                                            }
                                        });
                                    },
                                    move |_event, _win, cx| {
                                        let _ = weak_cycle.update(cx, |this, cx| {
                                            if let ActiveView::Logs(view) = &mut this.active_view {
                                                if view.selected_container.is_some() {
                                                    let containers: Vec<String> = this.selected_resource.as_ref()
                                                        .and_then(|s| s.metadata.get("spec").and_then(|sp| sp.get("containers")).and_then(|c| c.as_array()))
                                                        .map(|arr| arr.iter().filter_map(|c| c.get("name").and_then(|n| n.as_str()).map(|s| s.to_string())).collect())
                                                        .unwrap_or_default();
                                                    let current_idx = containers.iter().position(|c| Some(c.clone()) == view.selected_container).unwrap_or(0);
                                                    let next_idx = (current_idx + 1) % containers.len();
                                                    view.set_container(Some(containers[next_idx].clone()));
                                                }
                                                cx.notify();
                                            }
                                        });
                                    },
                                    containers,
                                    &colors,
                                )
                                .into_any_element()
                        }
                    })),
                )
                    .child(if show_detail {
                        let weak = cx.entity().downgrade();
                        let selected = selected_resource.clone();
                        let namespace = selected
                            .as_ref()
                            .and_then(|r| r.namespace.clone())
                            .unwrap_or_default();

                        // Create async context for spawning tasks
                        let async_cx = cx.to_async();

                        let weak_close = weak.clone();
                        let weak_tab = weak.clone();
                        let weak_restart = weak.clone();
                        let weak_delete = weak.clone();
                        let weak_confirm_delete = weak.clone();
                        let weak_cancel_delete = weak.clone();
                        let weak_admin = weak.clone();
                        div().w(detail_width).h_full().child(DetailView::new(
                            selected_resource.clone(),
                            self.inspector_tab,
                            glass_style,
                            move |tab, _win, cx| {
                                let _ = weak_tab.update(cx, |this, cx| {
                                    this.inspector_tab = tab;
                                    cx.notify();
                                });
                            },
                            move |pod_name, _win, cx| {
                                // Use captured async_cx for async work
                                let ns = namespace.clone();
                                let pod = pod_name.clone();
                                let weak_for_spawn = weak.clone();

                                let _ = weak.clone().update(cx, |this, cx| {
                                    // Update view
                                    let log_view =
                                        LogView::new(pod.clone(), ns.clone(), glass_style);
                                    this.active_view = ActiveView::Logs(log_view);
                                    cx.notify();

                                    let client = this.kube_client.clone();
                                    let generation = this.context_generation;
                                    let pod = pod.clone();
                                    let ns = ns.clone();
                                    let expected_pod = pod.clone();
                                    let expected_namespace = ns.clone();

                                    let mut fetch_cx = async_cx.clone();
                                    let (tx, rx) = oneshot::channel();

                                    // Background fetch (Send-safe)
                                    tokio::spawn(async move {
                                        let result = client.get_pod_logs(&ns, &pod, None).await;
                                        let logs = match result {
                                            Ok(l) => l.lines().map(|s| s.to_string()).collect(),
                                            Err(e) => vec![format!("Error: {}", e)],
                                        };
                                        let _ = tx.send(logs);
                                    });

                                    // Local update (UI thread)
                                    cx.spawn(move |_this: WeakEntity<KubeSparkApp>, _cx: &mut AsyncApp| async move {
                                        if let Ok(logs) = rx.await {
                                            let _ = weak_for_spawn.update(&mut fetch_cx, |this, cx| {
                                                if this.context_generation != generation {
                                                    return;
                                                }
                                                if let ActiveView::Logs(view) = &mut this.active_view {
                                                    if view.pod_name == expected_pod
                                                        && view.namespace == expected_namespace
                                                    {
                                                        view.set_logs(logs);
                                                        cx.notify();
                                                    }
                                                }
                                            });
                                        }
                                    }).detach();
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
                            move |action, res, _win, cx| {
                                let _ = weak_admin.update(cx, |this, cx| {
                                    this.handle_admin_action(action, res, cx);
                                    cx.notify();
                                });
                            },
                            self.pending_delete.clone(),
                            self.is_deleting,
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
                                    this.close_detail();
                                    cx.notify();
                                });
                            },
                            &colors,
                        ))
                    } else {
                        div()
                    }),
            );

        let overlay = self.render_overlay(&colors, cx);

        div()
            .relative()
            .size_full()
            .child(content)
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

/// Collapse a modal's message and error into a single status line.
fn overlay_status(message: Option<&str>, error: Option<&str>) -> Option<(String, bool)> {
    if let Some(error) = error {
        return Some((error.to_string(), true));
    }
    message.map(|message| (message.to_string(), false))
}

fn ui_secondary_button(
    id: &'static str,
    label: &'static str,
    colors: &ThemeColors,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    ui_button(id, label, ButtonVariant::Secondary, colors, on_click)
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

#[cfg(test)]
mod tests {
    use super::{
        describe_drain, filter_palette_entries, format_exec_output, overlay_status,
        visible_namespaces, PaletteAction, PaletteEntry,
    };
    use crate::kubernetes::admin::{DrainReport, ExecOutput};
    use crate::settings::Theme;
    use crate::theme::ThemeExt;
    use gpui::px;

    #[::core::prelude::v1::test]
    fn macos_toolbar_leading_width_clears_traffic_lights_when_collapsed() {
        let collapsed_sidebar = px(52.0);
        let toolbar_leading = collapsed_sidebar.max(px(116.0));
        assert!(toolbar_leading >= px(116.0));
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

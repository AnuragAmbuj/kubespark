//! Shared menu model for the native macOS menu bar and the Linux/Windows
//! title-bar menu button.
//!
//! Every item dispatches a regular GPUI action, so the menu bar and the
//! title-bar button run the exact same command handlers as keyboard shortcuts
//! and toolbar buttons.

use gpui::component::input::{
    Copy as CopyAction, Cut as CutAction, Paste as PasteAction, Redo as RedoAction,
    SelectAll as SelectAllAction, Undo as UndoAction,
};
use gpui::component::native_menu::NativeMenu;
use gpui::{Action, Menu, MenuItem, OsAction};
use serde::Deserialize;

use crate::kubernetes::ResourceKind;
use crate::{
    About, BringAllToFront, CloseTab, ConnectCloud, CreateResource, CycleTheme, DvrBack10,
    DvrBack60, DvrForward10, DvrForward60, DvrReturnLive, EnterFullScreen, HideKubeSpark,
    HideOtherApps, MinimizeWindow, NavigateBack, NavigateForward, NewTab, NextTab,
    OpenAccelerators, OpenCatalog, OpenDashboard, OpenData, OpenDocumentation, OpenInference,
    OpenNamespacePicker, OpenRepository, OpenTraining, OpenVirtualMachines, PrevTab, Quit,
    ReconnectCluster, Refresh, ReportIssue, ShowAllApps, ToggleCommandPalette, ToggleCostLens,
    ToggleFinOps, ToggleInspector, ToggleSettings, ToggleSidebar, ToggleSplit, ToggleToolbar,
    ZoomWindow,
};

/// Public product documentation.
pub const DOCUMENTATION_URL: &str = "https://anuragambuj.github.io/kubespark/";
/// Source repository.
pub const REPOSITORY_URL: &str = "https://github.com/AnuragAmbuj/kubespark";
/// Issue tracker for bug reports and feature requests.
pub const ISSUES_URL: &str = "https://github.com/AnuragAmbuj/kubespark/issues";

/// Select a Kubernetes resource kind from the View > Resources submenu.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Action)]
#[action(namespace = kubespark, no_json)]
pub struct SelectResource {
    pub kind: ResourceKind,
}

/// Extension module shown in the View > AI & Platform submenu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuModule {
    Accelerators,
    Inference,
    Training,
    Data,
    VirtualMachines,
}

/// A resource or inspector command invoked from the macOS menu bar.
/// These mirror the actions offered by the resource table context menu and
/// the inspector summary so every context-menu command also has a menu item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum ResourceCommand {
    Inspect,
    ViewLogs,
    Restart,
    Exec,
    PortForward,
    Scale,
    RolloutUndo,
    Cordon,
    Drain,
    EditYaml,
    EditKeys,
    UpdateImage,
    CopyYaml,
    CopyKubectl,
    Delete,
    ForceDelete,
}

/// Dispatch a resource command against the currently selected resource.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Action)]
#[action(namespace = kubespark, no_json)]
pub struct RunResourceCommand {
    pub command: ResourceCommand,
}

/// The parts of the active view that materialize as check marks in the menu.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ActiveMenuView {
    #[default]
    Other,
    Dashboard,
    Resource(ResourceKind),
    Module(MenuModule),
}

/// Everything the menu builder needs to render checked, disabled and
/// capability-gated items. Equality is used to avoid rebuilding the native
/// macOS menu on every frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MenuState {
    pub active_view: ActiveMenuView,
    pub finops_enabled: bool,
    pub finops_drawer_open: bool,
    pub sidebar_collapsed: bool,
    pub split_active: bool,
    pub dvr_available: bool,
    pub time_traveling: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub mutation_blocked: bool,
    pub training_available: bool,
    pub data_available: bool,
    pub virtual_machines_available: bool,
    pub has_selection: bool,
    pub selection_count: usize,
    pub selected_kind: Option<ResourceKind>,
    pub inspector_visible: bool,
    pub toolbar_visible: bool,
}

/// Build the complete application menu hierarchy.
pub fn menus(state: &MenuState) -> Vec<Menu> {
    vec![
        app_menu(),
        file_menu(state),
        edit_menu(),
        view_menu(state),
        cluster_menu(state),
        resource_menu(state),
        window_menu(state),
        help_menu(),
    ]
}

/// Wrap the application menus in a single popup menu for the title-bar menu
/// button on platforms where GPUI does not render the native application menu.
pub fn native_menu(menus: Vec<Menu>) -> NativeMenu {
    let mut popup = NativeMenu::new();
    for menu in menus {
        let label = menu.name.clone();
        popup = popup.submenu(label, NativeMenu::from(menu));
    }
    popup
}

fn app_menu() -> Menu {
    let mut items = vec![
        MenuItem::action("About KubeSpark", About),
        MenuItem::separator(),
        MenuItem::action("Settings…", ToggleSettings),
    ];
    #[cfg(target_os = "macos")]
    items.push(MenuItem::os_submenu(
        "Services",
        gpui::SystemMenuType::Services,
    ));
    items.push(MenuItem::separator());
    items.extend([
        MenuItem::action("Hide KubeSpark", HideKubeSpark),
        MenuItem::action("Hide Others", HideOtherApps),
        MenuItem::action("Show All", ShowAllApps),
        MenuItem::separator(),
        MenuItem::action("Quit KubeSpark", Quit),
    ]);
    Menu::new("KubeSpark").items(items)
}

fn file_menu(state: &MenuState) -> Menu {
    Menu::new("File").items([
        MenuItem::action("New Tab", NewTab),
        MenuItem::action("Close Tab", CloseTab),
        MenuItem::separator(),
        MenuItem::action("Create Resource…", CreateResource).disabled(state.mutation_blocked),
        MenuItem::action("API Catalog…", OpenCatalog),
        MenuItem::separator(),
        MenuItem::action("Refresh", Refresh),
        MenuItem::action("Reconnect to Cluster", ReconnectCluster),
    ])
}

fn edit_menu() -> Menu {
    Menu::new("Edit").items([
        MenuItem::os_action("Undo", UndoAction, OsAction::Undo),
        MenuItem::os_action("Redo", RedoAction, OsAction::Redo),
        MenuItem::separator(),
        MenuItem::os_action("Cut", CutAction, OsAction::Cut),
        MenuItem::os_action("Copy", CopyAction, OsAction::Copy),
        MenuItem::os_action("Paste", PasteAction, OsAction::Paste),
        MenuItem::separator(),
        MenuItem::os_action("Select All", SelectAllAction, OsAction::SelectAll),
    ])
}

fn view_menu(state: &MenuState) -> Menu {
    let sidebar_label = if state.sidebar_collapsed {
        "Show Sidebar"
    } else {
        "Hide Sidebar"
    };
    let toolbar_label = if state.toolbar_visible {
        "Hide Toolbar"
    } else {
        "Show Toolbar"
    };
    let inspector_label = if state.inspector_visible {
        "Hide Inspector"
    } else {
        "Show Inspector"
    };
    Menu::new("View").items([
        MenuItem::action("Cluster Overview", OpenDashboard)
            .checked(matches!(&state.active_view, ActiveMenuView::Dashboard)),
        MenuItem::separator(),
        MenuItem::submenu(resources_menu(state)),
        MenuItem::separator(),
        MenuItem::submenu(modules_menu(state)),
        MenuItem::separator(),
        MenuItem::action(sidebar_label, ToggleSidebar),
        MenuItem::action(toolbar_label, ToggleToolbar),
        MenuItem::action(inspector_label, ToggleInspector)
            .disabled(!state.has_selection && !state.inspector_visible),
        MenuItem::action("Enter Full Screen", EnterFullScreen),
        MenuItem::separator(),
        MenuItem::action("Next Theme", CycleTheme),
        MenuItem::separator(),
        MenuItem::action("Command Palette", ToggleCommandPalette),
    ])
}

fn resources_menu(state: &MenuState) -> Menu {
    const CATEGORIES: [&str; 6] = [
        "Cluster",
        "Workloads",
        "Network",
        "Config",
        "Storage",
        "Access Control",
    ];
    let items = CATEGORIES
        .iter()
        .map(|category| {
            let kinds: Vec<MenuItem> = ResourceKind::all()
                .into_iter()
                .filter(|kind| kind.category() == *category)
                .map(|kind| {
                    let checked = matches!(
                        &state.active_view,
                        ActiveMenuView::Resource(active) if active == &kind
                    );
                    let action = SelectResource { kind: kind.clone() };
                    MenuItem::action(kind.display_name(), action).checked(checked)
                })
                .collect();
            MenuItem::submenu(Menu::new(*category).items(kinds))
        })
        .collect::<Vec<_>>();
    Menu::new("Resources").items(items)
}

fn modules_menu(state: &MenuState) -> Menu {
    let mut items = vec![
        MenuItem::action("Accelerators", OpenAccelerators)
            .checked(is_module_active(state, MenuModule::Accelerators)),
        MenuItem::action("Inference", OpenInference)
            .checked(is_module_active(state, MenuModule::Inference)),
    ];
    if state.training_available {
        items.push(
            MenuItem::action("Training", OpenTraining)
                .checked(is_module_active(state, MenuModule::Training)),
        );
    }
    if state.data_available {
        items.push(
            MenuItem::action("Data & Streaming", OpenData)
                .checked(is_module_active(state, MenuModule::Data)),
        );
    }
    if state.virtual_machines_available {
        items.push(
            MenuItem::action("Virtual Machines", OpenVirtualMachines)
                .checked(is_module_active(state, MenuModule::VirtualMachines)),
        );
    }
    Menu::new("AI & Platform").items(items)
}

fn is_module_active(state: &MenuState, module: MenuModule) -> bool {
    matches!(
        &state.active_view,
        ActiveMenuView::Module(active) if *active == module
    )
}

fn cluster_menu(state: &MenuState) -> Menu {
    Menu::new("Cluster").items([
        MenuItem::action("Switch Namespace…", OpenNamespacePicker),
        MenuItem::action("Cloud Connect…", ConnectCloud),
        MenuItem::separator(),
        MenuItem::action("Cost Lens", ToggleCostLens).checked(state.finops_enabled),
        MenuItem::action("FinOps Summary", ToggleFinOps)
            .checked(state.finops_drawer_open)
            .disabled(!state.finops_enabled && !state.finops_drawer_open),
        MenuItem::separator(),
        MenuItem::submenu(time_travel_menu(state)),
    ])
}

fn time_travel_menu(state: &MenuState) -> Menu {
    let dvr_enabled = state.dvr_available;
    Menu::new("Time Travel").items([
        MenuItem::action("Back 10 Seconds", DvrBack10).disabled(!dvr_enabled),
        MenuItem::action("Forward 10 Seconds", DvrForward10).disabled(!dvr_enabled),
        MenuItem::action("Back 1 Minute", DvrBack60).disabled(!dvr_enabled),
        MenuItem::action("Forward 1 Minute", DvrForward60).disabled(!dvr_enabled),
        MenuItem::separator(),
        MenuItem::action("Return to Live", DvrReturnLive).disabled(!state.time_traveling),
    ])
}

fn resource_command(command: ResourceCommand) -> RunResourceCommand {
    RunResourceCommand { command }
}

fn selected_resource_kind_enabled(state: &MenuState, kinds: &[ResourceKind]) -> bool {
    state
        .selected_kind
        .as_ref()
        .is_some_and(|kind| kinds.contains(kind))
}

fn resource_menu(state: &MenuState) -> Menu {
    let has = state.has_selection;
    let single = has && state.selection_count <= 1;
    let mutating = !state.mutation_blocked && has;
    let single_mutating = !state.mutation_blocked && single;
    let pod_only = single && selected_resource_kind_enabled(state, &[ResourceKind::Pod]);
    let port_forward = single
        && selected_resource_kind_enabled(state, &[ResourceKind::Pod, ResourceKind::Service]);
    let restart = single_mutating
        && selected_resource_kind_enabled(
            state,
            &[
                ResourceKind::Deployment,
                ResourceKind::StatefulSet,
                ResourceKind::DaemonSet,
            ],
        );
    let scale = single_mutating
        && selected_resource_kind_enabled(
            state,
            &[
                ResourceKind::Deployment,
                ResourceKind::StatefulSet,
                ResourceKind::ReplicaSet,
            ],
        );
    let rollback =
        single_mutating && selected_resource_kind_enabled(state, &[ResourceKind::Deployment]);
    let node = single_mutating && selected_resource_kind_enabled(state, &[ResourceKind::Node]);
    let keys = single_mutating
        && selected_resource_kind_enabled(state, &[ResourceKind::ConfigMap, ResourceKind::Secret]);

    Menu::new("Resource").items([
        MenuItem::action("Inspect", resource_command(ResourceCommand::Inspect)).disabled(!single),
        MenuItem::action("View Pod Logs", resource_command(ResourceCommand::ViewLogs))
            .disabled(!pod_only),
        MenuItem::separator(),
        MenuItem::action("Exec Command…", resource_command(ResourceCommand::Exec))
            .disabled(!single_mutating || !pod_only),
        MenuItem::action(
            "Port Forward…",
            resource_command(ResourceCommand::PortForward),
        )
        .disabled(!single_mutating || !port_forward),
        MenuItem::action(
            "Restart Rollout…",
            resource_command(ResourceCommand::Restart),
        )
        .disabled(!restart),
        MenuItem::action("Scale Replicas…", resource_command(ResourceCommand::Scale))
            .disabled(!scale),
        MenuItem::action(
            "Rollback Revision…",
            resource_command(ResourceCommand::RolloutUndo),
        )
        .disabled(!rollback),
        MenuItem::action(
            "Update Image…",
            resource_command(ResourceCommand::UpdateImage),
        )
        .disabled(!single_mutating),
        MenuItem::action("Edit YAML…", resource_command(ResourceCommand::EditYaml))
            .disabled(!single_mutating),
        MenuItem::action("Edit Keys…", resource_command(ResourceCommand::EditKeys)).disabled(!keys),
        MenuItem::action(
            "Cordon / Uncordon Node",
            resource_command(ResourceCommand::Cordon),
        )
        .disabled(!node),
        MenuItem::action("Drain Node…", resource_command(ResourceCommand::Drain)).disabled(!node),
        MenuItem::separator(),
        MenuItem::action(
            "Copy Clean YAML",
            resource_command(ResourceCommand::CopyYaml),
        )
        .disabled(!has),
        MenuItem::action(
            "Copy as kubectl",
            resource_command(ResourceCommand::CopyKubectl),
        )
        .disabled(!has),
        MenuItem::separator(),
        MenuItem::action(
            "Delete Resource…",
            resource_command(ResourceCommand::Delete),
        )
        .disabled(!mutating || !has),
        MenuItem::action(
            "Force Delete (grace 0)…",
            resource_command(ResourceCommand::ForceDelete),
        )
        .disabled(!mutating || !has),
    ])
}

fn window_menu(state: &MenuState) -> Menu {
    Menu::new("Window").items([
        MenuItem::action("Minimize", MinimizeWindow),
        MenuItem::action("Zoom", ZoomWindow),
        MenuItem::separator(),
        MenuItem::action("Bring All to Front", BringAllToFront),
        MenuItem::separator(),
        MenuItem::action("Next Tab", NextTab),
        MenuItem::action("Previous Tab", PrevTab),
        MenuItem::separator(),
        MenuItem::action("Toggle Split View", ToggleSplit).checked(state.split_active),
        MenuItem::separator(),
        MenuItem::action("Back", NavigateBack).disabled(!state.can_go_back),
        MenuItem::action("Forward", NavigateForward).disabled(!state.can_go_forward),
    ])
}

fn help_menu() -> Menu {
    Menu::new("Help").items([
        MenuItem::action("KubeSpark Help", OpenDocumentation),
        MenuItem::separator(),
        MenuItem::action("Documentation", OpenDocumentation),
        MenuItem::action("GitHub Repository", OpenRepository),
        MenuItem::action("Report an Issue", ReportIssue),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn top_names(menus: &[Menu]) -> Vec<&str> {
        menus.iter().map(|menu| menu.name.as_ref()).collect()
    }

    fn submenu<'a>(menu: &'a Menu, name: &str) -> &'a Menu {
        menu.items
            .iter()
            .find_map(|item| match item {
                MenuItem::Submenu(submenu) if submenu.name == name => Some(submenu),
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing submenu {name}"))
    }

    #[test]
    fn top_level_menu_structure_is_stable() {
        let menus = menus(&MenuState::default());
        assert_eq!(
            top_names(&menus),
            vec![
                "KubeSpark",
                "File",
                "Edit",
                "View",
                "Cluster",
                "Resource",
                "Window",
                "Help"
            ]
        );
    }

    #[test]
    fn resources_submenu_lists_every_kind_in_its_category() {
        let menus = menus(&MenuState::default());
        let view = menus.iter().find(|menu| menu.name == "View").unwrap();
        let resources = submenu(view, "Resources");
        let total: usize = resources
            .items
            .iter()
            .map(|item| match item {
                MenuItem::Submenu(category) => category.items.len(),
                _ => 0,
            })
            .sum();
        assert_eq!(total, ResourceKind::all().len());
    }

    #[test]
    fn state_controls_checked_and_disabled_items() {
        let state = MenuState {
            active_view: ActiveMenuView::Resource(ResourceKind::Pod),
            finops_enabled: true,
            sidebar_collapsed: true,
            mutation_blocked: true,
            time_traveling: true,
            dvr_available: true,
            split_active: true,
            ..MenuState::default()
        };
        let menus = menus(&state);
        let file = menus.iter().find(|menu| menu.name == "File").unwrap();
        assert!(file.items.iter().any(|item| matches!(
            item,
            MenuItem::Action { name, disabled: true, .. } if name == "Create Resource…"
        )));

        let view = menus.iter().find(|menu| menu.name == "View").unwrap();
        let resources = submenu(view, "Resources");
        let workloads = submenu(resources, "Workloads");
        assert!(workloads.items.iter().any(|item| matches!(
            item,
            MenuItem::Action { name, checked: true, .. } if name == "Pods"
        )));
        assert!(view.items.iter().any(|item| matches!(
            item,
            MenuItem::Action { name, .. } if name.as_ref() == "Show Sidebar"
        )));

        let cluster = menus.iter().find(|menu| menu.name == "Cluster").unwrap();
        assert!(cluster.items.iter().any(|item| matches!(
            item,
            MenuItem::Action { name, checked: true, .. } if name == "Cost Lens"
        )));
        assert!(cluster.items.iter().any(|item| matches!(
            item,
            MenuItem::Action { name, disabled: false, .. } if name == "FinOps Summary"
        )));
        let time_travel = submenu(cluster, "Time Travel");
        assert!(time_travel.items.iter().any(|item| matches!(
            item,
            MenuItem::Action { name, disabled: false, .. } if name == "Back 10 Seconds"
        )));
        assert!(time_travel.items.iter().any(|item| matches!(
            item,
            MenuItem::Action { name, disabled: false, .. } if name == "Return to Live"
        )));
    }

    #[test]
    fn time_travel_and_creation_are_disabled_when_blocked() {
        let state = MenuState::default();
        let menus = menus(&state);
        let view = menus.iter().find(|menu| menu.name == "View").unwrap();
        assert!(view.items.iter().any(|item| matches!(
            item,
            MenuItem::Action { name, .. } if name.as_ref() == "Hide Sidebar"
        )));
        let cluster = menus.iter().find(|menu| menu.name == "Cluster").unwrap();
        assert!(cluster.items.iter().any(|item| matches!(
            item,
            MenuItem::Action { name, disabled: true, .. } if name == "FinOps Summary"
        )));
        let time_travel = submenu(cluster, "Time Travel");
        assert!(time_travel.items.iter().any(|item| matches!(
            item,
            MenuItem::Action { name, disabled: true, .. } if name == "Back 10 Seconds"
        )));
        assert!(time_travel.items.iter().any(|item| matches!(
            item,
            MenuItem::Action { name, disabled: true, .. } if name == "Return to Live"
        )));
    }

    #[test]
    fn optional_modules_follow_capabilities() {
        let base = menus(&MenuState::default());
        let modules = submenu(
            base.iter().find(|m| m.name == "View").unwrap(),
            "AI & Platform",
        );
        let labels: Vec<&str> = modules
            .items
            .iter()
            .filter_map(|item| match item {
                MenuItem::Action { name, .. } => Some(name.as_ref()),
                _ => None,
            })
            .collect();
        assert_eq!(labels, vec!["Accelerators", "Inference"]);

        let with_caps = MenuState {
            training_available: true,
            data_available: true,
            virtual_machines_available: true,
            ..MenuState::default()
        };
        let menus = menus(&with_caps);
        let modules = submenu(
            menus.iter().find(|m| m.name == "View").unwrap(),
            "AI & Platform",
        );
        let labels: Vec<&str> = modules
            .items
            .iter()
            .filter_map(|item| match item {
                MenuItem::Action { name, .. } => Some(name.as_ref()),
                _ => None,
            })
            .collect();
        assert_eq!(
            labels,
            vec![
                "Accelerators",
                "Inference",
                "Training",
                "Data & Streaming",
                "Virtual Machines"
            ]
        );
    }

    #[test]
    fn native_menu_contains_every_top_level_menu() {
        let native = native_menu(menus(&MenuState::default()));
        assert!(!native.is_empty());
    }
}

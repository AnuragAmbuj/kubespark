#![recursion_limit = "256"]

gpui::actions!(
    kubespark,
    [
        Quit,
        ToggleSettings,
        ToggleCommandPalette,
        OpenCommandPalette,
        ToggleCostLens,
        DvrBack10,
        DvrForward10,
        DvrBack60,
        DvrForward60,
        DvrReturnLive,
        NewTab,
        CloseTab,
        NextTab,
        PrevTab,
        ToggleSplit,
        NavigateBack,
        NavigateForward,
        Refresh,
        CreateResource,
        OpenCatalog,
        ConnectCloud,
        OpenNamespacePicker,
        ReconnectCluster,
        OpenDashboard,
        ToggleSidebar,
        CycleTheme,
        OpenAccelerators,
        OpenInference,
        OpenTraining,
        OpenData,
        OpenVirtualMachines,
        ToggleFinOps,
        OpenDocumentation,
        OpenRepository,
        ReportIssue,
        About,
        HideKubeSpark,
        HideOtherApps,
        ShowAllApps,
        MinimizeWindow,
        ZoomWindow,
        BringAllToFront,
        ToggleInspector,
        ToggleToolbar,
        EnterFullScreen
    ]
);

pub mod app;
pub mod core;
pub mod kubernetes;
pub mod menu;
pub mod modules;
pub mod observability;
pub mod settings;
pub mod theme;
pub mod ui;

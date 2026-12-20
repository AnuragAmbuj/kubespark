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
        NavigateForward
    ]
);

pub mod app;
pub mod core;
pub mod kubernetes;
pub mod modules;
pub mod observability;
pub mod settings;
pub mod theme;
pub mod ui;

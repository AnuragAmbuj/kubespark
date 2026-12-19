#![recursion_limit = "256"]

gpui::actions!(
    kubespark,
    [
        Quit,
        ToggleSettings,
        ToggleCommandPalette,
        OpenCommandPalette
    ]
);

pub mod app;
pub mod kubernetes;
pub mod observability;
pub mod settings;
pub mod theme;
pub mod ui;

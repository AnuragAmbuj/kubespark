#![recursion_limit = "256"]

gpui::actions!(kubespark, [ToggleSettings, ToggleCommandPalette]);

pub mod app;
pub mod kubernetes;
pub mod settings;
pub mod theme;
pub mod ui;

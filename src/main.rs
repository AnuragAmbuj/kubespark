#![recursion_limit = "256"]

use gpui::component::input::ShowCompletions;
use gpui::component::{Theme, ThemeMode, TitleBar};
use gpui::*;
use kubespark::app::KubeSparkApp;
use kubespark::ui;
use kubespark::{
    CloseTab, CreateResource, CycleTheme, DvrBack10, DvrBack60, DvrForward10, DvrForward60,
    DvrReturnLive, NavigateBack, NavigateForward, NewTab, NextTab, OpenCatalog, OpenCommandPalette,
    OpenNamespacePicker, PrevTab, Quit, Refresh, ToggleCommandPalette, ToggleCostLens,
    ToggleInspector, ToggleSettings, ToggleSidebar, ToggleSplit,
};
use std::sync::Arc;

/// Reverse-DNS identifier shared with the macOS bundle, Linux desktop entry and
/// Windows executable metadata.
pub const APP_ID: &str = "com.kubespark.KubeSpark";

fn main() {
    env_logger::init();

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let _guard = runtime.enter();

    gpui::application()
        .with_assets(ui::icons::AppAssets)
        .run(|cx: &mut App| {
            // GPUI Kit initializes the component library, its theme and the
            // default icon set before any view is built.
            gpui::init(cx);
            ui::yaml_completion::configure_yaml_language(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            cx.activate(true);
            cx.on_action(quit);
            cx.bind_keys([
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-q", Quit, None),
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-,", ToggleSettings, None),
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-k", ToggleCommandPalette, None),
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-f", OpenCommandPalette, None),
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-alt-f", OpenCommandPalette, None),
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-ctrl-s", ToggleSidebar, None),
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-ctrl-i", ToggleInspector, None),
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-n", CreateResource, None),
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-shift-n", OpenNamespacePicker, None),
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-alt-t", CycleTheme, None),
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-alt-c", OpenCatalog, None),
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-r", Refresh, None),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-q", Quit, None),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-,", ToggleSettings, None),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-k", ToggleCommandPalette, None),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-f", OpenCommandPalette, None),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-alt-f", OpenCommandPalette, None),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-alt-s", ToggleSidebar, None),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-shift-i", ToggleInspector, None),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-n", CreateResource, None),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-shift-n", OpenNamespacePicker, None),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-alt-t", CycleTheme, None),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-alt-c", OpenCatalog, None),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-r", Refresh, None),
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-$", ToggleCostLens, None),
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-shift-4", ToggleCostLens, None),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-$", ToggleCostLens, None),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-shift-4", ToggleCostLens, None),
                KeyBinding::new("[", DvrBack10, None),
                KeyBinding::new("]", DvrForward10, None),
                KeyBinding::new("shift-[", DvrBack60, None),
                KeyBinding::new("shift-]", DvrForward60, None),
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-l", DvrReturnLive, None),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-l", DvrReturnLive, None),
                KeyBinding::new("escape", DvrReturnLive, None),
                // Double-tap Shift opens the palette. GPUI turns a standalone
                // Shift tap into a "shift" keystroke, so two taps form a chord.
                KeyBinding::new("shift shift", OpenCommandPalette, None),
                // Manual completion trigger for the YAML manifest editor.
                KeyBinding::new(
                    "ctrl-space",
                    ShowCompletions,
                    Some("Input && mode == editor"),
                ),
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-t", NewTab, None),
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-w", CloseTab, None),
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-shift-]", NextTab, None),
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-shift-[", PrevTab, None),
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-\\", ToggleSplit, None),
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-[", NavigateBack, None),
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-]", NavigateForward, None),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-t", NewTab, None),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-w", CloseTab, None),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-shift-]", NextTab, None),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-shift-[", PrevTab, None),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-\\", ToggleSplit, None),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-[", NavigateBack, None),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-]", NavigateForward, None),
            ]);

            let mut options = TitleBar::window_options();
            if let Some(titlebar) = options.titlebar.as_mut() {
                // Center the native traffic lights inside the custom title bar.
                titlebar.traffic_light_position =
                    Some(point(px(9.0), kubespark::app::TRAFFIC_LIGHT_Y));
            }
            let startup_settings =
                kubespark::settings::manager::SettingsManager::new().get_settings();
            let centered =
                WindowBounds::Windowed(Bounds::centered(None, size(px(1400.0), px(900.0)), cx));
            let restored = if startup_settings.window.remember_window_state {
                match (
                    startup_settings.window.last_window_x,
                    startup_settings.window.last_window_y,
                    startup_settings.window.last_window_width,
                    startup_settings.window.last_window_height,
                ) {
                    (Some(x), Some(y), Some(width), Some(height)) => {
                        let w = width.max(800.0);
                        let h = height.max(600.0);
                        let displays = cx.displays();
                        let fits_display = if displays.is_empty() {
                            x > -4000.0 && y > -4000.0
                        } else {
                            displays.iter().any(|display| {
                                let db = display.bounds();
                                let dx = f32::from(db.origin.x);
                                let dy = f32::from(db.origin.y);
                                let dw = f32::from(db.size.width);
                                let dh = f32::from(db.size.height);
                                x < dx + dw - 100.0
                                    && x + w > dx + 100.0
                                    && y < dy + dh - 80.0
                                    && y + h > dy + 40.0
                            })
                        };
                        if fits_display {
                            Some(WindowBounds::Windowed(Bounds::new(
                                point(px(x), px(y)),
                                size(px(w), px(h)),
                            )))
                        } else {
                            None
                        }
                    }
                    _ => None,
                }
            } else {
                None
            };
            options.window_bounds = Some(restored.unwrap_or(centered));
            options.window_min_size = Some(size(px(800.0), px(600.0)));
            options.window_background = WindowBackgroundAppearance::Opaque;
            // Groups the window with its .desktop entry on Wayland/X11 and
            // gives the X11 backend the window icon (Wayland uses the icon
            // theme entry installed by run-app-linux.sh).
            options.app_id = Some(APP_ID.to_string());
            options.icon =
                image::load_from_memory(include_bytes!("../assets/app-icon/png/kubespark-256.png"))
                    .ok()
                    .map(|image| Arc::new(image.to_rgba8()));

            gpui::open_window(options, cx, |window, cx| {
                cx.new(|cx| KubeSparkApp::new(window, cx))
            })
            .detach_and_log_err(cx);
        });
}

fn quit(_: &Quit, cx: &mut App) {
    cx.quit();
}

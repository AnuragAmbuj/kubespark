#![recursion_limit = "256"]

use gpui::component::{Theme, ThemeMode, TitleBar};
use gpui::*;
use kubespark::app::KubeSparkApp;
use kubespark::ui;
use kubespark::{ToggleCommandPalette, ToggleSettings};

actions!(kubespark, [Quit]);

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
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-q", Quit, None),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-,", ToggleSettings, None),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-k", ToggleCommandPalette, None),
            ]);

            let mut options = TitleBar::window_options();
            if let Some(titlebar) = options.titlebar.as_mut() {
                // Center the native traffic lights inside the custom title bar.
                titlebar.traffic_light_position =
                    Some(point(px(9.0), kubespark::app::TRAFFIC_LIGHT_Y));
            }
            options.window_bounds = Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(1400.0), px(900.0)),
                cx,
            )));
            options.window_min_size = Some(size(px(800.0), px(600.0)));
            options.window_background = WindowBackgroundAppearance::Blurred;

            gpui::open_window(options, cx, |window, cx| {
                cx.new(|cx| KubeSparkApp::new(window, cx))
            })
            .detach_and_log_err(cx);
        });
}

fn quit(_: &Quit, cx: &mut App) {
    cx.quit();
}

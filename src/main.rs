#![recursion_limit = "256"]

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

    Application::new()
        .with_assets(ui::icons::EmbeddedAssets)
        .run(|cx: &mut App| {
            gpui_component::init(cx);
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

            let bounds = Bounds::centered(None, size(px(1400.0), px(900.0)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_background: WindowBackgroundAppearance::Blurred,
                    titlebar: Some(TitlebarOptions {
                        title: None,
                        appears_transparent: true,
                        traffic_light_position: if cfg!(target_os = "macos") {
                            Some(point(px(14.0), px(17.0)))
                        } else {
                            None
                        },
                    }),
                    window_min_size: Some(gpui::Size {
                        width: px(800.),
                        height: px(600.),
                    }),
                    ..Default::default()
                },
                |_, cx| cx.new(KubeSparkApp::new),
            )
            .unwrap();
        });
}

fn quit(_: &Quit, cx: &mut App) {
    cx.quit();
}

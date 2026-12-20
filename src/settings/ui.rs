use super::config::*;
use super::manager::SettingsManager;
use crate::theme::{ThemeColors, ThemeExt};
use crate::ui::components::{ui_button, ui_section_header, ButtonVariant};
use gpui::prelude::*;
use gpui::*;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Appearance,
    Kubernetes,
    Editor,
    Window,
}

impl SettingsTab {
    pub fn all() -> Vec<SettingsTab> {
        vec![
            SettingsTab::Appearance,
            SettingsTab::Kubernetes,
            SettingsTab::Editor,
            SettingsTab::Window,
        ]
    }

    pub fn name(&self) -> &str {
        match self {
            SettingsTab::Appearance => "Appearance",
            SettingsTab::Kubernetes => "Kubernetes",
            SettingsTab::Editor => "Editor",
            SettingsTab::Window => "Window",
        }
    }
}

pub struct SettingsPanel;

impl SettingsPanel {
    #[allow(clippy::new_ret_no_self)]
    pub fn new(
        settings_manager: Arc<SettingsManager>,
        on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_change: impl Fn(&mut Window, &mut App) + 'static + Clone,
    ) -> impl IntoElement {
        let settings = settings_manager.get_settings();
        Self::render_panel(
            settings_manager,
            settings,
            SettingsTab::Appearance,
            on_close,
            on_change,
        )
    }

    pub fn render_panel(
        settings_manager: Arc<SettingsManager>,
        settings: AppSettings,
        _active_tab: SettingsTab,
        on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_change: impl Fn(&mut Window, &mut App) + 'static + Clone,
    ) -> impl IntoElement {
        let colors = settings.appearance.theme.colors();

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .bg(colors.bg_app)
            .items_center()
            .child(
                div()
                    .id("settings-scroll")
                    .flex()
                    .flex_col()
                    .w_full()
                    .max_w(px(720.0))
                    .flex_1()
                    .min_h_0()
                    .p_6()
                    .gap_6()
                    .overflow_y_scroll()
                    .child(Self::render_header(on_close, &colors))
                    .child(Self::render_theme_group(
                        settings_manager.clone(),
                        &settings,
                        on_change.clone(),
                        &colors,
                    ))
                    .child(Self::render_appearance_group(
                        settings_manager.clone(),
                        &settings,
                        on_change.clone(),
                        &colors,
                    ))
                    .child(Self::render_kubernetes_group(
                        settings_manager.clone(),
                        &settings,
                        on_change.clone(),
                        &colors,
                    ))
                    .child(Self::render_observability_group(
                        settings_manager.clone(),
                        &settings,
                        on_change.clone(),
                        &colors,
                    ))
                    .child(Self::render_footer(settings_manager, on_change, &colors)),
            )
    }

    fn render_header(
        on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .pb_3()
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
                            .child("Settings"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child("Appearance, themes, and cluster preferences"),
                    ),
            )
            .child(ui_button(
                "settings-done-btn",
                "Done",
                ButtonVariant::Primary,
                colors,
                on_close,
            ))
    }

    fn render_theme_group(
        settings_manager: Arc<SettingsManager>,
        settings: &AppSettings,
        on_change: impl Fn(&mut Window, &mut App) + 'static + Clone,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let current_theme = settings.appearance.theme;

        div()
            .flex()
            .flex_col()
            .gap_2p5()
            .child(ui_section_header("Theme", colors))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .children(Theme::all().into_iter().map(move |theme| {
                        let is_selected = theme == current_theme;
                        let tc = theme.colors();
                        let mgr = settings_manager.clone();
                        let cb = on_change.clone();

                        div()
                            .id(SharedString::from(format!("theme-opt-{}", theme.name())))
                            .flex()
                            .items_center()
                            .gap_2()
                            .h(px(34.0))
                            .px_3()
                            .rounded_lg()
                            .bg(colors.bg_panel)
                            .border_1()
                            .border_color(if is_selected {
                                colors.accent
                            } else {
                                colors.border
                            })
                            .cursor(CursorStyle::PointingHand)
                            .hover({
                                let hover_bg = colors.bg_element_hover;
                                move |s| s.bg(hover_bg)
                            })
                            .on_click(move |_, win, app| {
                                let _ = mgr.update_settings(|s| {
                                    s.appearance.theme = theme;
                                });
                                cb(win, app);
                            })
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        div()
                                            .w(px(12.0))
                                            .h(px(12.0))
                                            .rounded_full()
                                            .bg(tc.bg_app)
                                            .border_1()
                                            .border_color(tc.border),
                                    )
                                    .child(
                                        div().w(px(8.0)).h(px(8.0)).rounded_full().bg(tc.accent),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(if is_selected {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(if is_selected {
                                        colors.text_primary
                                    } else {
                                        colors.text_secondary
                                    })
                                    .child(theme.name().to_string()),
                            )
                    })),
            )
    }

    fn render_appearance_group(
        settings_manager: Arc<SettingsManager>,
        settings: &AppSettings,
        on_change: impl Fn(&mut Window, &mut App) + 'static + Clone,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let glass_enabled = settings.appearance.glassomorphism_enabled;
        let show_icons = settings.appearance.show_sidebar_icons;

        let mgr_glass = settings_manager.clone();
        let cb_glass = on_change.clone();

        let mgr_icons = settings_manager;
        let cb_icons = on_change;

        div()
            .flex()
            .flex_col()
            .gap_2p5()
            .child(ui_section_header("Sidebar & Window", colors))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .rounded_xl()
                    .bg(colors.bg_panel)
                    .border_1()
                    .border_color(colors.border)
                    .child(Self::render_toggle_row(
                        "toggle-glass",
                        "Translucent Sidebar",
                        "Subtle macOS vibrancy behind the navigation source list",
                        glass_enabled,
                        true,
                        colors,
                        move |_, win, app| {
                            let _ = mgr_glass.update_settings(|s| {
                                s.appearance.glassomorphism_enabled =
                                    !s.appearance.glassomorphism_enabled;
                            });
                            cb_glass(win, app);
                        },
                    ))
                    .child(Self::render_toggle_row(
                        "toggle-sidebar-icons",
                        "Sidebar Icons",
                        "Display monochrome vector icons next to resource groups",
                        show_icons,
                        false,
                        colors,
                        move |_, win, app| {
                            let _ = mgr_icons.update_settings(|s| {
                                s.appearance.show_sidebar_icons = !s.appearance.show_sidebar_icons;
                            });
                            cb_icons(win, app);
                        },
                    )),
            )
    }

    fn render_kubernetes_group(
        settings_manager: Arc<SettingsManager>,
        settings: &AppSettings,
        on_change: impl Fn(&mut Window, &mut App) + 'static + Clone,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let show_system = settings.kubernetes.show_system_namespaces;
        let refresh = settings.kubernetes.auto_refresh_interval;
        let kubeconfig_path = if settings.kubernetes.kubeconfig_path.trim().is_empty() {
            "KUBECONFIG or ~/.kube/config".to_string()
        } else {
            settings.kubernetes.kubeconfig_path.clone()
        };
        let context = if settings.kubernetes.context.trim().is_empty() {
            "Current kubeconfig context".to_string()
        } else {
            settings.kubernetes.context.clone()
        };

        let mgr_sys = settings_manager.clone();
        let cb_sys = on_change.clone();
        let mgr_ro = settings_manager.clone();
        let cb_ro = on_change.clone();
        let mgr_bg = settings_manager.clone();
        let cb_bg = on_change.clone();
        let read_only = settings.kubernetes.read_only;
        let background_gpu = settings.kubernetes.background_gpu_watcher;

        let intervals: &[(u64, &str)] =
            &[(0, "Off"), (5, "5s"), (15, "15s"), (30, "30s"), (60, "60s")];

        div()
            .flex()
            .flex_col()
            .gap_2p5()
            .child(ui_section_header("Kubernetes", colors))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .rounded_xl()
                    .bg(colors.bg_panel)
                    .border_1()
                    .border_color(colors.border)
                    .child(Self::render_toggle_row(
                        "toggle-sys-ns",
                        "Show System Namespaces",
                        "Include kube-system and kube-public in namespace filters",
                        show_system,
                        true,
                        colors,
                        move |_, win, app| {
                            let _ = mgr_sys.update_settings(|s| {
                                s.kubernetes.show_system_namespaces =
                                    !s.kubernetes.show_system_namespaces;
                            });
                            cb_sys(win, app);
                        },
                    ))
                    .child(Self::render_toggle_row(
                        "toggle-read-only",
                        "Read-only mode",
                        "Disable every mutating action; confirmation dialogs show a read-only guard",
                        read_only,
                        true,
                        colors,
                        move |_, win, app| {
                            let _ = mgr_ro.update_settings(|s| {
                                s.kubernetes.read_only = !s.kubernetes.read_only;
                            });
                            cb_ro(win, app);
                        },
                    ))
                    .child(Self::render_toggle_row(
                        "toggle-bg-gpu",
                        "Background GPU idle watcher",
                        "Run the DCGM idle-GPU detector while other views are open",
                        background_gpu,
                        true,
                        colors,
                        move |_, win, app| {
                            let _ = mgr_bg.update_settings(|s| {
                                s.kubernetes.background_gpu_watcher =
                                    !s.kubernetes.background_gpu_watcher;
                            });
                            cb_bg(win, app);
                        },
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_4()
                            .py_3()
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
                                            .child("Auto-Refresh Interval"),
                                    )
                                    .child(div().text_xs().text_color(colors.text_muted).child(
                                        "How often the cluster overview and metrics refresh",
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .p_0p5()
                                    .rounded_lg()
                                    .bg(colors.bg_app)
                                    .border_1()
                                    .border_color(colors.border)
                                    .children(intervals.iter().map(|&(secs, label)| {
                                        let is_active = refresh == secs;
                                        let mgr = settings_manager.clone();
                                        let cb = on_change.clone();
                                        div()
                                            .id(SharedString::from(format!("refresh-{}", secs)))
                                            .px_2p5()
                                            .py_1()
                                            .rounded_md()
                                            .text_xs()
                                            .cursor(CursorStyle::PointingHand)
                                            .when(is_active, |el| el.bg(colors.bg_element))
                                            .text_color(if is_active {
                                                colors.text_primary
                                            } else {
                                                colors.text_muted
                                            })
                                            .font_weight(if is_active {
                                                FontWeight::SEMIBOLD
                                            } else {
                                                FontWeight::NORMAL
                                            })
                                            .on_click(move |_, win, app| {
                                                let _ = mgr.update_settings(|s| {
                                                    s.kubernetes.auto_refresh_interval = secs;
                                                });
                                                cb(win, app);
                                            })
                                            .child(label)
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .px_4()
                            .py_3()
                            .border_t_1()
                            .border_color(colors.border)
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(colors.text_primary)
                                    .child("Kubeconfig & Context"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(colors.text_muted)
                                    .child(format!("Kubeconfig: {kubeconfig_path}")),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(colors.text_muted)
                                    .child(format!("Context: {context}")),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(colors.text_muted)
                                    .child("Open the context picker or Command Palette → Connect cluster… to import an EKS, GKE or AKS cluster, or to choose another kubeconfig."),
                            ),
                    ),
            )
    }

    fn render_observability_group(
        settings_manager: Arc<SettingsManager>,
        settings: &AppSettings,
        on_change: impl Fn(&mut Window, &mut App) + 'static + Clone,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let auto_discover = settings.observability.auto_discover;
        let direct_scrape = settings.observability.direct_pod_scrape;
        let refresh = settings.observability.refresh_seconds;
        let prometheus = if settings.observability.prometheus_url.trim().is_empty() {
            "auto-discovered".to_string()
        } else {
            settings.observability.prometheus_url.clone()
        };
        let loki = if settings.observability.loki_url.trim().is_empty() {
            "auto-discovered".to_string()
        } else {
            settings.observability.loki_url.clone()
        };

        let mgr_discover = settings_manager.clone();
        let cb_discover = on_change.clone();
        let mgr_scrape = settings_manager.clone();
        let cb_scrape = on_change.clone();
        let mgr_refresh = settings_manager;
        let cb_refresh = on_change;

        let intervals: &[(u64, &str)] =
            &[(0, "Off"), (5, "5s"), (10, "10s"), (30, "30s"), (60, "60s")];

        div()
            .flex()
            .flex_col()
            .gap_2p5()
            .child(ui_section_header("Observability", colors))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .rounded_xl()
                    .bg(colors.bg_panel)
                    .border_1()
                    .border_color(colors.border)
                    .child(Self::render_toggle_row(
                        "toggle-obs-discover",
                        "Discover Telemetry Backends",
                        "Find Prometheus and Loki Services in the cluster automatically",
                        auto_discover,
                        true,
                        colors,
                        move |_, win, app| {
                            let _ = mgr_discover.update_settings(|s| {
                                s.observability.auto_discover =
                                    !s.observability.auto_discover;
                            });
                            cb_discover(win, app);
                        },
                    ))
                    .child(Self::render_toggle_row(
                        "toggle-obs-scrape",
                        "Direct Pod Metrics",
                        "Scrape /metrics from pods annotated with prometheus.io/scrape",
                        direct_scrape,
                        true,
                        colors,
                        move |_, win, app| {
                            let _ = mgr_scrape.update_settings(|s| {
                                s.observability.direct_pod_scrape =
                                    !s.observability.direct_pod_scrape;
                            });
                            cb_scrape(win, app);
                        },
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_4()
                            .py_3()
                            .border_b_1()
                            .border_color(colors.border)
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
                                            .child("Telemetry Refresh"),
                                    )
                                    .child(div().text_xs().text_color(colors.text_muted).child(
                                        "How often RED metrics, events and pod scrapes refresh",
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .p_0p5()
                                    .rounded_lg()
                                    .bg(colors.bg_app)
                                    .border_1()
                                    .border_color(colors.border)
                                    .children(intervals.iter().map(|&(secs, label)| {
                                        let is_active = refresh == secs;
                                        let mgr = mgr_refresh.clone();
                                        let cb = cb_refresh.clone();
                                        div()
                                            .id(SharedString::from(format!("obs-refresh-{}", secs)))
                                            .px_2p5()
                                            .py_1()
                                            .rounded_md()
                                            .text_xs()
                                            .cursor(CursorStyle::PointingHand)
                                            .when(is_active, |el| el.bg(colors.bg_element))
                                            .text_color(if is_active {
                                                colors.text_primary
                                            } else {
                                                colors.text_muted
                                            })
                                            .font_weight(if is_active {
                                                FontWeight::SEMIBOLD
                                            } else {
                                                FontWeight::NORMAL
                                            })
                                            .on_click(move |_, win, app| {
                                                let _ = mgr.update_settings(|s| {
                                                    s.observability.refresh_seconds = secs;
                                                });
                                                cb(win, app);
                                            })
                                            .child(label)
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .px_4()
                            .py_3()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(colors.text_secondary)
                                    .child(format!("Prometheus: {prometheus}")),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(colors.text_secondary)
                                    .child(format!("Loki / OTel logs: {loki}")),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(colors.text_muted)
                                    .child(
                                        "Set prometheus_url or loki_url in settings.json to override auto-discovery.",
                                    ),
                            ),
                    ),
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn render_toggle_row(
        id: &'static str,
        title: &'static str,
        subtitle: &'static str,
        enabled: bool,
        with_divider: bool,
        colors: &ThemeColors,
        on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> impl IntoElement {
        let mut row = div().flex().items_center().justify_between().px_4().py_3();

        if with_divider {
            row = row.border_b_1().border_color(colors.border);
        }

        row.child(
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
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
        .child(
            div()
                .id(id)
                .w(px(38.0))
                .h(px(22.0))
                .p_0p5()
                .rounded_full()
                .bg(if enabled {
                    colors.accent
                } else {
                    colors.bg_element
                })
                .flex()
                .items_center()
                .when(enabled, |el| el.justify_end())
                .when(!enabled, |el| el.justify_start())
                .cursor(CursorStyle::PointingHand)
                .on_click(on_toggle)
                .child(
                    div()
                        .w(px(18.0))
                        .h(px(18.0))
                        .rounded_full()
                        .bg(colors.text_inverse),
                ),
        )
    }

    fn render_footer(
        settings_manager: Arc<SettingsManager>,
        on_change: impl Fn(&mut Window, &mut App) + 'static + Clone,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .pt_2()
            .child(
                div()
                    .text_xs()
                    .text_color(colors.text_muted)
                    .child("Changes are saved automatically"),
            )
            .child(ui_button(
                "settings-reset-btn",
                "Reset to Defaults",
                ButtonVariant::Secondary,
                colors,
                move |_, win, app| {
                    let _ = settings_manager.reset_to_defaults();
                    on_change(win, app);
                },
            ))
    }
}

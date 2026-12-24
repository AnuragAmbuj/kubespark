use super::config::*;
use super::manager::SettingsManager;
use crate::theme::{ThemeColors, ThemeExt};
use crate::ui::components::{ui_button, ui_button_with_icon, ui_section_header, ButtonVariant};
use crate::ui::icons;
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
                    .child(Self::render_dvr_group(
                        settings_manager.clone(),
                        &settings,
                        on_change.clone(),
                        &colors,
                    ))
                    .child(Self::render_finops_group(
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
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(icons::icon(icons::SETTINGS, 18.0, colors.accent))
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.text_primary)
                                    .child("Settings"),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child("Appearance, themes, and cluster preferences"),
                    ),
            )
            .child(ui_button_with_icon(
                "settings-done-btn",
                icons::CHECK,
                "Done",
                ButtonVariant::Primary,
                colors,
                on_close,
            ))
    }

    fn render_theme_preview(tc: &ThemeColors) -> impl IntoElement {
        let subtle_bar = Hsla::from(tc.text_secondary).alpha(0.55);
        let muted_bar = Hsla::from(tc.text_muted).alpha(0.45);
        let status_surface = |color: Rgba| Hsla::from(color).alpha(0.22);

        div()
            .w_full()
            .h(px(76.0))
            .flex()
            .rounded_md()
            .overflow_hidden()
            .border_1()
            .border_color(tc.border)
            .bg(tc.bg_app)
            .child(
                // Miniature sidebar
                div()
                    .w(px(34.0))
                    .h_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .pt_2()
                    .bg(tc.bg_sidebar)
                    .child(div().w(px(10.0)).h(px(10.0)).rounded_full().bg(tc.accent))
                    .child(div().w(px(16.0)).h(px(3.0)).rounded_full().bg(subtle_bar))
                    .child(div().w(px(12.0)).h(px(3.0)).rounded_full().bg(muted_bar))
                    .child(div().w(px(14.0)).h(px(3.0)).rounded_full().bg(muted_bar)),
            )
            .child(
                // Miniature window: title bar, content card, status tiles
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .h_full()
                    .bg(tc.bg_app)
                    .child(
                        div()
                            .h(px(16.0))
                            .flex()
                            .items_center()
                            .gap_1()
                            .px_1p5()
                            .bg(tc.bg_panel)
                            .border_b_1()
                            .border_color(tc.border_subtle)
                            .child(
                                div()
                                    .w(px(3.0))
                                    .h(px(3.0))
                                    .rounded_full()
                                    .bg(tc.traffic_light_close),
                            )
                            .child(
                                div()
                                    .w(px(3.0))
                                    .h(px(3.0))
                                    .rounded_full()
                                    .bg(tc.traffic_light_minimize),
                            )
                            .child(
                                div()
                                    .w(px(3.0))
                                    .h(px(3.0))
                                    .rounded_full()
                                    .bg(tc.traffic_light_maximize),
                            )
                            .child(div().flex_1())
                            .child(
                                div()
                                    .w(px(18.0))
                                    .h(px(4.0))
                                    .rounded_full()
                                    .bg(Hsla::from(tc.accent).alpha(0.85)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .gap_1p5()
                            .p_2()
                            .child(
                                div()
                                    .flex_1()
                                    .h_full()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .p_1p5()
                                    .rounded_sm()
                                    .bg(tc.bg_panel)
                                    .border_1()
                                    .border_color(tc.border)
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_1()
                                            .child(
                                                div()
                                                    .w(px(5.0))
                                                    .h(px(5.0))
                                                    .rounded_full()
                                                    .bg(tc.accent),
                                            )
                                            .child(
                                                div()
                                                    .w(px(26.0))
                                                    .h(px(3.0))
                                                    .rounded_full()
                                                    .bg(subtle_bar),
                                            ),
                                    )
                                    .child(
                                        div().w(px(34.0)).h(px(3.0)).rounded_full().bg(muted_bar),
                                    )
                                    .child(
                                        div().w(px(22.0)).h(px(3.0)).rounded_full().bg(muted_bar),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .w(px(24.0))
                                    .child(
                                        div().w_full().h(px(12.0)).rounded_sm().bg(tc.bg_element),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .h(px(12.0))
                                            .rounded_sm()
                                            .bg(status_surface(tc.status_ok)),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .h(px(12.0))
                                            .rounded_sm()
                                            .bg(status_surface(tc.status_info)),
                                    ),
                            ),
                    ),
            )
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
                    .gap_2p5()
                    .children(Theme::all().into_iter().map(move |theme| {
                        let is_selected = theme == current_theme;
                        let tc = theme.colors();
                        let mgr = settings_manager.clone();
                        let cb = on_change.clone();

                        div()
                            .id(SharedString::from(format!("theme-opt-{}", theme.name())))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .w(px(158.0))
                            .p_2()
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
                                let hover_border = colors.accent;
                                move |s| s.bg(hover_bg).border_color(hover_border)
                            })
                            .on_click(move |_, win, app| {
                                let _ = mgr.update_settings(|s| {
                                    s.appearance.theme = theme;
                                });
                                cb(win, app);
                            })
                            .child(Self::render_theme_preview(&tc))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_1()
                                    .px_0p5()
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
                                    .when(is_selected, |row| {
                                        row.child(icons::icon(icons::CHECK, 13.0, colors.accent))
                                    }),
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
        let auto_reload_kubeconfig = settings.kubernetes.auto_reload_kubeconfig;
        let pinned_contexts = settings.kubernetes.pinned_contexts.clone();
        let pinned_namespaces = settings.kubernetes.pinned_namespaces.clone();
        let mgr_auto_reload = settings_manager.clone();
        let cb_auto_reload = on_change.clone();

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
                    .child(Self::render_toggle_row(
                        "toggle-auto-reload-kubeconfig",
                        "Auto-reload kubeconfig",
                        "Watch kubeconfig for credential changes and reconnect automatically",
                        auto_reload_kubeconfig,
                        true,
                        colors,
                        move |_, win, app| {
                            let _ = mgr_auto_reload.update_settings(|s| {
                                s.kubernetes.auto_reload_kubeconfig =
                                    !s.kubernetes.auto_reload_kubeconfig;
                            });
                            cb_auto_reload(win, app);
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
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(colors.text_muted)
                                    .child(if pinned_contexts.is_empty() && pinned_namespaces.is_empty() {
                                        "Pin clusters from the context picker and namespaces from the namespace picker or Command Palette.".to_string()
                                    } else {
                                        format!(
                                            "Pinned clusters: {} · Pinned namespaces: {}",
                                            if pinned_contexts.is_empty() { "none".to_string() } else { pinned_contexts.join(", ") },
                                            if pinned_namespaces.is_empty() { "none".to_string() } else { pinned_namespaces.join(", ") },
                                        )
                                    }),
                            ),
                    ),
            )
    }

    fn render_dvr_group(
        settings_manager: Arc<SettingsManager>,
        settings: &AppSettings,
        on_change: impl Fn(&mut Window, &mut App) + 'static + Clone,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let enabled = settings.dvr.enabled;
        let retention = settings.dvr.retention_minutes;
        let disk_cap = settings.dvr.disk_cap_mb;
        let mgr_toggle = settings_manager.clone();
        let cb_toggle = on_change.clone();

        div()
            .flex()
            .flex_col()
            .gap_2p5()
            .child(ui_section_header("Incident DVR", colors))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .rounded_xl()
                    .bg(colors.bg_panel)
                    .border_1()
                    .border_color(colors.border)
                    .child(Self::render_toggle_row(
                        "toggle-dvr-enabled",
                        "Local Incident DVR",
                        "Continuously record cluster state, events and telemetry into per-context SQLite WAL",
                        enabled,
                        true,
                        colors,
                        move |_, win, app| {
                            let _ = mgr_toggle.update_settings(|s| {
                                s.dvr.enabled = !s.dvr.enabled;
                            });
                            cb_toggle(win, app);
                        },
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_4()
                            .py_3()
                            .border_t_1()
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
                                            .child("Retention window"),
                                    )
                                    .child(div().text_xs().text_color(colors.text_muted).child(
                                        "Older records are pruned automatically; secrets are never stored",
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .children([30u64, 120, 360, 1440].into_iter().map(|minutes| {
                                        let active = retention == minutes;
                                        let mgr = settings_manager.clone();
                                        let cb = on_change.clone();
                                        let label = match minutes {
                                            30 => "30m",
                                            120 => "2h",
                                            360 => "6h",
                                            _ => "24h",
                                        };
                                        div()
                                            .id(SharedString::from(format!("dvr-retention-{minutes}")))
                                            .px_2p5()
                                            .py_1()
                                            .rounded_md()
                                            .text_xs()
                                            .cursor(CursorStyle::PointingHand)
                                            .when(active, |el| el.bg(colors.bg_element))
                                            .text_color(if active {
                                                colors.text_primary
                                            } else {
                                                colors.text_muted
                                            })
                                            .font_weight(if active {
                                                FontWeight::SEMIBOLD
                                            } else {
                                                FontWeight::NORMAL
                                            })
                                            .on_click(move |_, win, app| {
                                                let _ = mgr.update_settings(|s| {
                                                    s.dvr.retention_minutes = minutes;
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
                            .items_center()
                            .justify_between()
                            .px_4()
                            .py_3()
                            .border_t_1()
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
                                            .child("Disk cap per context"),
                                    )
                                    .child(div().text_xs().text_color(colors.text_muted).child(
                                        "Pruner keeps the SQLite DB and WAL within budget",
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .children([64u64, 250, 1024].into_iter().map(|cap| {
                                        let active = disk_cap == cap;
                                        let mgr = settings_manager.clone();
                                        let cb = on_change.clone();
                                        let label = if cap >= 1024 {
                                            format!("{} GB", cap / 1024)
                                        } else {
                                            format!("{cap} MB")
                                        };
                                        div()
                                            .id(SharedString::from(format!("dvr-cap-{cap}")))
                                            .px_2p5()
                                            .py_1()
                                            .rounded_md()
                                            .text_xs()
                                            .cursor(CursorStyle::PointingHand)
                                            .when(active, |el| el.bg(colors.bg_element))
                                            .text_color(if active {
                                                colors.text_primary
                                            } else {
                                                colors.text_muted
                                            })
                                            .font_weight(if active {
                                                FontWeight::SEMIBOLD
                                            } else {
                                                FontWeight::NORMAL
                                            })
                                            .on_click(move |_, win, app| {
                                                let _ = mgr.update_settings(|s| {
                                                    s.dvr.disk_cap_mb = cap;
                                                });
                                                cb(win, app);
                                            })
                                            .child(label)
                                    })),
                            ),
                    ),
            )
    }

    fn render_finops_group(
        settings_manager: Arc<SettingsManager>,
        settings: &AppSettings,
        on_change: impl Fn(&mut Window, &mut App) + 'static + Clone,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let finops = &settings.finops;
        let refresh_enabled = finops.catalog_refresh_enabled;
        let mgr_refresh = settings_manager.clone();
        let cb_refresh = on_change.clone();
        let discount = finops.discount_pct.round() as i32;
        let unpriceable = finops.fallback_vcpu_hr <= 0.0 && finops.fallback_gib_hr <= 0.0;

        #[allow(clippy::too_many_arguments)]
        fn stepper<F: Fn(&mut Window, &mut App) + 'static + Clone>(
            colors: &ThemeColors,
            id: &'static str,
            label: &'static str,
            value: f64,
            step: f64,
            min: f64,
            max: f64,
            fmt: fn(f64) -> String,
            mgr: Arc<SettingsManager>,
            cb: F,
        ) -> AnyElement {
            let value_inc = (value + step).min(max);
            let value_dec = (value - step).max(min);
            let mgr_dec = mgr.clone();
            let cb_dec = cb.clone();
            let mgr_inc = mgr;
            let cb_inc = cb;
            let setter: fn(&mut FinOpsSettings, f64) = match id {
                "finops-fallback-vcpu" => |s, v| s.fallback_vcpu_hr = v,
                "finops-fallback-gib" => |s, v| s.fallback_gib_hr = v,
                "finops-fallback-gpu" => |s, v| s.fallback_gpu_hr = v,
                _ => |s, v| s.storage_rate_per_gib_mo = v,
            };
            div()
                .flex()
                .items_center()
                .justify_between()
                .px_4()
                .py_2p5()
                .border_t_1()
                .border_color(colors.border)
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_primary)
                        .child(label),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .id(SharedString::from(format!("{id}-dec")))
                                .w(px(22.0))
                                .h(px(22.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_md()
                                .border_1()
                                .border_color(colors.border)
                                .cursor(CursorStyle::PointingHand)
                                .text_color(colors.text_secondary)
                                .on_click(move |_, win, app| {
                                    let _ = mgr_dec
                                        .update_settings(|s| setter(&mut s.finops, value_dec));
                                    cb_dec(win, app);
                                })
                                .child(icons::icon(icons::MINUS, 12.0, colors.text_secondary)),
                        )
                        .child(
                            div()
                                .w(px(76.0))
                                .text_center()
                                .text_xs()
                                .text_color(colors.text_primary)
                                .child(fmt(value)),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("{id}-inc")))
                                .w(px(22.0))
                                .h(px(22.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_md()
                                .border_1()
                                .border_color(colors.border)
                                .cursor(CursorStyle::PointingHand)
                                .text_color(colors.text_secondary)
                                .on_click(move |_, win, app| {
                                    let _ = mgr_inc
                                        .update_settings(|s| setter(&mut s.finops, value_inc));
                                    cb_inc(win, app);
                                })
                                .child(icons::icon(icons::PLUS, 12.0, colors.text_secondary)),
                        ),
                )
                .into_any_element()
        }

        let mgr_preset = settings_manager.clone();
        let cb_preset = on_change.clone();
        let mgr_clear = settings_manager.clone();
        let cb_clear = on_change.clone();

        div()
            .flex()
            .flex_col()
            .gap_2p5()
            .child(ui_section_header("FinOps & Pricing", colors))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .rounded_xl()
                    .bg(colors.bg_panel)
                    .border_1()
                    .border_color(colors.border)
                    .child(Self::render_toggle_row(
                        "toggle-finops-catalog-refresh",
                        "Weekly list-price catalog refresh",
                        "Check the static public catalog once every 7 days; no cluster data ever leaves this machine",
                        refresh_enabled,
                        true,
                        colors,
                        move |_, win, app| {
                            let _ = mgr_refresh.update_settings(|s| {
                                s.finops.catalog_refresh_enabled = !s.finops.catalog_refresh_enabled;
                            });
                            cb_refresh(win, app);
                        },
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_4()
                            .py_3()
                            .border_t_1()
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
                                            .child("Global EDP / enterprise discount"),
                                    )
                                    .child(div().text_xs().text_color(colors.text_muted).child(
                                        "Applied to every resolved cloud node rate before component split",
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .children([0f32, 10.0, 20.0, 25.0, 30.0].into_iter().map(|pct| {
                                        let active = (discount as f32 - pct).abs() < 0.5;
                                        let mgr = settings_manager.clone();
                                        let cb = on_change.clone();
                                        div()
                                            .id(SharedString::from(format!("finops-discount-{}", pct as i32)))
                                            .px_2p5()
                                            .py_1()
                                            .rounded_md()
                                            .text_xs()
                                            .cursor(CursorStyle::PointingHand)
                                            .when(active, |el| el.bg(colors.bg_element))
                                            .text_color(if active {
                                                colors.text_primary
                                            } else {
                                                colors.text_muted
                                            })
                                            .font_weight(if active {
                                                FontWeight::SEMIBOLD
                                            } else {
                                                FontWeight::NORMAL
                                            })
                                            .on_click(move |_, win, app| {
                                                let _ = mgr.update_settings(|s| {
                                                    s.finops.discount_pct = pct;
                                                });
                                                cb(win, app);
                                            })
                                            .child(format!("{}%", pct as i32))
                                    })),
                            ),
                    )
                    .child(stepper(
                        colors,
                        "finops-fallback-vcpu",
                        "Fallback CPU rate ($/vCPU-hr)",
                        finops.fallback_vcpu_hr,
                        0.005,
                        0.0,
                        10.0,
                        |v| format!("$ {:.3}", v),
                        settings_manager.clone(),
                        on_change.clone(),
                    ))
                    .child(stepper(
                        colors,
                        "finops-fallback-gib",
                        "Fallback RAM rate ($/GiB-hr)",
                        finops.fallback_gib_hr,
                        0.001,
                        0.0,
                        5.0,
                        |v| format!("$ {:.3}", v),
                        settings_manager.clone(),
                        on_change.clone(),
                    ))
                    .child(stepper(
                        colors,
                        "finops-fallback-gpu",
                        "Fallback GPU rate ($/GPU-hr)",
                        finops.fallback_gpu_hr,
                        0.25,
                        0.0,
                        50.0,
                        |v| format!("$ {:.2}", v),
                        settings_manager.clone(),
                        on_change.clone(),
                    ))
                    .child(stepper(
                        colors,
                        "finops-storage-rate",
                        "PVC storage rate ($/GiB-mo)",
                        finops.storage_rate_per_gib_mo,
                        0.01,
                        0.0,
                        5.0,
                        |v| format!("$ {:.2}", v),
                        settings_manager.clone(),
                        on_change.clone(),
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .px_4()
                            .py_3()
                            .border_t_1()
                            .border_color(colors.border)
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(colors.text_muted)
                                            .child(if unpriceable {
                                                "Bare-metal / Kind nodes show Unpriced until custom rates are set."
                                            } else {
                                                "Fallback rates price bare-metal, Kind and unrecognized nodes."
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(colors.text_muted)
                                            .child(if finops.catalog_last_checked_ms > 0 {
                                                format!(
                                                    "Catalog last checked {}",
                                                    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(
                                                        finops.catalog_last_checked_ms
                                                    )
                                                    .map(|t| t.format("%Y-%m-%d %H:%M UTC").to_string())
                                                    .unwrap_or_else(|| "recently".to_string())
                                                )
                                            } else {
                                                "Catalog: embedded offline list prices".to_string()
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_none()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .id("finops-preset-aws")
                                            .px_2p5()
                                            .py_1()
                                            .rounded_md()
                                            .border_1()
                                            .border_color(colors.border)
                                            .text_xs()
                                            .cursor(CursorStyle::PointingHand)
                                            .text_color(colors.text_primary)
                                            .on_click(move |_, win, app| {
                                                let _ = mgr_preset.update_settings(|s| {
                                                    s.finops.fallback_vcpu_hr = 0.048;
                                                    s.finops.fallback_gib_hr = 0.012;
                                                    s.finops.fallback_gpu_hr = 3.50;
                                                });
                                                cb_preset(win, app);
                                            })
                                            .child("Simulate AWS us-east-1"),
                                    )
                                    .child(
                                        div()
                                            .id("finops-preset-clear")
                                            .px_2p5()
                                            .py_1()
                                            .rounded_md()
                                            .border_1()
                                            .border_color(colors.border)
                                            .text_xs()
                                            .cursor(CursorStyle::PointingHand)
                                            .text_color(colors.text_muted)
                                            .on_click(move |_, win, app| {
                                                let _ = mgr_clear.update_settings(|s| {
                                                    s.finops.fallback_vcpu_hr = 0.0;
                                                    s.finops.fallback_gib_hr = 0.0;
                                                    s.finops.fallback_gpu_hr = 0.0;
                                                });
                                                cb_clear(win, app);
                                            })
                                            .child("Clear custom"),
                                    ),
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

use super::config::*;
use super::manager::SettingsManager;
use crate::theme::{ThemeColors, ThemeExt};
use crate::ui::components::{ui_button, ui_section_header, ButtonVariant};
use crate::ui::icons;
use gpui::prelude::*;
use gpui::*;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Appearance,
    Kubernetes,
    Observability,
    IncidentDvr,
    FinOps,
    EditorWindow,
}

impl SettingsTab {
    pub fn all() -> Vec<SettingsTab> {
        vec![
            SettingsTab::Appearance,
            SettingsTab::Kubernetes,
            SettingsTab::Observability,
            SettingsTab::IncidentDvr,
            SettingsTab::FinOps,
            SettingsTab::EditorWindow,
        ]
    }

    pub fn name(&self) -> &str {
        match self {
            SettingsTab::Appearance => "Appearance",
            SettingsTab::Kubernetes => "Kubernetes",
            SettingsTab::Observability => "Observability",
            SettingsTab::IncidentDvr => "Incident DVR",
            SettingsTab::FinOps => "FinOps",
            SettingsTab::EditorWindow => "Editor & Window",
        }
    }

    pub fn icon(&self) -> &'static str {
        match self {
            SettingsTab::Appearance => icons::THEME,
            SettingsTab::Kubernetes => icons::CLOUD,
            SettingsTab::Observability => icons::ACTIVITY,
            SettingsTab::IncidentDvr => icons::HISTORY,
            SettingsTab::FinOps => icons::COST,
            SettingsTab::EditorWindow => icons::CODE,
        }
    }

    pub fn subtitle(&self) -> &str {
        match self {
            SettingsTab::Appearance => "Themes, sidebar and window behavior",
            SettingsTab::Kubernetes => "Namespace visibility, refresh and safety",
            SettingsTab::Observability => "Prometheus, Loki and direct pod metrics",
            SettingsTab::IncidentDvr => "Local flight recorder retention and storage",
            SettingsTab::FinOps => "Pricing, discounts and fallback rates",
            SettingsTab::EditorWindow => "YAML editor and window preferences",
        }
    }

    pub fn from_name(name: &str) -> Self {
        Self::all()
            .into_iter()
            .find(|tab| tab.name() == name)
            .unwrap_or(SettingsTab::Appearance)
    }
}

pub struct SettingsWindow {
    settings_manager: Arc<SettingsManager>,
    active_tab: SettingsTab,
    reset_armed: bool,
    weak_main: WeakEntity<crate::app::KubeSparkApp>,
}

impl SettingsWindow {
    pub fn new(
        settings_manager: Arc<SettingsManager>,
        weak_main: WeakEntity<crate::app::KubeSparkApp>,
        _cx: &mut Context<Self>,
    ) -> Self {
        let settings = settings_manager.get_settings();
        let active_tab = SettingsTab::from_name(&settings.window.last_settings_tab);
        Self {
            settings_manager,
            active_tab,
            reset_armed: false,
            weak_main,
        }
    }

    fn select_tab(&mut self, tab: SettingsTab, cx: &mut Context<Self>) {
        if self.active_tab == tab {
            return;
        }
        self.active_tab = tab;
        self.reset_armed = false;
        let tab_name = tab.name().to_string();
        self.settings_manager
            .update_settings(move |settings| {
                settings.window.last_settings_tab = tab_name;
            })
            .ok();
        cx.notify();
    }

    fn render_reset_footer(&self, cx: &mut Context<Self>, colors: &ThemeColors) -> AnyElement {
        let entity = cx.entity().downgrade();
        let manager = self.settings_manager.clone();
        let weak_main = self.weak_main.clone();
        if self.reset_armed {
            let entity_cancel = entity.clone();
            let entity_confirm = entity;
            let manager_confirm = manager;
            let weak_main_confirm = weak_main;
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .pt_2()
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
                                .child("Reset all preferences?"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors.text_muted)
                                .child("Theme, layout, Kubernetes, DVR, FinOps and editor settings return to defaults. Local DVR history is kept."),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(ui_button(
                            "settings-reset-cancel",
                            "Cancel",
                            ButtonVariant::Secondary,
                            colors,
                            move |_, _, app| {
                                let _ = entity_cancel.update(app, |this, cx| {
                                    this.reset_armed = false;
                                    cx.notify();
                                });
                            },
                        ))
                        .child(ui_button(
                            "settings-reset-confirm",
                            "Reset to Defaults",
                            ButtonVariant::Danger,
                            colors,
                            move |_, window, app| {
                                let _ = manager_confirm.reset_to_defaults();
                                let _ = entity_confirm.update(app, |this, cx| {
                                    this.reset_armed = false;
                                    cx.notify();
                                });
                                let _ = weak_main_confirm.update(app, |main, cx| {
                                    main.apply_settings_from_settings_window(window, cx);
                                });
                            },
                        )),
                )
                .into_any_element()
        } else {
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
                    move |_, _, app| {
                        let _ = entity.update(app, |this, cx| {
                            this.reset_armed = true;
                            cx.notify();
                        });
                    },
                ))
                .into_any_element()
        }
    }
}

impl Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = self.settings_manager.get_settings();
        let system_is_dark = !matches!(
            window.appearance(),
            WindowAppearance::Light | WindowAppearance::VibrantLight
        );
        let active_palette = settings.appearance.resolved_theme(system_is_dark);
        let colors = active_palette.colors();
        window.set_window_title(&format!("{} Settings", self.active_tab.name()));

        let closed_style = self.settings_manager.get_settings();
        let _ = closed_style;
        let weak_main = self.weak_main.clone();
        let entity_for_change = cx.entity().downgrade();
        let on_change = move |window: &mut Window, app: &mut App| {
            let _ = entity_for_change.update(app, |_this, cx| cx.notify());
            let weak = weak_main.clone();
            let _ = weak.update(app, |main, cx| {
                main.apply_settings_from_settings_window(window, cx);
            });
        };

        let tabs: Vec<AnyElement> = SettingsTab::all()
            .into_iter()
            .map(|tab| {
                let is_active = tab == self.active_tab;
                let entity = cx.entity().downgrade();
                let icon_color = if is_active {
                    colors.accent
                } else {
                    colors.text_muted
                };
                div()
                    .id(SharedString::from(format!("settings-tab-{}", tab.name())))
                    .role(Role::Tab)
                    .aria_label(tab.name().to_string())
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .h(px(28.0))
                    .px_2p5()
                    .rounded_md()
                    .cursor(CursorStyle::PointingHand)
                    .when(is_active, |el| {
                        el.bg(colors.bg_element).font_weight(FontWeight::SEMIBOLD)
                    })
                    .when(!is_active, |el| {
                        el.hover({
                            let hover_bg = colors.bg_element_hover;
                            move |style| style.bg(hover_bg)
                        })
                    })
                    .text_xs()
                    .text_color(if is_active {
                        colors.text_primary
                    } else {
                        colors.text_secondary
                    })
                    .on_click(move |_, _window, app| {
                        let _ = entity.update(app, |this, cx| this.select_tab(tab, cx));
                    })
                    .child(icons::icon(tab.icon(), 13.0, icon_color))
                    .child(tab.name().to_string())
                    .into_any_element()
            })
            .collect();

        let tab_body = match self.active_tab {
            SettingsTab::Appearance => div()
                .flex()
                .flex_col()
                .gap_5()
                .child(SettingsPanel::render_theme_group(
                    self.settings_manager.clone(),
                    &settings,
                    on_change.clone(),
                    &colors,
                    system_is_dark,
                ))
                .child(SettingsPanel::render_appearance_group(
                    self.settings_manager.clone(),
                    &settings,
                    on_change.clone(),
                    &colors,
                ))
                .child(self.render_reset_footer(cx, &colors))
                .into_any_element(),
            SettingsTab::Kubernetes => SettingsPanel::render_kubernetes_group(
                self.settings_manager.clone(),
                &settings,
                on_change.clone(),
                &colors,
            )
            .into_any_element(),
            SettingsTab::Observability => SettingsPanel::render_observability_group(
                self.settings_manager.clone(),
                &settings,
                on_change.clone(),
                &colors,
            )
            .into_any_element(),
            SettingsTab::IncidentDvr => SettingsPanel::render_dvr_group(
                self.settings_manager.clone(),
                &settings,
                on_change.clone(),
                &colors,
            )
            .into_any_element(),
            SettingsTab::FinOps => SettingsPanel::render_finops_group(
                self.settings_manager.clone(),
                &settings,
                on_change.clone(),
                &colors,
            )
            .into_any_element(),
            SettingsTab::EditorWindow => SettingsPanel::render_editor_window_group(
                self.settings_manager.clone(),
                &settings,
                on_change.clone(),
                &colors,
            )
            .into_any_element(),
        };

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(colors.bg_app)
            .text_color(colors.text_primary)
            .font_family(crate::theme::FONT_SANS)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_1()
                    .h(px(46.0))
                    .px_4()
                    .border_b_1()
                    .border_color(colors.border_subtle)
                    .children(tabs),
            )
            .child(
                div()
                    .id("settings-scroll")
                    .flex()
                    .flex_col()
                    .items_center()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_5()
                            .w_full()
                            .max_w(px(520.0))
                            .p_5()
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
                                            .child(self.active_tab.name().to_string()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(colors.text_muted)
                                            .child(self.active_tab.subtitle().to_string()),
                                    ),
                            )
                            .child(tab_body),
                    ),
            )
    }
}

pub struct SettingsPanel;

impl SettingsPanel {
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
        system_is_dark: bool,
    ) -> impl IntoElement {
        let follow_system = settings.appearance.follow_system_appearance;
        let current_theme = settings.appearance.theme;
        let mgr_system = settings_manager.clone();
        let cb_system = on_change.clone();

        let system_card = div()
            .id("theme-option-system")
            .role(Role::Button)
            .aria_label("Follow System appearance")
            .flex()
            .items_center()
            .gap_3()
            .w_full()
            .p_2()
            .rounded_lg()
            .bg(colors.bg_panel)
            .border_1()
            .border_color(if follow_system {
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
                let is_dark = !matches!(
                    win.appearance(),
                    WindowAppearance::Light | WindowAppearance::VibrantLight
                );
                let _ = mgr_system.update_settings(|s| {
                    s.appearance.follow_system_appearance = true;
                    s.appearance.theme = if is_dark { Theme::Dark } else { Theme::Light };
                });
                cb_system(win, app);
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(34.0))
                    .h(px(28.0))
                    .rounded_md()
                    .bg(colors.bg_element)
                    .child(icons::icon(icons::THEME, 16.0, colors.text_secondary)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .flex_1()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(if follow_system {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(colors.text_primary)
                            .child("System"),
                    )
                    .child(div().text_xs().text_color(colors.text_secondary).child(
                        if system_is_dark {
                            "Follows system appearance — currently Dark (Obsidian Dark)"
                        } else {
                            "Follows system appearance — currently Light (Alabaster Light)"
                        },
                    )),
            )
            .when(follow_system, |row| {
                row.child(icons::icon(icons::CHECK, 13.0, colors.accent))
            });

        div()
            .flex()
            .flex_col()
            .gap_2p5()
            .child(ui_section_header("Theme", colors))
            .child(div().flex().flex_col().gap_2().child(system_card))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2p5()
                    .children(Theme::all().into_iter().map(move |theme| {
                        let is_selected = !follow_system && theme == current_theme;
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
                                    s.appearance.follow_system_appearance = false;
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
        subtitle: impl Into<SharedString>,
        enabled: bool,
        with_divider: bool,
        colors: &ThemeColors,
        on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> impl IntoElement {
        let subtitle = subtitle.into();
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

    fn render_editor_window_group(
        settings_manager: Arc<SettingsManager>,
        settings: &AppSettings,
        on_change: impl Fn(&mut Window, &mut App) + 'static + Clone,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let remember = settings.window.remember_window_state;
        let mgr_remember = settings_manager.clone();
        let cb_remember = on_change.clone();
        let editor = &settings.editor;
        let code_font = settings.appearance.code_font_size;
        let word_wrap = editor.word_wrap;
        let whitespace = editor.show_whitespace;
        let line_numbers = editor.show_line_numbers;
        let mgr_wrap = settings_manager.clone();
        let cb_wrap = on_change.clone();
        let mgr_ws = settings_manager.clone();
        let cb_ws = on_change.clone();
        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    .child(ui_section_header("Window", colors))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .rounded_xl()
                            .bg(colors.bg_panel)
                            .border_1()
                            .border_color(colors.border)
                            .child(Self::render_toggle_row(
                                "toggle-remember-window",
                                "Remember Window",
                                "Restore window frame, tabs, selection and inspector position",
                                remember,
                                true,
                                colors,
                                move |_, win, app| {
                                    let _ = mgr_remember.update_settings(|s| {
                                        s.window.remember_window_state =
                                            !s.window.remember_window_state;
                                    });
                                    cb_remember(win, app);
                                },
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    .child(ui_section_header("Editor", colors))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .rounded_xl()
                            .bg(colors.bg_panel)
                            .border_1()
                            .border_color(colors.border)
                            .child(Self::render_toggle_row(
                                "toggle-editor-line-numbers",
                                "Line Numbers",
                                format!("Show line numbers in YAML ({:.0}pt code font)", code_font),
                                line_numbers,
                                true,
                                colors,
                                {
                                    let mgr = settings_manager.clone();
                                    let cb = on_change.clone();
                                    move |_, win, app| {
                                        let _ = mgr.update_settings(|s| {
                                            s.editor.show_line_numbers =
                                                !s.editor.show_line_numbers;
                                        });
                                        cb(win, app);
                                    }
                                },
                            ))
                            .child(Self::render_toggle_row(
                                "toggle-editor-wrap",
                                "Word Wrap",
                                "Wrap long YAML lines instead of horizontal scrolling",
                                word_wrap,
                                true,
                                colors,
                                move |_, win, app| {
                                    let _ = mgr_wrap.update_settings(|s| {
                                        s.editor.word_wrap = !s.editor.word_wrap;
                                    });
                                    cb_wrap(win, app);
                                },
                            ))
                            .child(Self::render_toggle_row(
                                "toggle-editor-whitespace",
                                "Show Whitespace",
                                "Reveal spaces and tabs in YAML",
                                whitespace,
                                true,
                                colors,
                                move |_, win, app| {
                                    let _ = mgr_ws.update_settings(|s| {
                                        s.editor.show_whitespace = !s.editor.show_whitespace;
                                    });
                                    cb_ws(win, app);
                                },
                            ))
                            .child(Self::render_toggle_row(
                                "toggle-animations",
                                "Interface Animations",
                                "Allow nonessential motion (respects system Reduce Motion)",
                                settings.appearance.animations_enabled,
                                false,
                                colors,
                                {
                                    let mgr = settings_manager.clone();
                                    let cb = on_change.clone();
                                    move |_, win, app| {
                                        let _ = mgr.update_settings(|s| {
                                            s.appearance.animations_enabled =
                                                !s.appearance.animations_enabled;
                                        });
                                        cb(win, app);
                                    }
                                },
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    .child(ui_section_header("Keyboard Shortcuts", colors))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .rounded_xl()
                            .bg(colors.bg_panel)
                            .border_1()
                            .border_color(colors.border)
                            .children(
                                [
                                    ("Command Palette / Search", "⌘K · ⌥⌘F · Ctrl+K"),
                                    ("Settings", "⌘, · Ctrl+,"),
                                    ("Refresh", "⌘R · Ctrl+R"),
                                    ("Create Resource", "⌘N · Ctrl+N"),
                                    ("Namespace Picker", "⇧⌘N · Ctrl+Shift+N"),
                                    ("Toggle Sidebar", "⌃⌘S · Ctrl+Alt+S"),
                                    ("Toggle Inspector", "⌃⌘I · Ctrl+Shift+I"),
                                    ("Next Theme", "⌥⌘T · Ctrl+Alt+T"),
                                    ("New Tab / Close Tab", "⌘T / ⌘W · Ctrl+T / Ctrl+W"),
                                    ("Switch Tabs", "⇧⌘[ / ⇧⌘] · Ctrl+Shift+[ / ]"),
                                    ("Split View", "⌘\\ · Ctrl+\\"),
                                    ("Cost Lens", "⌘$ · Ctrl+$"),
                                    ("DVR Back / Forward 10s", "[ / ]"),
                                    ("DVR Return to Live", "⌘L · Esc"),
                                ]
                                .into_iter()
                                .enumerate()
                                .map(
                                    |(index, (action, shortcut))| {
                                        let divider = index + 1 < 14;
                                        let mut row = div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap_3()
                                            .px_4()
                                            .py_2p5()
                                            .text_xs();
                                        if divider {
                                            row = row.border_b_1().border_color(colors.border);
                                        }
                                        row.child(
                                            div().text_color(colors.text_primary).child(action),
                                        )
                                        .child(
                                            div()
                                                .font_family(crate::theme::FONT_MONO)
                                                .text_color(colors.text_secondary)
                                                .child(shortcut),
                                        )
                                    },
                                ),
                            ),
                    ),
            )
    }
}

use super::config::*;
use super::manager::SettingsManager;
use crate::theme::{ThemeColors, ThemeExt};
use crate::ui::components::{ui_button, ButtonVariant, TooltipExt};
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
    AiPrivacy,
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
            SettingsTab::AiPrivacy,
        ]
    }

    pub fn name(&self) -> &str {
        match self {
            SettingsTab::Appearance => "Appearance",
            SettingsTab::Kubernetes => "Kubernetes",
            SettingsTab::Observability => "Observability",
            SettingsTab::IncidentDvr => "DVR",
            SettingsTab::FinOps => "FinOps",
            SettingsTab::EditorWindow => "Editor",
            SettingsTab::AiPrivacy => "AI & Privacy",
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
            SettingsTab::AiPrivacy => icons::SECRET,
        }
    }

    pub fn subtitle(&self) -> &str {
        match self {
            SettingsTab::Appearance => "Themes, sidebar and motion",
            SettingsTab::Kubernetes => "Namespace visibility, refresh and safety",
            SettingsTab::Observability => "Prometheus, Loki and direct pod metrics",
            SettingsTab::IncidentDvr => "Local flight recorder retention and storage",
            SettingsTab::FinOps => "Pricing, discounts and fallback rates",
            SettingsTab::EditorWindow => "YAML editor, window and shortcuts",
            SettingsTab::AiPrivacy => "Local/BYO policy, spend cap and Secrets lock",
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
    focus_handle: FocusHandle,
    tab_focus: Vec<FocusHandle>,
}

impl SettingsWindow {
    pub fn new(
        settings_manager: Arc<SettingsManager>,
        weak_main: WeakEntity<crate::app::KubeSparkApp>,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = settings_manager.get_settings();
        let active_tab = SettingsTab::from_name(&settings.window.last_settings_tab);
        Self {
            settings_manager,
            active_tab,
            reset_armed: false,
            weak_main,
            focus_handle: cx.focus_handle(),
            tab_focus: (0..SettingsTab::all().len())
                .map(|_| cx.focus_handle().tab_stop(true).tab_index(0))
                .collect(),
        }
    }

    pub fn focus_handle(&self) -> FocusHandle {
        self.focus_handle.clone()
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
                .flex_col()
                .gap_2()
                .w_full()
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
                                .text_color(colors.text_secondary)
                                .child("Theme, layout, Kubernetes, observability, DVR, FinOps and editor settings return to defaults. Local DVR history is kept."),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_end()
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
                .gap_3()
                .w_full()
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.text_secondary)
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
        window.set_window_title("Settings");

        let weak_main = self.weak_main.clone();
        let entity_for_change = cx.entity().downgrade();
        let on_change = move |window: &mut Window, app: &mut App| {
            let _ = entity_for_change.update(app, |_this, cx| cx.notify());
            let weak = weak_main.clone();
            let _ = weak.update(app, |main, cx| {
                main.apply_settings_from_settings_window(window, cx);
            });
        };

        let tab_focus = self.tab_focus.clone();
        let tabs: Vec<AnyElement> = SettingsTab::all()
            .into_iter()
            .enumerate()
            .map(|(tab_index, tab)| {
                let is_active = tab == self.active_tab;
                let entity = cx.entity().downgrade();
                let entity_keys = entity.clone();
                let icon_color = if is_active {
                    colors.accent
                } else {
                    colors.text_muted
                };
                let focus_bg = Hsla::from(colors.accent).alpha(0.18);
                let tab_focus_handle = self.tab_focus[tab_index].clone();
                let tab_focus_for_keys = tab_focus.clone();
                div()
                    .id(SharedString::from(format!("settings-tab-{}", tab.name())))
                    .role(Role::Tab)
                    .aria_label(tab.name().to_string())
                    .aria_selected(is_active)
                    .track_focus(&tab_focus_handle)
                    .flex()
                    .items_center()
                    .gap_1()
                    .h(px(28.0))
                    .px_2()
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
                    .focus_visible(move |style| style.bg(focus_bg))
                    .text_xs()
                    .text_color(if is_active {
                        colors.text_primary
                    } else {
                        colors.text_secondary
                    })
                    .on_click(move |_, _window, app| {
                        let _ = entity.update(app, |this, cx| this.select_tab(tab, cx));
                    })
                    .on_key_down(move |event: &KeyDownEvent, window, app| {
                        let all = SettingsTab::all();
                        let next_index = match event.keystroke.key.as_str() {
                            "left" => Some((tab_index + all.len() - 1) % all.len()),
                            "right" => Some((tab_index + 1) % all.len()),
                            "home" => Some(0),
                            "end" => Some(all.len() - 1),
                            _ => None,
                        };
                        if let Some(next_index) = next_index {
                            let next = all[next_index];
                            let _ = entity_keys.update(app, |this, cx| this.select_tab(next, cx));
                            if let Some(handle) = tab_focus_for_keys.get(next_index) {
                                window.focus(handle, app);
                            }
                            window.prevent_default();
                            app.stop_propagation();
                        }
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
            SettingsTab::AiPrivacy => SettingsPanel::render_ai_privacy_group(
                self.settings_manager.clone(),
                &settings,
                on_change.clone(),
                &colors,
            )
            .into_any_element(),
        };

        div()
            .id("settings-window-root")
            .track_focus(&self.focus_handle)
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let stroke = &event.keystroke;
                if stroke.key.eq("tab")
                    && !stroke.modifiers.control
                    && !stroke.modifiers.alt
                    && !stroke.modifiers.platform
                {
                    if stroke.modifiers.shift {
                        window.focus_prev(cx);
                    } else {
                        window.focus_next(cx);
                    }
                    cx.stop_propagation();
                }
            })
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
                    .justify_start()
                    .gap_0p5()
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
                                            .text_color(colors.text_secondary)
                                            .child(self.active_tab.subtitle().to_string()),
                                    ),
                            )
                            .child(tab_body),
                    ),
            )
            .child(
                div()
                    .flex()
                    .justify_center()
                    .w_full()
                    .border_t_1()
                    .border_color(colors.border_subtle)
                    .bg(colors.bg_app)
                    .child(
                        div()
                            .w_full()
                            .max_w(px(520.0))
                            .px_5()
                            .py_3()
                            .child(self.render_reset_footer(cx, &colors)),
                    ),
            )
    }
}

pub struct SettingsPanel;

impl SettingsPanel {
    fn section_header(title: &'static str, colors: &ThemeColors) -> impl IntoElement {
        div()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.text_secondary)
            .child(title.to_uppercase())
    }

    #[allow(clippy::too_many_arguments)]
    fn render_segmented_row<F>(
        colors: &ThemeColors,
        title: &'static str,
        description: &'static str,
        id_prefix: &'static str,
        options: &[(u64, &'static str)],
        selected: u64,
        with_top_border: bool,
        with_bottom_border: bool,
        on_select: F,
    ) -> AnyElement
    where
        F: Fn(u64, &mut Window, &mut App) + Clone + 'static,
    {
        let mut row = div().flex().flex_col().gap_2().px_4().py_3();
        if with_top_border {
            row = row.border_t_1().border_color(colors.border_subtle);
        }
        if with_bottom_border {
            row = row.border_b_1().border_color(colors.border_subtle);
        }

        row.child(
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .w_full()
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
                        .text_color(colors.text_secondary)
                        .child(description),
                ),
        )
        .child(
            div()
                .id(SharedString::from(format!("{id_prefix}-group")))
                .role(Role::RadioGroup)
                .aria_label(title.to_string())
                .flex()
                .items_center()
                .gap_1()
                .p_0p5()
                .w_full()
                .rounded_lg()
                .bg(colors.bg_app)
                .border_1()
                .border_color(colors.border_subtle)
                .children(options.iter().map(|&(value, label)| {
                    let is_active = selected == value;
                    let on_select = on_select.clone();
                    let hover_bg = Hsla::from(colors.bg_element).alpha(0.65);
                    let focus_border = colors.accent;
                    let transparent = Rgba {
                        a: 0.0,
                        ..colors.border
                    };
                    div()
                        .id(SharedString::from(format!("{id_prefix}-{value}")))
                        .role(Role::RadioButton)
                        .aria_label(format!("{title}: {label}"))
                        .aria_selected(is_active)
                        .tab_index(0)
                        .flex()
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .h(px(28.0))
                        .px_2()
                        .rounded_md()
                        .border_1()
                        .border_color(if is_active {
                            colors.border
                        } else {
                            transparent
                        })
                        .cursor(CursorStyle::PointingHand)
                        .text_xs()
                        .when(is_active, |el| {
                            el.bg(colors.bg_element)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.text_primary)
                        })
                        .when(!is_active, |el| {
                            el.text_color(colors.text_secondary)
                                .hover(move |s| s.bg(hover_bg))
                        })
                        .focus_visible(move |s| s.border_color(focus_border).bg(hover_bg))
                        .on_click(move |_, win, app| on_select(value, win, app))
                        .child(label)
                })),
        )
        .into_any_element()
    }
}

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
        let system_card_focus_bg = Hsla::from(colors.accent).alpha(0.12);

        let system_description = if system_is_dark {
            "Follows desktop appearance — currently dark (Quiet Obsidian)"
        } else {
            "Follows desktop appearance — currently light (Alabaster Paper)"
        };
        let selected_wash = Hsla::from(colors.accent).alpha(0.08);
        let selected_hairline = Hsla::from(colors.accent).alpha(0.45);

        let system_card = div()
            .id("theme-option-system")
            .role(Role::Button)
            .aria_label("System appearance")
            .aria_description(system_description.to_string())
            .aria_selected(follow_system)
            .tab_index(0)
            .flex()
            .items_center()
            .gap_3()
            .w_full()
            .p_2()
            .rounded(px(8.0))
            .bg(if follow_system {
                selected_wash
            } else {
                Hsla::from(colors.bg_panel)
            })
            .border_1()
            .border_color(if follow_system {
                selected_hairline
            } else {
                Hsla::from(colors.border_subtle)
            })
            .cursor(CursorStyle::PointingHand)
            .hover({
                let hover_bg = colors.bg_element_hover;
                let hover_border = selected_hairline;
                move |s| s.bg(hover_bg).border_color(hover_border)
            })
            .focus_visible(move |s| s.bg(system_card_focus_bg).border_color(colors.accent))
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
                    .flex_none()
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
                    .min_w_0()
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
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_secondary)
                            .child(system_description),
                    ),
            )
            .when(follow_system, |row| {
                row.child(icons::icon(icons::CHECK, 13.0, colors.accent))
            });

        div()
            .flex()
            .flex_col()
            .gap_2p5()
            .child(Self::section_header("Theme", colors))
            .child(div().flex().flex_col().gap_2().child(system_card))
            .child(div().flex().flex_wrap().gap_2().w_full().children(
                Theme::all().into_iter().map(move |theme| {
                    let is_selected = !follow_system && theme == current_theme;
                    let tc = theme.colors();
                    let mgr = settings_manager.clone();
                    let cb = on_change.clone();
                    let focus_bg = Hsla::from(colors.accent).alpha(0.10);

                    div()
                        .id(SharedString::from(format!("theme-opt-{}", theme.name())))
                        .role(Role::Button)
                        .aria_label(format!("{} theme", theme.name()))
                        .aria_selected(is_selected)
                        .tab_index(0)
                        .flex()
                        .flex_col()
                        .gap_2()
                        .w(px(154.0))
                        .flex_none()
                        .p_2()
                        .rounded(px(8.0))
                        .bg(if is_selected {
                            selected_wash
                        } else {
                            Hsla::from(colors.bg_panel)
                        })
                        .border_1()
                        .border_color(if is_selected {
                            selected_hairline
                        } else {
                            Hsla::from(colors.border_subtle)
                        })
                        .cursor(CursorStyle::PointingHand)
                        .hover({
                            let hover_bg = colors.bg_element_hover;
                            let hover_border = selected_hairline;
                            move |s| s.bg(hover_bg).border_color(hover_border)
                        })
                        .focus_visible(move |s| s.bg(focus_bg).border_color(colors.accent))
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
                }),
            ))
    }

    fn render_appearance_group(
        settings_manager: Arc<SettingsManager>,
        settings: &AppSettings,
        on_change: impl Fn(&mut Window, &mut App) + 'static + Clone,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let glass_enabled = settings.appearance.glassomorphism_enabled;
        let show_icons = settings.appearance.show_sidebar_icons;
        let animations = settings.appearance.animations_enabled;

        let mgr_glass = settings_manager.clone();
        let cb_glass = on_change.clone();
        let mgr_icons = settings_manager.clone();
        let cb_icons = on_change.clone();
        let mgr_anim = settings_manager;
        let cb_anim = on_change;

        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    .child(Self::section_header("Sidebar", colors))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .rounded(px(8.0))
                            .bg(colors.bg_panel)
                            .border_1()
                            .border_color(colors.border_subtle)
                            .child(Self::render_toggle_row(
                                "toggle-glass",
                                "Translucent sidebar",
                                "Use a subtle translucent material behind the sidebar (respects system Reduce Transparency)",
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
                                "Sidebar icons",
                                "Show monochrome icons next to sidebar items",
                                show_icons,
                                false,
                                colors,
                                move |_, win, app| {
                                    let _ = mgr_icons.update_settings(|s| {
                                        s.appearance.show_sidebar_icons =
                                            !s.appearance.show_sidebar_icons;
                                    });
                                    cb_icons(win, app);
                                },
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    .child(Self::section_header("Motion", colors))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .rounded(px(8.0))
                            .bg(colors.bg_panel)
                            .border_1()
                            .border_color(colors.border_subtle)
                            .child(Self::render_toggle_row(
                                "toggle-animations",
                                "Interface animations",
                                "Allow nonessential interface motion (respects system Reduce Motion)",
                                animations,
                                false,
                                colors,
                                move |_, win, app| {
                                    let _ = mgr_anim.update_settings(|s| {
                                        s.appearance.animations_enabled =
                                            !s.appearance.animations_enabled;
                                    });
                                    cb_anim(win, app);
                                },
                            )),
                    ),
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
        let pinned_contexts = settings.kubernetes.pinned_contexts.clone();
        let pinned_namespaces = settings.kubernetes.pinned_namespaces.clone();
        let pinned_text = if pinned_contexts.is_empty() && pinned_namespaces.is_empty() {
            "Pin clusters from the context picker and namespaces from the namespace picker or Command Palette.".to_string()
        } else {
            format!(
                "Pinned clusters: {} · Pinned namespaces: {}",
                if pinned_contexts.is_empty() {
                    "none".to_string()
                } else {
                    pinned_contexts.join(", ")
                },
                if pinned_namespaces.is_empty() {
                    "none".to_string()
                } else {
                    pinned_namespaces.join(", ")
                },
            )
        };

        let read_only = settings.kubernetes.read_only;
        let background_gpu = settings.kubernetes.background_gpu_watcher;
        let auto_reload_kubeconfig = settings.kubernetes.auto_reload_kubeconfig;
        let refresh_options: &[(u64, &'static str)] =
            &[(0, "Off"), (5, "5s"), (15, "15s"), (30, "30s"), (60, "60s")];

        let mgr_sys = settings_manager.clone();
        let cb_sys = on_change.clone();
        let mgr_ro = settings_manager.clone();
        let cb_ro = on_change.clone();
        let mgr_bg = settings_manager.clone();
        let cb_bg = on_change.clone();
        let mgr_auto_reload = settings_manager.clone();
        let cb_auto_reload = on_change.clone();
        let mgr_refresh = settings_manager;
        let cb_refresh = on_change;

        let refresh_callback = move |value: u64, win: &mut Window, app: &mut App| {
            let _ = mgr_refresh.update_settings(|s| {
                s.kubernetes.auto_refresh_interval = value;
            });
            cb_refresh(win, app);
        };

        div().flex().flex_col().child(
            div()
                .flex()
                .flex_col()
                .rounded(px(8.0))
                .bg(colors.bg_panel)
                .border_1()
                .border_color(colors.border_subtle)
                .child(Self::render_toggle_row(
                    "toggle-sys-ns",
                    "Show system namespaces",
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
                .child(Self::render_segmented_row(
                    colors,
                    "Auto-refresh interval",
                    "How often the cluster overview and metrics refresh",
                    "refresh",
                    refresh_options,
                    refresh,
                    false,
                    true,
                    refresh_callback,
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .px_4()
                        .py_3()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors.text_primary)
                                .child("Kubeconfig & context"),
                        )
                        .child(
                            div()
                                .id("settings-kubeconfig-path")
                                .w_full()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .text_color(colors.text_secondary)
                                .child(format!("Kubeconfig: {kubeconfig_path}"))
                                .tooltip_content(
                                    "Kubeconfig path",
                                    kubeconfig_path.clone(),
                                    colors,
                                ),
                        )
                        .child(
                            div()
                                .id("settings-kubeconfig-context")
                                .w_full()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .text_color(colors.text_secondary)
                                .child(format!("Context: {context}"))
                                .tooltip_content("Active context", context.clone(), colors),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors.text_secondary)
                                .child("Open the context picker or run Connect Cluster from the Command Palette to import an EKS, GKE or AKS cluster, or to choose another kubeconfig."),
                        )
                        .child({
                            let has_pins = !pinned_contexts.is_empty()
                                || !pinned_namespaces.is_empty();
                            let line = div()
                                .id("settings-pinned-summary")
                                .w_full()
                                .min_w_0()
                                .text_xs()
                                .text_color(colors.text_secondary)
                                .child(pinned_text.clone());
                            if has_pins {
                                line.truncate().tooltip_content(
                                    "Pinned clusters and namespaces",
                                    pinned_text,
                                    colors,
                                )
                            } else {
                                line
                            }
                        }),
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
        let mgr_retention = settings_manager.clone();
        let cb_retention = on_change.clone();
        let mgr_cap = settings_manager;
        let cb_cap = on_change;

        let retention_options: &[(u64, &'static str)] =
            &[(30, "30m"), (120, "2h"), (360, "6h"), (1440, "24h")];
        let disk_options: &[(u64, &'static str)] =
            &[(64, "64 MB"), (250, "250 MB"), (1024, "1 GB")];

        let retention_callback = move |value: u64, win: &mut Window, app: &mut App| {
            let _ = mgr_retention.update_settings(|s| {
                s.dvr.retention_minutes = value;
            });
            cb_retention(win, app);
        };
        let disk_callback = move |value: u64, win: &mut Window, app: &mut App| {
            let _ = mgr_cap.update_settings(|s| {
                s.dvr.disk_cap_mb = value;
            });
            cb_cap(win, app);
        };

        div().flex().flex_col().child(
            div()
                .flex()
                .flex_col()
                .rounded(px(8.0))
                .bg(colors.bg_panel)
                .border_1()
                .border_color(colors.border_subtle)
                .child(Self::render_toggle_row(
                    "toggle-dvr-enabled",
                    "Local Incident DVR",
                    "Continuously record cluster state, events and telemetry into per-context SQLite WAL",
                    enabled,
                    false,
                    colors,
                    move |_, win, app| {
                        let _ = mgr_toggle.update_settings(|s| {
                            s.dvr.enabled = !s.dvr.enabled;
                        });
                        cb_toggle(win, app);
                    },
                ))
                .child(Self::render_segmented_row(
                    colors,
                    "Retention window",
                    "Older records are pruned automatically; secrets are never stored",
                    "dvr-retention",
                    retention_options,
                    retention,
                    true,
                    false,
                    retention_callback,
                ))
                .child(Self::render_segmented_row(
                    colors,
                    "Disk cap per context",
                    "Pruner keeps the SQLite database and WAL within budget",
                    "dvr-cap",
                    disk_options,
                    disk_cap,
                    true,
                    false,
                    disk_callback,
                )),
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
        let discount = finops.discount_pct.round().max(0.0) as u64;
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
            let can_dec = value > min + 1e-9;
            let can_inc = value < max - 1e-9;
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
            let hover_bg = colors.bg_element_hover;
            let accent = colors.accent;
            let border = colors.border;
            let icon_active = colors.text_secondary;
            let icon_disabled = colors.text_muted;
            let dec_label = format!("Decrease {label}");
            let inc_label = format!("Increase {label}");

            let dec_icon_color = if can_dec { icon_active } else { icon_disabled };
            let inc_icon_color = if can_inc { icon_active } else { icon_disabled };

            let dec = div()
                .id(SharedString::from(format!("{id}-dec")))
                .role(Role::Button)
                .aria_label(dec_label.clone())
                .flex()
                .items_center()
                .justify_center()
                .w(px(28.0))
                .h(px(28.0))
                .flex_none()
                .rounded_md()
                .border_1()
                .border_color(border)
                .text_color(dec_icon_color)
                .when(can_dec, move |el| {
                    el.tab_index(0)
                        .cursor(CursorStyle::PointingHand)
                        .hover(move |s| s.bg(hover_bg).border_color(hover_bg))
                        .focus_visible(move |s| s.border_color(accent))
                        .on_click(move |_, win, app| {
                            let _ = mgr_dec.update_settings(|s| setter(&mut s.finops, value_dec));
                            cb_dec(win, app);
                        })
                })
                .child(icons::icon(icons::MINUS, 12.0, dec_icon_color));
            let dec = if can_dec {
                dec.tooltip_content("Decrease", dec_label, colors)
            } else {
                dec
            };

            let inc = div()
                .id(SharedString::from(format!("{id}-inc")))
                .role(Role::Button)
                .aria_label(inc_label.clone())
                .flex()
                .items_center()
                .justify_center()
                .w(px(28.0))
                .h(px(28.0))
                .flex_none()
                .rounded_md()
                .border_1()
                .border_color(border)
                .text_color(inc_icon_color)
                .when(can_inc, move |el| {
                    el.tab_index(0)
                        .cursor(CursorStyle::PointingHand)
                        .hover(move |s| s.bg(hover_bg).border_color(hover_bg))
                        .focus_visible(move |s| s.border_color(accent))
                        .on_click(move |_, win, app| {
                            let _ = mgr_inc.update_settings(|s| setter(&mut s.finops, value_inc));
                            cb_inc(win, app);
                        })
                })
                .child(icons::icon(icons::PLUS, 12.0, inc_icon_color));
            let inc = if can_inc {
                inc.tooltip_content("Increase", inc_label, colors)
            } else {
                inc
            };

            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .px_4()
                .py_2p5()
                .border_t_1()
                .border_color(colors.border_subtle)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_primary)
                        .child(label),
                )
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap_2()
                        .child(dec)
                        .child(
                            div()
                                .w(px(82.0))
                                .text_center()
                                .text_sm()
                                .text_color(colors.text_primary)
                                .child(fmt(value)),
                        )
                        .child(inc),
                )
                .into_any_element()
        }

        let mgr_refresh = settings_manager.clone();
        let cb_refresh = on_change.clone();
        let mgr_discount = settings_manager.clone();
        let cb_discount = on_change.clone();
        let mgr_preset = settings_manager.clone();
        let cb_preset = on_change.clone();
        let mgr_clear = settings_manager.clone();
        let cb_clear = on_change.clone();

        let discount_options: &[(u64, &'static str)] = &[
            (0, "0%"),
            (10, "10%"),
            (20, "20%"),
            (25, "25%"),
            (30, "30%"),
        ];
        let discount_callback = move |value: u64, win: &mut Window, app: &mut App| {
            let _ = mgr_discount.update_settings(|s| {
                s.finops.discount_pct = value as f32;
            });
            cb_discount(win, app);
        };

        div().flex().flex_col().child(
            div()
                .flex()
                .flex_col()
                .rounded(px(8.0))
                .bg(colors.bg_panel)
                .border_1()
                .border_color(colors.border_subtle)
                .child(Self::render_toggle_row(
                    "toggle-finops-catalog-refresh",
                    "Weekly list-price catalog refresh",
                    "Check the static public catalog once every 7 days; no cluster data ever leaves this machine",
                    refresh_enabled,
                    false,
                    colors,
                    move |_, win, app| {
                        let _ = mgr_refresh.update_settings(|s| {
                            s.finops.catalog_refresh_enabled =
                                !s.finops.catalog_refresh_enabled;
                        });
                        cb_refresh(win, app);
                    },
                ))
                .child(Self::render_segmented_row(
                    colors,
                    "Global EDP / enterprise discount",
                    "Applied to every resolved cloud node rate before component split",
                    "finops-discount",
                    discount_options,
                    discount,
                    true,
                    false,
                    discount_callback,
                ))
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
                    settings_manager,
                    on_change.clone(),
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .px_4()
                        .py_3()
                        .border_t_1()
                        .border_color(colors.border_subtle)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_0p5()
                                .w_full()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(colors.text_secondary)
                                        .child(if unpriceable {
                                            "Bare-metal and Kind nodes show Unpriced until custom rates are set."
                                        } else {
                                            "Fallback rates price bare-metal, Kind and unrecognized nodes."
                                        }),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(colors.text_secondary)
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
                                .items_center()
                                .gap_2()
                                .flex_wrap()
                                .child(ui_button(
                                    "finops-preset-aws",
                                    "Simulate AWS us-east-1",
                                    ButtonVariant::Secondary,
                                    colors,
                                    move |_, win, app| {
                                        let _ = mgr_preset.update_settings(|s| {
                                            s.finops.fallback_vcpu_hr = 0.048;
                                            s.finops.fallback_gib_hr = 0.012;
                                            s.finops.fallback_gpu_hr = 3.50;
                                        });
                                        cb_preset(win, app);
                                    },
                                ))
                                .child(ui_button(
                                    "finops-preset-clear",
                                    "Clear custom rates",
                                    ButtonVariant::Ghost,
                                    colors,
                                    move |_, win, app| {
                                        let _ = mgr_clear.update_settings(|s| {
                                            s.finops.fallback_vcpu_hr = 0.0;
                                            s.finops.fallback_gib_hr = 0.0;
                                            s.finops.fallback_gpu_hr = 0.0;
                                        });
                                        cb_clear(win, app);
                                    },
                                )),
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
        let fallback = if auto_discover {
            "auto-discovered"
        } else {
            "Disabled"
        };
        let prometheus = if settings.observability.prometheus_url.trim().is_empty() {
            fallback.to_string()
        } else {
            settings.observability.prometheus_url.clone()
        };
        let loki = if settings.observability.loki_url.trim().is_empty() {
            fallback.to_string()
        } else {
            settings.observability.loki_url.clone()
        };

        let mgr_discover = settings_manager.clone();
        let cb_discover = on_change.clone();
        let mgr_scrape = settings_manager.clone();
        let cb_scrape = on_change.clone();
        let mgr_refresh = settings_manager;
        let cb_refresh = on_change;

        let intervals: &[(u64, &'static str)] =
            &[(0, "Off"), (5, "5s"), (10, "10s"), (30, "30s"), (60, "60s")];
        let refresh_callback = move |value: u64, win: &mut Window, app: &mut App| {
            let _ = mgr_refresh.update_settings(|s| {
                s.observability.refresh_seconds = value;
            });
            cb_refresh(win, app);
        };

        div().flex().flex_col().child(
            div()
                .flex()
                .flex_col()
                .rounded(px(8.0))
                .bg(colors.bg_panel)
                .border_1()
                .border_color(colors.border_subtle)
                .child(Self::render_toggle_row(
                    "toggle-obs-discover",
                    "Discover telemetry backends",
                    "Find Prometheus and Loki services in the cluster automatically",
                    auto_discover,
                    true,
                    colors,
                    move |_, win, app| {
                        let _ = mgr_discover.update_settings(|s| {
                            s.observability.auto_discover = !s.observability.auto_discover;
                        });
                        cb_discover(win, app);
                    },
                ))
                .child(Self::render_toggle_row(
                    "toggle-obs-scrape",
                    "Direct pod metrics",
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
                .child(Self::render_segmented_row(
                    colors,
                    "Telemetry refresh",
                    "How often RED metrics, events and pod scrapes refresh",
                    "obs-refresh",
                    intervals,
                    refresh,
                    false,
                    true,
                    refresh_callback,
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .px_4()
                        .py_3()
                        .child(
                            div()
                                .id("settings-prometheus-url")
                                .w_full()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .text_color(colors.text_secondary)
                                .child(format!("Prometheus: {prometheus}"))
                                .tooltip_content(
                                    "Prometheus backend",
                                    prometheus.clone(),
                                    colors,
                                ),
                        )
                        .child(
                            div()
                                .id("settings-loki-url")
                                .w_full()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .text_color(colors.text_secondary)
                                .child(format!("Loki / OTel logs: {loki}"))
                                .tooltip_content("Loki / OTel logs backend", loki.clone(), colors),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors.text_secondary)
                                .child("To use a fixed backend instead of auto-discovery, set prometheus_url or loki_url in settings.json."),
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
        let hover_bg = Hsla::from(colors.bg_element).alpha(0.35);
        let focus_bg = Hsla::from(colors.accent).alpha(0.12);
        let primary = colors.text_primary;
        let secondary = colors.text_secondary;
        let accent = colors.accent;
        let element = colors.bg_element;
        let inverse = colors.text_inverse;
        let border = colors.border;

        let mut row = div()
            .id(id)
            .role(Role::Switch)
            .aria_label(title.to_string())
            .aria_description(subtitle.clone())
            .aria_toggled(if enabled {
                Toggled::True
            } else {
                Toggled::False
            })
            .tab_index(0)
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .w_full()
            .px_4()
            .py_3()
            .cursor(CursorStyle::PointingHand)
            .hover(move |s| s.bg(hover_bg))
            .focus_visible(move |s| s.bg(focus_bg))
            .on_click(on_toggle);

        if with_divider {
            row = row.border_b_1().border_color(border);
        }

        row.child(
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(primary)
                        .child(title),
                )
                .child(div().text_xs().text_color(secondary).child(subtitle)),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .w(px(38.0))
                .h(px(22.0))
                .p_0p5()
                .rounded_full()
                .bg(if enabled { accent } else { element })
                .flex()
                .items_center()
                .when(enabled, |el| el.justify_end())
                .when(!enabled, |el| el.justify_start())
                .child(div().w(px(18.0)).h(px(18.0)).rounded_full().bg(if enabled {
                    inverse
                } else {
                    secondary
                })),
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
        let mgr_line = settings_manager.clone();
        let cb_line = on_change.clone();
        let mgr_wrap = settings_manager.clone();
        let cb_wrap = on_change.clone();
        let mgr_ws = settings_manager.clone();
        let cb_ws = on_change.clone();

        let shortcuts: Vec<(&'static str, &'static str)> = if cfg!(target_os = "macos") {
            vec![
                ("Command Palette", "Double Shift · ⌘K"),
                ("Search", "⌘F · ⌥⌘F"),
                ("Settings", "⌘,"),
                ("Refresh", "⌘R"),
                ("Create Resource", "⌘N"),
                ("Switch Namespace", "⇧⌘N"),
                ("Toggle Sidebar", "⌃⌘S"),
                ("Toggle Inspector", "⌃⌘I"),
                ("Next Theme", "⌥⌘T"),
                ("API Catalog", "⌥⌘C"),
                ("New Tab / Close Tab", "⌘T / ⌘W"),
                ("Switch Tabs", "⇧⌘[ / ⇧⌘]"),
                ("Split View", "⌘\\"),
                ("Cost Lens", "⌘$"),
                ("Back / Forward", "⌘[ / ⌘]"),
                ("DVR Back / Forward 10s", "[ / ]"),
                ("DVR Back / Forward 1 Min", "Shift+[ / Shift+]"),
                ("Return to Live", "⌘L · Esc"),
                ("Multi-select Rows", "⌘-click · Shift-click"),
                ("Apply Manifest", "⌘↩"),
            ]
        } else {
            vec![
                ("Command Palette", "Double Shift · Ctrl+K"),
                ("Search", "Ctrl+F · Ctrl+Alt+F"),
                ("Settings", "Ctrl+,"),
                ("Refresh", "Ctrl+R"),
                ("Create Resource", "Ctrl+N"),
                ("Switch Namespace", "Ctrl+Shift+N"),
                ("Toggle Sidebar", "Ctrl+Alt+S"),
                ("Toggle Inspector", "Ctrl+Shift+I"),
                ("Next Theme", "Ctrl+Alt+T"),
                ("API Catalog", "Ctrl+Alt+C"),
                ("New Tab / Close Tab", "Ctrl+T / Ctrl+W"),
                ("Switch Tabs", "Ctrl+Shift+[ / ]"),
                ("Split View", "Ctrl+\\"),
                ("Cost Lens", "Ctrl+$"),
                ("Back / Forward", "Ctrl+[ / ]"),
                ("DVR Back / Forward 10s", "[ / ]"),
                ("DVR Back / Forward 1 Min", "Shift+[ / Shift+]"),
                ("Return to Live", "Ctrl+L · Esc"),
                ("Multi-select Rows", "Ctrl-click · Shift-click"),
                ("Apply Manifest", "Ctrl+Enter"),
            ]
        };
        let shortcut_count = shortcuts.len();

        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    .child(Self::section_header("Window", colors))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .rounded(px(8.0))
                            .bg(colors.bg_panel)
                            .border_1()
                            .border_color(colors.border_subtle)
                            .child(Self::render_toggle_row(
                                "toggle-remember-window",
                                "Remember window",
                                "Restore window frame, tabs, selection and inspector state",
                                remember,
                                false,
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
                    .child(Self::section_header("Editor", colors))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .rounded(px(8.0))
                            .bg(colors.bg_panel)
                            .border_1()
                            .border_color(colors.border_subtle)
                            .child(Self::render_toggle_row(
                                "toggle-editor-line-numbers",
                                "Line numbers",
                                format!("Show line numbers in YAML ({:.0}pt code font)", code_font),
                                line_numbers,
                                true,
                                colors,
                                move |_, win, app| {
                                    let _ = mgr_line.update_settings(|s| {
                                        s.editor.show_line_numbers = !s.editor.show_line_numbers;
                                    });
                                    cb_line(win, app);
                                },
                            ))
                            .child(Self::render_toggle_row(
                                "toggle-editor-wrap",
                                "Word wrap",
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
                                "Show whitespace",
                                "Reveal spaces and tabs in YAML",
                                whitespace,
                                false,
                                colors,
                                move |_, win, app| {
                                    let _ = mgr_ws.update_settings(|s| {
                                        s.editor.show_whitespace = !s.editor.show_whitespace;
                                    });
                                    cb_ws(win, app);
                                },
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    .child(Self::section_header("Keyboard Shortcuts", colors))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .rounded(px(8.0))
                            .bg(colors.bg_panel)
                            .border_1()
                            .border_color(colors.border_subtle)
                            .children(shortcuts.into_iter().enumerate().map(
                                |(index, (action, shortcut))| {
                                    let mut row = div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_3()
                                        .px_4()
                                        .py_2p5()
                                        .text_xs();
                                    if index + 1 < shortcut_count {
                                        row = row.border_b_1().border_color(colors.border_subtle);
                                    }
                                    row.child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_color(colors.text_primary)
                                            .child(action),
                                    )
                                    .child(
                                        div()
                                            .flex_none()
                                            .font_family(crate::theme::FONT_MONO)
                                            .text_color(colors.text_secondary)
                                            .child(shortcut),
                                    )
                                },
                            )),
                    ),
            )
    }

    fn render_ai_privacy_group(
        settings_manager: Arc<SettingsManager>,
        settings: &AppSettings,
        on_change: impl Fn(&mut Window, &mut App) + 'static + Clone,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let policy = settings.ai_privacy.provider_policy.clone();
        let cap = settings.ai_privacy.monthly_spend_cap_usd.round() as u64;
        let explicit_only = settings.ai_privacy.explicit_click_only;

        let policy_id: u64 = match policy.as_str() {
            "disabled" => 0,
            "hybrid" => 2,
            _ => 1,
        };
        let policy_options: &[(u64, &'static str)] =
            &[(0, "Disabled"), (1, "Local Only"), (2, "Hybrid")];
        let cap_options: &[(u64, &'static str)] =
            &[(0, "$0"), (15, "$15"), (50, "$50"), (100, "$100")];

        let mgr_policy = settings_manager.clone();
        let cb_policy = on_change.clone();
        let mgr_cap = settings_manager.clone();
        let cb_cap = on_change.clone();
        let mgr_explicit = settings_manager;
        let cb_explicit = on_change;

        div().flex().flex_col().gap_4().child(
            div()
                .flex()
                .flex_col()
                .rounded(px(8.0))
                .bg(colors.bg_panel)
                .border_1()
                .border_color(colors.border_subtle)
                .child(Self::render_segmented_row(
                    colors,
                    "Provider policy",
                    "Local Ollama by default; optional cloud fallback only when explicitly enabled",
                    "ai-provider-policy",
                    policy_options,
                    policy_id,
                    false,
                    false,
                    move |value: u64, win: &mut Window, app: &mut App| {
                        let next = match value {
                            0 => "disabled",
                            2 => "hybrid",
                            _ => "local_only",
                        };
                        let _ = mgr_policy.update_settings(|s| {
                            s.ai_privacy.provider_policy = next.to_string();
                        });
                        cb_policy(win, app);
                    },
                ))
                .child(Self::render_segmented_row(
                    colors,
                    "Monthly spend cap",
                    "Saved preference — enforced once Inline AI is connected",
                    "ai-spend-cap",
                    cap_options,
                    cap,
                    true,
                    false,
                    move |value: u64, win: &mut Window, app: &mut App| {
                        let _ = mgr_cap.update_settings(|s| {
                            s.ai_privacy.monthly_spend_cap_usd = value as f32;
                        });
                        cb_cap(win, app);
                    },
                ))
                .child(Self::render_toggle_row(
                    "toggle-ai-explicit-only",
                    "Explicit click only",
                    "Never run background AI calls automatically",
                    explicit_only,
                    true,
                    colors,
                    move |_, win, app| {
                        let _ = mgr_explicit.update_settings(|s| {
                            s.ai_privacy.explicit_click_only = !s.ai_privacy.explicit_click_only;
                        });
                        cb_explicit(win, app);
                    },
                ))
                .child(Self::render_toggle_row(
                    "toggle-ai-exclude-secrets",
                    "Exclude Kubernetes Secrets",
                    "Mandatory — Secret payloads and env values are never sent (cannot be disabled)",
                    true,
                    true,
                    colors,
                    |_, _, _| {},
                )),
        )
    }
}

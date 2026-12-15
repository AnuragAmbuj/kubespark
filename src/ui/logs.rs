use crate::theme::ThemeColors;
use crate::ui::components::{ui_button, ButtonVariant};
use crate::ui::glass::{GlassExt, GlassStyle};
use gpui::*;

#[derive(Clone, Debug, PartialEq)]
pub struct LogView {
    pub pod_name: String,
    pub namespace: String,
    pub logs: Vec<String>,
    pub glass_style: GlassStyle,
    pub is_following: bool,
    pub selected_container: Option<String>,
}

impl LogView {
    pub fn new(pod_name: String, namespace: String, glass_style: GlassStyle) -> Self {
        Self {
            pod_name,
            namespace,
            logs: vec!["Loading logs...".to_string()],
            glass_style,
            is_following: false,
            selected_container: None,
        }
    }

    pub fn set_logs(&mut self, logs: Vec<String>) {
        self.logs = logs;
    }

    pub fn append_log(&mut self, line: String) {
        self.logs.push(line);
        if self.logs.len() > 5000 {
            let drain = self.logs.len() - 5000;
            self.logs.drain(0..drain);
        }
    }

    pub fn set_following(&mut self, following: bool) {
        self.is_following = following;
    }

    pub fn set_container(&mut self, container: Option<String>) {
        self.selected_container = container;
    }

    pub fn render(
        &self,
        on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + Clone,
        on_toggle_follow: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + Clone,
        on_cycle_container: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + Clone,
        containers: Vec<String>,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .size_full()
            .glass_panel(self.glass_style, colors)
            .child(self.render_header(
                on_close,
                on_toggle_follow,
                on_cycle_container,
                containers,
                colors,
            ))
            .child(self.render_log_content(colors))
    }

    fn render_header(
        &self,
        on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + Clone,
        on_toggle_follow: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + Clone,
        on_cycle_container: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + Clone,
        containers: Vec<String>,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let container_label = self
            .selected_container
            .clone()
            .unwrap_or_else(|| "All".to_string());
        let has_containers = !containers.is_empty();
        let selected_container = self.selected_container.clone();

        let left_content = div()
            .flex()
            .items_baseline()
            .gap_2()
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.text_primary)
                    .child("Logs"),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(colors.text_muted)
                    .child(self.pod_name.clone()),
            )
            .child(if let Some(c) = selected_container {
                div()
                    .text_xs()
                    .text_color(colors.accent)
                    .child(format!(" [{}]", c))
            } else {
                div()
            })
            .child(if has_containers {
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child("Container:"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(colors.text_secondary)
                                    .child(container_label),
                            )
                            .child(ui_button(
                                "log-cycle-container",
                                "↻",
                                ButtonVariant::Ghost,
                                colors,
                                on_cycle_container,
                            )),
                    )
            } else {
                div()
            });

        let right_content = div()
            .flex()
            .items_center()
            .gap_2()
            .child(ui_button(
                if self.is_following {
                    "stop-follow"
                } else {
                    "start-follow"
                },
                if self.is_following {
                    "Stop Follow"
                } else {
                    "Follow"
                },
                if self.is_following {
                    ButtonVariant::Danger
                } else {
                    ButtonVariant::Primary
                },
                colors,
                on_toggle_follow,
            ))
            .child(
                div()
                    .id("close-logs")
                    .px_2()
                    .py_1()
                    .text_sm()
                    .text_color(colors.text_secondary)
                    .hover({
                        let cloned = colors.clone();
                        move |style| style.text_color(cloned.text_primary)
                    })
                    .cursor(CursorStyle::PointingHand)
                    .on_click(on_close)
                    .child("Close"),
            );

        div()
            .flex()
            .items_center()
            .justify_between()
            .h(px(52.0))
            .px_5()
            .glass_titlebar(self.glass_style, colors)
            .child(left_content)
            .child(right_content)
    }

    fn render_log_content(&self, colors: &ThemeColors) -> impl IntoElement {
        div()
            .id("pod-logs-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .overflow_y_scroll()
            .p_4()
            .bg(if Hsla::from(colors.bg_app).l > 0.5 {
                Hsla::from(colors.bg_sidebar)
            } else {
                Hsla::from(colors.bg_app).opacity(0.5)
            })
            .child(
                div()
                    .font_family("'JetBrains Mono', 'Fira Code', monospace")
                    .text_xs()
                    .text_color(colors.text_secondary)
                    .line_height(relative(1.5))
                    .children(self.logs.iter().map(|line| div().child(line.clone()))),
            )
    }
}

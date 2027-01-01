use crate::core::log_tools::{
    filtered_indices, parse_log_line, LogLevel, ParsedLogLine, MAX_LOG_LINES,
};
use crate::theme::ThemeColors;
use crate::ui::components::{ui_button_with_icon, ButtonVariant};
use crate::ui::glass::{GlassExt, GlassStyle};
use crate::ui::icons;
use gpui::component::input::{Input, InputState};
use gpui::prelude::*;
use gpui::*;

#[derive(Clone, Debug, PartialEq)]
pub struct LogView {
    pub pod_name: String,
    pub namespace: String,
    pub containers: Vec<String>,
    pub logs: Vec<String>,
    pub parsed: Vec<ParsedLogLine>,
    pub glass_style: GlassStyle,
    pub is_following: bool,
    pub selected_container: Option<String>,
    pub previous: bool,
    pub show_timestamps: bool,
    pub wrap: bool,
    pub errors_only: bool,
    pub query: String,
    pub message: Option<String>,
}

impl LogView {
    pub fn new(pod_name: String, namespace: String, glass_style: GlassStyle) -> Self {
        Self {
            pod_name,
            namespace,
            containers: Vec::new(),
            logs: vec!["Loading logs...".to_string()],
            parsed: vec![parse_log_line("Loading logs...")],
            glass_style,
            is_following: false,
            selected_container: None,
            previous: false,
            show_timestamps: false,
            wrap: false,
            errors_only: false,
            query: String::new(),
            message: None,
        }
    }

    pub fn set_containers(&mut self, containers: Vec<String>) {
        self.containers = containers;
    }

    pub fn set_logs(&mut self, logs: Vec<String>) {
        self.logs = logs;
        if self.logs.len() > MAX_LOG_LINES {
            let drain = self.logs.len() - MAX_LOG_LINES;
            self.logs.drain(0..drain);
        }
        self.parsed = self.logs.iter().map(|line| parse_log_line(line)).collect();
        self.message = None;
    }

    pub fn append_log(&mut self, line: String) {
        if self.logs.len() + 1 > MAX_LOG_LINES {
            let drain = self.logs.len() + 1 - MAX_LOG_LINES;
            self.logs.drain(0..drain);
            if drain <= self.parsed.len() {
                self.parsed.drain(0..drain);
            }
        }
        self.parsed.push(parse_log_line(&line));
        self.logs.push(line);
    }

    pub fn set_following(&mut self, following: bool) {
        self.is_following = following;
    }

    pub fn set_container(&mut self, container: Option<String>) {
        self.selected_container = container;
    }

    pub fn set_query(&mut self, query: String) {
        self.query = query;
    }

    pub fn set_previous(&mut self, previous: bool) {
        self.previous = previous;
    }

    pub fn set_timestamps(&mut self, timestamps: bool) {
        self.show_timestamps = timestamps;
    }

    pub fn set_wrap(&mut self, wrap: bool) {
        self.wrap = wrap;
    }

    pub fn set_errors_only(&mut self, errors_only: bool) {
        self.errors_only = errors_only;
    }

    pub fn set_message(&mut self, message: Option<String>) {
        self.message = message;
    }

    pub fn visible_count(&self) -> usize {
        filtered_indices(&self.parsed, &self.query, self.errors_only).len()
    }

    pub fn download_text(&self) -> String {
        let mut out = String::new();
        for index in filtered_indices(&self.parsed, &self.query, self.errors_only) {
            out.push_str(&self.parsed[index].display_text(self.show_timestamps));
            out.push('\n');
        }
        out
    }

    pub fn suggested_filename(&self) -> String {
        let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S");
        let suffix = if self.previous { "-previous" } else { "" };
        format!(
            "{}-{}-logs{}.log",
            self.pod_name
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '-'
                })
                .collect::<String>(),
            stamp,
            suffix
        )
    }

    pub fn next_container(&self) -> Option<String> {
        if self.containers.is_empty() {
            return None;
        }
        let current = self
            .selected_container
            .as_ref()
            .and_then(|selected| self.containers.iter().position(|c| c == selected));
        match current {
            None => Some(self.containers[0].clone()),
            Some(index) if index + 1 < self.containers.len() => {
                Some(self.containers[index + 1].clone())
            }
            Some(_) if self.containers.len() > 1 => Some(self.containers[0].clone()),
            Some(_) => None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &self,
        on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + Clone,
        on_toggle_follow: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + Clone,
        on_cycle_container: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + Clone,
        on_toggle_previous: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + Clone,
        on_toggle_timestamps: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + Clone,
        on_toggle_wrap: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + Clone,
        on_toggle_errors: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + Clone,
        on_download: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + Clone,
        on_copy_command: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + Clone,
        filter_input: Entity<InputState>,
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
                on_copy_command,
                on_download,
                colors,
            ))
            .child(self.render_filter_bar(
                on_toggle_previous,
                on_toggle_timestamps,
                on_toggle_wrap,
                on_toggle_errors,
                filter_input,
                colors,
            ))
            .children(self.message.as_ref().map(|message| {
                div()
                    .px_4()
                    .py_1()
                    .border_b_1()
                    .border_color(colors.border_subtle)
                    .bg(colors.bg_element)
                    .text_xs()
                    .text_color(colors.text_secondary)
                    .child(message.clone())
            }))
            .child(self.render_log_content(colors))
    }

    #[allow(clippy::too_many_arguments)]
    fn render_header(
        &self,
        on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + Clone,
        on_toggle_follow: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + Clone,
        on_cycle_container: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + Clone,
        on_copy_command: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + Clone,
        on_download: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + Clone,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let container_label = self
            .selected_container
            .clone()
            .unwrap_or_else(|| "All containers".to_string());
        let has_containers = !self.containers.is_empty();

        let left_content = div()
            .flex()
            .items_center()
            .gap_2()
            .min_w_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(icons::icon(icons::LOGS, 18.0, colors.accent))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.text_primary)
                            .child("Logs"),
                    ),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(colors.text_muted)
                    .truncate()
                    .child(format!("{}/{}", self.namespace, self.pod_name)),
            )
            .when(has_containers, |el| {
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors.accent)
                                .child(container_label),
                        )
                        .child(ui_button_with_icon(
                            "log-cycle-container",
                            icons::REFRESH,
                            "Cycle",
                            ButtonVariant::Ghost,
                            colors,
                            on_cycle_container,
                        )),
                )
            });

        let right_content = div()
            .flex()
            .items_center()
            .gap_2()
            .child(ui_button_with_icon(
                "log-copy-command",
                icons::TERMINAL,
                "Copy kubectl",
                ButtonVariant::Ghost,
                colors,
                on_copy_command,
            ))
            .child(ui_button_with_icon(
                "log-download",
                icons::DOWNLOAD,
                "Download",
                ButtonVariant::Secondary,
                colors,
                on_download,
            ))
            .child(ui_button_with_icon(
                "log-follow",
                if self.is_following {
                    icons::PAUSE
                } else {
                    icons::PLAY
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
            .child(ui_button_with_icon(
                "close-logs",
                icons::CLOSE,
                "Close",
                ButtonVariant::Ghost,
                colors,
                on_close,
            ));

        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .h(px(52.0))
            .px_5()
            .glass_titlebar(self.glass_style, colors)
            .child(left_content)
            .child(right_content)
    }

    #[allow(clippy::too_many_arguments)]
    fn render_filter_bar(
        &self,
        on_toggle_previous: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + Clone,
        on_toggle_timestamps: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + Clone,
        on_toggle_wrap: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + Clone,
        on_toggle_errors: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + Clone,
        filter_input: Entity<InputState>,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap_2()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(colors.border_subtle)
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&filter_input)
                        .id("log-filter-input")
                        .h(px(30.0))
                        .w_full()
                        .bg(colors.bg_app)
                        .text_color(colors.text_primary)
                        .border_color(colors.border_subtle),
                ),
            )
            .child(log_toggle_chip(
                "log-errors-only",
                "Errors only",
                self.errors_only,
                colors,
                on_toggle_errors,
            ))
            .child(log_toggle_chip(
                "log-previous",
                "Previous",
                self.previous,
                colors,
                on_toggle_previous,
            ))
            .child(log_toggle_chip(
                "log-timestamps",
                "Timestamps",
                self.show_timestamps,
                colors,
                on_toggle_timestamps,
            ))
            .child(log_toggle_chip(
                "log-wrap",
                "Wrap",
                self.wrap,
                colors,
                on_toggle_wrap,
            ))
            .child(
                div()
                    .text_xs()
                    .text_color(colors.text_muted)
                    .child(format!("{} lines", self.visible_count())),
            )
    }

    fn render_log_content(&self, colors: &ThemeColors) -> impl IntoElement {
        const MAX_RENDERED_LINES: usize = 2000;
        let mut visible = filtered_indices(&self.parsed, &self.query, self.errors_only);
        let total_visible = visible.len();
        if visible.len() > MAX_RENDERED_LINES {
            visible.drain(..visible.len() - MAX_RENDERED_LINES);
        }
        let empty = visible.is_empty();
        let truncated = total_visible > MAX_RENDERED_LINES;
        div()
            .id("pod-logs-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p_4()
            .gap_0p5()
            .bg(if Hsla::from(colors.bg_app).l > 0.5 {
                Hsla::from(colors.bg_sidebar)
            } else {
                Hsla::from(colors.bg_app).opacity(0.5)
            })
            .when(truncated, |el| {
                el.child(
                    div()
                        .pb_2()
                        .text_xs()
                        .text_color(colors.text_muted)
                        .child(format!(
                            "Showing the latest {MAX_RENDERED_LINES} of {total_visible} matching lines. Download exports all filtered lines."
                        )),
                )
            })
            .when(empty, |el| {
                el.child(
                    div()
                        .p_4()
                        .text_xs()
                        .text_color(colors.text_muted)
                        .child(if self.query.trim().is_empty() && !self.errors_only {
                            "No log lines yet."
                        } else {
                            "No log lines match the current filter."
                        }),
                )
            })
            .children(visible.into_iter().map(|index| {
                render_log_line(
                    &self.parsed[index],
                    self.show_timestamps,
                    self.wrap,
                    colors,
                )
            }))
    }
}

fn log_toggle_chip(
    id: &'static str,
    label: &'static str,
    active: bool,
    colors: &ThemeColors,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .h(px(28.0))
        .px_2p5()
        .flex()
        .items_center()
        .rounded_md()
        .border_1()
        .cursor(CursorStyle::PointingHand)
        .text_xs()
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        })
        .when(active, |el| {
            el.bg(colors.accent_subtle)
                .border_color(colors.accent_subtle)
                .text_color(colors.accent)
        })
        .when(!active, |el| {
            el.bg(colors.bg_element)
                .border_color(colors.border_subtle)
                .text_color(colors.text_secondary)
        })
        .on_click(on_click)
        .child(label)
}

fn render_log_line(
    line: &ParsedLogLine,
    show_timestamp: bool,
    wrap: bool,
    colors: &ThemeColors,
) -> impl IntoElement {
    let level_color = match line.level {
        LogLevel::Error | LogLevel::Fatal => colors.status_error,
        LogLevel::Warn => colors.status_warning,
        LogLevel::Info => colors.status_info,
        LogLevel::Debug | LogLevel::Trace => colors.text_muted,
        LogLevel::Unknown => colors.text_secondary,
    };
    let row = div()
        .flex()
        .items_start()
        .gap_2()
        .px_1()
        .py_0p5()
        .rounded_sm()
        .font_family(crate::theme::FONT_MONO)
        .text_xs()
        .line_height(relative(1.5))
        .when(line.is_error(), |el| {
            el.bg(Hsla::from(colors.status_error).alpha(0.08))
        });

    let mut left = div().flex().items_center().gap_1p5().flex_none();
    if show_timestamp {
        left = left.child(
            div()
                .text_color(colors.text_muted)
                .whitespace_nowrap()
                .child(line.timestamp.clone().unwrap_or_default()),
        );
    }
    if line.level != LogLevel::Unknown {
        left = left.child(
            div()
                .w(px(42.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(level_color)
                .child(line.level.label()),
        );
    }

    let mut body = div().flex_1().min_w_0().text_color(if line.is_error() {
        colors.text_primary
    } else {
        colors.text_secondary
    });
    if line.is_json {
        body = body.child(line.message.clone());
        if !line.fields.is_empty() {
            let fields = line
                .fields
                .iter()
                .map(|(key, value)| format!("{key}={value}"))
                .collect::<Vec<_>>()
                .join(" ");
            body = body.child(
                div()
                    .text_color(colors.text_muted)
                    .when(wrap, |el| el.whitespace_normal())
                    .when(!wrap, |el| el.truncate())
                    .child(fields),
            );
        }
    } else {
        body = body.child(
            div()
                .when(wrap, |el| el.whitespace_normal())
                .when(!wrap, |el| el.whitespace_nowrap().truncate())
                .child(if show_timestamp {
                    line.message.clone()
                } else {
                    line.raw.clone()
                }),
        );
    }

    row.child(left).child(body)
}

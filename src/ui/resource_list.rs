use crate::kubernetes::{ResourceItem, ResourceKind};
use crate::theme::ThemeColors;
use crate::ui::editor::{render_input, TextEditor};
use crate::ui::glass::{GlassExt, GlassStyle};
use gpui::prelude::*;
use gpui::*;

pub struct ResourceListView;

impl ResourceListView {
    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::new_ret_no_self)]
    pub fn new(
        selected_kind: Option<ResourceKind>,
        resources: Vec<ResourceItem>,
        total: usize,
        is_loading: bool,
        glass_style: GlassStyle,
        filter: &TextEditor,
        filter_focus: &FocusHandle,
        on_filter_key: impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
        on_select: impl Fn(ResourceItem, &mut Window, &mut App) + 'static + Clone,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let has_query = !filter.value().trim().is_empty();
        let (empty_title, empty_subtitle) = if is_loading {
            (
                "Loading Resources…",
                "Fetching the latest state from Kubernetes.",
            )
        } else if has_query {
            ("No Matches", "Nothing matches the current filter.")
        } else {
            (
                "No Resources",
                "No resources were found in the selected namespace.",
            )
        };

        let count_label = if has_query {
            format!("{} of {total}", resources.len())
        } else {
            format!("{total}")
        };

        div()
            .flex()
            .flex_col()
            .size_full()
            .glass_panel(glass_style, colors)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_5()
                    .py_2p5()
                    .border_b_1()
                    .border_color(colors.border)
                    .child(div().flex_1().child(render_input(
                        "resource-filter",
                        filter,
                        filter_focus,
                        "Filter by name, namespace or status",
                        colors,
                        on_filter_key,
                    )))
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child(count_label),
                    ),
            )
            .child(Self::render_table_header(selected_kind, colors))
            .child(if resources.is_empty() {
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_1p5()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors.text_secondary)
                            .child(empty_title),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child(empty_subtitle),
                    )
                    .into_any_element()
            } else {
                div()
                    .id("resource-list-scroll")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .overflow_y_scroll()
                    .children(resources.into_iter().enumerate().map({
                        let colors = colors.clone();
                        move |(i, r)| Self::render_row(i, r, on_select.clone(), &colors)
                    }))
                    .into_any_element()
            })
    }

    fn render_table_header(
        selected_kind: Option<ResourceKind>,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let is_pod = matches!(selected_kind, Some(ResourceKind::Pod));

        div()
            .flex()
            .items_center()
            .h(px(30.0))
            .px_5()
            .bg(colors.bg_panel)
            .border_b_1()
            .border_color(colors.border)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.text_muted)
            .child(div().flex_1().child("Name"))
            .child(div().w(px(140.0)).child("Namespace"))
            .child(div().w(px(120.0)).child("Status"))
            .child(if is_pod {
                div().w(px(80.0)).child("Restarts")
            } else {
                div().w(px(0.0))
            })
            .child(div().w(px(72.0)).child("Age"))
    }

    fn render_row(
        index: usize,
        resource: ResourceItem,
        on_select: impl Fn(ResourceItem, &mut Window, &mut App) + 'static + Clone,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let is_even = index % 2 == 1;
        let bg_color = if is_even {
            Hsla::from(colors.bg_panel).alpha(0.45)
        } else {
            Hsla::transparent_black()
        };

        let resource_clone = resource.clone();
        let resource_id = resource.name.clone();

        div()
            .id(resource_id)
            .flex()
            .items_center()
            .h(px(34.0))
            .px_5()
            .bg(bg_color)
            .border_b_1()
            .border_color(Hsla::from(colors.border).alpha(0.35))
            .text_sm()
            .text_color(colors.text_primary)
            .cursor(CursorStyle::PointingHand)
            .hover({
                let cloned = colors.clone();
                move |style| style.bg(cloned.bg_element_hover)
            })
            .on_click(move |_, win, app| on_select(resource_clone.clone(), win, app))
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::MEDIUM)
                    .child(resource.name.clone()),
            )
            .child(
                div()
                    .w(px(140.0))
                    .text_xs()
                    .text_color(colors.text_secondary)
                    .child(
                        resource
                            .namespace
                            .clone()
                            .unwrap_or_else(|| "—".to_string()),
                    ),
            )
            .child(
                div()
                    .w(px(120.0))
                    .child(Self::render_status(resource.status.clone(), colors)),
            )
            .child(if resource.kind == ResourceKind::Pod {
                div()
                    .w(px(80.0))
                    .text_xs()
                    .text_color(colors.text_secondary)
                    .child(resource.restart_count.unwrap_or(0).to_string())
            } else {
                div().w(px(0.0))
            })
            .child(
                div()
                    .w(px(72.0))
                    .text_xs()
                    .text_color(colors.text_muted)
                    .child(resource.age.clone()),
            )
    }

    fn render_status(status: String, colors: &ThemeColors) -> impl IntoElement {
        let color = match status.as_str() {
            "Running" | "Ready" | "Succeeded" => colors.status_ok,
            "Pending" | "ContainerCreating" => colors.status_warning,
            "Failed" | "Error" | "CrashLoopBackOff" => colors.status_error,
            _ => colors.text_muted,
        };

        div()
            .flex()
            .items_center()
            .gap_1p5()
            .text_xs()
            .text_color(colors.text_secondary)
            .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(color))
            .child(status)
    }
}

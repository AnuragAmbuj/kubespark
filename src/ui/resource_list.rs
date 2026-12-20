use crate::kubernetes::admin::{format_cpu, format_memory, NodeMetric, PodMetric, PodResources};
use crate::kubernetes::{ResourceItem, ResourceKind};
use crate::theme::ThemeColors;
use crate::ui::components::TooltipExt;
use crate::ui::glass::{GlassExt, GlassStyle};
use crate::ui::sparkline::{sparkline, SPARKLINE_HEIGHT, SPARKLINE_WIDTH};
use gpui::component::input::{Input, InputState};
use gpui::prelude::*;
use gpui::*;
use std::collections::HashMap;

/// Number of CPU/memory samples kept per Pod or Node row.
pub const MAX_ROW_HISTORY: usize = 32;

/// One CPU/memory reading retained for a list row's Sparkline.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RowSample {
    pub cpu_millicores: u64,
    pub memory_bytes: u64,
}

/// Append a sample to a row's Sparkline history, keeping the newest window.
pub fn push_row_sample(history: &mut Vec<RowSample>, sample: RowSample) {
    history.push(sample);
    if history.len() > MAX_ROW_HISTORY {
        let excess = history.len() - MAX_ROW_HISTORY;
        history.drain(..excess);
    }
}

/// Stable key joining a Pod row (and metrics) to its history.
pub fn pod_row_key(namespace: Option<&str>, name: &str) -> String {
    match namespace.filter(|namespace| !namespace.is_empty()) {
        Some(namespace) => format!("{namespace}/{name}"),
        None => name.to_string(),
    }
}

#[derive(Clone, Debug)]
pub struct PodRowMetrics {
    pub metric: PodMetric,
    pub history: Vec<RowSample>,
}

#[derive(Clone, Debug)]
pub struct NodeRowMetrics {
    pub metric: NodeMetric,
    pub history: Vec<RowSample>,
}

/// Per-row metrics passed from the application to the resource table.
#[derive(Clone, Debug, Default)]
pub struct ResourceRowMetrics {
    pub show: bool,
    pub pods: HashMap<String, PodRowMetrics>,
    pub nodes: HashMap<String, NodeRowMetrics>,
}

#[derive(Clone)]
struct SparkSeries {
    values: Vec<f32>,
    max_value: Option<f32>,
    color: Hsla,
    baseline: Hsla,
    title: String,
    detail: String,
}

#[derive(Clone)]
struct FlagView {
    label: &'static str,
    title: String,
    detail: String,
    accent: Hsla,
}

#[derive(Clone, Default)]
struct RowMetricView {
    cpu: Option<SparkSeries>,
    memory: Option<SparkSeries>,
    flags: Vec<FlagView>,
}

fn row_series_values(history: &[RowSample], cpu: u64, memory: u64) -> (Vec<f32>, Vec<f32>) {
    let mut cpu_values: Vec<f32> = history
        .iter()
        .map(|sample| sample.cpu_millicores as f32)
        .collect();
    let mut memory_values: Vec<f32> = history
        .iter()
        .map(|sample| sample.memory_bytes as f32)
        .collect();
    let cpu_now = cpu as f32;
    let memory_now = memory as f32;
    if cpu_values.last().copied() != Some(cpu_now) {
        cpu_values.push(cpu_now);
    }
    if memory_values.last().copied() != Some(memory_now) {
        memory_values.push(memory_now);
    }
    if cpu_values.len() > MAX_ROW_HISTORY + 1 {
        let excess = cpu_values.len() - (MAX_ROW_HISTORY + 1);
        cpu_values.drain(..excess);
    }
    if memory_values.len() > MAX_ROW_HISTORY + 1 {
        let excess = memory_values.len() - (MAX_ROW_HISTORY + 1);
        memory_values.drain(..excess);
    }
    (cpu_values, memory_values)
}

fn percentage_of(used: u64, total: u64) -> f32 {
    if total == 0 {
        0.0
    } else {
        (used as f32 / total as f32 * 100.0).clamp(0.0, 999.0)
    }
}

fn build_pod_view(
    resource: &ResourceItem,
    metrics: &ResourceRowMetrics,
    colors: &ThemeColors,
) -> RowMetricView {
    let mut view = RowMetricView::default();
    let key = pod_row_key(resource.namespace.as_deref(), &resource.name);
    let pod_metrics = metrics.pods.get(&key);
    let spec_resources = PodResources::from_metadata(&resource.metadata);

    let (missing_cpu, missing_memory) = spec_resources
        .as_ref()
        .map(|resources| {
            (
                resources.missing_cpu_request(),
                resources.missing_memory_request(),
            )
        })
        .or_else(|| {
            pod_metrics.map(|row| {
                (
                    row.metric.missing_cpu_request,
                    row.metric.missing_memory_request,
                )
            })
        })
        .unwrap_or((false, false));

    if let Some(row) = pod_metrics {
        let metric = &row.metric;
        let (cpu_values, memory_values) =
            row_series_values(&row.history, metric.cpu_millicores, metric.memory_bytes);
        let baseline = Hsla::from(colors.border).alpha(0.55);

        let mut cpu_detail = format!("{} used", format_cpu(metric.cpu_millicores));
        if let Some(request) = metric.cpu_request_millicores {
            cpu_detail.push_str(&format!(" · request {}", format_cpu(request)));
        }
        if let Some(limit) = metric.cpu_limit_millicores {
            cpu_detail.push_str(&format!(" · limit {}", format_cpu(limit)));
        }
        if missing_cpu {
            cpu_detail.push_str(" · no request");
        }
        view.cpu = Some(SparkSeries {
            values: cpu_values,
            max_value: metric
                .cpu_limit_millicores
                .filter(|limit| *limit > 0)
                .map(|limit| limit as f32),
            color: Hsla::from(colors.accent),
            baseline,
            title: "Pod CPU".to_string(),
            detail: cpu_detail,
        });

        let pressure = metric.memory_pressure();
        let mut memory_detail = format!("{} used", format_memory(metric.memory_bytes));
        if let Some(limit) = metric.memory_limit_bytes {
            memory_detail.push_str(&format!(
                " · limit {} ({:.0}%)",
                format_memory(limit),
                percentage_of(metric.memory_bytes, limit)
            ));
        }
        if let Some(request) = metric.memory_request_bytes {
            memory_detail.push_str(&format!(" · request {}", format_memory(request)));
        }
        if missing_memory {
            memory_detail.push_str(" · no request");
        }
        if pressure {
            memory_detail.push_str(" · near limit");
        }
        view.memory = Some(SparkSeries {
            values: memory_values,
            max_value: metric
                .memory_limit_bytes
                .filter(|limit| *limit > 0)
                .map(|limit| limit as f32),
            color: Hsla::from(if pressure {
                colors.status_error
            } else {
                colors.status_info
            }),
            baseline,
            title: if pressure {
                "Pod memory — OOM risk".to_string()
            } else {
                "Pod memory".to_string()
            },
            detail: memory_detail,
        });

        if pressure {
            let detail = match metric.memory_limit_bytes {
                Some(limit) => format!(
                    "Using {} of {} ({:.0}%). The container is about to hit its memory limit and may be OOMKilled.",
                    format_memory(metric.memory_bytes),
                    format_memory(limit),
                    percentage_of(metric.memory_bytes, limit)
                ),
                None => "Memory usage is close to the configured limit.".to_string(),
            };
            view.flags.push(FlagView {
                label: "OOM risk",
                title: "Memory near limit".to_string(),
                detail,
                accent: Hsla::from(colors.status_error),
            });
        }
    }

    if missing_cpu && missing_memory {
        view.flags.push(FlagView {
            label: "No req",
            title: "Missing CPU and memory requests".to_string(),
            detail: "Containers in this pod declare neither CPU nor memory requests. Set resources.requests so the scheduler can place it reliably and it is less likely to be evicted.".to_string(),
            accent: Hsla::from(colors.status_warning),
        });
    } else if missing_cpu {
        view.flags.push(FlagView {
            label: "No CPU",
            title: "Missing CPU request".to_string(),
            detail: "Containers in this pod do not declare a CPU request. Set resources.requests.cpu for predictable scheduling.".to_string(),
            accent: Hsla::from(colors.status_warning),
        });
    } else if missing_memory {
        view.flags.push(FlagView {
            label: "No mem",
            title: "Missing memory request".to_string(),
            detail: "Containers in this pod do not declare a memory request. Set resources.requests.memory so the pod is less likely to be evicted under pressure.".to_string(),
            accent: Hsla::from(colors.status_warning),
        });
    }

    view
}

fn build_node_view(
    resource: &ResourceItem,
    metrics: &ResourceRowMetrics,
    colors: &ThemeColors,
) -> RowMetricView {
    let mut view = RowMetricView::default();
    let Some(row) = metrics.nodes.get(&resource.name) else {
        return view;
    };
    let metric = &row.metric;
    let (cpu_values, memory_values) =
        row_series_values(&row.history, metric.cpu_millicores, metric.memory_bytes);
    let baseline = Hsla::from(colors.border).alpha(0.55);
    view.cpu = Some(SparkSeries {
        values: cpu_values,
        max_value: (metric.cpu_capacity_millicores > 0)
            .then_some(metric.cpu_capacity_millicores as f32),
        color: Hsla::from(colors.accent),
        baseline,
        title: "Node CPU".to_string(),
        detail: format!(
            "{} of {} allocatable ({:.0}%)",
            format_cpu(metric.cpu_millicores),
            format_cpu(metric.cpu_capacity_millicores),
            percentage_of(metric.cpu_millicores, metric.cpu_capacity_millicores)
        ),
    });
    view.memory = Some(SparkSeries {
        values: memory_values,
        max_value: (metric.memory_capacity_bytes > 0)
            .then_some(metric.memory_capacity_bytes as f32),
        color: Hsla::from(colors.status_info),
        baseline,
        title: "Node memory".to_string(),
        detail: format!(
            "{} of {} allocatable ({:.0}%)",
            format_memory(metric.memory_bytes),
            format_memory(metric.memory_capacity_bytes),
            percentage_of(metric.memory_bytes, metric.memory_capacity_bytes)
        ),
    });
    view
}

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
        filter: &Entity<InputState>,
        has_query: bool,
        metrics: ResourceRowMetrics,
        on_select: impl Fn(ResourceItem, &mut Window, &mut App) + 'static + Clone,
        colors: &ThemeColors,
    ) -> impl IntoElement {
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

        let show_metric_columns = metrics.show
            && matches!(
                selected_kind,
                Some(ResourceKind::Pod) | Some(ResourceKind::Node)
            );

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
                    .child(
                        div().flex_1().child(
                            Input::new(filter)
                                .id("resource-filter")
                                .h(px(32.0))
                                .w_full()
                                .bg(colors.bg_app)
                                .text_color(colors.text_primary)
                                .border_color(colors.border),
                        ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child(count_label),
                    ),
            )
            .child(Self::render_table_header(
                selected_kind.as_ref(),
                show_metric_columns,
                colors,
            ))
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
                        let metrics = metrics.clone();
                        move |(i, r)| {
                            let view = if show_metric_columns {
                                match r.kind {
                                    ResourceKind::Pod => {
                                        Some(build_pod_view(&r, &metrics, &colors))
                                    }
                                    ResourceKind::Node => {
                                        Some(build_node_view(&r, &metrics, &colors))
                                    }
                                    _ => None,
                                }
                            } else {
                                None
                            };
                            Self::render_row(
                                i,
                                r,
                                view,
                                show_metric_columns,
                                on_select.clone(),
                                &colors,
                            )
                        }
                    }))
                    .into_any_element()
            })
    }

    fn render_table_header(
        selected_kind: Option<&ResourceKind>,
        show_metric_columns: bool,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let is_pod = matches!(selected_kind, Some(ResourceKind::Pod));
        let is_node = matches!(selected_kind, Some(ResourceKind::Node));

        let mut header = div()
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
            .child(div().flex_1().child("Name"));
        if !is_node {
            header = header.child(div().w(px(140.0)).child("Namespace"));
        }
        header = header.child(div().w(px(120.0)).child("Status"));
        if is_pod {
            header = header.child(div().w(px(80.0)).child("Restarts"));
        }
        if show_metric_columns {
            header = header
                .child(div().w(px(64.0)).child("CPU"))
                .child(div().w(px(64.0)).child("Memory"));
            if is_pod {
                header = header.child(div().w(px(96.0)).child("Alerts"));
            }
        }
        header.child(div().w(px(72.0)).child("Age"))
    }

    fn render_row(
        index: usize,
        resource: ResourceItem,
        metrics: Option<RowMetricView>,
        show_metric_columns: bool,
        on_select: impl Fn(ResourceItem, &mut Window, &mut App) + 'static + Clone,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let is_even = index % 2 == 1;
        let bg_color = if is_even {
            Hsla::from(colors.bg_panel).alpha(0.45)
        } else {
            Hsla::transparent_black()
        };

        let is_pod = resource.kind == ResourceKind::Pod;
        let is_node = resource.kind == ResourceKind::Node;
        let resource_clone = resource.clone();
        let resource_id = SharedString::from(format!(
            "{}-{}-{}",
            index,
            resource.namespace.as_deref().unwrap_or(""),
            resource.name
        ));
        let metrics = metrics.unwrap_or_default();

        let mut row = div()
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
                div().flex_1().min_w_0().pr_2().child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .child(resource.name.clone()),
                ),
            );
        if !is_node {
            row = row.child(
                div()
                    .w(px(140.0))
                    .pr_2()
                    .min_w_0()
                    .text_xs()
                    .text_color(colors.text_secondary)
                    .child(
                        div().truncate().child(
                            resource
                                .namespace
                                .clone()
                                .unwrap_or_else(|| "—".to_string()),
                        ),
                    ),
            );
        }
        row = row.child(
            div()
                .w(px(120.0))
                .pr_2()
                .min_w_0()
                .child(Self::render_status(resource.status.clone(), colors)),
        );
        if is_pod {
            row = row.child(
                div()
                    .w(px(80.0))
                    .text_xs()
                    .text_color(colors.text_secondary)
                    .child(resource.restart_count.unwrap_or(0).to_string()),
            );
        }
        if show_metric_columns {
            row = row
                .child(Self::render_spark_cell(
                    format!("row-{index}-cpu"),
                    metrics.cpu,
                    colors,
                ))
                .child(Self::render_spark_cell(
                    format!("row-{index}-memory"),
                    metrics.memory,
                    colors,
                ));
            if is_pod {
                row = row.child(Self::render_flags_cell(index, metrics.flags, colors));
            }
        }
        row.child(
            div()
                .w(px(72.0))
                .text_xs()
                .text_color(colors.text_muted)
                .child(resource.age.clone()),
        )
    }

    fn render_spark_cell(
        id: String,
        series: Option<SparkSeries>,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let cell = div().w(px(64.0)).flex().items_center();
        match series {
            Some(series) => cell.child(
                div()
                    .id(SharedString::from(id))
                    .flex()
                    .items_center()
                    .tooltip_content(series.title, series.detail, colors)
                    .child(sparkline(
                        &series.values,
                        series.max_value,
                        series.color,
                        series.baseline,
                        SPARKLINE_WIDTH,
                        SPARKLINE_HEIGHT,
                    )),
            ),
            None => cell.child(
                div()
                    .text_xs()
                    .text_color(Hsla::from(colors.text_muted).alpha(0.6))
                    .child("—"),
            ),
        }
    }

    fn render_flags_cell(
        index: usize,
        flags: Vec<FlagView>,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let mut cell = div().w(px(96.0)).flex().items_center().gap_1();
        if flags.is_empty() {
            cell = cell.child(
                div()
                    .text_xs()
                    .text_color(Hsla::from(colors.text_muted).alpha(0.6))
                    .child("—"),
            );
            return cell;
        }
        for (flag_index, flag) in flags.into_iter().enumerate() {
            let accent = flag.accent;
            cell = cell.child(
                div()
                    .id(SharedString::from(format!("row-{index}-flag-{flag_index}")))
                    .h(px(16.0))
                    .px_1p5()
                    .flex()
                    .items_center()
                    .rounded_md()
                    .bg(Hsla { a: 0.15, ..accent })
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(accent)
                    .tooltip_content(flag.title, flag.detail, colors)
                    .child(flag.label),
            );
        }
        cell
    }

    fn render_status(status: String, colors: &ThemeColors) -> impl IntoElement {
        let color = crate::theme::status_color(&status, colors);

        div()
            .flex()
            .items_center()
            .gap_1p5()
            .min_w_0()
            .text_xs()
            .text_color(colors.text_secondary)
            .child(
                div()
                    .w(px(6.0))
                    .h(px(6.0))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(color),
            )
            .child(div().truncate().child(status))
    }
}

#[cfg(test)]
mod tests {
    use super::{pod_row_key, push_row_sample, row_series_values, RowSample, MAX_ROW_HISTORY};
    use crate::kubernetes::admin::PodMetric;

    #[test]
    fn row_history_keeps_the_newest_window() {
        let mut history = Vec::new();
        for value in 0..(MAX_ROW_HISTORY + 5) {
            push_row_sample(
                &mut history,
                RowSample {
                    cpu_millicores: value as u64,
                    memory_bytes: value as u64 * 1024,
                },
            );
        }
        assert_eq!(history.len(), MAX_ROW_HISTORY);
        assert_eq!(history.first().unwrap().cpu_millicores, 5);
        assert_eq!(
            history.last().unwrap().cpu_millicores,
            (MAX_ROW_HISTORY + 4) as u64
        );
    }

    #[test]
    fn pod_row_key_matches_pod_metric_key() {
        let mut metric = PodMetric {
            name: "api".into(),
            namespace: "prod".into(),
            ..Default::default()
        };
        assert_eq!(metric.key(), pod_row_key(Some("prod"), "api"));
        metric.namespace.clear();
        assert_eq!(metric.key(), pod_row_key(None, "api"));
    }

    #[test]
    fn series_values_append_current_sample_when_history_is_stale() {
        let history = vec![RowSample {
            cpu_millicores: 100,
            memory_bytes: 1024,
        }];
        let (cpu, memory) = row_series_values(&history, 250, 2048);
        assert_eq!(cpu, vec![100.0, 250.0]);
        assert_eq!(memory, vec![1024.0, 2048.0]);

        let same = row_series_values(
            &[RowSample {
                cpu_millicores: 250,
                memory_bytes: 2048,
            }],
            250,
            2048,
        );
        assert_eq!(same.0, vec![250.0]);
        assert_eq!(same.1, vec![2048.0]);
    }
}

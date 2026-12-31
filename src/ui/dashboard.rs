use crate::kubernetes::admin::{format_cpu, format_memory, NodeMetric, PodMetric};
use crate::kubernetes::{ClusterEvent, ClusterOverview};
use crate::observability::{relative_time, EbpfMetricsSnapshot, ObservabilitySnapshot};
use crate::theme::ThemeColors;
use crate::ui::glass::{GlassExt, GlassStyle};
use crate::ui::icons;
use gpui::component::chart::{AreaChart, BarChart, PieChart};
use gpui::component::plot::shape::BarAlignment;
use gpui::prelude::FluentBuilder;
use gpui::*;

const MAX_CHART_ROWS: usize = 6;
pub const MAX_USAGE_SAMPLES: usize = 60;

/// One cluster-wide CPU/memory utilization reading captured on refresh.
#[derive(Clone, Debug, PartialEq)]
pub struct UsageSample {
    pub timestamp_ms: i64,
    pub cpu_percent: f32,
    pub memory_percent: f32,
}

impl UsageSample {
    /// Capture a sample only when both capacities and node metrics exist.
    pub fn capture(
        timestamp_ms: i64,
        overview: &ClusterOverview,
        node_metrics: &[NodeMetric],
    ) -> Option<Self> {
        if node_metrics.is_empty()
            || overview.cpu_capacity_millicores == 0
            || overview.memory_capacity_bytes == 0
        {
            return None;
        }
        let cpu_used: u64 = node_metrics
            .iter()
            .map(|metric| metric.cpu_millicores)
            .sum();
        let memory_used: u64 = node_metrics.iter().map(|metric| metric.memory_bytes).sum();
        Some(Self {
            timestamp_ms,
            cpu_percent: percentage(cpu_used, overview.cpu_capacity_millicores),
            memory_percent: percentage(memory_used, overview.memory_capacity_bytes),
        })
    }
}

#[derive(Clone)]
struct TrendPoint {
    label: SharedString,
    tooltip_time: SharedString,
    cpu: f64,
    memory: f64,
}

fn relative_age_label(age_ms: i64) -> String {
    let seconds = age_ms.max(0) / 1000;
    if seconds == 0 {
        "now".to_string()
    } else if seconds < 60 {
        format!("-{seconds}s")
    } else if seconds < 3600 {
        format!("-{}m", seconds / 60)
    } else {
        format!("-{}h", seconds / 3600)
    }
}

fn trend_points(samples: &[UsageSample], newest_ms: i64) -> Vec<TrendPoint> {
    samples
        .iter()
        .map(|sample| {
            let label = relative_age_label(newest_ms - sample.timestamp_ms);
            let tooltip_time = if label == "now" {
                "now".to_string()
            } else {
                format!("{} ago", label.trim_start_matches('-'))
            };
            TrendPoint {
                label: SharedString::from(label),
                tooltip_time: SharedString::from(tooltip_time),
                cpu: sample.cpu_percent as f64,
                memory: sample.memory_percent as f64,
            }
        })
        .collect()
}

fn format_window(span_ms: i64) -> String {
    let seconds = span_ms.max(0) / 1000;
    if seconds < 60 {
        format!("{seconds}s")
    } else if seconds < 3600 {
        format!("{}m", seconds / 60)
    } else {
        format!("{}h", seconds / 3600)
    }
}

#[derive(Clone)]
struct UsageBar {
    label: String,
    full_label: String,
    tooltip: String,
    value: f64,
}

#[derive(Clone)]
struct GaugeSlice {
    label: &'static str,
    value: f32,
    color: Hsla,
}

#[derive(Clone, Copy)]
enum BarFormat {
    Cpu,
    Memory,
    Percent,
}

fn format_count(value: f64) -> String {
    let value = value.max(0.0);
    if value >= 1_000_000_000.0 {
        format!("{:.2}B", value / 1_000_000_000.0)
    } else if value >= 1_000_000.0 {
        format!("{:.2}M", value / 1_000_000.0)
    } else if value >= 1_000.0 {
        format!("{:.1}k", value / 1_000.0)
    } else if value >= 10.0 {
        format!("{value:.0}")
    } else if value > 0.0 {
        format!("{value:.2}")
    } else {
        "0".to_string()
    }
}

fn format_rate_count(rate: Option<f64>) -> String {
    match rate {
        Some(value) => format!("{}/s", format_count(value)),
        None => "—".to_string(),
    }
}

fn format_bytes(value: f64) -> String {
    format_memory(value.max(0.0).round() as u64)
}

fn format_rate_bytes(rate: Option<f64>) -> String {
    match rate {
        Some(value) => format!("{}/s", format_bytes(value)),
        None => "—".to_string(),
    }
}

fn format_percent(value: Option<f64>) -> String {
    match value {
        Some(value) if value > 0.0 && value < 0.01 => "<0.01%".to_string(),
        Some(value) => format!("{value:.2}%"),
        None => "—".to_string(),
    }
}

fn format_bar_value(value: f64, format: BarFormat) -> String {
    let value = value.max(0.0);
    match format {
        BarFormat::Cpu => format_cpu(value.round() as u64),
        BarFormat::Memory => format_memory(value.round() as u64),
        BarFormat::Percent => format!("{value:.0}%"),
    }
}

fn percentage(part: u64, total: u64) -> f32 {
    if total == 0 {
        0.0
    } else {
        (part as f32 / total as f32 * 100.0).clamp(0.0, 100.0)
    }
}

fn shorten_label(label: &str, max_chars: usize) -> String {
    if label.chars().count() <= max_chars {
        return label.to_string();
    }
    let mut shortened: String = label.chars().take(max_chars.saturating_sub(1)).collect();
    shortened.push('…');
    shortened
}

fn pod_display_name(metric: &PodMetric) -> String {
    if metric.namespace.is_empty() {
        metric.name.clone()
    } else {
        format!("{}/{}", metric.namespace, metric.name)
    }
}

fn pod_bars(pod_metrics: &[PodMetric], by_memory: bool) -> Vec<UsageBar> {
    let mut sorted: Vec<&PodMetric> = pod_metrics.iter().collect();
    sorted.sort_by_key(|metric| {
        std::cmp::Reverse(if by_memory {
            metric.memory_bytes
        } else {
            metric.cpu_millicores
        })
    });
    sorted
        .into_iter()
        .take(MAX_CHART_ROWS)
        .map(|metric| {
            let full_label = pod_display_name(metric);
            let (numeric, tooltip) = if by_memory {
                (
                    metric.memory_bytes as f64,
                    format_memory(metric.memory_bytes),
                )
            } else {
                (
                    metric.cpu_millicores as f64,
                    format_cpu(metric.cpu_millicores),
                )
            };
            UsageBar {
                label: shorten_label(&full_label, 24),
                full_label,
                tooltip,
                value: numeric,
            }
        })
        .collect()
}

fn node_bars(node_metrics: &[NodeMetric], by_memory: bool) -> Vec<UsageBar> {
    let mut sorted: Vec<&NodeMetric> = node_metrics.iter().collect();
    sorted.sort_by_key(|metric| {
        std::cmp::Reverse(if by_memory {
            metric.memory_bytes
        } else {
            metric.cpu_millicores
        })
    });
    sorted
        .into_iter()
        .take(MAX_CHART_ROWS)
        .map(|metric| {
            let (used, capacity) = if by_memory {
                (metric.memory_bytes, metric.memory_capacity_bytes)
            } else {
                (metric.cpu_millicores, metric.cpu_capacity_millicores)
            };
            let percent = percentage(used, capacity);
            let format = if by_memory { format_memory } else { format_cpu };
            let tooltip = if capacity > 0 {
                format!("{percent:.0}% · {} / {}", format(used), format(capacity))
            } else {
                format(used)
            };
            UsageBar {
                label: shorten_label(&metric.name, 24),
                full_label: metric.name.clone(),
                tooltip,
                value: percent as f64,
            }
        })
        .collect()
}

pub struct DashboardView {
    glass_style: GlassStyle,
    colors: ThemeColors,
    context_name: String,
    overview: Option<ClusterOverview>,
    is_loading: bool,
    pod_metrics: Vec<PodMetric>,
    node_metrics: Vec<NodeMetric>,
    usage_history: Vec<UsageSample>,
    observability: ObservabilitySnapshot,
    observability_loading: bool,
    ebpf_metrics: EbpfMetricsSnapshot,
}

impl DashboardView {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        glass_style: GlassStyle,
        colors: &ThemeColors,
        context_name: String,
        overview: Option<ClusterOverview>,
        is_loading: bool,
        pod_metrics: Vec<PodMetric>,
        node_metrics: Vec<NodeMetric>,
        usage_history: Vec<UsageSample>,
        observability: ObservabilitySnapshot,
        observability_loading: bool,
        ebpf_metrics: EbpfMetricsSnapshot,
    ) -> Self {
        Self {
            glass_style,
            colors: colors.clone(),
            context_name,
            overview,
            is_loading,
            pod_metrics,
            node_metrics,
            usage_history,
            observability,
            observability_loading,
            ebpf_metrics,
        }
    }

    pub fn render(&self) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .size_full()
            .p_5()
            .glass_panel(self.glass_style, &self.colors)
            .id("dashboard-scroll")
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .max_w(px(1200.0))
                    .gap_5()
                    .child(self.render_stats())
                    .child(self.render_health())
                    .child(self.render_usage_trend())
                    .child(self.render_application_health())
                    .when(self.ebpf_metrics.detected, |panel| {
                        panel.child(self.render_ebpf_metrics())
                    })
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .w_full()
                            .gap_5()
                            .child(self.render_top_pods())
                            .child(self.render_node_usage()),
                    )
                    .child(self.render_recent_events()),
            )
    }

    fn render_stats(&self) -> impl IntoElement {
        let overview = self.overview.as_ref();
        let loading = self.is_loading && overview.is_none();
        let value = |count: Option<usize>| {
            if loading {
                "…".to_string()
            } else {
                count.map_or_else(|| "—".to_string(), |count| count.to_string())
            }
        };
        let node_subtitle = overview.map_or_else(
            || "No cluster data".to_string(),
            |overview| format!("{} Ready", overview.ready_nodes),
        );
        let pod_subtitle = overview.map_or_else(
            || "No cluster data".to_string(),
            |overview| format!("{} Running", overview.running_pods),
        );
        let event_count = overview.map(|overview| overview.recent_events.len());

        div()
            .flex()
            .w_full()
            .gap_4()
            .child(self.render_stat_card(
                icons::NODE,
                "Nodes",
                &value(overview.map(|overview| overview.total_nodes)),
                &node_subtitle,
                self.colors.status_ok,
            ))
            .child(self.render_stat_card(
                icons::POD,
                "Pods",
                &value(overview.map(|overview| overview.total_pods)),
                &pod_subtitle,
                self.colors.status_ok,
            ))
            .child(self.render_stat_card(
                icons::NAMESPACE,
                "Namespaces",
                &value(overview.map(|overview| overview.namespace_count)),
                &self.context_name,
                self.colors.accent,
            ))
            .child(self.render_stat_card(
                icons::EVENT,
                "Recent Events",
                &value(event_count),
                "Latest cluster activity",
                self.colors.status_info,
            ))
    }

    fn render_stat_card(
        &self,
        icon_path: &'static str,
        title: &str,
        value: &str,
        subtitle: &str,
        status_color: Rgba,
    ) -> impl IntoElement {
        div()
            .flex_1()
            .min_w_0()
            .p_4()
            .flex()
            .flex_col()
            .gap_2()
            .glass_card(self.glass_style, &self.colors)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(icons::icon(icon_path, 13.0, self.colors.text_muted))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(self.colors.text_muted)
                                    .child(title.to_string()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .min_w_0()
                            .child(icons::icon(
                                if status_color == self.colors.status_ok {
                                    icons::CHECK
                                } else if status_color == self.colors.status_error {
                                    icons::CLOSE
                                } else if status_color == self.colors.status_warning {
                                    icons::ALERT
                                } else {
                                    icons::INFO
                                },
                                12.0,
                                status_color,
                            ))
                            .child(
                                div()
                                    .truncate()
                                    .text_xs()
                                    .text_color(self.colors.text_secondary)
                                    .child(subtitle.to_string()),
                            ),
                    ),
            )
            .child(
                div()
                    .text_2xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(self.colors.text_primary)
                    .child(value.to_string()),
            )
    }

    fn render_health(&self) -> impl IntoElement {
        let overview = self.overview.as_ref();
        let loading = self.is_loading && overview.is_none();
        let (status_title, status_detail, status_color) = if loading {
            (
                "Loading cluster data…",
                "Querying the Kubernetes API".to_string(),
                self.colors.status_warning,
            )
        } else if overview.is_some() {
            (
                "Kubernetes API connected",
                self.context_name.clone(),
                self.colors.status_ok,
            )
        } else {
            (
                "Cluster data unavailable",
                "Check the connection and RBAC permissions".to_string(),
                self.colors.status_error,
            )
        };

        let track = Hsla::from(self.colors.bg_element);
        let (pod_percent, pod_detail, pod_slices, pod_has_data) = match overview {
            Some(ov) if ov.total_pods > 0 => {
                let percent = percentage(ov.ready_pods as u64, ov.total_pods as u64);
                let mut slices = vec![GaugeSlice {
                    label: "Ready",
                    value: percent,
                    color: Hsla::from(self.colors.status_ok),
                }];
                let other = 100.0 - percent;
                if other > 0.0 {
                    slices.push(GaugeSlice {
                        label: "Not ready",
                        value: other,
                        color: Hsla::from(self.colors.status_warning),
                    });
                }
                (
                    Some(percent),
                    format!("{} of {} ready", ov.ready_pods, ov.total_pods),
                    slices,
                    true,
                )
            }
            Some(ov) => (
                None,
                format!("0 of {} ready", ov.total_pods),
                vec![GaugeSlice {
                    label: "No pods",
                    value: 100.0,
                    color: track,
                }],
                false,
            ),
            None => (
                None,
                "No cluster data".to_string(),
                vec![GaugeSlice {
                    label: "No data",
                    value: 100.0,
                    color: track,
                }],
                false,
            ),
        };

        let (node_percent, node_detail, node_slices, node_has_data) = match overview {
            Some(ov) if ov.total_nodes > 0 => {
                let percent = percentage(ov.ready_nodes as u64, ov.total_nodes as u64);
                let mut slices = vec![GaugeSlice {
                    label: "Ready",
                    value: percent,
                    color: Hsla::from(self.colors.status_ok),
                }];
                let other = 100.0 - percent;
                if other > 0.0 {
                    slices.push(GaugeSlice {
                        label: "Not ready",
                        value: other,
                        color: Hsla::from(self.colors.status_error),
                    });
                }
                (
                    Some(percent),
                    format!("{} of {} ready", ov.ready_nodes, ov.total_nodes),
                    slices,
                    true,
                )
            }
            Some(ov) => (
                None,
                format!("0 of {} ready", ov.total_nodes),
                vec![GaugeSlice {
                    label: "No nodes",
                    value: 100.0,
                    color: track,
                }],
                false,
            ),
            None => (
                None,
                "No cluster data".to_string(),
                vec![GaugeSlice {
                    label: "No data",
                    value: 100.0,
                    color: track,
                }],
                false,
            ),
        };

        let cpu_used: u64 = self.node_metrics.iter().map(|m| m.cpu_millicores).sum();
        let memory_used: u64 = self.node_metrics.iter().map(|m| m.memory_bytes).sum();
        let cpu_capacity = overview.map_or(0, |ov| ov.cpu_capacity_millicores);
        let memory_capacity = overview.map_or(0, |ov| ov.memory_capacity_bytes);

        let (cpu_percent, cpu_detail, cpu_slices, cpu_has_data) =
            if cpu_capacity > 0 && !self.node_metrics.is_empty() {
                let percent = percentage(cpu_used, cpu_capacity);
                (
                    Some(percent),
                    format!("{} of {}", format_cpu(cpu_used), format_cpu(cpu_capacity)),
                    vec![
                        GaugeSlice {
                            label: "Used",
                            value: percent,
                            color: Hsla::from(self.colors.status_info),
                        },
                        GaugeSlice {
                            label: "Available",
                            value: 100.0 - percent,
                            color: track,
                        },
                    ],
                    true,
                )
            } else {
                (
                    None,
                    "metrics-server offline".to_string(),
                    vec![GaugeSlice {
                        label: "No data",
                        value: 100.0,
                        color: track,
                    }],
                    false,
                )
            };

        let (memory_percent, memory_detail, memory_slices, memory_has_data) =
            if memory_capacity > 0 && !self.node_metrics.is_empty() {
                let percent = percentage(memory_used, memory_capacity);
                (
                    Some(percent),
                    format!(
                        "{} of {}",
                        format_memory(memory_used),
                        format_memory(memory_capacity)
                    ),
                    vec![
                        GaugeSlice {
                            label: "Used",
                            value: percent,
                            color: Hsla::from(self.colors.status_warning),
                        },
                        GaugeSlice {
                            label: "Available",
                            value: 100.0 - percent,
                            color: track,
                        },
                    ],
                    true,
                )
            } else {
                (
                    None,
                    "metrics-server offline".to_string(),
                    vec![GaugeSlice {
                        label: "No data",
                        value: 100.0,
                        color: track,
                    }],
                    false,
                )
            };

        let (container_percent, container_detail, container_slices, container_has_data) =
            match overview {
                Some(ov) if ov.total_containers > 0 => {
                    let percent =
                        percentage(ov.ready_containers as u64, ov.total_containers as u64);
                    let mut slices = vec![GaugeSlice {
                        label: "Ready",
                        value: percent,
                        color: Hsla::from(self.colors.status_ok),
                    }];
                    let other = 100.0 - percent;
                    if other > 0.0 {
                        slices.push(GaugeSlice {
                            label: "Not ready",
                            value: other,
                            color: Hsla::from(self.colors.status_error),
                        });
                    }
                    (
                        Some(percent),
                        format!("{} of {} ready", ov.ready_containers, ov.total_containers),
                        slices,
                        true,
                    )
                }
                Some(_) => (
                    None,
                    "No containers".to_string(),
                    vec![GaugeSlice {
                        label: "No containers",
                        value: 100.0,
                        color: track,
                    }],
                    false,
                ),
                None => (
                    None,
                    "No cluster data".to_string(),
                    vec![GaugeSlice {
                        label: "No data",
                        value: 100.0,
                        color: track,
                    }],
                    false,
                ),
            };

        let (stable_percent, stable_detail, stable_slices, stable_has_data) = match overview {
            Some(ov) if ov.total_pods > 0 => {
                let stable_pods = ov.total_pods.saturating_sub(ov.restarting_pods);
                let percent = percentage(stable_pods as u64, ov.total_pods as u64);
                let stable_color = if ov.restarting_pods == 0 {
                    self.colors.status_ok
                } else {
                    self.colors.status_warning
                };
                let mut slices = vec![GaugeSlice {
                    label: "Stable",
                    value: percent,
                    color: Hsla::from(stable_color),
                }];
                let other = 100.0 - percent;
                if other > 0.0 {
                    slices.push(GaugeSlice {
                        label: "Restarting",
                        value: other,
                        color: Hsla::from(self.colors.status_error),
                    });
                }
                let detail = if ov.restart_count == 0 {
                    "No restarts".to_string()
                } else if ov.restart_count == 1 {
                    "1 restart".to_string()
                } else {
                    format!("{} restarts", ov.restart_count)
                };
                (Some(percent), detail, slices, true)
            }
            Some(_) => (
                None,
                "No pods".to_string(),
                vec![GaugeSlice {
                    label: "No pods",
                    value: 100.0,
                    color: track,
                }],
                false,
            ),
            None => (
                None,
                "No cluster data".to_string(),
                vec![GaugeSlice {
                    label: "No data",
                    value: 100.0,
                    color: track,
                }],
                false,
            ),
        };

        let usage_note = if self.pod_metrics.is_empty() {
            "metrics-server is not reporting usage for this cluster.".to_string()
        } else {
            format!(
                "Live usage from metrics-server for {} {} and {} {}.",
                self.pod_metrics.len(),
                if self.pod_metrics.len() == 1 {
                    "pod"
                } else {
                    "pods"
                },
                self.node_metrics.len(),
                if self.node_metrics.len() == 1 {
                    "node"
                } else {
                    "nodes"
                }
            )
        };

        div()
            .flex()
            .flex_col()
            .w_full()
            .p_5()
            .gap_4()
            .glass_card(self.glass_style, &self.colors)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(icons::icon(icons::ACTIVITY, 16.0, self.colors.accent))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(self.colors.text_primary)
                                            .child("Cluster Health"),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(icons::icon(
                                        if status_color == self.colors.status_ok {
                                            icons::CHECK
                                        } else if status_color == self.colors.status_error {
                                            icons::CLOSE
                                        } else if status_color == self.colors.status_warning {
                                            icons::ALERT
                                        } else {
                                            icons::INFO
                                        },
                                        12.0,
                                        status_color,
                                    ))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(self.colors.text_primary)
                                            .child(status_title),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(self.colors.text_muted)
                                            .child(status_detail),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(self.colors.text_muted)
                            .child(usage_note),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .w_full()
                    .gap_4()
                    .child(self.render_gauge(
                        "gauge-pods",
                        "Pods",
                        &pod_detail,
                        pod_percent,
                        pod_slices,
                        pod_has_data,
                        self.colors.accent,
                    ))
                    .child(self.render_gauge(
                        "gauge-nodes",
                        "Nodes",
                        &node_detail,
                        node_percent,
                        node_slices,
                        node_has_data,
                        self.colors.status_ok,
                    ))
                    .child(self.render_gauge(
                        "gauge-containers",
                        "Containers",
                        &container_detail,
                        container_percent,
                        container_slices,
                        container_has_data,
                        self.colors.accent,
                    ))
                    .child(self.render_gauge(
                        "gauge-cpu",
                        "CPU",
                        &cpu_detail,
                        cpu_percent,
                        cpu_slices,
                        cpu_has_data,
                        self.colors.status_info,
                    ))
                    .child(self.render_gauge(
                        "gauge-memory",
                        "Memory",
                        &memory_detail,
                        memory_percent,
                        memory_slices,
                        memory_has_data,
                        self.colors.status_warning,
                    ))
                    .child(self.render_gauge(
                        "gauge-stable-pods",
                        "Stable Pods",
                        &stable_detail,
                        stable_percent,
                        stable_slices,
                        stable_has_data,
                        self.colors.status_ok,
                    )),
            )
    }

    fn render_usage_trend(&self) -> impl IntoElement {
        let samples = &self.usage_history;
        let latest = samples.last();
        let newest_ms = latest.map(|sample| sample.timestamp_ms);
        let window = samples
            .first()
            .zip(newest_ms)
            .map(|(first, newest)| format_window(newest - first.timestamp_ms));
        let refresh_word = if samples.len() == 1 {
            "refresh"
        } else {
            "refreshes"
        };
        let subtitle = match (samples.len(), window) {
            (0, _) => "Awaiting usage samples".to_string(),
            (count, Some(window)) => format!("Last {count} {refresh_word} · {window}"),
            (count, None) => format!("Last {count} {refresh_word}"),
        };
        let cpu = Hsla::from(self.colors.status_info);
        let memory = Hsla::from(self.colors.status_warning);

        let legend = div()
            .flex()
            .items_center()
            .gap_4()
            .child(self.render_trend_legend("CPU", latest.map(|sample| sample.cpu_percent), cpu))
            .child(self.render_trend_legend(
                "Memory",
                latest.map(|sample| sample.memory_percent),
                memory,
            ));

        let panel = div()
            .flex()
            .flex_col()
            .w_full()
            .p_5()
            .gap_4()
            .glass_card(self.glass_style, &self.colors)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .w_full()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(icons::icon(icons::TELEMETRY, 16.0, self.colors.accent))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(self.colors.text_primary)
                                            .child("Cluster Usage Trend"),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(self.colors.text_muted)
                                    .child(subtitle),
                            ),
                    )
                    .child(legend),
            );

        if samples.len() < 2 {
            return panel.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w_full()
                    .h(px(180.0))
                    .rounded_lg()
                    .bg(Hsla::from(self.colors.bg_element).alpha(0.25))
                    .child(
                        div()
                            .text_xs()
                            .text_color(self.colors.text_muted)
                            .child(
                                "Sampling CPU and memory on each refresh — the trend appears after two refreshes.",
                            ),
                    ),
            );
        }

        let newest_ms = newest_ms.unwrap_or(0);
        let points = trend_points(samples, newest_ms);
        let chart = AreaChart::new(points)
            .id("cluster-usage-trend-chart")
            .x(|point: &TrendPoint| point.label.clone())
            .y(|point: &TrendPoint| point.cpu)
            .stroke(cpu)
            .fill(cpu.alpha(0.16))
            .name("CPU")
            .y(|point: &TrendPoint| point.memory)
            .stroke(memory)
            .fill(memory.alpha(0.14))
            .name("Memory")
            .linear()
            .y_domain(0., 100.)
            .y_padding(0.0, 0.0)
            .y_axis(true)
            .y_tick_count(5)
            .y_tick_format(|value| format!("{value:.0}%"))
            .x_axis(true)
            .x_tick_count(5)
            .grid(true)
            .grid_dashed(true)
            .tooltip_title(|point: &TrendPoint| point.tooltip_time.clone())
            .tooltip_value(|_point: &TrendPoint, _series, value| {
                SharedString::from(format!("{value:.1}%"))
            })
            .accessibility_label("Cluster CPU and memory utilization trend");

        panel.child(div().w_full().min_w_0().h(px(210.0)).child(chart))
    }

    fn render_trend_legend(
        &self,
        label: &str,
        value: Option<f32>,
        color: Hsla,
    ) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(div().w(px(10.0)).h(px(2.5)).rounded(px(1.0)).bg(color))
            .child(
                div()
                    .text_xs()
                    .text_color(self.colors.text_secondary)
                    .child(label.to_string()),
            )
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(self.colors.text_primary)
                    .child(value.map_or_else(|| "—".to_string(), |value| format!("{value:.0}%"))),
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn render_gauge(
        &self,
        id: &'static str,
        title: &str,
        detail: &str,
        percent: Option<f32>,
        slices: Vec<GaugeSlice>,
        has_data: bool,
        text_color: Rgba,
    ) -> impl IntoElement {
        let has_data = has_data && percent.is_some();
        let percent = percent.unwrap_or(0.0);
        let slices = if slices.iter().all(|slice| slice.value <= 0.0) {
            vec![GaugeSlice {
                label: "No data",
                value: 100.0,
                color: Hsla::from(self.colors.bg_element),
            }]
        } else {
            slices
        };
        let chart = PieChart::new(slices)
            .id(id)
            .value(|slice: &GaugeSlice| slice.value)
            .color(|slice: &GaugeSlice| slice.color)
            .inner_radius_ratio(0.68)
            .pad_angle(if has_data { 1.5 } else { 0.0 })
            .interactive(has_data)
            .tooltip_name(|slice: &GaugeSlice| SharedString::from(slice.label))
            .tooltip_value(|_, value, _| SharedString::from(format!("{value:.0}%")));

        let ring_size = px(104.0);
        div()
            .flex()
            .flex_col()
            .items_center()
            .flex_1()
            .min_w_0()
            .gap_1p5()
            .child(
                div()
                    .relative()
                    .w(ring_size)
                    .h(ring_size)
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .w(px(74.0))
                                    .h(px(74.0))
                                    .rounded_full()
                                    .bg(Hsla::from(self.colors.bg_element).alpha(0.35)),
                            ),
                    )
                    .child(div().size_full().child(chart))
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if has_data {
                                        self.colors.text_primary
                                    } else {
                                        self.colors.text_muted
                                    })
                                    .child(if has_data {
                                        format!("{percent:.0}%")
                                    } else {
                                        "—".to_string()
                                    }),
                            ),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if has_data {
                        text_color
                    } else {
                        self.colors.text_muted
                    })
                    .child(title.to_string()),
            )
            .child(
                div()
                    .text_xs()
                    .text_center()
                    .text_color(self.colors.text_muted)
                    .child(detail.to_string()),
            )
    }

    fn render_application_health(&self) -> impl IntoElement {
        let snapshot = &self.observability;
        let connected_backends = snapshot
            .backends
            .iter()
            .filter(|backend| backend.connected)
            .count();
        let prometheus_connected = snapshot.backends.iter().any(|backend| {
            backend.kind == crate::observability::BackendKind::Prometheus && backend.connected
        });
        let subtitle = if self.observability_loading && snapshot.backends.is_empty() {
            "Discovering Prometheus, Loki and annotated pods…".to_string()
        } else if snapshot.backends.is_empty() {
            "No telemetry backends configured".to_string()
        } else {
            format!(
                "{} of {} telemetry sources connected",
                connected_backends,
                snapshot.backends.len()
            )
        };

        let mut panel = div()
            .flex()
            .flex_col()
            .w_full()
            .p_5()
            .gap_4()
            .glass_card(self.glass_style, &self.colors)
            .child(self.render_panel_header(icons::ACTIVITY, "Application Health", &subtitle));

        if snapshot.backends.is_empty() {
            panel = panel.child(self.render_empty_state(if self.observability_loading {
                "Collecting application telemetry…"
            } else {
                "Enable auto-discovery or set Prometheus/Loki URLs in Settings."
            }));
            return panel;
        }

        let backend_cards = snapshot.backends.iter().map(|backend| {
            let dot_color = if backend.connected {
                self.colors.status_ok
            } else {
                self.colors.text_muted
            };
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_1()
                .p_3()
                .rounded(px(8.0))
                .bg(self.colors.bg_panel)
                .border_1()
                .border_color(self.colors.border_subtle)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(icons::icon(
                            if dot_color == self.colors.status_ok {
                                icons::CHECK
                            } else if dot_color == self.colors.status_error {
                                icons::CLOSE
                            } else if dot_color == self.colors.status_warning {
                                icons::ALERT
                            } else {
                                icons::INFO
                            },
                            12.0,
                            dot_color,
                        ))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(self.colors.text_primary)
                                .child(backend.kind.label()),
                        ),
                )
                .child(
                    div()
                        .truncate()
                        .text_xs()
                        .text_color(self.colors.text_muted)
                        .child(backend.detail.clone()),
                )
        });
        panel = panel.child(
            div()
                .flex()
                .items_stretch()
                .w_full()
                .gap_3()
                .children(backend_cards),
        );

        if !snapshot.service_health.is_empty() {
            panel = panel
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(self.colors.text_secondary)
                        .child("Services · RED metrics"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_2()
                        .text_xs()
                        .text_color(self.colors.text_muted)
                        .child(div().flex_1().child("Service"))
                        .child(div().w(px(110.0)).child("Namespace"))
                        .child(div().w(px(80.0)).child("Req/s"))
                        .child(div().w(px(80.0)).child("Errors"))
                        .child(div().w(px(90.0)).child("p95")),
                );
            for service in &snapshot.service_health {
                panel = panel.child(self.render_service_health_row(service));
            }
        } else if prometheus_connected {
            panel = panel
                .child(self.render_empty_state("Prometheus has not reported RED metrics yet."));
        }

        if !snapshot.database_health.is_empty() {
            panel = panel
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(self.colors.text_secondary)
                        .child("Database · client metrics"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_2()
                        .text_xs()
                        .text_color(self.colors.text_muted)
                        .child(div().flex_1().child("Service"))
                        .child(div().w(px(110.0)).child("Namespace"))
                        .child(div().w(px(80.0)).child("Ops/s"))
                        .child(div().w(px(90.0)).child("p95")),
                );
            for database in &snapshot.database_health {
                panel = panel.child(self.render_database_health_row(database));
            }
        }

        if !snapshot.events.is_empty() {
            panel = panel.child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(self.colors.text_secondary)
                    .child("Recent OTel events"),
            );
            for event in snapshot.events.iter().take(5) {
                panel = panel.child(self.render_telemetry_event_row(event));
            }
        }

        if !snapshot.direct_scrapes.is_empty() {
            panel = panel.child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(self.colors.text_secondary)
                    .child("Direct pod metrics"),
            );
            for scrape in snapshot.direct_scrapes.iter().take(4) {
                let (detail, color) = match &scrape.error {
                    Some(error) => (format!("failed · {error}"), self.colors.status_error),
                    None => (
                        format!(
                            "{} /metrics samples · port {}",
                            scrape.total_samples, scrape.port
                        ),
                        self.colors.status_info,
                    ),
                };
                panel = panel.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .py_1()
                        .child(
                            div()
                                .truncate()
                                .text_xs()
                                .text_color(self.colors.text_primary)
                                .child(format!(
                                    "{}/{}:{}",
                                    scrape.namespace, scrape.pod, scrape.port
                                )),
                        )
                        .child(div().truncate().text_xs().text_color(color).child(detail)),
                );
            }
        }

        if let Some(error) = snapshot.errors.first() {
            panel = panel.child(
                div()
                    .truncate()
                    .pt_1()
                    .text_xs()
                    .text_color(self.colors.text_muted)
                    .child(error.clone()),
            );
        }

        panel
    }

    fn render_ebpf_metrics(&self) -> impl IntoElement {
        let snapshot = &self.ebpf_metrics;
        let subtitle = if snapshot.agents_total > 0 {
            if snapshot.agents_sampled < snapshot.agents_total {
                format!(
                    "Cilium · {} of {} agents sampled",
                    snapshot.agents_scraped, snapshot.agents_total
                )
            } else {
                format!(
                    "Cilium · {}/{} agents",
                    snapshot.agents_scraped, snapshot.agents_total
                )
            }
        } else {
            "Cilium dataplane".to_string()
        };
        let mut panel = div()
            .flex()
            .flex_col()
            .w_full()
            .p_5()
            .gap_4()
            .glass_card(self.glass_style, &self.colors)
            .child(self.render_panel_header(icons::FLOWS, "Network & Service Metrics", &subtitle));

        if snapshot.agents_scraped == 0 {
            return panel.child(
                self.render_empty_state(
                    snapshot
                        .error
                        .as_deref()
                        .unwrap_or("Waiting for Cilium agent metrics…"),
                ),
            );
        }

        panel = panel.child(
            div()
                .flex()
                .items_stretch()
                .w_full()
                .gap_3()
                .child(self.render_ebpf_metric_card(
                    "Forwarded",
                    &format_rate_count(snapshot.forwarded_packets_per_sec),
                    &format!(
                        "{} packets total",
                        format_count(snapshot.forwarded_packets_total)
                    ),
                    self.colors.status_ok,
                ))
                .child(self.render_ebpf_metric_card(
                    "Throughput",
                    &format_rate_bytes(snapshot.forwarded_bytes_per_sec),
                    &format!("{} forwarded", format_bytes(snapshot.forwarded_bytes_total)),
                    self.colors.status_info,
                ))
                .child(self.render_ebpf_metric_card(
                    "Dropped",
                    &format_rate_count(snapshot.dropped_packets_per_sec),
                    &format!(
                        "{} packets total",
                        format_count(snapshot.dropped_packets_total)
                    ),
                    self.colors.status_warning,
                ))
                .child(self.render_ebpf_metric_card(
                    "Drop Rate",
                    &format_percent(snapshot.drop_percent),
                    &format!("{} dropped", format_bytes(snapshot.dropped_bytes_total)),
                    self.colors.status_error,
                )),
        );

        let mut dataplane_tiles: Vec<(&'static str, String, String, Rgba)> = Vec::new();
        if let Some(endpoints) = snapshot.endpoints {
            dataplane_tiles.push((
                "Endpoints",
                format_count(endpoints),
                "Cilium endpoints".to_string(),
                self.colors.status_info,
            ));
        }
        if let Some(policies) = snapshot.policies {
            dataplane_tiles.push((
                "Policies",
                format_count(policies),
                "Policies loaded".to_string(),
                self.colors.status_ok,
            ));
        }
        if let Some(revision) = snapshot.policy_revision {
            dataplane_tiles.push((
                "Policy Revision",
                format_count(revision),
                "Highest policy revision".to_string(),
                self.colors.status_info,
            ));
        }
        if let Some(entries) = snapshot.conntrack_entries {
            let detail = if snapshot.conntrack_gc_ran_total > 0.0 {
                format!(
                    "{} GC runs · {} fallbacks",
                    format_count(snapshot.conntrack_gc_ran_total),
                    format_count(snapshot.conntrack_key_fallbacks_total)
                )
            } else {
                "Active connections".to_string()
            };
            dataplane_tiles.push((
                "Connections",
                format_count(entries),
                detail,
                self.colors.status_info,
            ));
        }
        if snapshot.bpf_map_ops_total > 0.0 {
            dataplane_tiles.push((
                "Map Operations",
                format_count(snapshot.bpf_map_ops_total),
                format!(
                    "{} operation errors",
                    format_count(snapshot.bpf_map_ops_errors_total)
                ),
                if snapshot.bpf_map_ops_errors_total > 0.0 {
                    self.colors.status_error
                } else {
                    self.colors.status_info
                },
            ));
        }
        if let Some(map_memory) = snapshot.bpf_map_memory_bytes {
            dataplane_tiles.push((
                "Map Memory",
                format_bytes(map_memory),
                "Kernel map memory".to_string(),
                self.colors.status_info,
            ));
        }
        if let Some(prog_memory) = snapshot.bpf_prog_memory_bytes {
            dataplane_tiles.push((
                "Program Memory",
                format_bytes(prog_memory),
                "Kernel program memory".to_string(),
                self.colors.status_info,
            ));
        }
        if let Some(pressure) = snapshot.bpf_map_pressure_max {
            let color = if pressure >= 1.0 {
                self.colors.status_error
            } else if pressure >= 0.8 {
                self.colors.status_warning
            } else {
                self.colors.status_info
            };
            dataplane_tiles.push((
                "Map Pressure",
                format_percent(Some(pressure * 100.0)),
                "Peak map capacity used".to_string(),
                color,
            ));
        }
        if snapshot.bpf_ratelimit_dropped_total > 0.0 {
            dataplane_tiles.push((
                "Rate Limit Drops",
                format_count(snapshot.bpf_ratelimit_dropped_total),
                "Dropped by kernel limit".to_string(),
                self.colors.status_warning,
            ));
        }
        if snapshot.proxy_redirects_total > 0.0 {
            dataplane_tiles.push((
                "Proxy Redirects",
                format_count(snapshot.proxy_redirects_total),
                "Installed redirects".to_string(),
                self.colors.status_info,
            ));
        }
        if snapshot.policy_l7_total > 0.0 {
            dataplane_tiles.push((
                "L7 Policy",
                format_count(snapshot.policy_l7_total),
                "Rule evaluations".to_string(),
                self.colors.status_info,
            ));
        }
        if snapshot.policy_import_errors_total > 0.0 {
            dataplane_tiles.push((
                "Policy Errors",
                format_count(snapshot.policy_import_errors_total),
                "Import failures".to_string(),
                self.colors.status_error,
            ));
        }
        if let Some(missing) = snapshot.policy_missing_proxy_redirects {
            if missing > 0.0 {
                dataplane_tiles.push((
                    "Missing Redirects",
                    format_count(missing),
                    "Proxy redirects missing".to_string(),
                    self.colors.status_error,
                ));
            }
        }
        if snapshot.ipsec_errors_total > 0.0 {
            dataplane_tiles.push((
                "IPsec Errors",
                format_count(snapshot.ipsec_errors_total),
                "XFRM errors".to_string(),
                self.colors.status_error,
            ));
        }
        if let Some(unreachable) = snapshot.unreachable_health_endpoints {
            if unreachable > 0.0 {
                dataplane_tiles.push((
                    "Connectivity Checks",
                    format_count(unreachable),
                    "Unreachable peers".to_string(),
                    self.colors.status_warning,
                ));
            }
        }
        for chunk in dataplane_tiles.chunks(4) {
            panel = panel.child(div().flex().items_stretch().w_full().gap_3().children(
                chunk.iter().map(|(title, value, detail, color)| {
                    self.render_ebpf_metric_card(title, value, detail, *color)
                }),
            ));
        }

        if !snapshot.forwarded_by_protocol.is_empty() {
            let direction_summary = if snapshot.forwarded_ingress_packets_total > 0.0
                || snapshot.forwarded_egress_packets_total > 0.0
            {
                format!(
                    "Ingress {} pkt · {}   Egress {} pkt · {}",
                    format_count(snapshot.forwarded_ingress_packets_total),
                    format_bytes(snapshot.forwarded_ingress_bytes_total),
                    format_count(snapshot.forwarded_egress_packets_total),
                    format_bytes(snapshot.forwarded_egress_bytes_total),
                )
            } else {
                String::new()
            };
            panel = panel.child(
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .gap_1p5()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(self.colors.text_secondary)
                                    .child("Traffic by protocol"),
                            )
                            .when(!direction_summary.is_empty(), |row| {
                                row.child(
                                    div()
                                        .text_xs()
                                        .text_color(self.colors.text_muted)
                                        .child(direction_summary),
                                )
                            }),
                    )
                    .children(snapshot.forwarded_by_protocol.iter().map(|entry| {
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .px_2()
                            .py_1p5()
                            .rounded_md()
                            .bg(Hsla::from(self.colors.bg_element).alpha(0.3))
                            .text_xs()
                            .child(
                                div()
                                    .text_color(self.colors.text_primary)
                                    .child(entry.label.clone()),
                            )
                            .child(div().text_color(self.colors.text_muted).child(format!(
                                "{} pkt · {}",
                                format_count(entry.packets),
                                format_bytes(entry.bytes)
                            )))
                    })),
            );
        }

        if snapshot.hubble_flows_seen {
            let mut flow_detail = format!(
                "{}/s · {} total",
                format_count(snapshot.hubble_flows_per_sec.unwrap_or(0.0)),
                format_count(snapshot.hubble_flows_total)
            );
            if snapshot.hubble_dropped_flows_total > 0.0 {
                flow_detail.push_str(&format!(
                    " · {} dropped",
                    format_count(snapshot.hubble_dropped_flows_total)
                ));
            }
            panel = panel.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .px_2()
                    .py_1p5()
                    .rounded_md()
                    .bg(Hsla::from(self.colors.bg_element).alpha(0.3))
                    .text_xs()
                    .child(
                        div()
                            .text_color(self.colors.text_secondary)
                            .child("Observed Flows"),
                    )
                    .child(
                        div()
                            .text_color(self.colors.text_primary)
                            .child(flow_detail),
                    ),
            );
        }

        let mut l7_tiles: Vec<(&'static str, String, String, Rgba)> = Vec::new();
        if snapshot.hubble_dns_queries_total > 0.0
            || snapshot.hubble_dns_responses_total > 0.0
            || snapshot.hubble_dns_errors_total > 0.0
        {
            let mut detail = format!(
                "{} queries · {} responses",
                format_count(snapshot.hubble_dns_queries_total),
                format_count(snapshot.hubble_dns_responses_total)
            );
            if snapshot.hubble_dns_errors_total > 0.0 {
                detail.push_str(&format!(
                    " · {} errors",
                    format_count(snapshot.hubble_dns_errors_total)
                ));
            }
            l7_tiles.push((
                "DNS",
                format_rate_count(snapshot.hubble_dns_queries_per_sec),
                detail,
                if snapshot.hubble_dns_errors_total > 0.0 {
                    self.colors.status_error
                } else {
                    self.colors.status_info
                },
            ));
        }
        if snapshot.hubble_http_requests_total > 0.0
            || snapshot.hubble_http_responses_total > 0.0
            || snapshot.hubble_http_errors_total > 0.0
        {
            let mut detail = format!(
                "{} requests",
                format_count(snapshot.hubble_http_requests_total)
            );
            if snapshot.hubble_http_responses_total > 0.0 {
                detail.push_str(&format!(
                    " · {} responses",
                    format_count(snapshot.hubble_http_responses_total)
                ));
            }
            if snapshot.hubble_http_errors_total > 0.0 {
                detail.push_str(&format!(
                    " · {} 5xx",
                    format_count(snapshot.hubble_http_errors_total)
                ));
            }
            l7_tiles.push((
                "HTTP",
                format_rate_count(snapshot.hubble_http_requests_per_sec),
                detail,
                if snapshot.hubble_http_errors_total > 0.0 {
                    self.colors.status_error
                } else {
                    self.colors.status_info
                },
            ));
        }
        if snapshot.hubble_icmp_total > 0.0 {
            l7_tiles.push((
                "ICMP",
                format_count(snapshot.hubble_icmp_total),
                "ICMP messages".to_string(),
                self.colors.status_info,
            ));
        }
        if snapshot.hubble_tcp_resets_total > 0.0 {
            l7_tiles.push((
                "TCP Resets",
                format_count(snapshot.hubble_tcp_resets_total),
                "Abnormal closures".to_string(),
                self.colors.status_warning,
            ));
        }
        if snapshot.hubble_lost_events_total > 0.0 {
            l7_tiles.push((
                "Lost Events",
                format_count(snapshot.hubble_lost_events_total),
                "Telemetry buffer drops".to_string(),
                self.colors.status_error,
            ));
        }
        for chunk in l7_tiles.chunks(4) {
            panel = panel.child(div().flex().items_stretch().w_full().gap_3().children(
                chunk.iter().map(|(title, value, detail, color)| {
                    self.render_ebpf_metric_card(title, value, detail, *color)
                }),
            ));
        }

        if !snapshot.hubble_top_ports.is_empty() {
            panel = panel.child(
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .gap_1p5()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(self.colors.text_secondary)
                            .child("Top Destination Ports"),
                    )
                    .children(snapshot.hubble_top_ports.iter().map(|entry| {
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .px_2()
                            .py_1p5()
                            .rounded_md()
                            .bg(Hsla::from(self.colors.bg_element).alpha(0.3))
                            .text_xs()
                            .child(
                                div()
                                    .text_color(self.colors.text_primary)
                                    .child(format!("{}/{}", entry.protocol, entry.port)),
                            )
                            .child(
                                div()
                                    .text_color(self.colors.text_muted)
                                    .child(format_count(entry.count)),
                            )
                    })),
            );
        }

        if !snapshot.drop_reasons.is_empty() {
            panel = panel.child(
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .gap_1p5()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(self.colors.text_secondary)
                            .child("Top drop reasons"),
                    )
                    .children(snapshot.drop_reasons.iter().map(|reason| {
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .px_2()
                            .py_1p5()
                            .rounded_md()
                            .bg(Hsla::from(self.colors.bg_element).alpha(0.3))
                            .text_xs()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_color(self.colors.text_primary)
                                    .child(reason.reason.clone()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_3()
                                    .child(
                                        div()
                                            .text_color(self.colors.status_error)
                                            .child(format!("{} drops", format_count(reason.count))),
                                    )
                                    .when(reason.bytes > 0.0, |row| {
                                        row.child(
                                            div()
                                                .text_color(self.colors.text_muted)
                                                .child(format_bytes(reason.bytes)),
                                        )
                                    }),
                            )
                    })),
            );
        }

        panel
    }

    fn render_ebpf_metric_card(
        &self,
        title: &str,
        value: &str,
        detail: &str,
        dot_color: Rgba,
    ) -> impl IntoElement {
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_1()
            .p_3()
            .rounded(px(8.0))
            .bg(self.colors.bg_panel)
            .border_1()
            .border_color(self.colors.border_subtle)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(icons::icon(
                        if dot_color == self.colors.status_ok {
                            icons::CHECK
                        } else if dot_color == self.colors.status_error {
                            icons::CLOSE
                        } else if dot_color == self.colors.status_warning {
                            icons::ALERT
                        } else {
                            icons::INFO
                        },
                        12.0,
                        dot_color,
                    ))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(self.colors.text_primary)
                            .child(title.to_string()),
                    ),
            )
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(self.colors.text_primary)
                    .child(value.to_string()),
            )
            .child(
                div()
                    .truncate()
                    .text_xs()
                    .text_color(self.colors.text_muted)
                    .child(detail.to_string()),
            )
    }

    fn render_database_health_row(
        &self,
        database: &crate::observability::DatabaseHealth,
    ) -> impl IntoElement {
        let p95 = database
            .p95_latency_ms
            .map(|ms| {
                if ms >= 1000.0 {
                    format!("{:.2}s", ms / 1000.0)
                } else {
                    format!("{ms:.0}ms")
                }
            })
            .unwrap_or_else(|| "—".to_string());

        div()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_2()
            .rounded_md()
            .bg(Hsla::from(self.colors.bg_element).alpha(0.3))
            .text_xs()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(self.colors.text_primary)
                    .child(database.service.clone()),
            )
            .child(
                div()
                    .w(px(110.0))
                    .truncate()
                    .text_color(self.colors.text_secondary)
                    .child(if database.namespace.is_empty() {
                        "—".to_string()
                    } else {
                        database.namespace.clone()
                    }),
            )
            .child(
                div()
                    .w(px(80.0))
                    .text_color(self.colors.text_secondary)
                    .child(format!("{:.2}", database.operation_rate)),
            )
            .child(
                div()
                    .w(px(90.0))
                    .text_color(self.colors.status_info)
                    .child(p95),
            )
    }

    fn render_service_health_row(
        &self,
        service: &crate::observability::ServiceHealth,
    ) -> impl IntoElement {
        let error_color = if service.error_rate_percent >= 5.0 {
            self.colors.status_error
        } else if service.error_rate_percent >= 1.0 {
            self.colors.status_warning
        } else {
            self.colors.status_ok
        };
        let p95 = service
            .p95_latency_ms
            .map(|ms| {
                if ms >= 1000.0 {
                    format!("{:.2}s", ms / 1000.0)
                } else {
                    format!("{ms:.0}ms")
                }
            })
            .unwrap_or_else(|| "—".to_string());

        div()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_2()
            .rounded_md()
            .bg(Hsla::from(self.colors.bg_element).alpha(0.3))
            .text_xs()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(self.colors.text_primary)
                    .child(service.service.clone()),
            )
            .child(
                div()
                    .w(px(110.0))
                    .truncate()
                    .text_color(self.colors.text_secondary)
                    .child(if service.namespace.is_empty() {
                        "—".to_string()
                    } else {
                        service.namespace.clone()
                    }),
            )
            .child(
                div()
                    .w(px(80.0))
                    .text_color(self.colors.text_secondary)
                    .child(format!("{:.2}", service.request_rate)),
            )
            .child(
                div()
                    .w(px(80.0))
                    .text_color(error_color)
                    .child(format!("{:.1}%", service.error_rate_percent)),
            )
            .child(
                div()
                    .w(px(90.0))
                    .text_color(self.colors.text_secondary)
                    .child(p95),
            )
    }

    fn render_telemetry_event_row(
        &self,
        event: &crate::observability::TelemetryEvent,
    ) -> impl IntoElement {
        let severity_color = match event.severity.as_str() {
            "ERROR" => self.colors.status_error,
            "WARN" => self.colors.status_warning,
            _ => self.colors.status_info,
        };
        let title = if event.name.is_empty() {
            event.service.clone()
        } else {
            format!("{} · {}", event.service, event.name)
        };
        let trace = event
            .trace_id
            .as_ref()
            .map(|trace| format!(" · trace {}", trace.chars().take(12).collect::<String>()))
            .unwrap_or_default();

        div()
            .flex()
            .flex_col()
            .gap_1()
            .py_1p5()
            .border_b_1()
            .border_color(Hsla::from(self.colors.border).alpha(0.35))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .min_w_0()
                            .child(icons::icon(
                                if severity_color == self.colors.status_error {
                                    icons::CLOSE
                                } else if severity_color == self.colors.status_warning {
                                    icons::ALERT
                                } else {
                                    icons::INFO
                                },
                                12.0,
                                severity_color,
                            ))
                            .child(
                                div()
                                    .truncate()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(self.colors.text_primary)
                                    .child(title),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(self.colors.text_muted)
                            .child(relative_time(event.timestamp_ms)),
                    ),
            )
            .child(
                div()
                    .pl(px(14.0))
                    .truncate()
                    .text_xs()
                    .text_color(self.colors.text_secondary)
                    .child(format!("{}{}", event.body, trace)),
            )
    }

    fn render_top_pods(&self) -> impl IntoElement {
        let cpu_bars = pod_bars(&self.pod_metrics, false);
        let memory_bars = pod_bars(&self.pod_metrics, true);

        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .p_5()
            .gap_4()
            .glass_card(self.glass_style, &self.colors)
            .child(self.render_panel_header(
                icons::POD,
                "Top Pods",
                if self.pod_metrics.is_empty() {
                    "Metrics unavailable"
                } else {
                    "Live CPU and memory by pod"
                },
            ))
            .child(self.render_bar_panel(
                "Top Pods · CPU",
                "pod-cpu-chart",
                cpu_bars,
                self.colors.accent,
                BarFormat::Cpu,
            ))
            .child(self.render_bar_panel(
                "Top Pods · Memory",
                "pod-memory-chart",
                memory_bars,
                self.colors.status_info,
                BarFormat::Memory,
            ))
    }

    fn render_node_usage(&self) -> impl IntoElement {
        let cpu_bars = node_bars(&self.node_metrics, false);
        let memory_bars = node_bars(&self.node_metrics, true);

        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .p_5()
            .gap_4()
            .glass_card(self.glass_style, &self.colors)
            .child(self.render_panel_header(
                icons::NODE,
                "Node Usage",
                if self.node_metrics.is_empty() {
                    "Metrics unavailable"
                } else {
                    "Share of allocatable capacity"
                },
            ))
            .child(self.render_bar_panel(
                "Nodes · CPU utilization",
                "node-cpu-chart",
                cpu_bars,
                self.colors.status_info,
                BarFormat::Percent,
            ))
            .child(self.render_bar_panel(
                "Nodes · Memory utilization",
                "node-memory-chart",
                memory_bars,
                self.colors.status_warning,
                BarFormat::Percent,
            ))
    }

    fn render_panel_header(
        &self,
        icon_path: &'static str,
        title: &str,
        subtitle: &str,
    ) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(icons::icon(icon_path, 16.0, self.colors.accent))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(self.colors.text_primary)
                            .child(title.to_string()),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(self.colors.text_muted)
                    .child(subtitle.to_string()),
            )
    }

    fn render_bar_panel(
        &self,
        title: &str,
        id: &'static str,
        bars: Vec<UsageBar>,
        color: Rgba,
        format: BarFormat,
    ) -> impl IntoElement {
        let mut chart_slot = div().h(px(172.0)).w_full().min_w_0();
        if bars.is_empty() {
            chart_slot = chart_slot.child(
                div()
                    .py_4()
                    .text_xs()
                    .text_color(self.colors.text_muted)
                    .child("No metrics reported"),
            );
        } else {
            let count = bars.len();
            let fill = Hsla::from(color);
            let chart = BarChart::new(bars)
                .id(id)
                .alignment(BarAlignment::Left)
                .band(|bar: &UsageBar| SharedString::from(bar.label.clone()))
                .value(|bar: &UsageBar| bar.value)
                .fill_gradient(move |_: &UsageBar, _, _| {
                    [
                        linear_color_stop(fill.alpha(0.5), 0.0),
                        linear_color_stop(fill, 1.0),
                    ]
                })
                .corner_radii(Corners::all(px(4.0)))
                .tooltip_title(|bar: &UsageBar| SharedString::from(bar.full_label.clone()))
                .tooltip_value(|bar: &UsageBar, _| SharedString::from(bar.tooltip.clone()))
                .label_axis(true)
                .value_axis(true)
                .value_tick_count(3)
                .value_tick_format(move |value| format_bar_value(value, format))
                .band_tick_count(count)
                .grid(false)
                .max_band_width(px(18.0))
                .padding_inner(0.42)
                .padding_outer(0.15);
            chart_slot = chart_slot.child(chart);
        }

        div()
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(self.colors.text_secondary)
                    .child(title.to_string()),
            )
            .child(chart_slot)
    }

    fn render_recent_events(&self) -> impl IntoElement {
        let mut panel = div()
            .flex()
            .flex_col()
            .w_full()
            .p_5()
            .gap_3()
            .glass_card(self.glass_style, &self.colors)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(icons::icon(icons::EVENT, 16.0, self.colors.accent))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(self.colors.text_primary)
                            .child("Recent Cluster Events"),
                    ),
            );

        if let Some(error) = self
            .overview
            .as_ref()
            .and_then(|overview| overview.events_error.as_ref())
        {
            panel = panel.child(self.render_empty_state(&format!("Events unavailable: {error}")));
        } else if self.is_loading && self.overview.is_none() {
            panel = panel.child(self.render_empty_state("Loading events…"));
        } else if let Some(overview) = &self.overview {
            if overview.recent_events.is_empty() {
                panel = panel.child(self.render_empty_state("No recent cluster events"));
            } else {
                for event in &overview.recent_events {
                    panel = panel.child(self.render_event_row(event));
                }
            }
        } else {
            panel = panel.child(self.render_empty_state("No event data"));
        }

        panel
    }

    fn render_empty_state(&self, message: &str) -> impl IntoElement {
        div()
            .py_4()
            .text_xs()
            .text_color(self.colors.text_muted)
            .child(message.to_string())
    }

    fn render_event_row(&self, event: &ClusterEvent) -> impl IntoElement {
        let color = if event.event_type == "Warning" {
            self.colors.status_warning
        } else {
            self.colors.status_info
        };
        let title = if event.object_name.is_empty() {
            event.reason.clone()
        } else {
            format!("{} · {}", event.reason, event.object_name)
        };

        div()
            .flex()
            .flex_col()
            .gap_1()
            .py_2()
            .border_b_1()
            .border_color(Hsla::from(self.colors.border).alpha(0.5))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2p5()
                            .child(icons::icon(
                                if color == self.colors.status_error {
                                    icons::CLOSE
                                } else if color == self.colors.status_warning {
                                    icons::ALERT
                                } else {
                                    icons::INFO
                                },
                                12.0,
                                color,
                            ))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(self.colors.text_primary)
                                    .child(title),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(self.colors.text_muted)
                            .child(event.age.clone()),
                    ),
            )
            .child(
                div()
                    .pl(px(15.0))
                    .text_xs()
                    .text_color(self.colors.text_secondary)
                    .child(event.message.clone()),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{
        format_bar_value, format_bytes, format_count, format_percent, format_rate_bytes,
        format_rate_count, format_window, node_bars, percentage, pod_bars, relative_age_label,
        shorten_label, trend_points, BarFormat, PodMetric, UsageSample,
    };
    use crate::kubernetes::ClusterOverview;

    fn pod(namespace: &str, name: &str, cpu: u64, memory: u64) -> PodMetric {
        PodMetric {
            name: name.to_string(),
            namespace: namespace.to_string(),
            cpu_millicores: cpu,
            memory_bytes: memory,
            ..Default::default()
        }
    }

    #[test]
    fn percentage_handles_zero_total_and_clamps() {
        assert_eq!(percentage(0, 0), 0.0);
        assert_eq!(percentage(1, 2), 50.0);
        assert_eq!(percentage(5, 4), 100.0);
    }

    #[test]
    fn shorten_label_keeps_short_and_truncates_long_names() {
        assert_eq!(shorten_label("pod", 10), "pod");
        let long = shorten_label("very-long-namespace/very-long-pod-name", 12);
        assert_eq!(long.chars().count(), 12);
        assert!(long.ends_with('…'));
    }

    #[test]
    fn pod_bars_sort_by_cpu_or_memory_and_cap_rows() {
        let metrics = vec![
            pod("default", "cpu-heavy", 900, 10),
            pod("default", "memory-heavy", 20, 500),
            pod("default", "middle", 400, 300),
            pod("default", "small", 1, 1),
        ];
        let cpu = pod_bars(&metrics, false);
        assert_eq!(cpu[0].full_label, "default/cpu-heavy");
        let memory = pod_bars(&metrics, true);
        assert_eq!(memory[0].full_label, "default/memory-heavy");
        assert!(memory[0].value > memory[1].value);
        assert!(memory.len() <= 6);
    }

    #[test]
    fn node_bars_report_utilization_percentage() {
        let nodes = vec![crate::kubernetes::admin::NodeMetric {
            name: "node-a".into(),
            cpu_millicores: 1500,
            memory_bytes: 2 * 1024 * 1024 * 1024,
            cpu_capacity_millicores: 4000,
            memory_capacity_bytes: 8 * 1024 * 1024 * 1024,
        }];
        let cpu = node_bars(&nodes, false);
        assert!((cpu[0].value - 37.5).abs() < 0.01);
        assert!(cpu[0].tooltip.starts_with("38%"));
        let memory = node_bars(&nodes, true);
        assert!((memory[0].value - 25.0).abs() < 0.01);
    }

    #[test]
    fn ebpf_metric_formatters_cover_rates_and_percentages() {
        assert_eq!(format_count(0.0), "0");
        assert_eq!(format_count(4.2), "4.20");
        assert_eq!(format_count(1500.0), "1.5k");
        assert_eq!(format_count(2_500_000.0), "2.50M");
        assert_eq!(format_rate_count(Some(120.0)), "120/s");
        assert_eq!(format_rate_count(None), "—");
        assert_eq!(format_rate_bytes(Some(2048.0)), "2 KiB/s");
        assert_eq!(format_bytes(512.0), "512 B");
        assert_eq!(format_percent(Some(0.0)), "0.00%");
        assert_eq!(format_percent(Some(0.002)), "<0.01%");
        assert_eq!(format_percent(Some(8.0)), "8.00%");
        assert_eq!(format_percent(None), "—");
    }

    #[test]
    fn bar_values_format_by_metric() {
        assert_eq!(format_bar_value(250.0, BarFormat::Cpu), "250m");
        assert_eq!(format_bar_value(2048.0, BarFormat::Memory), "2 KiB");
        assert_eq!(format_bar_value(42.4, BarFormat::Percent), "42%");
    }

    fn overview() -> ClusterOverview {
        ClusterOverview {
            total_nodes: 1,
            ready_nodes: 1,
            total_pods: 2,
            running_pods: 2,
            ready_pods: 2,
            total_containers: 2,
            ready_containers: 2,
            restart_count: 0,
            restarting_pods: 0,
            namespace_count: 1,
            cpu_capacity_millicores: 4000,
            memory_capacity_bytes: 8 * 1024 * 1024 * 1024,
            recent_events: Vec::new(),
            events_error: None,
        }
    }

    #[test]
    fn usage_sample_captures_utilization_and_skips_missing_data() {
        let nodes = vec![crate::kubernetes::admin::NodeMetric {
            name: "node-a".into(),
            cpu_millicores: 1000,
            memory_bytes: 2 * 1024 * 1024 * 1024,
            cpu_capacity_millicores: 4000,
            memory_capacity_bytes: 8 * 1024 * 1024 * 1024,
        }];
        let sample = UsageSample::capture(1_000, &overview(), &nodes).unwrap();
        assert!((sample.cpu_percent - 25.0).abs() < 0.01);
        assert!((sample.memory_percent - 25.0).abs() < 0.01);
        assert_eq!(sample.timestamp_ms, 1_000);
        assert!(UsageSample::capture(2_000, &overview(), &[]).is_none());
        let mut no_capacity = overview();
        no_capacity.cpu_capacity_millicores = 0;
        assert!(UsageSample::capture(3_000, &no_capacity, &nodes).is_none());
    }

    #[test]
    fn trend_points_label_relative_ages() {
        let samples = vec![
            UsageSample {
                timestamp_ms: 6_000,
                cpu_percent: 10.0,
                memory_percent: 20.0,
            },
            UsageSample {
                timestamp_ms: 56_000,
                cpu_percent: 15.0,
                memory_percent: 25.0,
            },
            UsageSample {
                timestamp_ms: 66_000,
                cpu_percent: 20.0,
                memory_percent: 30.0,
            },
        ];
        let points = trend_points(&samples, 66_000);
        assert_eq!(points[0].label.as_ref(), "-1m");
        assert_eq!(points[1].label.as_ref(), "-10s");
        assert_eq!(points[2].label.as_ref(), "now");
        assert_eq!(points[0].tooltip_time.as_ref(), "1m ago");
        assert_eq!(points[2].tooltip_time.as_ref(), "now");
        assert_eq!(points[2].cpu, 20.0);
        assert_eq!(points[2].memory, 30.0);
        assert_eq!(relative_age_label(3_370_000), "-56m");
        assert_eq!(relative_age_label(7_200_000), "-2h");
        assert_eq!(format_window(65_000), "1m");
        assert_eq!(format_window(42_000), "42s");
    }
}

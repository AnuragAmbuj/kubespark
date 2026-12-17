use crate::kubernetes::admin::{format_cpu, format_memory, NodeMetric, PodMetric};
use crate::kubernetes::{ClusterEvent, ClusterOverview};
use crate::theme::ThemeColors;
use crate::ui::glass::{GlassExt, GlassStyle};
use gpui::component::chart::{BarChart, PieChart};
use gpui::component::plot::shape::BarAlignment;
use gpui::*;

const MAX_CHART_ROWS: usize = 6;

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
}

impl DashboardView {
    pub fn new(
        glass_style: GlassStyle,
        colors: &ThemeColors,
        context_name: String,
        overview: Option<ClusterOverview>,
        is_loading: bool,
        pod_metrics: Vec<PodMetric>,
        node_metrics: Vec<NodeMetric>,
    ) -> Self {
        Self {
            glass_style,
            colors: colors.clone(),
            context_name,
            overview,
            is_loading,
            pod_metrics,
            node_metrics,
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
                "Nodes",
                &value(overview.map(|overview| overview.total_nodes)),
                &node_subtitle,
                self.colors.status_ok,
            ))
            .child(self.render_stat_card(
                "Pods",
                &value(overview.map(|overview| overview.total_pods)),
                &pod_subtitle,
                self.colors.status_ok,
            ))
            .child(self.render_stat_card(
                "Namespaces",
                &value(overview.map(|overview| overview.namespace_count)),
                &self.context_name,
                self.colors.accent,
            ))
            .child(self.render_stat_card(
                "Recent Events",
                &value(event_count),
                "Latest cluster activity",
                self.colors.status_info,
            ))
    }

    fn render_stat_card(
        &self,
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
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(self.colors.text_muted)
                            .child(title.to_string()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .min_w_0()
                            .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(status_color))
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
                let percent = percentage(ov.running_pods as u64, ov.total_pods as u64);
                let mut slices = vec![GaugeSlice {
                    label: "Running",
                    value: percent,
                    color: Hsla::from(self.colors.status_ok),
                }];
                let other = 100.0 - percent;
                if other > 0.0 {
                    slices.push(GaugeSlice {
                        label: "Not running",
                        value: other,
                        color: Hsla::from(self.colors.status_warning),
                    });
                }
                (
                    Some(percent),
                    format!("{} of {} running", ov.running_pods, ov.total_pods),
                    slices,
                    true,
                )
            }
            Some(ov) => (
                None,
                format!("0 of {} running", ov.total_pods),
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
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(self.colors.text_primary)
                                    .child("Cluster Health"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div().w(px(6.0)).h(px(6.0)).rounded_full().bg(status_color),
                                    )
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
                    )),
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

    fn render_panel_header(&self, title: &str, subtitle: &str) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(self.colors.text_primary)
                    .child(title.to_string()),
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
                .fill(move |_: &UsageBar, _, _, _| fill)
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
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(self.colors.text_primary)
                    .child("Recent Cluster Events"),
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
                            .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(color))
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
        format_bar_value, node_bars, percentage, pod_bars, shorten_label, BarFormat, PodMetric,
    };

    fn pod(namespace: &str, name: &str, cpu: u64, memory: u64) -> PodMetric {
        PodMetric {
            name: name.to_string(),
            namespace: namespace.to_string(),
            cpu_millicores: cpu,
            memory_bytes: memory,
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
    fn bar_values_format_by_metric() {
        assert_eq!(format_bar_value(250.0, BarFormat::Cpu), "250m");
        assert_eq!(format_bar_value(2048.0, BarFormat::Memory), "2 KiB");
        assert_eq!(format_bar_value(42.4, BarFormat::Percent), "42%");
    }
}

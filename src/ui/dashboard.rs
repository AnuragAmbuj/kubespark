use crate::kubernetes::admin::{format_cpu, format_memory, NodeMetric, PodMetric};
use crate::kubernetes::{ClusterEvent, ClusterOverview};
use crate::theme::ThemeColors;
use crate::ui::glass::{GlassExt, GlassStyle};
use gpui::*;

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
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .w_full()
                            .gap_5()
                            .child(self.render_cluster_status())
                            .child(self.render_recent_events()),
                    )
                    .child(self.render_usage()),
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
                            .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(status_color))
                            .child(
                                div()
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

    fn render_cluster_status(&self) -> impl IntoElement {
        let (status, detail) = if self.is_loading && self.overview.is_none() {
            ("Loading cluster data…", "Querying the Kubernetes API")
        } else if self.overview.is_some() {
            (
                "Kubernetes API connected",
                "Counts and events come from the current context",
            )
        } else {
            (
                "Cluster data unavailable",
                "Check the connection and RBAC permissions",
            )
        };

        div()
            .flex_1()
            .flex()
            .flex_col()
            .p_5()
            .gap_4()
            .glass_card(self.glass_style, &self.colors)
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(self.colors.text_primary)
                    .child("Cluster Overview"),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(self.colors.text_primary)
                            .child(status),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(self.colors.text_secondary)
                            .child(detail),
                    ),
            )
            .child(
                div()
                    .pt_2()
                    .border_t_1()
                    .border_color(self.colors.border)
                    .text_xs()
                    .text_color(self.colors.text_muted)
                    .child(if self.pod_metrics.is_empty() {
                        "metrics-server is not reporting usage for this cluster.".to_string()
                    } else {
                        format!(
                            "Live usage from metrics-server for {} pods and {} nodes.",
                            self.pod_metrics.len(),
                            self.node_metrics.len()
                        )
                    }),
            )
    }

    fn render_usage(&self) -> impl IntoElement {
        let pods: Vec<(String, u64, u64)> = self
            .pod_metrics
            .iter()
            .take(6)
            .map(|metric| {
                (
                    if metric.namespace.is_empty() {
                        metric.name.clone()
                    } else {
                        format!("{}/{}", metric.namespace, metric.name)
                    },
                    metric.cpu_millicores,
                    metric.memory_bytes,
                )
            })
            .collect();
        let nodes: Vec<(String, u64, u64)> = self
            .node_metrics
            .iter()
            .take(6)
            .map(|metric| {
                (
                    metric.name.clone(),
                    metric.cpu_millicores,
                    metric.memory_bytes,
                )
            })
            .collect();

        div()
            .flex()
            .items_start()
            .w_full()
            .gap_5()
            .child(self.render_usage_panel("Top Pods by CPU", &pods))
            .child(self.render_usage_panel("Top Nodes by CPU", &nodes))
    }

    fn render_usage_panel(&self, title: &str, rows: &[(String, u64, u64)]) -> impl IntoElement {
        let mut panel = div()
            .flex_1()
            .flex()
            .flex_col()
            .p_5()
            .gap_3()
            .glass_card(self.glass_style, &self.colors)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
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
                            .child("CPU · Memory"),
                    ),
            );

        if rows.is_empty() {
            panel = panel.child(
                div()
                    .py_4()
                    .text_xs()
                    .text_color(self.colors.text_muted)
                    .child("No metrics reported"),
            );
            return panel;
        }

        let max_cpu = rows
            .iter()
            .map(|(_, cpu, _)| *cpu)
            .max()
            .unwrap_or(0)
            .max(1);

        for (name, cpu, memory) in rows {
            let ratio = (*cpu as f32 / max_cpu as f32).clamp(0.04, 1.0);
            panel = panel.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .py_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(self.colors.text_primary)
                                    .child(name.clone()),
                            )
                            .child(div().text_xs().text_color(self.colors.text_muted).child(
                                format!("{} · {}", format_cpu(*cpu), format_memory(*memory)),
                            )),
                    )
                    .child(
                        div()
                            .h(px(4.0))
                            .w_full()
                            .rounded_full()
                            .bg(self.colors.bg_element)
                            .child(
                                div()
                                    .h(px(4.0))
                                    .rounded_full()
                                    .bg(self.colors.accent)
                                    .w(relative(ratio)),
                            ),
                    ),
            );
        }

        panel
    }

    fn render_recent_events(&self) -> impl IntoElement {
        let mut panel = div()
            .flex_1()
            .flex()
            .flex_col()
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

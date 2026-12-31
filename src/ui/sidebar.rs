use crate::core::capabilities::ClusterCapabilities;
use crate::kubernetes::{ClusterProvider, ContextInfo, ResourceKind};
use crate::settings::AppearanceSettings;
use crate::theme::{ThemeColors, ThemeExt};
use crate::ui::components::TooltipExt;
use crate::ui::glass::{GlassExt, GlassStyle};
use crate::ui::icons;
use crate::ui::ActiveView;
use gpui::component::menu::{ContextMenuExt, PopupMenuItem};
use gpui::prelude::*;
use gpui::*;

/// Sidebar customization events sent back to the app for persistence.
#[derive(Clone, Debug)]
pub enum SidebarPref {
    ToggleGroup(String),
    ToggleHidden(String),
    ShowAllHidden,
    Reorder(Vec<String>),
}

pub struct Sidebar;

impl Sidebar {
    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::new_ret_no_self)]
    pub fn new(
        glass_style: GlassStyle,
        settings: &AppearanceSettings,
        active_view: &ActiveView,
        capabilities: ClusterCapabilities,
        is_collapsed: bool,
        current_context: String,
        available_contexts: Vec<ContextInfo>,
        pinned_contexts: Vec<String>,
        pinned_namespaces: Vec<String>,
        collapsed_groups: Vec<String>,
        hidden_items: Vec<String>,
        item_order: Vec<String>,
        on_pref: impl Fn(SidebarPref, &mut Window, &mut App) + 'static + Clone,
        show_context_menu: bool,
        connection_color: Rgba,
        connection_label: String,
        auth_status: Option<(String, bool)>,
        on_refresh: impl Fn(&mut Window, &mut App) + 'static + Clone,
        _on_open_settings: impl Fn(&mut Window, &mut App) + 'static + Clone,
        on_select: impl Fn(ActiveView, &mut Window, &mut App) + 'static + Clone,
        on_open_catalog: impl Fn(&mut Window, &mut App) + 'static + Clone,
        on_toggle_context_menu: impl Fn(&mut Window, &mut App) + 'static + Clone,
        on_switch_context: impl Fn(String, &mut Window, &mut App) + 'static + Clone,
        on_connect_cluster: impl Fn(&mut Window, &mut App) + 'static + Clone,
        on_toggle_pin_context: impl Fn(String, &mut Window, &mut App) + 'static + Clone,
        on_toggle_pin_namespace: impl Fn(String, &mut Window, &mut App) + 'static + Clone,
        on_select_namespace: impl Fn(Option<String>, &mut Window, &mut App) + 'static + Clone,
    ) -> impl IntoElement {
        let colors = settings.theme.colors();
        let show_icons = settings.show_sidebar_icons;
        let active_view = active_view.clone();

        // Rows live in their own column inside the scroll container. GPUI's
        // default flex_shrink is 1, so the column must opt out of shrinking or
        // the navigation would squash to fit instead of scrolling.
        let mut items = div().flex().flex_col().w_full().flex_none().gap_3();

        if !is_collapsed {
            items = items.child(Self::render_context_picker(
                current_context,
                available_contexts,
                pinned_contexts,
                show_context_menu,
                connection_color,
                on_toggle_context_menu,
                on_switch_context,
                on_connect_cluster,
                on_toggle_pin_context,
                glass_style,
                &colors,
            ));
            if let Some((label, warning)) = auth_status {
                items = items.child(
                    div()
                        .px_2p5()
                        .py_1()
                        .rounded_md()
                        .bg(if warning {
                            Hsla::from(colors.status_warning).alpha(0.14)
                        } else {
                            Hsla::from(colors.bg_element).alpha(0.4)
                        })
                        .text_xs()
                        .text_color(if warning {
                            colors.status_warning
                        } else {
                            colors.text_muted
                        })
                        .child(label),
                );
            }
        }

        // Overview item
        let is_dashboard = matches!(active_view, ActiveView::Dashboard);
        let on_dash = on_select.clone();
        items = items.child(Self::render_row(
            "nav-dashboard",
            "Cluster Overview",
            "Health gauges, usage trends and live cluster activity",
            icons::DASHBOARD,
            is_dashboard,
            is_collapsed,
            show_icons,
            None,
            None,
            None,
            on_pref.clone(),
            move |_, win, app| on_dash(ActiveView::Dashboard, win, app),
            &colors,
        ));

        items = items.child(Self::render_row(
            "nav-api-catalog",
            "API Catalog",
            "Browse and create supported cluster resources",
            icons::CATALOG,
            false,
            is_collapsed,
            show_icons,
            None,
            None,
            None,
            on_pref.clone(),
            move |_, win, app| on_open_catalog(win, app),
            &colors,
        ));

        if !is_collapsed && !pinned_namespaces.is_empty() {
            items = items.child(
                div()
                    .px_2p5()
                    .pt_2()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.text_muted)
                    .child("Pinned Namespaces"),
            );
            let mut pinned_group = div().flex().flex_col().gap_0p5();
            for namespace in &pinned_namespaces {
                let target = namespace.clone();
                let on_select_ns = on_select_namespace.clone();
                let unpin_name = namespace.clone();
                let on_unpin = on_toggle_pin_namespace.clone();
                pinned_group = pinned_group.child(
                    div()
                        .id(SharedString::from(format!("pinned-ns-{}", namespace)))
                        .role(Role::Button)
                        .aria_label(format!("Namespace {namespace}"))
                        .flex()
                        .items_center()
                        .justify_between()
                        .h(px(28.0))
                        .px_2p5()
                        .rounded_md()
                        .cursor(CursorStyle::PointingHand)
                        .text_sm()
                        .text_color(colors.text_secondary)
                        .hover({
                            let hover_bg = colors.bg_element_hover;
                            let hover_fg = colors.text_primary;
                            move |s| s.bg(hover_bg).text_color(hover_fg)
                        })
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(icons::icon(icons::NAMESPACE, 14.0, colors.text_muted))
                                .child(namespace.clone()),
                        )
                        .on_click(move |_, win, app| {
                            on_select_ns(Some(target.clone()), win, app);
                        })
                        .child(
                            div()
                                .id(SharedString::from(format!("unpin-ns-{}", namespace)))
                                .role(Role::Button)
                                .aria_label(format!("Unpin namespace {namespace}"))
                                .flex()
                                .items_center()
                                .px_1()
                                .cursor(CursorStyle::PointingHand)
                                .on_click(move |_, win, app| {
                                    app.stop_propagation();
                                    on_unpin(unpin_name.clone(), win, app);
                                })
                                .child(icons::icon(
                                    icons::STAR_FILLED,
                                    12.0,
                                    colors.status_warning,
                                )),
                        ),
                );
            }
            items = items.child(pinned_group);
        }

        let extension_rows: Vec<(
            ActiveView,
            &'static str,
            &'static str,
            &'static str,
            &'static str,
        )> = vec![
            (
                ActiveView::Accelerators,
                "Accelerators",
                "GPU/MIG allocation, DCGM telemetry, idle waste and DRA claims",
                icons::ACCELERATORS,
                "nav-ext-accelerators",
            ),
            (
                ActiveView::Inference,
                "Inference",
                "vLLM, SGLang, Triton and inference CRDs with live telemetry",
                icons::INFERENCE,
                "nav-ext-inference",
            ),
        ];
        let mut extension_rows = extension_rows;
        if capabilities.intersects(
            ClusterCapabilities::KUEUE
                | ClusterCapabilities::VOLCANO
                | ClusterCapabilities::KUBEFLOW_TRAINING
                | ClusterCapabilities::JOBSET
                | ClusterCapabilities::KUBERAY,
        ) {
            extension_rows.push((
                ActiveView::Training,
                "Training",
                "Kueue/Volcano queues and grouped distributed training jobs",
                icons::TRAINING,
                "nav-ext-training",
            ));
        }
        if capabilities.intersects(ClusterCapabilities::CNPG | ClusterCapabilities::STRIMZI) {
            extension_rows.push((
                ActiveView::Data,
                "Data & Streaming",
                "CloudNativePG, Strimzi Kafka and Valkey/Redis workloads",
                icons::STORAGE,
                "nav-ext-data",
            ));
        }
        if capabilities.contains(ClusterCapabilities::KUBEVIRT) {
            extension_rows.push((
                ActiveView::VirtualMachines,
                "Virtual Machines",
                "KubeVirt VM lifecycle, serial console and VNC bridge",
                icons::VIRTUAL_MACHINE,
                "nav-ext-vms",
            ));
        }
        extension_rows.push((
            ActiveView::CiCd,
            "CI/CD",
            "Direct deploys, canary rollouts, repos, registries and runners",
            icons::DEPLOYMENT,
            "nav-ext-cicd",
        ));
        extension_rows.push((
            ActiveView::ObservabilityHub,
            "Observability",
            "Traces, metrics, logs, service map and loopback OTLP sink",
            icons::ACTIVITY,
            "nav-ext-obshub",
        ));
        extension_rows.push((
            ActiveView::AgentOps,
            "AgentOps",
            "Agent runs, tool-call waterfalls, token cost and guardrails",
            icons::TELEMETRY,
            "nav-ext-agentops",
        ));
        extension_rows.push((
            ActiveView::DataPipelines,
            "Data & MLOps",
            "Airflow/Dagster/Spark/Flink DAGs and model registry",
            icons::TRAINING,
            "nav-ext-mlops",
        ));
        extension_rows.push((
            ActiveView::LlmOps,
            "LLMOps",
            "Served models, LoRA adapters, eval suites and routing",
            icons::INFERENCE,
            "nav-ext-llmops",
        ));
        extension_rows.push((
            ActiveView::Plugins,
            "Plugins",
            "Local declarative manifests and stdio JSON-RPC CLI extensions",
            icons::CATALOG,
            "nav-ext-plugins",
        ));
        let group_expanded = |name: &str| !collapsed_groups.iter().any(|g| g == name);
        let ai_collapsed = !group_expanded("AI & Platform");
        if !is_collapsed {
            let pref_toggle = on_pref.clone();
            items = items.child(Self::render_group_header(
                "sidebar-group-ai",
                "AI & Platform",
                ai_collapsed,
                &colors,
                move |_, win, app| {
                    pref_toggle(
                        SidebarPref::ToggleGroup("AI & Platform".to_string()),
                        win,
                        app,
                    );
                },
            ));
        }
        if !ai_collapsed || is_collapsed {
            extension_rows.retain(|(_, _, _, _, id)| !hidden_items.iter().any(|h| h == id));
            let order_pos = |id: &str| {
                item_order
                    .iter()
                    .position(|x| x == id)
                    .unwrap_or(usize::MAX)
            };
            extension_rows.sort_by_key(|(_, _, _, _, id)| order_pos(id));
            let ext_ids: Vec<String> = extension_rows
                .iter()
                .map(|(_, _, _, _, id)| (*id).to_string())
                .collect();
            let mut ext_group = div().flex().flex_col().gap_0p5();
            for (view, label, description, icon, id) in extension_rows {
                let is_active = matches!(
                    (&view, &active_view),
                    (ActiveView::Accelerators, ActiveView::Accelerators)
                        | (ActiveView::Inference, ActiveView::Inference)
                        | (ActiveView::Training, ActiveView::Training)
                        | (ActiveView::Data, ActiveView::Data)
                        | (ActiveView::VirtualMachines, ActiveView::VirtualMachines)
                        | (ActiveView::CiCd, ActiveView::CiCd)
                        | (ActiveView::ObservabilityHub, ActiveView::ObservabilityHub)
                        | (ActiveView::AgentOps, ActiveView::AgentOps)
                        | (ActiveView::DataPipelines, ActiveView::DataPipelines)
                        | (ActiveView::LlmOps, ActiveView::LlmOps)
                        | (ActiveView::Plugins, ActiveView::Plugins)
                );
                let on_click = on_select.clone();
                let view_clone = view.clone();
                ext_group = ext_group.child(Self::render_row(
                    id,
                    label,
                    description,
                    icon,
                    is_active,
                    is_collapsed,
                    show_icons,
                    Some(colors.status_info),
                    Some(ext_ids.clone()),
                    None,
                    on_pref.clone(),
                    move |_, win, app| on_click(view_clone.clone(), win, app),
                    &colors,
                ));
            }
            items = items.child(ext_group);
        }

        // Resource groups (Apple HIG 2-level hierarchy)
        for (group_name, kinds) in Self::resource_groups() {
            let group_collapsed = !group_expanded(group_name);
            if !is_collapsed {
                let pref_toggle = on_pref.clone();
                let group_owned = group_name.to_string();
                items = items.child(Self::render_group_header(
                    SharedString::from(format!("sidebar-group-{group_name}")),
                    group_name,
                    group_collapsed,
                    &colors,
                    move |_, win, app| {
                        pref_toggle(SidebarPref::ToggleGroup(group_owned.clone()), win, app);
                    },
                ));
            }
            if group_collapsed && !is_collapsed {
                continue;
            }
            let mut kinds: Vec<(ResourceKind, &'static str)> = kinds;
            kinds.retain(|(kind, _)| {
                let id = format!("nav-{}", kind.display_name());
                !hidden_items.iter().any(|h| h == &id)
            });
            let order_pos = |id: &str| {
                item_order
                    .iter()
                    .position(|x| x == id)
                    .unwrap_or(usize::MAX)
            };
            kinds.sort_by_key(|(kind, _)| order_pos(&format!("nav-{}", kind.display_name())));
            let group_ids: Vec<String> = kinds
                .iter()
                .map(|(kind, _)| format!("nav-{}", kind.display_name()))
                .collect();
            let mut group = div().flex().flex_col().gap_0p5();
            let tint = Self::group_tint(group_name, &colors);
            for (kind, icon_path) in kinds {
                let is_active = matches!(&active_view, ActiveView::Resources(k) if *k == kind);
                let on_click = on_select.clone();
                let k_clone = kind.clone();
                let label = kind.display_name().to_string();
                let description = Self::resource_description(&kind);
                group = group.child(Self::render_row(
                    SharedString::from(format!("nav-{}", label)),
                    label,
                    description,
                    icon_path,
                    is_active,
                    is_collapsed,
                    show_icons,
                    Some(tint),
                    Some(group_ids.clone()),
                    None,
                    on_pref.clone(),
                    move |_, win, app| on_click(ActiveView::Resources(k_clone.clone()), win, app),
                    &colors,
                ));
            }
            items = items.child(group);
        }
        if !is_collapsed && !hidden_items.is_empty() {
            let pref_restore = on_pref.clone();
            items = items.child(
                div()
                    .id("sidebar-restore-hidden")
                    .flex()
                    .items_center()
                    .gap_2()
                    .h(px(28.0))
                    .px_2p5()
                    .rounded_md()
                    .cursor(CursorStyle::PointingHand)
                    .text_xs()
                    .text_color(colors.text_muted)
                    .hover({
                        let hover_bg = colors.bg_element_hover;
                        move |style| style.bg(hover_bg)
                    })
                    .on_click(move |_, win, app| {
                        pref_restore(SidebarPref::ShowAllHidden, win, app);
                    })
                    .child(icons::icon(icons::PLUS, 12.0, colors.text_muted))
                    .child(format!(
                        "Show {} hidden item{}",
                        hidden_items.len(),
                        if hidden_items.len() == 1 { "" } else { "s" }
                    )),
            );
        }

        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .glass_sidebar(glass_style, &colors)
            .child(
                div()
                    .id("resource-sidebar-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .px_2p5()
                    .pt_2()
                    .pb_5()
                    .child(items),
            )
            .child(Self::render_footer(
                is_collapsed,
                connection_color,
                connection_label,
                on_refresh,
                &colors,
            ))
    }

    fn render_footer(
        is_collapsed: bool,
        connection_color: Rgba,
        connection_label: String,
        on_refresh: impl Fn(&mut Window, &mut App) + 'static + Clone,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let mut footer = div()
            .flex()
            .w_full()
            .flex_none()
            .px_2p5()
            .pt_2p5()
            .pb_3()
            .border_t_1()
            .border_color(colors.border_subtle)
            .bg(Hsla::from(colors.bg_panel).alpha(0.35));

        if is_collapsed {
            footer = footer
                .flex_col()
                .items_center()
                .gap_1p5()
                .child(Self::render_connection_status(
                    &connection_label,
                    connection_color,
                    is_collapsed,
                    colors,
                ))
                .child(Self::render_footer_button(
                    "sidebar-footer-refresh",
                    "Refresh",
                    "Reload cluster resources and metrics (⌘R)",
                    icons::REFRESH,
                    true,
                    is_collapsed,
                    on_refresh,
                    colors,
                ));
        } else {
            footer =
                footer
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(Self::render_connection_status(
                        &connection_label,
                        connection_color,
                        is_collapsed,
                        colors,
                    ))
                    .child(div().flex().items_center().gap_1p5().child(
                        Self::render_footer_button(
                            "sidebar-footer-refresh",
                            "Refresh",
                            "Reload cluster resources and metrics (⌘R)",
                            icons::REFRESH,
                            true,
                            is_collapsed,
                            on_refresh,
                            colors,
                        ),
                    ));
        }

        footer
    }

    fn render_connection_status(
        connection_label: &str,
        connection_color: Rgba,
        is_collapsed: bool,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let mut status = div()
            .id("sidebar-footer-status")
            .aria_label(format!("Cluster API connection status: {connection_label}"))
            .flex()
            .items_center()
            .justify_center()
            .gap_2()
            .h(px(26.0))
            .tooltip_content(
                connection_label.to_string(),
                "Cluster API connection status",
                colors,
            );
        if is_collapsed {
            status = status.w(px(26.0)).rounded(px(6.0)).child(icons::icon(
                icons::CHECK,
                14.0,
                connection_color,
            ));
        } else {
            status = status
                .px_1p5()
                .rounded(px(6.0))
                .child(icons::icon(
                    if connection_label == "Connected" {
                        icons::CHECK
                    } else {
                        icons::ACTIVITY
                    },
                    12.0,
                    connection_color,
                ))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_secondary)
                        .truncate()
                        .child(connection_label.to_string()),
                );
        }
        status
    }

    #[allow(clippy::too_many_arguments)]
    fn render_footer_button(
        id: &'static str,
        title: &'static str,
        description: &'static str,
        icon_path: &'static str,
        emphasised: bool,
        is_collapsed: bool,
        on_click: impl Fn(&mut Window, &mut App) + 'static,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let hover_bg = colors.bg_element_hover;
        let button = div()
            .id(id)
            .role(Role::Button)
            .aria_label(title)
            .flex()
            .items_center()
            .justify_center()
            .w(if is_collapsed { px(34.0) } else { px(30.0) })
            .h(px(28.0))
            .rounded_md()
            .cursor(CursorStyle::PointingHand)
            .bg(Hsla::from(colors.bg_element).alpha(if emphasised { 0.75 } else { 0.45 }))
            .hover(move |style| style.bg(hover_bg))
            .on_click(move |_, win, app| on_click(win, app))
            .child(icons::icon(
                icon_path,
                14.0,
                if emphasised {
                    colors.accent
                } else {
                    colors.text_secondary
                },
            ));
        button.tooltip_content(title, description, colors)
    }

    #[allow(clippy::too_many_arguments)]
    fn render_context_picker(
        current_context: String,
        mut available_contexts: Vec<ContextInfo>,
        pinned_contexts: Vec<String>,
        show_menu: bool,
        connection_color: Rgba,
        on_toggle: impl Fn(&mut Window, &mut App) + 'static + Clone,
        on_switch: impl Fn(String, &mut Window, &mut App) + 'static + Clone,
        on_connect: impl Fn(&mut Window, &mut App) + 'static + Clone,
        on_toggle_pin: impl Fn(String, &mut Window, &mut App) + 'static + Clone,
        glass_style: GlassStyle,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        available_contexts.sort_by_key(|context| {
            let pinned = pinned_contexts
                .iter()
                .position(|name| name == &context.name);
            (pinned.is_none(), pinned.unwrap_or(usize::MAX))
        });
        let current_provider = available_contexts
            .iter()
            .find(|context| context.name == current_context)
            .map(|context| context.provider);
        let mut container = div().flex().flex_col().gap_1().relative();

        container = container.child(
            div()
                .id("context-picker")
                .flex()
                .items_center()
                .justify_between()
                .h(px(28.0))
                .px_2p5()
                .rounded(px(6.0))
                .bg(colors.bg_element)
                .border_1()
                .border_color(colors.border_subtle)
                .cursor(CursorStyle::PointingHand)
                .hover({
                    let hover_bg = colors.bg_element_hover;
                    move |s| s.bg(hover_bg)
                })
                .on_click(move |_, win, app| on_toggle(win, app))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .when_some(current_provider, |el, provider| {
                            el.child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(provider_badge_color(provider, colors))
                                    .child(provider.short_label()),
                            )
                        })
                        .when(current_provider.is_none(), |el| {
                            el.child(icons::icon(icons::CLOUD, 12.0, connection_color))
                        })
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors.text_primary)
                                .child(current_context.clone()),
                        ),
                )
                .child(icons::icon(
                    if show_menu {
                        icons::CHEVRON_UP
                    } else {
                        icons::CHEVRON_DOWN
                    },
                    12.0,
                    colors.text_muted,
                )),
        );

        if show_menu {
            let mut menu = div()
                .flex()
                .flex_col()
                .p_1()
                .gap_0p5()
                .bg(glass_style.apply_to_popover(colors.bg_panel.into()))
                .border_1()
                .border_color(colors.border_subtle)
                .rounded(px(8.0))
                .shadow_md();

            for ctx in available_contexts {
                let is_current = ctx.name == current_context;
                let is_pinned = pinned_contexts.iter().any(|name| name == &ctx.name);
                let ctx_name = ctx.name.clone();
                let provider = ctx.provider;
                let tooltip = context_tooltip(&ctx);
                let on_sw = on_switch.clone();
                let pin_name = ctx.name.clone();
                let on_pin = on_toggle_pin.clone();
                menu = menu.child(
                    div()
                        .id(SharedString::from(format!("ctx-{}", ctx.name)))
                        .flex()
                        .items_center()
                        .gap_1()
                        .h(px(26.0))
                        .px_2()
                        .rounded_md()
                        .text_xs()
                        .cursor(CursorStyle::PointingHand)
                        .when(is_current, |el| el.bg(colors.bg_element))
                        .text_color(if is_current {
                            colors.text_primary
                        } else {
                            colors.text_secondary
                        })
                        .hover({
                            let hover_bg = colors.bg_element_hover;
                            move |s| s.bg(hover_bg)
                        })
                        .on_click(move |_, win, app| on_sw(ctx_name.clone(), win, app))
                        .child(
                            div()
                                .w(px(35.0))
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(provider_badge_color(provider, colors))
                                .child(provider.short_label()),
                        )
                        .child(div().flex_1().min_w_0().truncate().child(ctx.name.clone()))
                        .child(
                            div()
                                .id(SharedString::from(format!("pin-ctx-{}", ctx.name)))
                                .flex()
                                .items_center()
                                .px_1()
                                .cursor(CursorStyle::PointingHand)
                                .on_click(move |_, win, app| {
                                    app.stop_propagation();
                                    on_pin(pin_name.clone(), win, app);
                                })
                                .child(icons::icon(
                                    if is_pinned {
                                        icons::STAR_FILLED
                                    } else {
                                        icons::STAR
                                    },
                                    13.0,
                                    if is_pinned {
                                        colors.status_warning
                                    } else {
                                        colors.text_muted
                                    },
                                )),
                        )
                        .tooltip_content(ctx.provider.display_name(), tooltip, colors),
                );
            }
            let on_connect = on_connect.clone();
            menu = menu.child(
                div()
                    .mt_1()
                    .pt_1()
                    .border_t_1()
                    .border_color(colors.border_subtle)
                    .child(
                        div()
                            .id("context-connect-cluster")
                            .flex()
                            .items_center()
                            .gap_2()
                            .h(px(28.0))
                            .px_2()
                            .rounded_md()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors.accent)
                            .cursor(CursorStyle::PointingHand)
                            .hover({
                                let hover = colors.bg_element_hover;
                                move |s| s.bg(hover)
                            })
                            .on_click(move |_, win, app| on_connect(win, app))
                            .child(icons::icon(icons::PLUS, 12.0, colors.accent))
                            .child("Connect cluster…"),
                    ),
            );
            container = container.child(menu);
        }

        container
    }

    fn render_group_header(
        id: impl Into<SharedString>,
        label: &'static str,
        collapsed: bool,
        colors: &ThemeColors,
        on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> impl IntoElement {
        div()
            .id(id.into())
            .role(Role::Button)
            .aria_label(format!("Toggle {label} section"))
            .flex()
            .items_center()
            .gap_1()
            .h(px(24.0))
            .px_2p5()
            .pt_1()
            .rounded_md()
            .cursor(CursorStyle::PointingHand)
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.text_muted)
            .hover({
                let hover_fg = colors.text_secondary;
                move |style| style.text_color(hover_fg)
            })
            .on_click(on_toggle)
            .child(icons::icon(
                if collapsed {
                    icons::CHEVRON_RIGHT
                } else {
                    icons::CHEVRON_DOWN
                },
                10.0,
                colors.text_muted,
            ))
            .child(label)
    }

    #[allow(clippy::too_many_arguments)]
    fn render_row(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        description: impl Into<SharedString>,
        icon_path: &'static str,
        is_active: bool,
        is_collapsed: bool,
        show_icons: bool,
        icon_tint: Option<Rgba>,
        order_group: Option<Vec<String>>,
        _unused: Option<()>,
        on_pref: impl Fn(SidebarPref, &mut Window, &mut App) + 'static + Clone + 'static,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        colors: &ThemeColors,
    ) -> AnyElement {
        let id: SharedString = id.into();
        let id_string = id.to_string();
        let label = label.into();
        let description = description.into();
        let mut item = div()
            .id(id)
            .role(Role::Button)
            .aria_label(label.to_string())
            .when(is_active, |el| el.aria_selected(true))
            .flex()
            .items_center()
            .when(is_collapsed, |el| el.justify_center())
            .when(!is_collapsed, |el| el.gap_2p5().px_2p5())
            .h(px(28.0))
            .rounded_md()
            .cursor(CursorStyle::PointingHand)
            .text_sm()
            .on_click(on_click)
            .tooltip_content(label.clone(), description, colors);

        if is_active {
            item = item
                .bg(colors.bg_element)
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_primary);
        } else {
            item = item.text_color(colors.text_secondary).hover({
                let hover_bg = colors.bg_element_hover;
                let hover_fg = colors.text_primary;
                move |s| s.bg(hover_bg).text_color(hover_fg)
            });
        }

        if show_icons {
            // Icons are the only navigation cue once the sidebar collapses, so
            // they are drawn large, bold and tinted by resource family.
            item = item.child(icons::icon(
                icon_path,
                16.0,
                if is_active {
                    colors.accent
                } else {
                    icon_tint.unwrap_or(colors.text_secondary)
                },
            ));
        }

        if !is_collapsed {
            item = item.child(label);
        }

        if is_collapsed {
            return item.into_any_element();
        }

        let pref_hide = on_pref.clone();
        let hide_id = id_string.clone();
        let order_for_menu = order_group;
        let id_for_up = id_string.clone();
        let id_for_down = id_string;
        let pref_move = on_pref;
        item.context_menu(move |menu, _window, _cx| {
            let mut menu =
                menu.min_w(px(190.0))
                    .item(PopupMenuItem::new("Hide from Sidebar").on_click({
                        let pref_hide = pref_hide.clone();
                        let hide_id = hide_id.clone();
                        move |_, win, app| {
                            pref_hide(SidebarPref::ToggleHidden(hide_id.clone()), win, app);
                        }
                    }));
            if let Some(group) = order_for_menu.clone() {
                if let Some(index) = group.iter().position(|entry| entry == &id_for_up) {
                    if index > 0 {
                        let mut next = group.clone();
                        next.swap(index, index - 1);
                        menu = menu.item(PopupMenuItem::new("Move Up").on_click({
                            let pref = pref_move.clone();
                            move |_, win, app| {
                                pref(SidebarPref::Reorder(next.clone()), win, app);
                            }
                        }));
                    }
                    if index + 1 < group.len() {
                        let mut next = group.clone();
                        next.swap(index, index + 1);
                        menu = menu.item(PopupMenuItem::new("Move Down").on_click({
                            let pref = pref_move.clone();
                            move |_, win, app| {
                                pref(SidebarPref::Reorder(next.clone()), win, app);
                            }
                        }));
                    }
                }
            }
            let _ = &id_for_down;
            menu
        })
        .into_any_element()
    }

    fn resource_description(kind: &ResourceKind) -> &'static str {
        match kind {
            ResourceKind::Namespace => "Isolate and organize cluster resources",
            ResourceKind::Pod => "Smallest deployable units running containers",
            ResourceKind::Deployment => "Declarative rolling updates for replicated pods",
            ResourceKind::StatefulSet => "Pods with stable identities and ordered storage",
            ResourceKind::DaemonSet => "One pod on every eligible node",
            ResourceKind::ReplicaSet => "Maintain a stable set of replica pods",
            ResourceKind::Job => "Run pods to completion",
            ResourceKind::CronJob => "Run jobs on a schedule",
            ResourceKind::HorizontalPodAutoscaler => "Scale workloads from observed demand",
            ResourceKind::PodDisruptionBudget => "Limit voluntary disruptions during updates",
            ResourceKind::Service => "Stable virtual IP and load balancing for pods",
            ResourceKind::Ingress => "HTTP and HTTPS routing into the cluster",
            ResourceKind::NetworkPolicy => "Control pod traffic with firewall rules",
            ResourceKind::ConfigMap => "Non-secret configuration for workloads",
            ResourceKind::Secret => "Sensitive data for workloads",
            ResourceKind::PersistentVolume => "Cluster-level storage capacity",
            ResourceKind::PersistentVolumeClaim => "A workload's request for storage",
            ResourceKind::StorageClass => "Dynamic provisioning profiles for volumes",
            ResourceKind::ServiceAccount => "Identity for pods calling the API",
            ResourceKind::Role => "Namespace-scoped access permissions",
            ResourceKind::RoleBinding => "Grant a Role to users or subjects",
            ResourceKind::ClusterRole => "Cluster-wide access permissions",
            ResourceKind::ClusterRoleBinding => "Grant a ClusterRole across the cluster",
            ResourceKind::Node => "Worker machines hosting pods",
            ResourceKind::Event => "Cluster activity and warnings, newest first",
            ResourceKind::CustomResourceDefinition => "Extend Kubernetes with custom APIs",
        }
    }

    /// Family colour for navigation icons, so a collapsed sidebar still shows
    /// what kind of resource each glyph belongs to.
    fn group_tint(group: &str, colors: &ThemeColors) -> Rgba {
        match group {
            "Workloads" => colors.accent,
            "Network" => colors.status_info,
            "Config & Storage" => colors.status_warning,
            "Access Control" => colors.text_secondary,
            "Cluster" => colors.status_ok,
            _ => colors.text_muted,
        }
    }

    fn resource_groups() -> Vec<(&'static str, Vec<(ResourceKind, &'static str)>)> {
        vec![
            (
                "Workloads",
                vec![
                    (ResourceKind::Pod, icons::POD),
                    (ResourceKind::Deployment, icons::DEPLOYMENT),
                    (ResourceKind::StatefulSet, icons::STATEFULSET),
                    (ResourceKind::DaemonSet, icons::DAEMONSET),
                    (ResourceKind::ReplicaSet, icons::REPLICASET),
                    (ResourceKind::Job, icons::JOB),
                    (ResourceKind::CronJob, icons::CRONJOB),
                    (ResourceKind::HorizontalPodAutoscaler, icons::HPA),
                    (ResourceKind::PodDisruptionBudget, icons::PDB),
                ],
            ),
            (
                "Network",
                vec![
                    (ResourceKind::Service, icons::SERVICE),
                    (ResourceKind::Ingress, icons::INGRESS),
                    (ResourceKind::NetworkPolicy, icons::NETWORK_POLICY),
                ],
            ),
            (
                "Config & Storage",
                vec![
                    (ResourceKind::ConfigMap, icons::CONFIG),
                    (ResourceKind::Secret, icons::SECRET),
                    (ResourceKind::PersistentVolume, icons::PERSISTENT_VOLUME),
                    (
                        ResourceKind::PersistentVolumeClaim,
                        icons::PERSISTENT_VOLUME_CLAIM,
                    ),
                    (ResourceKind::StorageClass, icons::STORAGE_CLASS),
                ],
            ),
            (
                "Access Control",
                vec![
                    (ResourceKind::ServiceAccount, icons::SERVICE_ACCOUNT),
                    (ResourceKind::Role, icons::ROLE),
                    (ResourceKind::RoleBinding, icons::ROLE_BINDING),
                    (ResourceKind::ClusterRole, icons::CLUSTER_ROLE),
                    (
                        ResourceKind::ClusterRoleBinding,
                        icons::CLUSTER_ROLE_BINDING,
                    ),
                ],
            ),
            (
                "Cluster",
                vec![
                    (ResourceKind::Node, icons::NODE),
                    (ResourceKind::Namespace, icons::NAMESPACE),
                    (ResourceKind::Event, icons::EVENT),
                    (ResourceKind::CustomResourceDefinition, icons::CRD),
                ],
            ),
        ]
    }
}

fn provider_badge_color(provider: ClusterProvider, colors: &ThemeColors) -> Rgba {
    match provider {
        ClusterProvider::AwsEks => colors.status_warning,
        ClusterProvider::GoogleGke => colors.status_info,
        ClusterProvider::AzureAks => colors.accent,
        ClusterProvider::DigitalOcean => colors.status_info,
        ClusterProvider::OracleCloud => colors.destructive,
        ClusterProvider::OtherCloud => colors.text_secondary,
        ClusterProvider::Local => colors.status_ok,
        ClusterProvider::Kubernetes => colors.text_muted,
    }
}

fn context_tooltip(context: &ContextInfo) -> String {
    let mut details = vec![context.provider.display_name().to_string()];
    if !context.cluster.is_empty() && context.cluster != context.name {
        details.push(format!("cluster {}", context.cluster));
    }
    if let Some(server) = &context.server {
        details.push(server.clone());
    }
    details.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::Sidebar;
    use crate::kubernetes::ResourceKind;

    #[test]
    fn navigation_exposes_every_supported_resource_kind() {
        let navigable = Sidebar::resource_groups()
            .into_iter()
            .flat_map(|(_, kinds)| kinds)
            .map(|(kind, _)| kind)
            .collect::<Vec<_>>();

        for kind in ResourceKind::all() {
            assert!(
                navigable.contains(&kind),
                "{:?} is missing from sidebar navigation",
                kind
            );
        }
        assert_eq!(navigable.len(), ResourceKind::all().len());
    }
}

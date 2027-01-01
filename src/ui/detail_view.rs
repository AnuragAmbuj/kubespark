use gpui::prelude::*;
use gpui::*;

use crate::core::clean_yaml::clean_resource_yaml;
use crate::core::diagnose::{diagnose_resource, Diagnosis};
use crate::core::kv::container_images;
use crate::core::references::{extract_references, ResourceRef};
use crate::kubernetes::{ClusterEvent, ResourceItem, ResourceKind};
use crate::modules::extensions::gitops::GitOpsOwner;
use crate::modules::extensions::hubble::{FlowDirection, FlowRow, FlowVerdict};
use crate::observability::{
    relative_time, DatabaseHealth, MetricSample, ObservabilitySnapshot, ServiceHealth,
    TelemetryEvent,
};
use crate::theme::ThemeColors;
use crate::ui::components::{
    ui_badge, ui_button_with_icon, ui_kv_row, ui_section_header, ui_symbol_button, ButtonVariant,
};
use crate::ui::glass::{GlassExt, GlassStyle};
use crate::ui::icons;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InspectorTab {
    Summary,
    Yaml,
    Logs,
    Telemetry,
    NetworkFlows,
}

#[derive(Clone, Default)]
pub struct InspectorExtras {
    pub gitops_owner: Option<GitOpsOwner>,
    pub read_only: bool,
    pub show_flows_tab: bool,
    pub flows: Vec<FlowRow>,
    pub flow_dropped_only: bool,
    pub flow_status: Option<String>,
    pub flow_error: Option<String>,
    pub events: Vec<ClusterEvent>,
}

/// Administrative operations offered by the inspector. The app turns these into
/// cluster calls and modal editors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdminAction {
    EditYaml,
    Scale,
    Exec,
    PortForward,
    Cordon,
    Drain,
    RolloutUndo,
    EditKeys,
    UpdateImage,
}

pub struct DetailView;

impl DetailView {
    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::new_ret_no_self)]
    pub fn new(
        selected: Option<ResourceItem>,
        active_tab: InspectorTab,
        glass_style: GlassStyle,
        on_tab_change: impl Fn(InspectorTab, &mut Window, &mut App) + 'static + Clone,
        on_view_logs: impl Fn(String, &mut Window, &mut App) + 'static + Clone,
        on_restart: impl Fn(ResourceItem, &mut Window, &mut App) + 'static + Clone,
        on_delete: impl Fn(ResourceItem, &mut Window, &mut App) + 'static + Clone,
        on_force_delete: impl Fn(ResourceItem, &mut Window, &mut App) + 'static + Clone,
        on_admin: impl Fn(AdminAction, ResourceItem, &mut Window, &mut App) + 'static + Clone,
        on_open_ref: impl Fn(ResourceRef, &mut Window, &mut App) + 'static + Clone,
        on_copy_kubectl: impl Fn(ResourceItem, &mut Window, &mut App) + 'static + Clone,
        on_copy_yaml: impl Fn(ResourceItem, &mut Window, &mut App) + 'static + Clone,
        on_export_yaml: impl Fn(ResourceItem, &mut Window, &mut App) + 'static + Clone,
        pending_delete: Option<ResourceItem>,
        is_deleting: bool,
        force_delete_pending: bool,
        on_confirm_delete: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_cancel_delete: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_toggle_flow_filter: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        extras: InspectorExtras,
        observability: ObservabilitySnapshot,
        observability_loading: bool,
        chrome_active: bool,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let mut base = div()
            .flex()
            .flex_col()
            .size_full()
            .glass_panel(glass_style, colors)
            .border_l_1()
            .border_color(colors.border_subtle)
            .child(
                div()
                    .w_full()
                    .when(!chrome_active, |el| el.opacity(0.68))
                    .child(Self::render_header(
                        selected.as_ref(),
                        extras.gitops_owner.as_ref(),
                        glass_style,
                        on_close,
                        colors,
                    )),
            );

        if let Some(resource) = selected {
            base = base
                .child(
                    div()
                        .w_full()
                        .when(!chrome_active, |el| el.opacity(0.76))
                        .child(Self::render_tab_bar(
                            active_tab,
                            extras.show_flows_tab,
                            on_tab_change,
                            colors,
                        )),
                )
                .child(
                    div()
                        .id("inspector-scroll")
                        .flex()
                        .flex_col()
                        .flex_1()
                        .p_5()
                        .gap_4()
                        .overflow_y_scroll()
                        .child(match active_tab {
                            InspectorTab::Summary => Self::render_summary_tab(
                                &resource,
                                glass_style,
                                on_view_logs,
                                on_restart,
                                on_delete,
                                on_force_delete,
                                on_admin,
                                on_open_ref,
                                on_copy_kubectl,
                                pending_delete.as_ref(),
                                is_deleting,
                                force_delete_pending,
                                on_confirm_delete,
                                on_cancel_delete,
                                extras.read_only,
                                &extras.events,
                                colors,
                            )
                            .into_any_element(),
                            InspectorTab::Yaml => Self::render_yaml_tab(
                                &resource,
                                extras.gitops_owner.as_ref(),
                                glass_style,
                                on_copy_yaml,
                                on_export_yaml,
                                on_copy_kubectl,
                                colors,
                            )
                            .into_any_element(),
                            InspectorTab::Logs => {
                                Self::render_logs_tab(&resource, glass_style, on_view_logs, colors)
                                    .into_any_element()
                            }
                            InspectorTab::Telemetry => Self::render_telemetry_tab(
                                &resource,
                                glass_style,
                                &observability,
                                observability_loading,
                                colors,
                            ),
                            InspectorTab::NetworkFlows => {
                                Self::render_flows_tab(&extras, on_toggle_flow_filter, colors)
                                    .into_any_element()
                            }
                        }),
                );
        } else {
            base = base.child(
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
                            .child("No Resource Selected"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child("Select an item from the list to inspect"),
                    ),
            );
        }

        base
    }

    fn render_header(
        selected: Option<&ResourceItem>,
        gitops_owner: Option<&GitOpsOwner>,
        glass_style: GlassStyle,
        on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .h(px(48.0))
            .px_4()
            .glass_titlebar(glass_style, colors)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.text_primary)
                            .child(
                                selected
                                    .map(|r| r.name.clone())
                                    .unwrap_or_else(|| "Inspector".to_string()),
                            ),
                    )
                    .when_some(selected, |el, r| {
                        el.child(ui_badge(
                            r.kind.display_name().to_string(),
                            colors.accent,
                            false,
                            glass_style,
                        ))
                    })
                    .when_some(gitops_owner, |el, owner| {
                        let tint = if owner.sync_status == "Synced" || owner.sync_status == "Ready"
                        {
                            colors.status_ok
                        } else if owner.suspended {
                            colors.status_warning
                        } else {
                            colors.status_info
                        };
                        el.child(ui_badge(
                            format!("{} · {}", owner.tool.label(), owner.sync_status),
                            tint,
                            false,
                            glass_style,
                        ))
                    }),
            )
            .child(
                div()
                    .id("close-detail-btn")
                    .role(Role::Button)
                    .aria_label("Close inspector")
                    .w(px(26.0))
                    .h(px(26.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .text_xs()
                    .text_color(colors.text_muted)
                    .hover({
                        let hover_bg = colors.bg_element_hover;
                        let hover_fg = colors.text_primary;
                        move |style| style.bg(hover_bg).text_color(hover_fg)
                    })
                    .cursor(CursorStyle::PointingHand)
                    .on_click(on_close)
                    .child(icons::icon(icons::CLOSE, 13.0, colors.text_muted)),
            )
    }

    fn render_tab_bar(
        active_tab: InspectorTab,
        show_flows_tab: bool,
        on_tab_change: impl Fn(InspectorTab, &mut Window, &mut App) + 'static + Clone,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let mut tabs = vec![
            ("Summary", icons::INFO, InspectorTab::Summary),
            ("YAML", icons::CODE, InspectorTab::Yaml),
            ("Logs", icons::LOGS, InspectorTab::Logs),
            ("Telemetry", icons::TELEMETRY, InspectorTab::Telemetry),
        ];
        if show_flows_tab {
            tabs.push(("Flows", icons::FLOWS, InspectorTab::NetworkFlows));
        }

        div()
            .flex()
            .items_center()
            .gap_1()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(colors.border_subtle)
            .children(tabs.into_iter().map(move |(label, icon_path, tab)| {
                let is_active = active_tab == tab;
                let on_change = on_tab_change.clone();
                let icon_color = if is_active {
                    colors.text_secondary
                } else {
                    colors.text_muted
                };
                div()
                    .id(SharedString::from(format!("inspector-tab-{}", label)))
                    .role(Role::Tab)
                    .aria_label(label.to_string())
                    .when(is_active, |el| el.aria_selected(true))
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_1p5()
                    .h(px(28.0))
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
                    .hover({
                        let hover_bg = colors.bg_element_hover;
                        let hover_fg = colors.text_primary;
                        move |s| s.bg(hover_bg).text_color(hover_fg)
                    })
                    .on_click(move |_, win, app| on_change(tab, win, app))
                    .child(icons::icon(icon_path, 12.0, icon_color))
                    .child(label)
            }))
    }

    #[allow(clippy::too_many_arguments)]
    fn render_summary_tab(
        resource: &ResourceItem,
        glass_style: GlassStyle,
        on_view_logs: impl Fn(String, &mut Window, &mut App) + 'static + Clone,
        on_restart: impl Fn(ResourceItem, &mut Window, &mut App) + 'static + Clone,
        on_delete: impl Fn(ResourceItem, &mut Window, &mut App) + 'static + Clone,
        on_force_delete: impl Fn(ResourceItem, &mut Window, &mut App) + 'static + Clone,
        on_admin: impl Fn(AdminAction, ResourceItem, &mut Window, &mut App) + 'static + Clone,
        on_open_ref: impl Fn(ResourceRef, &mut Window, &mut App) + 'static + Clone,
        on_copy_kubectl: impl Fn(ResourceItem, &mut Window, &mut App) + 'static + Clone,
        pending_delete: Option<&ResourceItem>,
        is_deleting: bool,
        force_delete_pending: bool,
        on_confirm_delete: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_cancel_delete: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        read_only: bool,
        events: &[ClusterEvent],
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let status_color = crate::theme::status_color(&resource.status, colors);
        let diagnosis = diagnose_resource(resource, events);

        let mut card = div()
            .flex()
            .flex_col()
            .p_4()
            .gap_2()
            .glass_card(glass_style, colors)
            .child(ui_section_header("Metadata", colors))
            .child(ui_kv_row(
                "Kind",
                resource.kind.display_name().to_string(),
                colors,
            ))
            .child(ui_kv_row(
                "Namespace",
                resource
                    .namespace
                    .clone()
                    .unwrap_or_else(|| "cluster-scoped".to_string()),
                colors,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .py_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child("Status"),
                    )
                    .child(ui_badge(
                        resource.status.clone(),
                        status_color,
                        true,
                        glass_style,
                    )),
            )
            .child(ui_kv_row("Age", resource.age.clone(), colors));

        if resource.kind == ResourceKind::Pod {
            card = card.child(ui_kv_row(
                "Restarts",
                resource.restart_count.unwrap_or(0).to_string(),
                colors,
            ));
        }

        let mut action_row = div()
            .flex()
            .items_center()
            .justify_between()
            .w_full()
            .gap_2()
            .pb_3()
            .border_b_1()
            .border_color(colors.border_subtle);
        let mut left_actions = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1p5();

        if resource.kind == ResourceKind::Pod {
            let pod_name = resource.name.clone();
            left_actions = left_actions.child(ui_symbol_button(
                "inspector-open-logs",
                icons::icon(icons::LOGS, 14.0, colors.text_inverse),
                "View Pod Logs",
                "Open live logs for this pod's containers",
                ButtonVariant::Primary,
                colors,
                move |_, win, app| on_view_logs(pod_name.clone(), win, app),
            ));
        }

        if matches!(
            resource.kind,
            ResourceKind::Deployment | ResourceKind::StatefulSet | ResourceKind::DaemonSet
        ) {
            let res_restart = resource.clone();
            left_actions = left_actions.child(ui_symbol_button(
                "inspector-restart-btn",
                icons::icon(icons::RESTART, 14.0, colors.text_secondary),
                "Restart Rollout",
                "Restart this workload's pods with a fresh rollout",
                ButtonVariant::Secondary,
                colors,
                move |_, win, app| on_restart(res_restart.clone(), win, app),
            ));
        }

        let mut admin_buttons: Vec<(
            &'static str,
            &'static str,
            String,
            &'static str,
            AdminAction,
        )> = Vec::new();
        match resource.kind {
            ResourceKind::Pod => {
                admin_buttons.push((
                    "inspector-exec-btn",
                    icons::TERMINAL,
                    "Exec Command".to_string(),
                    "Run a command inside this pod's container",
                    AdminAction::Exec,
                ));
                admin_buttons.push((
                    "inspector-port-forward-btn",
                    icons::PORT_FORWARD,
                    "Port Forward".to_string(),
                    "Forward a local port to this pod",
                    AdminAction::PortForward,
                ));
            }
            ResourceKind::Service => {
                admin_buttons.push((
                    "inspector-port-forward-btn",
                    icons::PORT_FORWARD,
                    "Port Forward".to_string(),
                    "Forward a local port to this service",
                    AdminAction::PortForward,
                ));
            }
            ResourceKind::Deployment | ResourceKind::StatefulSet | ResourceKind::ReplicaSet => {
                admin_buttons.push((
                    "inspector-scale-btn",
                    icons::SCALE,
                    "Scale Replicas".to_string(),
                    "Change the desired replica count",
                    AdminAction::Scale,
                ));
            }
            _ => {}
        }
        if resource.kind == ResourceKind::Deployment {
            admin_buttons.push((
                "inspector-rollout-undo-btn",
                icons::ROLLBACK,
                "Rollback Revision".to_string(),
                "Roll back to the previous deployment revision",
                AdminAction::RolloutUndo,
            ));
        }
        if resource.kind == ResourceKind::Node {
            let unschedulable = resource
                .metadata
                .get("spec")
                .and_then(|spec| spec.get("unschedulable"))
                .and_then(|value| value.as_bool())
                .unwrap_or(false);
            admin_buttons.push((
                "inspector-cordon-btn",
                icons::CORDON,
                if unschedulable {
                    "Uncordon Node".to_string()
                } else {
                    "Cordon Node".to_string()
                },
                if unschedulable {
                    "Allow pods to schedule on this node again"
                } else {
                    "Stop new pods from scheduling on this node"
                },
                AdminAction::Cordon,
            ));
            admin_buttons.push((
                "inspector-drain-btn",
                icons::DRAIN,
                "Drain Node".to_string(),
                "Evict pods and cordon this node for maintenance",
                AdminAction::Drain,
            ));
        }
        if matches!(
            resource.kind,
            ResourceKind::ConfigMap | ResourceKind::Secret
        ) {
            admin_buttons.push((
                "inspector-edit-keys-btn",
                if resource.kind == ResourceKind::Secret {
                    icons::SECRET
                } else {
                    icons::CONFIG
                },
                "Edit Keys".to_string(),
                "Add, update or remove key-value data",
                AdminAction::EditKeys,
            ));
        }
        if !container_images(resource).is_empty() {
            admin_buttons.push((
                "inspector-update-image-btn",
                icons::DEPLOYMENT,
                "Update Image".to_string(),
                "Change a container image tag with a dry-run first",
                AdminAction::UpdateImage,
            ));
        }
        admin_buttons.push((
            "inspector-edit-yaml-btn",
            icons::CODE,
            "Edit YAML".to_string(),
            "Open this resource's manifest in the YAML editor",
            AdminAction::EditYaml,
        ));

        for (id, icon_path, title, description, action) in admin_buttons {
            let res = resource.clone();
            let on_admin = on_admin.clone();
            left_actions = left_actions.child(ui_symbol_button(
                id,
                icons::icon(icon_path, 14.0, colors.text_secondary),
                title,
                description,
                ButtonVariant::Secondary,
                colors,
                move |_, win, app| on_admin(action, res.clone(), win, app),
            ));
        }
        {
            let res = resource.clone();
            let on_copy = on_copy_kubectl.clone();
            left_actions = left_actions.child(ui_symbol_button(
                "inspector-copy-kubectl-btn",
                icons::icon(icons::COPY, 14.0, colors.text_secondary),
                "Copy as kubectl",
                "Copy the kubectl command for this resource",
                ButtonVariant::Secondary,
                colors,
                move |_, win, app| on_copy(res.clone(), win, app),
            ));
        }
        action_row = action_row.child(left_actions);

        let delete_pending = pending_delete.is_some_and(|pending| {
            pending.kind == resource.kind
                && pending.name == resource.name
                && pending.namespace == resource.namespace
        });

        let mut actions = div().flex().flex_col().gap_3();
        if read_only {
            actions = actions.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p_3()
                    .rounded_lg()
                    .border_1()
                    .border_color(colors.border_subtle)
                    .bg(colors.bg_element)
                    .text_xs()
                    .text_color(colors.text_muted)
                    .child("Read-only mode enabled — mutating resource actions are disabled."),
            );
        } else if delete_pending {
            let mut confirmation = div()
                .flex()
                .flex_col()
                .gap_3()
                .p_4()
                .rounded(px(8.0))
                .bg(Hsla::from(colors.status_error).alpha(0.08))
                .border_1()
                .border_color(colors.border_subtle)
                .child(ui_section_header(
                    if force_delete_pending {
                        "Confirm force deletion"
                    } else {
                        "Confirm deletion"
                    },
                    colors,
                ))
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.text_secondary)
                        .child(if force_delete_pending {
                            format!(
                                "Force delete {} '{}'? This sets gracePeriodSeconds=0 and removes the object immediately, skipping graceful termination.",
                                resource.kind.display_name(),
                                resource.name
                            )
                        } else {
                            format!(
                                "Delete {} '{}'? This action cannot be undone.",
                                resource.kind.display_name(),
                                resource.name
                            )
                        }),
                );

            if is_deleting {
                confirmation = confirmation.child(
                    div()
                        .text_xs()
                        .text_color(colors.text_muted)
                        .child("Deleting resource…"),
                );
            } else {
                let mut buttons = div().flex().flex_wrap().gap_2().child(ui_button_with_icon(
                    "inspector-confirm-delete-btn",
                    icons::TRASH,
                    if force_delete_pending {
                        "Confirm Force Delete"
                    } else {
                        "Confirm Delete"
                    },
                    ButtonVariant::Danger,
                    colors,
                    on_confirm_delete,
                ));
                if !force_delete_pending {
                    let res_force = resource.clone();
                    let on_force = on_force_delete.clone();
                    buttons = buttons.child(ui_button_with_icon(
                        "inspector-force-delete-btn",
                        icons::ALERT,
                        "Force Delete",
                        ButtonVariant::Secondary,
                        colors,
                        move |_, win, app| on_force(res_force.clone(), win, app),
                    ));
                }
                buttons = buttons.child(ui_button_with_icon(
                    "inspector-cancel-delete-btn",
                    icons::CLOSE,
                    "Cancel",
                    ButtonVariant::Secondary,
                    colors,
                    on_cancel_delete,
                ));
                confirmation = confirmation.child(buttons);
            }
            actions = actions.child(action_row).child(confirmation);
        } else {
            let res_del = resource.clone();
            let del_fg = colors.destructive;
            let del_bg: Hsla = Hsla::from(colors.destructive).alpha(0.12);
            let del_hover: Hsla = Hsla::from(colors.destructive).alpha(0.20);
            action_row = action_row.child(
                div()
                    .id("inspector-delete-btn")
                    .role(Role::Button)
                    .aria_label("Delete Resource")
                    .h(px(28.0))
                    .px_2p5()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_1p5()
                    .rounded(px(6.0))
                    .bg(del_bg)
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(del_fg)
                    .cursor(CursorStyle::PointingHand)
                    .hover(move |s| s.bg(del_hover))
                    .on_click(move |_, win, app| on_delete(res_del.clone(), win, app))
                    .child(icons::icon(icons::TRASH, 13.0, del_fg))
                    .child(div().line_height(relative(1.0)).child("Delete")),
            );
            actions = actions.child(action_row);
        }

        let related = extract_references(resource);
        let mut content = div().flex().flex_col().gap_4().child(actions);
        if let Some(diagnosis) = diagnosis {
            content = content.child(Self::render_diagnosis_banner(&diagnosis, colors));
        }
        content = content.child(card);
        if !related.is_empty() {
            content = content.child(Self::render_related_card(
                &related,
                on_open_ref,
                glass_style,
                colors,
            ));
        }
        content
    }

    fn render_diagnosis_banner(diagnosis: &Diagnosis, colors: &ThemeColors) -> AnyElement {
        let tint: Hsla = colors.status_error.into();
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .p_3()
            .rounded_lg()
            .border_1()
            .border_color(Hsla { a: 0.45, ..tint })
            .bg(Hsla { a: 0.10, ..tint })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(icons::icon(
                        icons::ALERT,
                        13.0,
                        colors.status_error,
                    ))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.text_primary)
                            .child(diagnosis.title.clone()),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(colors.text_secondary)
                    .child(diagnosis.explanation.clone()),
            )
            .children(diagnosis.steps.iter().map(|step| {
                div()
                    .flex()
                    .items_start()
                    .gap_1p5()
                    .text_xs()
                    .text_color(colors.text_secondary)
                    .child(icons::icon(icons::CHEVRON_RIGHT, 11.0, colors.text_muted))
                    .child(div().flex_1().child(step.clone()))
            }))
            .when_some(diagnosis.detail.clone(), |el, detail| {
                el.child(
                    div()
                        .mt_1()
                        .font_family(crate::theme::FONT_MONO)
                        .text_xs()
                        .text_color(colors.text_muted)
                        .child(detail),
                )
            })
            .into_any_element()
    }

    fn render_related_card(
        references: &[ResourceRef],
        on_open_ref: impl Fn(ResourceRef, &mut Window, &mut App) + 'static + Clone,
        glass_style: GlassStyle,
        colors: &ThemeColors,
    ) -> AnyElement {
        let card = div()
            .flex()
            .flex_col()
            .p_4()
            .gap_2()
            .glass_card(glass_style, colors)
            .child(ui_section_header("Related resources", colors))
            .child(
                div()
                    .text_xs()
                    .text_color(colors.text_muted)
                    .child("Cmd/Ctrl-click a reference to jump to it. Back/forward history is in the title bar."),
            );
        let mut chips = div().flex().flex_wrap().gap_1p5();
        for (index, reference) in references.iter().enumerate() {
            let reference_clone = reference.clone();
            let on_open = on_open_ref.clone();
            let label = format!(
                "{} · {}",
                reference.kind.display_name().trim_end_matches('s'),
                reference.qualified_name()
            );
            let hover_bg = colors.bg_element_hover;
            let border = colors.border_subtle;
            let hover_border = colors.border;
            chips = chips.child(
                div()
                    .id(SharedString::from(format!("related-ref-{index}")))
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_2p5()
                    .py_1()
                    .rounded(px(6.0))
                    .bg(colors.bg_element)
                    .border_1()
                    .border_color(border)
                    .cursor(CursorStyle::PointingHand)
                    .text_xs()
                    .text_color(colors.text_primary)
                    .hover(move |style| style.bg(hover_bg).border_color(hover_border))
                    .on_click(move |_event, win, app| {
                        on_open(reference_clone.clone(), win, app);
                    })
                    .child(label),
            );
        }
        card.child(chips).into_any_element()
    }

    fn render_flows_tab(
        extras: &InspectorExtras,
        on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let rows: Vec<&FlowRow> = extras
            .flows
            .iter()
            .filter(|row| !extras.flow_dropped_only || row.is_dropped())
            .collect();
        let truncated = rows.len() > 300;
        let visible: Vec<&FlowRow> = if truncated {
            rows[rows.len() - 300..].to_vec()
        } else {
            rows
        };
        let mut container = div().flex().flex_col().gap_3().w_full();
        container = container.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.text_primary)
                                .child("Network Flows"),
                        )
                        .child(div().text_xs().text_color(colors.text_muted).child(
                            match (&extras.flow_status, &extras.flow_error) {
                                (_, Some(error)) => error.clone(),
                                (Some(status), None) => status.clone(),
                                _ => "Waiting for Hubble flows…".to_string(),
                            },
                        )),
                )
                .child(ui_button_with_icon(
                    "flows-toggle-dropped",
                    icons::ALERT,
                    if extras.flow_dropped_only {
                        "Showing DROPPED only"
                    } else {
                        "Show DROPPED only"
                    },
                    if extras.flow_dropped_only {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Secondary
                    },
                    colors,
                    on_toggle,
                )),
        );
        if visible.is_empty() {
            return container.child(
                div()
                    .text_xs()
                    .text_color(colors.text_muted)
                    .child("No flows captured for this pod yet."),
            );
        }
        let header = div()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.text_muted)
            .child(div().w(px(58.0)).child("Time"))
            .child(div().w(px(64.0)).child("Direction"))
            .child(div().flex_1().min_w_0().child("Source"))
            .child(div().flex_1().min_w_0().child("Destination"))
            .child(div().w(px(70.0)).child("Proto/Port"))
            .child(div().w(px(120.0)).child("L7"))
            .child(div().w(px(78.0)).child("Verdict"))
            .child(div().w(px(110.0)).child("Drop reason"));
        let mut list = div().flex().flex_col().gap_1().w_full();
        for row in visible {
            let time = row
                .time_ms
                .map(|ms| {
                    chrono::DateTime::from_timestamp_millis(ms)
                        .map(|dt| dt.format("%H:%M:%S").to_string())
                        .unwrap_or_else(|| "—".to_string())
                })
                .unwrap_or_else(|| "—".to_string());
            let verdict_color = match row.verdict {
                FlowVerdict::Forwarded => colors.status_ok,
                FlowVerdict::Dropped => colors.status_error,
                FlowVerdict::Error => colors.status_error,
                FlowVerdict::Audit => colors.status_warning,
                FlowVerdict::Unknown => colors.text_muted,
            };
            let direction = match row.direction {
                FlowDirection::Ingress => "INGRESS",
                FlowDirection::Egress => "EGRESS",
                FlowDirection::Unknown => "UNKNOWN",
            };
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1p5()
                    .rounded_md()
                    .when(row.is_dropped(), |el| {
                        el.bg(Hsla::from(colors.status_error).alpha(0.08))
                    })
                    .text_xs()
                    .text_color(colors.text_secondary)
                    .child(div().w(px(58.0)).text_color(colors.text_muted).child(time))
                    .child(div().w(px(64.0)).child(direction))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(row.source.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(row.destination.clone()),
                    )
                    .child(div().w(px(70.0)).child(row.proto_port_label()))
                    .child(
                        div()
                            .w(px(120.0))
                            .truncate()
                            .child(row.l7_summary.clone().unwrap_or_else(|| "—".into())),
                    )
                    .child(
                        div()
                            .w(px(78.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(verdict_color)
                            .child(row.verdict.label()),
                    )
                    .child(
                        div()
                            .w(px(110.0))
                            .truncate()
                            .child(row.drop_reason.clone().unwrap_or_else(|| "—".into())),
                    ),
            );
        }
        container =
            container.child(header).child(list).when(truncated, |col| {
                col.child(div().text_xs().text_color(colors.text_muted).child(
                    "Showing the latest 300 flows; older ones remain in the 5,000-flow buffer.",
                ))
            });
        container.child(
            div()
                .text_xs()
                .text_color(colors.text_muted)
                .child("Drop filter is client-side; the gRPC stream stops when leaving this tab."),
        )
    }

    fn render_yaml_tab(
        resource: &ResourceItem,
        gitops_owner: Option<&GitOpsOwner>,
        glass_style: GlassStyle,
        on_copy_yaml: impl Fn(ResourceItem, &mut Window, &mut App) + 'static + Clone,
        on_export_yaml: impl Fn(ResourceItem, &mut Window, &mut App) + 'static + Clone,
        on_copy_kubectl: impl Fn(ResourceItem, &mut Window, &mut App) + 'static + Clone,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let yaml_preview = if let Ok(yaml) = clean_resource_yaml(resource) {
            yaml
        } else if let Ok(yaml) = crate::kubernetes::KubeClient::resource_yaml(resource) {
            yaml
        } else if !resource.metadata.is_null() && resource.metadata != serde_json::json!({}) {
            serde_yaml::to_string(&resource.metadata).unwrap_or_else(|_| {
                format!(
                    "apiVersion: v1\nkind: {}\nmetadata:\n  name: {}",
                    resource.kind.display_name(),
                    resource.name
                )
            })
        } else {
            format!(
                "apiVersion: v1\nkind: {}\nmetadata:\n  name: {}\n  namespace: {}\nstatus:\n  phase: {}\n  age: {}",
                resource.kind.display_name(),
                resource.name,
                resource.namespace.as_deref().unwrap_or("default"),
                resource.status,
                resource.age,
            )
        };

        let res_copy_yaml = resource.clone();
        let res_export = resource.clone();
        let res_copy_kubectl = resource.clone();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .p_4()
            .gap_2()
            .glass_card(glass_style, colors)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(ui_section_header("Clean Manifest", colors))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .flex_wrap()
                            .gap_1p5()
                            .child(ui_button_with_icon(
                                "yaml-copy-btn",
                                icons::COPY,
                                "Copy YAML",
                                ButtonVariant::Secondary,
                                colors,
                                move |_, win, app| on_copy_yaml(res_copy_yaml.clone(), win, app),
                            ))
                            .child(ui_button_with_icon(
                                "yaml-export-btn",
                                icons::DOWNLOAD,
                                "Export .yaml",
                                ButtonVariant::Secondary,
                                colors,
                                move |_, win, app| on_export_yaml(res_export.clone(), win, app),
                            ))
                            .child(ui_button_with_icon(
                                "yaml-kubectl-btn",
                                icons::TERMINAL,
                                "Copy kubectl",
                                ButtonVariant::Secondary,
                                colors,
                                move |_, win, app| {
                                    on_copy_kubectl(res_copy_kubectl.clone(), win, app)
                                },
                            )),
                    ),
            )
            .when_some(gitops_owner, |tab, owner| {
                tab.child(
                    div()
                        .p_3()
                        .rounded(px(6.0))
                        .bg(Hsla::from(colors.status_warning).alpha(0.14))
                        .text_xs()
                        .text_color(colors.status_warning)
                        .child(owner.drift_guard_message()),
                )
            })
            .child(
                div()
                    .flex_1()
                    .p_3()
                    .rounded_lg()
                    .bg(colors.bg_app)
                    .border_1()
                    .border_color(colors.border_subtle)
                    .font_family(crate::theme::FONT_MONO)
                    .text_xs()
                    .text_color(colors.text_secondary)
                    .whitespace_normal()
                    .child(yaml_preview),
            )
    }

    fn render_logs_tab(
        resource: &ResourceItem,
        glass_style: GlassStyle,
        on_view_logs: impl Fn(String, &mut Window, &mut App) + 'static + Clone,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        if resource.kind != ResourceKind::Pod {
            return div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .text_color(colors.text_muted)
                .child("Logs are available for Pod resources")
                .into_any_element();
        }

        let pod_name = resource.name.clone();
        div()
            .flex()
            .flex_col()
            .p_4()
            .gap_3()
            .glass_card(glass_style, colors)
            .child(ui_section_header("Pod Logs", colors))
            .child(
                div()
                    .text_xs()
                    .text_color(colors.text_secondary)
                    .child(format!(
                        "Fetch current container stdout/stderr for {}",
                        resource.name
                    )),
            )
            .child(ui_button_with_icon(
                "inspector-stream-logs",
                icons::LOGS,
                "Load Recent Logs",
                ButtonVariant::Primary,
                colors,
                move |_, win, app| on_view_logs(pod_name.clone(), win, app),
            ))
            .into_any_element()
    }

    fn render_telemetry_tab(
        resource: &ResourceItem,
        glass_style: GlassStyle,
        snapshot: &ObservabilitySnapshot,
        is_loading: bool,
        colors: &ThemeColors,
    ) -> AnyElement {
        let namespace = resource.namespace.clone();
        let is_workload = matches!(
            resource.kind,
            ResourceKind::Pod
                | ResourceKind::Deployment
                | ResourceKind::StatefulSet
                | ResourceKind::DaemonSet
                | ResourceKind::ReplicaSet
        );

        let scrapes: Vec<&crate::observability::DirectScrape> = snapshot
            .direct_scrapes
            .iter()
            .filter(|scrape| match resource.kind {
                ResourceKind::Namespace => scrape.namespace == resource.name,
                ResourceKind::Pod => {
                    namespace.as_deref() == Some(scrape.namespace.as_str())
                        && scrape.pod == resource.name
                }
                ResourceKind::Deployment
                | ResourceKind::StatefulSet
                | ResourceKind::DaemonSet
                | ResourceKind::ReplicaSet => {
                    namespace.as_deref() == Some(scrape.namespace.as_str())
                        && (scrape.pod == resource.name
                            || scrape.pod.starts_with(&format!("{}-", resource.name)))
                }
                _ => namespace.as_deref() == Some(scrape.namespace.as_str()),
            })
            .collect();

        let services: Vec<&ServiceHealth> = snapshot
            .service_health
            .iter()
            .filter(|service| match resource.kind {
                ResourceKind::Namespace => service.namespace == resource.name,
                ResourceKind::Service => {
                    service.service == resource.name
                        && namespace
                            .as_deref()
                            .is_none_or(|ns| service.namespace == ns)
                }
                _ => namespace
                    .as_deref()
                    .is_none_or(|ns| service.namespace == ns),
            })
            .collect();
        let databases: Vec<&DatabaseHealth> = snapshot
            .database_health
            .iter()
            .filter(|database| match resource.kind {
                ResourceKind::Namespace => database.namespace == resource.name,
                ResourceKind::Service => {
                    database.service == resource.name
                        && namespace
                            .as_deref()
                            .is_none_or(|ns| database.namespace == ns)
                }
                _ => namespace
                    .as_deref()
                    .is_none_or(|ns| database.namespace == ns),
            })
            .collect();

        let mut events: Vec<&TelemetryEvent> = snapshot
            .events
            .iter()
            .filter(|event| match resource.kind {
                ResourceKind::Namespace => event.namespace == resource.name,
                _ => namespace
                    .as_deref()
                    .is_none_or(|ns| event.namespace.is_empty() || event.namespace == ns),
            })
            .collect();
        if is_workload && namespace.is_some() {
            let prefix = format!("{}-", resource.name);
            let specific: Vec<&TelemetryEvent> = events
                .iter()
                .copied()
                .filter(|event| {
                    !event.pod.is_empty()
                        && (event.pod == resource.name || event.pod.starts_with(&prefix))
                })
                .collect();
            if !specific.is_empty() {
                events = specific;
            }
        }
        if resource.kind == ResourceKind::Service {
            let specific: Vec<&TelemetryEvent> = events
                .iter()
                .copied()
                .filter(|event| event.service == resource.name)
                .collect();
            if !specific.is_empty() {
                events = specific;
            }
        }

        let mut content = div().flex().flex_col().gap_4().w_full();

        if !snapshot.backends.is_empty() {
            let backend_cards = snapshot.backends.iter().map(|backend| {
                let dot = if backend.connected {
                    colors.status_ok
                } else {
                    colors.text_muted
                };
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .px_2()
                    .py_1()
                    .rounded(px(6.0))
                    .bg(Hsla::from(colors.bg_element).alpha(0.45))
                    .child(icons::icon(
                        if dot == colors.status_ok {
                            icons::CHECK
                        } else {
                            icons::INFO
                        },
                        11.0,
                        dot,
                    ))
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_secondary)
                            .child(backend.kind.label()),
                    )
            });
            content = content.child(div().flex().flex_wrap().gap_1p5().children(backend_cards));
        }

        if scrapes.is_empty() && services.is_empty() && databases.is_empty() && events.is_empty() {
            content = content.child(
                div()
                    .flex()
                    .flex_col()
                    .p_4()
                    .gap_2()
                    .glass_card(glass_style, colors)
                    .child(ui_section_header("Telemetry", colors))
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child(if is_loading {
                                "Collecting application telemetry…"
                            } else {
                                "No application telemetry reported for this resource yet. Enable discovery or annotate pods with prometheus.io/scrape in Settings."
                            }),
                    ),
            );
            return content.into_any_element();
        }

        if !scrapes.is_empty() {
            let mut card = div()
                .flex()
                .flex_col()
                .p_4()
                .gap_3()
                .glass_card(glass_style, colors)
                .child(ui_section_header("Direct Pod Metrics", colors));
            for scrape in scrapes {
                let target = format!("{}/{}:{}", scrape.namespace, scrape.pod, scrape.port);
                let mut target_card = div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .rounded_lg()
                    .bg(Hsla::from(colors.bg_app).alpha(0.55))
                    .border_1()
                    .border_color(colors.border_subtle)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .truncate()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(colors.text_primary)
                                    .child(target),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(colors.text_muted)
                                    .child(scrape.path.clone()),
                            ),
                    );
                if let Some(error) = &scrape.error {
                    target_card = target_card.child(
                        div()
                            .text_xs()
                            .text_color(colors.status_error)
                            .child(format!("Scrape failed: {error}")),
                    );
                } else if scrape.samples.is_empty() {
                    target_card = target_card.child(
                        div()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child("Endpoint responded without numeric samples"),
                    );
                } else {
                    let shown = scrape.samples.iter().take(18).map(|sample| {
                        div()
                            .truncate()
                            .font_family(crate::theme::FONT_MONO)
                            .text_xs()
                            .text_color(colors.text_secondary)
                            .child(Self::format_metric_sample(sample))
                    });
                    target_card =
                        target_card.child(div().flex().flex_col().gap_0p5().children(shown));
                    if scrape.total_samples > 18 {
                        target_card = target_card.child(
                            div()
                                .text_xs()
                                .text_color(colors.text_muted)
                                .child(format!("Showing 18 of {} samples", scrape.total_samples)),
                        );
                    }
                }
                card = card.child(target_card);
            }
            content = content.child(card);
        }

        if !services.is_empty() {
            let mut card = div()
                .flex()
                .flex_col()
                .p_4()
                .gap_2()
                .glass_card(glass_style, colors)
                .child(ui_section_header("Service RED Metrics", colors));
            for service in services {
                let error_color = if service.error_rate_percent >= 5.0 {
                    colors.status_error
                } else if service.error_rate_percent >= 1.0 {
                    colors.status_warning
                } else {
                    colors.status_ok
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
                card =
                    card.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .p_2p5()
                            .rounded_lg()
                            .bg(Hsla::from(colors.bg_element).alpha(0.35))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div()
                                            .truncate()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(colors.text_primary)
                                            .child(service.service.clone()),
                                    )
                                    .child(div().text_xs().text_color(colors.text_muted).child(
                                        if service.namespace.is_empty() {
                                            "—".to_string()
                                        } else {
                                            service.namespace.clone()
                                        },
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_3()
                                    .text_xs()
                                    .child(
                                        div()
                                            .text_color(colors.text_secondary)
                                            .child(format!("{:.2} req/s", service.request_rate)),
                                    )
                                    .child(div().text_color(error_color).child(format!(
                                        "{:.1}% errors",
                                        service.error_rate_percent
                                    )))
                                    .child(
                                        div()
                                            .text_color(colors.text_secondary)
                                            .child(format!("p95 {p95}")),
                                    ),
                            ),
                    );
            }
            content = content.child(card);
        }

        if !databases.is_empty() {
            let mut card = div()
                .flex()
                .flex_col()
                .p_4()
                .gap_2()
                .glass_card(glass_style, colors)
                .child(ui_section_header("Database Client Metrics", colors));
            for database in databases {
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
                card = card.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .p_2p5()
                        .rounded_lg()
                        .bg(Hsla::from(colors.bg_element).alpha(0.35))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .truncate()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(colors.text_primary)
                                        .child(database.service.clone()),
                                )
                                .child(div().text_xs().text_color(colors.text_muted).child(
                                    if database.namespace.is_empty() {
                                        "—".to_string()
                                    } else {
                                        database.namespace.clone()
                                    },
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .text_xs()
                                .child(
                                    div()
                                        .text_color(colors.text_secondary)
                                        .child(format!("{:.2} ops/s", database.operation_rate)),
                                )
                                .child(
                                    div()
                                        .text_color(colors.text_secondary)
                                        .child(format!("p95 {p95}")),
                                ),
                        ),
                );
            }
            content = content.child(card);
        }

        if !events.is_empty() {
            let mut card = div()
                .flex()
                .flex_col()
                .p_4()
                .gap_2()
                .glass_card(glass_style, colors)
                .child(ui_section_header("OTel / Application Events", colors));
            for event in events.into_iter().take(12) {
                card = card.child(Self::render_otel_event(event, colors));
            }
            content = content.child(card);
        }

        content.into_any_element()
    }

    fn format_metric_sample(sample: &MetricSample) -> String {
        let labels = if sample.labels.is_empty() {
            String::new()
        } else {
            let rendered = sample
                .labels
                .iter()
                .map(|(key, value)| format!("{key}=\"{value}\""))
                .collect::<Vec<_>>()
                .join(",");
            format!("{{{rendered}}}")
        };
        let value = if sample.value.fract() == 0.0 && sample.value.abs() < 1e12 {
            format!("{:.0}", sample.value)
        } else {
            format!("{:.4}", sample.value)
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_string()
        };
        format!("{}{labels} {value}", sample.name)
    }

    fn render_otel_event(event: &TelemetryEvent, colors: &ThemeColors) -> impl IntoElement {
        let severity_color = match event.severity.as_str() {
            "ERROR" => colors.status_error,
            "WARN" => colors.status_warning,
            _ => colors.status_info,
        };
        let title = if event.name.is_empty() {
            event.service.clone()
        } else {
            format!("{} · {}", event.service, event.name)
        };
        let origin = [event.namespace.clone(), event.pod.clone()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("/");
        let trace = event
            .trace_id
            .as_ref()
            .map(|trace| format!(" · trace {}", trace.chars().take(12).collect::<String>()))
            .unwrap_or_default();

        div()
            .flex()
            .flex_col()
            .gap_1()
            .p_2p5()
            .rounded_lg()
            .bg(Hsla::from(colors.bg_element).alpha(0.35))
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
                            .min_w_0()
                            .child(icons::icon(
                                if severity_color == colors.status_error {
                                    icons::CLOSE
                                } else if severity_color == colors.status_warning {
                                    icons::ALERT
                                } else {
                                    icons::INFO
                                },
                                11.0,
                                severity_color,
                            ))
                            .child(
                                div()
                                    .truncate()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(colors.text_primary)
                                    .child(title),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child(relative_time(event.timestamp_ms)),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(colors.text_secondary)
                    .child(format!("{}{}", event.body, trace)),
            )
            .when(!origin.is_empty(), |el| {
                el.child(div().text_xs().text_color(colors.text_muted).child(origin))
            })
    }
}

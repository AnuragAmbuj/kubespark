use gpui::prelude::*;
use gpui::*;

use crate::kubernetes::{ResourceItem, ResourceKind};
use crate::theme::ThemeColors;
use crate::ui::components::{ui_badge, ui_button, ui_kv_row, ui_section_header, ButtonVariant};
use crate::ui::glass::{GlassExt, GlassStyle};
use crate::ui::icons;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InspectorTab {
    Summary,
    Yaml,
    Logs,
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
        on_admin: impl Fn(AdminAction, ResourceItem, &mut Window, &mut App) + 'static + Clone,
        pending_delete: Option<ResourceItem>,
        is_deleting: bool,
        on_confirm_delete: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_cancel_delete: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let mut base = div()
            .flex()
            .flex_col()
            .size_full()
            .glass_panel(glass_style, colors)
            .border_l_1()
            .border_color(colors.border)
            .child(Self::render_header(
                selected.as_ref(),
                glass_style,
                on_close,
                colors,
            ));

        if let Some(resource) = selected {
            base = base
                .child(Self::render_tab_bar(active_tab, on_tab_change, colors))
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
                                on_admin,
                                pending_delete.as_ref(),
                                is_deleting,
                                on_confirm_delete,
                                on_cancel_delete,
                                colors,
                            )
                            .into_any_element(),
                            InspectorTab::Yaml => {
                                Self::render_yaml_tab(&resource, glass_style, colors)
                                    .into_any_element()
                            }
                            InspectorTab::Logs => {
                                Self::render_logs_tab(&resource, glass_style, on_view_logs, colors)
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
                    }),
            )
            .child(
                div()
                    .id("close-detail-btn")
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
        on_tab_change: impl Fn(InspectorTab, &mut Window, &mut App) + 'static + Clone,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let tabs = [
            ("Summary", InspectorTab::Summary),
            ("YAML", InspectorTab::Yaml),
            ("Logs", InspectorTab::Logs),
        ];

        div()
            .flex()
            .items_center()
            .gap_1()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(colors.border)
            .children(tabs.into_iter().map(move |(label, tab)| {
                let is_active = active_tab == tab;
                let on_change = on_tab_change.clone();
                div()
                    .id(SharedString::from(format!("inspector-tab-{}", label)))
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(28.0))
                    .rounded_md()
                    .text_xs()
                    .cursor(CursorStyle::PointingHand)
                    .bg(if is_active {
                        colors.bg_element
                    } else {
                        rgb(0x000000)
                    })
                    .when(!is_active, |el| el.bg(Hsla::transparent_black()))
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
        on_admin: impl Fn(AdminAction, ResourceItem, &mut Window, &mut App) + 'static + Clone,
        pending_delete: Option<&ResourceItem>,
        is_deleting: bool,
        on_confirm_delete: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_cancel_delete: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let status_color = match resource.status.as_str() {
            "Running" | "Ready" | "Succeeded" => colors.status_ok,
            "Pending" | "ContainerCreating" => colors.status_warning,
            "Failed" | "Error" | "CrashLoopBackOff" => colors.status_error,
            _ => colors.text_muted,
        };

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

        let mut actions = div().flex().flex_col().gap_2();

        if resource.kind == ResourceKind::Pod {
            let pod_name = resource.name.clone();
            actions = actions.child(ui_button(
                "inspector-open-logs",
                "View Pod Logs",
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
            actions = actions.child(ui_button(
                "inspector-restart-btn",
                "Restart Rollout",
                ButtonVariant::Secondary,
                colors,
                move |_, win, app| on_restart(res_restart.clone(), win, app),
            ));
        }

        let mut admin_buttons: Vec<(SharedString, String, AdminAction)> = Vec::new();
        match resource.kind {
            ResourceKind::Pod => {
                admin_buttons.push((
                    "inspector-exec-btn".into(),
                    "Exec Command".to_string(),
                    AdminAction::Exec,
                ));
                admin_buttons.push((
                    "inspector-port-forward-btn".into(),
                    "Port Forward".to_string(),
                    AdminAction::PortForward,
                ));
            }
            ResourceKind::Service => {
                admin_buttons.push((
                    "inspector-port-forward-btn".into(),
                    "Port Forward".to_string(),
                    AdminAction::PortForward,
                ));
            }
            ResourceKind::Deployment | ResourceKind::StatefulSet | ResourceKind::ReplicaSet => {
                admin_buttons.push((
                    "inspector-scale-btn".into(),
                    "Scale Replicas".to_string(),
                    AdminAction::Scale,
                ));
            }
            _ => {}
        }
        if resource.kind == ResourceKind::Deployment {
            admin_buttons.push((
                "inspector-rollout-undo-btn".into(),
                "Rollback Revision".to_string(),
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
                "inspector-cordon-btn".into(),
                if unschedulable {
                    "Uncordon Node".to_string()
                } else {
                    "Cordon Node".to_string()
                },
                AdminAction::Cordon,
            ));
            admin_buttons.push((
                "inspector-drain-btn".into(),
                "Drain Node".to_string(),
                AdminAction::Drain,
            ));
        }
        admin_buttons.push((
            "inspector-edit-yaml-btn".into(),
            "Edit YAML".to_string(),
            AdminAction::EditYaml,
        ));

        for (id, label, action) in admin_buttons {
            let res = resource.clone();
            let on_admin = on_admin.clone();
            actions = actions.child(ui_button(
                id,
                label,
                ButtonVariant::Secondary,
                colors,
                move |_, win, app| on_admin(action, res.clone(), win, app),
            ));
        }

        let delete_pending = pending_delete.is_some_and(|pending| {
            pending.kind == resource.kind
                && pending.name == resource.name
                && pending.namespace == resource.namespace
        });

        if delete_pending {
            let mut confirmation = div()
                .flex()
                .flex_col()
                .gap_3()
                .p_4()
                .rounded_lg()
                .border_1()
                .border_color(colors.status_error)
                .child(ui_section_header("Confirm deletion", colors))
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.text_secondary)
                        .child(format!(
                            "Delete {} '{}'? This action cannot be undone.",
                            resource.kind.display_name(),
                            resource.name
                        )),
                );

            if is_deleting {
                confirmation = confirmation.child(
                    div()
                        .text_xs()
                        .text_color(colors.text_muted)
                        .child("Deleting resource…"),
                );
            } else {
                confirmation = confirmation.child(
                    div()
                        .flex()
                        .gap_2()
                        .child(ui_button(
                            "inspector-confirm-delete-btn",
                            "Confirm Delete",
                            ButtonVariant::Danger,
                            colors,
                            on_confirm_delete,
                        ))
                        .child(ui_button(
                            "inspector-cancel-delete-btn",
                            "Cancel",
                            ButtonVariant::Secondary,
                            colors,
                            on_cancel_delete,
                        )),
                );
            }
            actions = actions.child(confirmation);
        } else {
            let res_del = resource.clone();
            actions = actions.child(ui_button(
                "inspector-delete-btn",
                "Delete Resource",
                ButtonVariant::Secondary,
                colors,
                move |_, win, app| on_delete(res_del.clone(), win, app),
            ));
        }

        div().flex().flex_col().gap_4().child(card).child(actions)
    }

    fn render_yaml_tab(
        resource: &ResourceItem,
        glass_style: GlassStyle,
        colors: &ThemeColors,
    ) -> impl IntoElement {
        let yaml_preview = if let Ok(yaml) = crate::kubernetes::KubeClient::resource_yaml(resource)
        {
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

        div()
            .flex()
            .flex_col()
            .flex_1()
            .p_4()
            .gap_2()
            .glass_card(glass_style, colors)
            .child(ui_section_header("Manifest Preview", colors))
            .child(
                div()
                    .flex_1()
                    .p_3()
                    .rounded_lg()
                    .bg(colors.bg_app)
                    .border_1()
                    .border_color(colors.border)
                    .font_family("JetBrains Mono, Menlo, Monaco, monospace")
                    .text_xs()
                    .text_color(colors.text_secondary)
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
            .child(ui_button(
                "inspector-stream-logs",
                "Load Recent Logs",
                ButtonVariant::Primary,
                colors,
                move |_, win, app| on_view_logs(pod_name.clone(), win, app),
            ))
            .into_any_element()
    }
}

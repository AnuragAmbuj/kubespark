pub mod quiet_modules;

use crate::core::capabilities::ClusterCapabilities;
use crate::core::inspector_trait::BadgeTone;
use crate::modules::extensions::databases::CnpgClusterInfo;
use crate::modules::extensions::kubevirt::{VirtualMachineInfo, VmAction};
use crate::modules::gpu::dcgm::DcgmGpuMetrics;
use crate::modules::gpu::discovery::NodeGpuInfo;
use crate::modules::inference::detector::{InferenceEngine, InferenceWorkload};
use crate::modules::snapshot::{
    AcceleratorSnapshot, DataSnapshot, ExtensionSnapshot, ExtensionViewKind, InferenceRow,
    InferenceSnapshot, TrainingSnapshot,
};
use crate::modules::training::grouping::TrainingJobGroup;
use crate::modules::training::rank_logs::pod_short_name;
use crate::theme::ThemeColors;
use crate::ui::components::{ui_badge, ui_button_with_icon, ButtonVariant, TooltipExt};
use crate::ui::glass::{GlassExt, GlassStyle};
use crate::ui::icons;
use crate::ui::sparkline::sparkline;
use gpui::prelude::*;
use gpui::*;
use std::rc::Rc;
use std::time::Duration;

pub type TabCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;
pub type WorkloadCallback = Rc<dyn Fn(InferenceWorkload, &mut Window, &mut App)>;
pub type GroupCallback = Rc<dyn Fn(TrainingJobGroup, &mut Window, &mut App)>;
pub type ClusterCallback = Rc<dyn Fn(CnpgClusterInfo, &mut Window, &mut App)>;
pub type VmActionCallback = Rc<dyn Fn(VirtualMachineInfo, VmAction, &mut Window, &mut App)>;
pub type VmCallback = Rc<dyn Fn(VirtualMachineInfo, &mut Window, &mut App)>;

#[derive(Clone)]
pub struct ExtensionViewActions {
    pub on_select_tab: TabCallback,
    pub on_smoke_test: WorkloadCallback,
    pub on_rank_logs: GroupCallback,
    pub on_cnpg_backup: ClusterCallback,
    pub on_cnpg_reload: ClusterCallback,
    pub on_vm_action: VmActionCallback,
    pub on_vm_serial: VmCallback,
    pub on_vm_vnc: VmCallback,
}

impl ExtensionViewActions {
    pub fn noop() -> Self {
        Self {
            on_select_tab: Rc::new(|_, _, _| {}),
            on_smoke_test: Rc::new(|_, _, _| {}),
            on_rank_logs: Rc::new(|_, _, _| {}),
            on_cnpg_backup: Rc::new(|_, _, _| {}),
            on_cnpg_reload: Rc::new(|_, _, _| {}),
            on_vm_action: Rc::new(|_, _, _, _| {}),
            on_vm_serial: Rc::new(|_, _, _| {}),
            on_vm_vnc: Rc::new(|_, _, _| {}),
        }
    }
}

fn badge_color(tone: BadgeTone, colors: &ThemeColors) -> Rgba {
    match tone {
        BadgeTone::Neutral => colors.text_secondary,
        BadgeTone::Info => colors.status_info,
        BadgeTone::Success => colors.status_ok,
        BadgeTone::Warning => colors.status_warning,
        BadgeTone::Danger => colors.status_error,
    }
}

fn tone_badge(
    label: impl Into<SharedString>,
    tone: BadgeTone,
    colors: &ThemeColors,
) -> impl IntoElement {
    ui_badge(
        label,
        badge_color(tone, colors),
        false,
        GlassStyle::default(),
    )
}

fn panel(colors: &ThemeColors) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .p_4()
        .rounded_lg()
        .bg(colors.bg_panel)
        .border_1()
        .border_color(colors.border_subtle)
}

fn stat_chip(
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    colors: &ThemeColors,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_0p5()
        .px_3()
        .py_2()
        .rounded_md()
        .bg(colors.bg_element)
        .child(
            div()
                .text_xs()
                .text_color(colors.text_muted)
                .child(label.into()),
        )
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_primary)
                .child(value.into()),
        )
}

fn tab_icon(label: &str) -> Option<&'static str> {
    match label {
        "Nodes & Topology" => Some(icons::NODE),
        "Idle Waste" => Some(icons::COST),
        "DRA Claims" => Some(icons::PERSISTENT_VOLUME_CLAIM),
        "Queues & Quotas" => Some(icons::SCALE),
        "Training Jobs" => Some(icons::TRAINING),
        _ => None,
    }
}

fn render_tabs(
    tabs: &[&'static str],
    active: usize,
    colors: &ThemeColors,
    on_select: &TabCallback,
) -> impl IntoElement {
    let mut row = div().flex().items_center().gap_1();
    for (index, label) in tabs.iter().enumerate() {
        let is_active = index == active;
        let on_select = on_select.clone();
        let icon_color = if is_active {
            colors.text_secondary
        } else {
            colors.text_muted
        };
        let mut tab = div()
            .id(SharedString::from(format!("ext-tab-{index}")))
            .px_3()
            .h(px(30.0))
            .flex()
            .items_center()
            .gap_1p5()
            .rounded_md()
            .cursor(CursorStyle::PointingHand)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .when(is_active, |tab| {
                tab.bg(colors.bg_element).text_color(colors.text_primary)
            })
            .when(!is_active, |tab| {
                tab.text_color(colors.text_secondary)
                    .hover(move |style| style.bg(colors.bg_element_hover))
            })
            .on_click(move |_, window, cx| on_select(index, window, cx));
        if let Some(icon_path) = tab_icon(label) {
            tab = tab.child(icons::icon(icon_path, 12.0, icon_color));
        }
        row = row.child(tab.child(*label));
    }
    row
}

fn action_button(
    id: impl Into<SharedString>,
    icon_path: &'static str,
    label: &'static str,
    enabled: bool,
    variant: ButtonVariant,
    colors: &ThemeColors,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let id: SharedString = id.into();
    if enabled {
        ui_button_with_icon(id, icon_path, label, variant, colors, on_click).into_any_element()
    } else {
        div()
            .id(id)
            .h(px(36.0))
            .px_4()
            .flex()
            .items_center()
            .justify_center()
            .gap_1p5()
            .rounded_md()
            .bg(colors.bg_element)
            .border_1()
            .border_color(colors.border_subtle)
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.text_muted)
            .cursor(CursorStyle::Arrow)
            .tooltip_content(
                "Read-only mode enabled",
                "Disable Read-only mode in Settings to run this action",
                colors,
            )
            .child(icons::icon(icon_path, 14.0, colors.text_muted))
            .child(label)
            .into_any_element()
    }
}

fn format_duration(duration: Duration) -> String {
    let secs = duration.as_secs();
    if secs >= 3600 {
        format!("{}h {}m", secs / 3600, (secs % 3600) / 60)
    } else if secs >= 60 {
        format!("{}m", secs / 60)
    } else {
        format!("{secs}s")
    }
}

fn format_elapsed(seconds: Option<i64>) -> String {
    match seconds {
        Some(seconds) if seconds >= 3600 => {
            format!("{}h {}m", seconds / 3600, (seconds % 3600) / 60)
        }
        Some(seconds) if seconds >= 60 => format!("{}m", seconds / 60),
        Some(seconds) => format!("{seconds}s"),
        None => "—".to_string(),
    }
}

fn bar_segment(width: f32, color: Rgba) -> impl IntoElement {
    div()
        .h(px(10.0))
        .w(px(width.max(1.0)))
        .rounded_sm()
        .bg(color)
}

#[allow(clippy::too_many_arguments)]
fn render_view_shell(
    kind: ExtensionViewKind,
    subtitle: &str,
    loading: bool,
    snapshot: Option<&ExtensionSnapshot>,
    colors: &ThemeColors,
    glass_style: GlassStyle,
    tabs: Option<(&[&'static str], usize, TabCallback)>,
    content: AnyElement,
) -> AnyElement {
    let header_icon = match kind {
        ExtensionViewKind::Accelerators => icons::ACCELERATORS,
        ExtensionViewKind::Inference => icons::INFERENCE,
        ExtensionViewKind::Training => icons::TRAINING,
        ExtensionViewKind::Data => icons::STORAGE,
        ExtensionViewKind::VirtualMachines => icons::VIRTUAL_MACHINE,
    };
    let mut header = div()
        .flex()
        .flex_col()
        .gap_2()
        .px_5()
        .py_4()
        .border_b_1()
        .border_color(colors.border_subtle)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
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
                                .child(icons::icon(header_icon, 18.0, colors.accent))
                                .child(
                                    div()
                                        .text_base()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(colors.text_primary)
                                        .child(kind.label()),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors.text_muted)
                                .child(subtitle.to_string()),
                        ),
                )
                .when(loading, |row| {
                    row.child(
                        div()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child("Refreshing…"),
                    )
                }),
        );
    if let Some((tabs, active, on_select)) = tabs {
        header = header.child(render_tabs(tabs, active, colors, &on_select));
    }
    let mut notes = Vec::new();
    if let Some(snapshot) = snapshot {
        for note in &snapshot.rbac_notes {
            notes.push(note.clone());
        }
        for error in &snapshot.errors {
            notes.push(error.clone());
        }
    }
    let note_row = if notes.is_empty() {
        None
    } else {
        Some(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .px_5()
                .py_2()
                .border_b_1()
                .border_color(colors.border_subtle)
                .children(notes.into_iter().take(4).map(|note| {
                    div()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(colors.bg_element)
                        .text_xs()
                        .text_color(colors.status_warning)
                        .child(note)
                })),
        )
    };
    div()
        .flex()
        .flex_col()
        .size_full()
        .glass_panel(glass_style, colors)
        .child(header)
        .children(note_row)
        .child(
            div()
                .id(SharedString::from(format!(
                    "extension-scroll-{}",
                    kind.key()
                )))
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p_5()
                .child(content),
        )
        .into_any_element()
}

fn render_empty_state(title: &str, subtitle: &str, colors: &ThemeColors) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_1p5()
        .py_12()
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_secondary)
                .child(title.to_string()),
        )
        .child(
            div()
                .text_xs()
                .text_color(colors.text_muted)
                .child(subtitle.to_string()),
        )
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
pub fn render_extension_view(
    kind: ExtensionViewKind,
    capabilities: ClusterCapabilities,
    active_tab: usize,
    snapshot: Option<&ExtensionSnapshot>,
    loading: bool,
    read_only: bool,
    colors: &ThemeColors,
    glass_style: GlassStyle,
    actions: &ExtensionViewActions,
) -> AnyElement {
    match kind {
        ExtensionViewKind::Accelerators => {
            let tabs: Vec<&'static str> = if capabilities.any_dra() {
                vec!["Nodes & Topology", "Idle Waste", "DRA Claims"]
            } else {
                vec!["Nodes & Topology", "Idle Waste"]
            };
            let active = active_tab.min(tabs.len().saturating_sub(1));
            let content = snapshot
                .map(|snapshot| match active {
                    0 => render_topology(&snapshot.accelerator, colors),
                    1 => render_idle_waste(&snapshot.accelerator, colors),
                    _ => render_dra_claims(&snapshot.accelerator, colors),
                })
                .unwrap_or_else(|| {
                    render_empty_state(
                        "Loading accelerator data…",
                        "Inspecting nodes, GPUs and DRA claims.",
                        colors,
                    )
                });
            render_view_shell(
                kind,
                "Static GPU/MIG allocation, DRA placement, live DCGM telemetry and idle waste",
                loading,
                snapshot,
                colors,
                glass_style,
                Some((&tabs, active, actions.on_select_tab.clone())),
                content,
            )
        }
        ExtensionViewKind::Inference => {
            let content = snapshot
                .map(|snapshot| render_inference(&snapshot.inference, colors, actions, read_only))
                .unwrap_or_else(|| {
                    render_empty_state(
                        "Loading inference workloads…",
                        "Detecting engines and scraping telemetry.",
                        colors,
                    )
                });
            render_view_shell(
                kind,
                "vLLM, SGLang, Triton, TGI and Ollama workloads with KV cache, throughput and startup tracking",
                loading,
                snapshot,
                colors,
                glass_style,
                None,
                content,
            )
        }
        ExtensionViewKind::Training => {
            let tabs: [&'static str; 2] = ["Queues & Quotas", "Training Jobs"];
            let active = active_tab.min(tabs.len() - 1);
            let content = snapshot
                .map(|snapshot| match active {
                    0 => render_training_queues(&snapshot.training, colors),
                    _ => render_training_jobs(&snapshot.training, colors, actions),
                })
                .unwrap_or_else(|| {
                    render_empty_state(
                        "Loading training workloads…",
                        "Reading Kueue, Volcano and grouped jobs.",
                        colors,
                    )
                });
            render_view_shell(
                kind,
                "Kueue and Volcano quota visualization plus grouped distributed training jobs",
                loading,
                snapshot,
                colors,
                glass_style,
                Some((&tabs, active, actions.on_select_tab.clone())),
                content,
            )
        }
        ExtensionViewKind::Data => {
            let content = snapshot
                .map(|snapshot| render_data_view(&snapshot.data, colors, actions, read_only))
                .unwrap_or_else(|| {
                    render_empty_state(
                        "Loading data workloads…",
                        "Inspecting CNPG, Strimzi and Valkey/Redis workloads.",
                        colors,
                    )
                });
            render_view_shell(
                kind,
                "CloudNativePG, Strimzi Kafka and Valkey/Redis clustering with role-aware actions",
                loading,
                snapshot,
                colors,
                glass_style,
                None,
                content,
            )
        }
        ExtensionViewKind::VirtualMachines => {
            let content = snapshot
                .map(|snapshot| {
                    render_virtual_machines(&snapshot.virtual_machines, colors, actions, read_only)
                })
                .unwrap_or_else(|| {
                    render_empty_state(
                        "Loading virtual machines…",
                        "Inspecting KubeVirt VMs and VMIs.",
                        colors,
                    )
                });
            render_view_shell(
                kind,
                "KubeVirt virtual machines with lifecycle subresources, serial console and VNC bridge",
                loading,
                snapshot,
                colors,
                glass_style,
                None,
                content,
            )
        }
    }
}

fn render_topology(snapshot: &AcceleratorSnapshot, colors: &ThemeColors) -> AnyElement {
    if snapshot.gpu_nodes.is_empty() {
        return render_empty_state(
            "No GPU nodes detected",
            "Nodes with GPU extended resources or accelerator labels appear here.",
            colors,
        );
    }
    let mut container = div().flex().flex_col().gap_4();
    for node in &snapshot.gpu_nodes {
        container = container.child(render_gpu_node_card(node, snapshot, colors));
    }
    container.into_any_element()
}

fn render_gpu_node_card(
    node: &NodeGpuInfo,
    snapshot: &AcceleratorSnapshot,
    colors: &ThemeColors,
) -> AnyElement {
    let dcgm = snapshot.dcgm_for_node(&node.node_name);
    let mut devices = div().flex().flex_wrap().gap_2();
    if dcgm.is_empty() {
        for index in 0..node.total_gpus.max(1) {
            devices = devices.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_3()
                    .w(px(180.0))
                    .rounded_md()
                    .bg(colors.bg_element)
                    .border_1()
                    .border_color(colors.border_subtle)
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors.text_primary)
                            .child(format!("GPU {index}")),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child("No DCGM telemetry"),
                    ),
            );
        }
    } else {
        for metrics in dcgm {
            devices = devices.child(render_dcgm_device_card(metrics, colors));
        }
    }
    let mut mig_boxes = div().flex().flex_wrap().gap_2();
    for resource in node
        .resources
        .iter()
        .filter(|resource| resource.key.starts_with("nvidia.com/mig-"))
    {
        for index in 0..resource.quantity {
            let label = resource.key.trim_start_matches("nvidia.com/");
            mig_boxes = mig_boxes.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_2()
                    .w(px(140.0))
                    .rounded_md()
                    .bg(Hsla::from(colors.status_info).alpha(0.12))
                    .border_1()
                    .border_color(Hsla::from(colors.status_info).alpha(0.45))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors.status_info)
                            .child(format!("{label} #{index}")),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child("MIG slice"),
                    ),
            );
        }
    }
    panel(colors)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.text_primary)
                                .child(node.node_name.clone()),
                        )
                        .child(
                            div().text_xs().text_color(colors.text_muted).child(
                                node.model
                                    .clone()
                                    .unwrap_or_else(|| "Unknown accelerator".into()),
                            ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(tone_badge(
                            format!("{} GPU", node.total_gpus),
                            BadgeTone::Info,
                            colors,
                        ))
                        .when_some(node.time_slicing_badge(), |row, label| {
                            row.child(tone_badge(label, BadgeTone::Warning, colors))
                        })
                        .when_some(node.mig_strategy.clone(), |row, strategy| {
                            row.child(tone_badge(
                                format!("MIG {strategy}"),
                                BadgeTone::Neutral,
                                colors,
                            ))
                        })
                        .when_some(node.vram_mib, |row, vram| {
                            row.child(tone_badge(
                                format!("{vram} MiB VRAM"),
                                BadgeTone::Neutral,
                                colors,
                            ))
                        }),
                ),
        )
        .child(devices)
        .when(!node.mig_profiles.is_empty(), |card| {
            card.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.text_muted)
                            .child("MIG slices"),
                    )
                    .child(mig_boxes),
            )
        })
        .into_any_element()
}

fn render_dcgm_device_card(metrics: &DcgmGpuMetrics, colors: &ThemeColors) -> AnyElement {
    let util = metrics.gpu_util_pct.unwrap_or(0.0);
    let pod = metrics
        .key
        .pod_name
        .as_ref()
        .map(|pod| match metrics.key.pod_namespace.as_deref() {
            Some(namespace) if !namespace.is_empty() => format!("{namespace}/{pod}"),
            _ => pod.clone(),
        });
    div()
        .flex()
        .flex_col()
        .gap_1()
        .p_3()
        .w(px(190.0))
        .rounded_md()
        .bg(colors.bg_element)
        .border_1()
        .border_color(if pod.is_some() {
            Hsla::from(colors.accent).alpha(0.5)
        } else {
            Hsla::from(colors.border)
        })
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_primary)
                        .child(metrics.key.gpu_id.clone()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.text_secondary)
                        .child(format!("{util:.0}%")),
                ),
        )
        .child(
            div()
                .text_xs()
                .text_color(colors.text_muted)
                .child(pod.unwrap_or_else(|| "Unassigned".into())),
        )
        .child(
            div()
                .flex()
                .gap_2()
                .text_xs()
                .text_color(colors.text_secondary)
                .when_some(metrics.vram_pct, |row, pct| {
                    row.child(format!("VRAM {pct:.0}%"))
                })
                .when_some(metrics.temp_c, |row, temp| {
                    row.child(format!("{temp:.0}°C"))
                })
                .when_some(metrics.power_w, |row, power| {
                    row.child(format!("{power:.0}W"))
                }),
        )
        .into_any_element()
}

fn render_idle_waste(snapshot: &AcceleratorSnapshot, colors: &ThemeColors) -> AnyElement {
    if snapshot.idle.is_empty() {
        return render_empty_state(
            "No idle GPU pods",
            "Pods requesting GPUs below 5% utilization for 15 minutes are flagged here.",
            colors,
        );
    }
    let mut list = div().flex().flex_col().gap_2();
    for pod in &snapshot.idle {
        list = list.child(
            panel(colors)
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors.text_primary)
                                .child(format!("{}/{}", pod.namespace, pod.pod)),
                        )
                        .child(div().text_xs().text_color(colors.text_muted).child(format!(
                            "{} GPU requested · max util {:.1}%",
                            pod.gpu_count,
                            pod.max_util_pct.unwrap_or(0.0)
                        ))),
                )
                .child(tone_badge(
                    format!("Idle {}", format_duration(pod.idle_duration)),
                    BadgeTone::Warning,
                    colors,
                )),
        );
    }
    list.into_any_element()
}

fn render_dra_claims(snapshot: &AcceleratorSnapshot, colors: &ThemeColors) -> AnyElement {
    if snapshot.dra_claims.is_empty()
        && snapshot.dra_classes.is_empty()
        && snapshot.dra_slices.is_empty()
    {
        return render_empty_state(
            "No DRA claims found",
            "ResourceClaims, ResourceSlices and DeviceClasses appear here when DRA is in use.",
            colors,
        );
    }
    let mut container = div().flex().flex_col().gap_4();
    if !snapshot.dra_pending.is_empty() {
        let mut diagnoses = div().flex().flex_col().gap_2();
        for diagnosis in &snapshot.dra_pending {
            diagnoses = diagnoses.child(
                panel(colors)
                    .border_color(colors.status_warning)
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.status_warning)
                            .child(format!(
                                "Pending claim {} for {}/{}",
                                diagnosis.claim_name, diagnosis.namespace, diagnosis.pod_name
                            )),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_secondary)
                            .child(format!(
                                "reservedFor: {}",
                                diagnosis.reserved_for.join(", ")
                            )),
                    )
                    .when(!diagnosis.events.is_empty(), |card| {
                        card.child(
                            div()
                                .text_xs()
                                .text_color(colors.text_muted)
                                .child(diagnosis.events.join(" · ")),
                        )
                    }),
            );
        }
        container = container.child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.text_muted)
                        .child("Pending Diagnosis"),
                )
                .child(diagnoses),
        );
    }
    let mut tree = div().flex().flex_col().gap_3();
    for class in &snapshot.dra_classes {
        let mut class_card = panel(colors).child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_primary)
                        .child(class.name.clone()),
                )
                .when_some(class.driver.clone(), |row, driver| {
                    row.child(tone_badge(driver, BadgeTone::Info, colors))
                }),
        );
        for slice in snapshot.dra_slices.iter().filter(|slice| {
            class
                .driver
                .as_deref()
                .map(|driver| driver == slice.driver)
                .unwrap_or(true)
        }) {
            class_card = class_card.child(
                div()
                    .pl_3()
                    .text_xs()
                    .text_color(colors.text_secondary)
                    .child(format!(
                        "Slice {} · pool {} · node {} · {} devices",
                        slice.name,
                        slice.pool_name,
                        slice.node_name.clone().unwrap_or_else(|| "—".into()),
                        slice.devices.len()
                    )),
            );
        }
        tree = tree.child(class_card);
    }
    if !snapshot.dra_claims.is_empty() {
        let mut claims = div().flex().flex_col().gap_2();
        claims = claims.child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_muted)
                .child("ResourceClaims"),
        );
        for claim in &snapshot.dra_claims {
            let devices = claim
                .allocation
                .as_ref()
                .map(|allocation| {
                    allocation
                        .devices
                        .iter()
                        .map(|device| {
                            format!("{}/{}/{}", device.driver, device.pool, device.device)
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_else(|| "Unallocated".to_string());
            claims = claims.child(
                panel(colors)
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(colors.text_primary)
                                    .child(format!("{}/{}", claim.namespace, claim.name)),
                            )
                            .child(div().text_xs().text_color(colors.text_muted).child(devices)),
                    )
                    .child(tone_badge(
                        if claim.allocation.is_some() {
                            "Allocated"
                        } else {
                            "Pending"
                        },
                        if claim.allocation.is_some() {
                            BadgeTone::Success
                        } else {
                            BadgeTone::Warning
                        },
                        colors,
                    )),
            );
        }
        tree = tree.child(claims);
    }
    container = container.child(tree);
    container.into_any_element()
}

fn render_inference(
    snapshot: &InferenceSnapshot,
    colors: &ThemeColors,
    actions: &ExtensionViewActions,
    _read_only: bool,
) -> AnyElement {
    if snapshot.workloads.is_empty() && snapshot.crd_workloads.is_empty() {
        return render_empty_state(
            "No inference workloads detected",
            "vLLM, SGLang, Triton, TGI, Ollama pods and KServe, Ray, LWS, InferencePool resources appear here.",
            colors,
        );
    }
    let mut container = div().flex().flex_col().gap_3();
    if snapshot.proxy_denied {
        container = container.child(
            div()
                .p_3()
                .rounded_md()
                .bg(colors.bg_element)
                .text_xs()
                .text_color(colors.status_warning)
                .child("Insufficient RBAC to scrape Pod /metrics through the API proxy; live telemetry is unavailable for this session."),
        );
    }
    for row in &snapshot.workloads {
        container = container.child(render_inference_card(row, colors, actions));
    }
    if !snapshot.crd_workloads.is_empty() {
        let mut crd = div().flex().flex_col().gap_2();
        crd = crd.child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_muted)
                .child("CRD Inference Resources"),
        );
        for workload in &snapshot.crd_workloads {
            crd = crd.child(
                panel(colors)
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(colors.text_primary)
                                    .child(format!(
                                        "{} · {}/{}",
                                        workload.kind.label(),
                                        workload.namespace,
                                        workload.name
                                    )),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(colors.text_muted)
                                    .child(workload.status.clone()),
                            )
                            .when_some(workload.detail.clone(), |col, detail| {
                                col.child(
                                    div()
                                        .text_xs()
                                        .text_color(colors.text_secondary)
                                        .child(detail),
                                )
                            }),
                    )
                    .child(tone_badge(
                        if workload.ready { "Ready" } else { "Not ready" },
                        if workload.ready {
                            BadgeTone::Success
                        } else {
                            BadgeTone::Warning
                        },
                        colors,
                    )),
            );
        }
        container = container.child(crd);
    }
    container.into_any_element()
}

fn render_inference_card(
    row: &InferenceRow,
    colors: &ThemeColors,
    actions: &ExtensionViewActions,
) -> AnyElement {
    let workload = &row.workload;
    let mut card = panel(colors).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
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
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.text_primary)
                                    .child(format!("{}/{}", workload.namespace, workload.pod)),
                            )
                            .child(tone_badge(workload.engine.label(), BadgeTone::Info, colors))
                            .when_some(workload.parallelism_label(), |row, label| {
                                row.child(tone_badge(label, BadgeTone::Neutral, colors))
                            }),
                    )
                    .child(div().text_xs().text_color(colors.text_muted).child(format!(
                        "{} · model {} · API :{} · metrics :{}{}",
                        workload.workload_name,
                        workload.model.clone().unwrap_or_else(|| "—".into()),
                        workload.api_port,
                        workload.metrics_port,
                        workload.metrics_path
                    ))),
            )
            .child({
                let workload = workload.clone();
                let on_smoke_test = actions.on_smoke_test.clone();
                ui_button_with_icon(
                    SharedString::from(format!("smoke-{}-{}", workload.namespace, workload.pod)),
                    icons::ACTIVITY,
                    "Smoke Test",
                    ButtonVariant::Primary,
                    colors,
                    move |_, window, cx| on_smoke_test(workload.clone(), window, cx),
                )
            }),
    );
    let metrics = &row.metrics;
    let mut stats = div().flex().flex_wrap().gap_2();
    if let Some(kv) = metrics.kv_cache_pct {
        stats = stats.child(stat_chip("KV cache", format!("{kv:.0}%"), colors));
    }
    if let Some(running) = metrics.requests_running {
        stats = stats.child(stat_chip("Running", running.to_string(), colors));
    }
    if let Some(waiting) = metrics.requests_waiting {
        stats = stats.child(stat_chip("Waiting", waiting.to_string(), colors));
    }
    if let Some(tps) = metrics.gen_tokens_per_sec {
        stats = stats.child(stat_chip("Gen tok/s", format!("{tps:.1}"), colors));
    }
    if workload.engine == InferenceEngine::Ollama {
        stats = stats.child(stat_chip("Telemetry", "Ollama /api/tags on demand", colors));
    }
    card = card.child(stats);
    let kv_values: Vec<f32> = metrics
        .history_kv_cache
        .values()
        .into_iter()
        .map(|value| value as f32)
        .collect();
    let tps_values: Vec<f32> = metrics
        .history_tps
        .values()
        .into_iter()
        .map(|value| value as f32)
        .collect();
    if !kv_values.is_empty() || !tps_values.is_empty() {
        let baseline = Hsla::from(colors.border).alpha(0.55);
        card = card.child(
            div()
                .flex()
                .items_center()
                .gap_4()
                .when(!kv_values.is_empty(), |row| {
                    row.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().text_xs().text_color(colors.text_muted).child("KV"))
                            .child(sparkline(
                                &kv_values,
                                Some(100.0),
                                Hsla::from(colors.status_info),
                                baseline,
                                96.0,
                                20.0,
                            )),
                    )
                })
                .when(!tps_values.is_empty(), |row| {
                    row.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().text_xs().text_color(colors.text_muted).child("tok/s"))
                            .child(sparkline(
                                &tps_values,
                                None,
                                Hsla::from(colors.accent),
                                baseline,
                                96.0,
                                20.0,
                            )),
                    )
                }),
        );
    }
    if let Some(startup) = &row.startup {
        let mut startup_col = div()
            .flex()
            .flex_col()
            .gap_1()
            .p_3()
            .rounded_md()
            .bg(colors.bg_element)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.text_primary)
                            .child("Startup"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_secondary)
                            .child(startup.phase.clone()),
                    )
                    .when_some(startup.waiting_reason.clone(), |row, reason| {
                        row.child(tone_badge(reason, BadgeTone::Warning, colors))
                    }),
            );
        if let Some(progress) = &startup.progress {
            startup_col =
                startup_col.child(div().text_xs().text_color(colors.text_secondary).child(
                    format!(
                        "Init {}: {:.0}%{}",
                        startup.init_container_running.clone().unwrap_or_else(|| "download".into()),
                        progress.percent,
                        match (&progress.downloaded, &progress.total) {
                            (Some(done), Some(total)) => format!(" ({done}/{total})"),
                            _ => String::new(),
                        }
                    ),
                ));
        }
        for pvc in &startup.pvc_mounts {
            startup_col =
                startup_col.child(div().text_xs().text_color(colors.text_muted).child(format!(
                    "PVC {} · {} · {} · {}",
                    pvc.claim_name,
                    pvc.phase.clone().unwrap_or_else(|| "Unknown".into()),
                    pvc.capacity.clone().unwrap_or_else(|| "—".into()),
                    pvc.mount_paths.join(", ")
                )));
        }
        if !startup.pulling_events.is_empty() {
            startup_col = startup_col.child(
                div().text_xs().text_color(colors.text_muted).child(
                    startup
                        .pulling_events
                        .iter()
                        .map(|event| {
                            format!(
                                "{} {} ({}s)",
                                event.reason, event.message, event.elapsed_seconds
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(" · "),
                ),
            );
        }
        card = card.child(startup_col);
    }
    card.into_any_element()
}

fn render_training_queues(snapshot: &TrainingSnapshot, colors: &ThemeColors) -> AnyElement {
    if snapshot.cluster_queues.is_empty()
        && snapshot.pending_workloads.is_empty()
        && snapshot.volcano_queues.is_empty()
    {
        return render_empty_state(
            "No queue resources found",
            "Kueue ClusterQueue/Workload and Volcano Queue/PodGroup resources appear here when installed.",
            colors,
        );
    }
    let mut container = div().flex().flex_col().gap_4();
    if !snapshot.cluster_queues.is_empty() {
        let mut queues = div().flex().flex_col().gap_3();
        queues = queues.child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_muted)
                .child("Kueue ClusterQueues"),
        );
        for queue in &snapshot.cluster_queues {
            let mut card = panel(colors).child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.text_primary)
                            .child(queue.name.clone()),
                    )
                    .when(queue.pending_workloads > 0, |row| {
                        row.child(tone_badge(
                            format!("{} pending", queue.pending_workloads),
                            BadgeTone::Warning,
                            colors,
                        ))
                    }),
            );
            for resource in &queue.resources {
                let nominal = resource.nominal.max(1.0) as f32;
                let used = resource.used.min(resource.nominal) as f32;
                let reserved = (resource.reserved - resource.used)
                    .max(0.0)
                    .min(resource.nominal) as f32;
                let borrowed = resource.borrowed() as f32;
                let scale = 240.0 / nominal.max(used + borrowed);
                card = card.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(colors.text_secondary)
                                        .child(resource.name.clone()),
                                )
                                .child(div().text_xs().text_color(colors.text_muted).child(
                                    format!(
                                        "used {:.1} · reserved {:.1} · nominal {:.1}{}",
                                        resource.used,
                                        resource.reserved,
                                        resource.nominal,
                                        resource
                                            .borrowing_limit
                                            .map(|limit| format!(" · borrow limit {limit:.1}"))
                                            .unwrap_or_default()
                                    ),
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(bar_segment(used * scale, colors.status_info))
                                .when(reserved > 0.0, |row| {
                                    row.child(bar_segment(reserved * scale, colors.text_muted))
                                })
                                .when(nominal > used + reserved, |row| {
                                    row.child(bar_segment(
                                        (nominal - used - reserved) * scale,
                                        colors.status_ok,
                                    ))
                                })
                                .when(borrowed > 0.0, |row| {
                                    row.child(bar_segment(borrowed * scale, colors.status_warning))
                                }),
                        ),
                );
            }
            queues = queues.child(card);
        }
        container = container.child(queues);
    }
    if !snapshot.pending_workloads.is_empty() {
        let mut pending = div().flex().flex_col().gap_2();
        pending = pending.child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_muted)
                .child("Pending Kueue Workloads"),
        );
        for workload in &snapshot.pending_workloads {
            pending = pending.child(
                panel(colors)
                    .border_color(colors.status_warning)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(colors.text_primary)
                                    .child(format!("{}/{}", workload.namespace, workload.name)),
                            )
                            .when_some(workload.priority, |row, priority| {
                                row.child(tone_badge(
                                    format!("priority {priority}"),
                                    BadgeTone::Neutral,
                                    colors,
                                ))
                            }),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.status_warning)
                            .child(format!(
                                "{}{}",
                                workload
                                    .quota_reason
                                    .clone()
                                    .unwrap_or_else(|| "Pending".into()),
                                workload
                                    .quota_message
                                    .clone()
                                    .map(|message| format!(": {message}"))
                                    .unwrap_or_default()
                            )),
                    )
                    .when(!workload.admission_checks.is_empty(), |card| {
                        card.child(
                            div().text_xs().text_color(colors.text_muted).child(
                                workload
                                    .admission_checks
                                    .iter()
                                    .map(|check| {
                                        format!(
                                            "check {}={}{}",
                                            check.name,
                                            check.state,
                                            check
                                                .message
                                                .clone()
                                                .map(|m| format!(" ({m})"))
                                                .unwrap_or_default()
                                        )
                                    })
                                    .collect::<Vec<_>>()
                                    .join(" · "),
                            ),
                        )
                    }),
            );
        }
        container = container.child(pending);
    }
    if !snapshot.volcano_queues.is_empty() {
        let mut queues = div().flex().flex_col().gap_2();
        queues = queues.child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_muted)
                .child("Volcano Queues"),
        );
        for queue in &snapshot.volcano_queues {
            queues = queues.child(
                panel(colors)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(colors.text_primary)
                                    .child(queue.name.clone()),
                            )
                            .when_some(queue.weight, |row, weight| {
                                row.child(tone_badge(
                                    format!("weight {weight:.0}"),
                                    BadgeTone::Neutral,
                                    colors,
                                ))
                            }),
                    )
                    .child(div().text_xs().text_color(colors.text_muted).child(format!(
                        "allocated {:?} · pending {:?} · running {:?}",
                        queue.allocated, queue.pending, queue.running
                    ))),
            );
        }
        container = container.child(queues);
    }
    container.into_any_element()
}

fn render_training_jobs(
    snapshot: &TrainingSnapshot,
    colors: &ThemeColors,
    actions: &ExtensionViewActions,
) -> AnyElement {
    if snapshot.groups.is_empty() {
        return render_empty_state(
            "No training jobs found",
            "PyTorchJob, TrainJob, Ray, JobSet and Indexed Job pods grouped by job appear here.",
            colors,
        );
    }
    let mut container = div().flex().flex_col().gap_3();
    for group in &snapshot.groups {
        let group_clone = group.clone();
        let on_rank_logs = actions.on_rank_logs.clone();
        container = container.child(
            panel(colors)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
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
                                        .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(colors.text_primary).child(format!("{}/{}", group.namespace, group.job_name)))
                                        .child(tone_badge(group.framework.label(), BadgeTone::Info, colors))
                                        .child(tone_badge(
                                            group.phase.clone(),
                                            match group.phase.as_str() {
                                                "Failed" => BadgeTone::Danger,
                                                "Succeeded" => BadgeTone::Success,
                                                "Running" => BadgeTone::Info,
                                                _ => BadgeTone::Warning,
                                            },
                                            colors,
                                        )),
                                )
                                .child(div().text_xs().text_color(colors.text_muted).child(format!(
                                    "workers running/succeeded/failed/total {} · GPUs {} · elapsed {} · rank-0 {}",
                                    group.workers_label(),
                                    group.total_gpus,
                                    format_elapsed(group.elapsed_seconds),
                                    group.rank0_pod.clone().unwrap_or_else(|| "—".into())
                                ))),
                        )
                        .child(ui_button_with_icon(
                            SharedString::from(format!("rank-logs-{}-{}", group.namespace, group.job_name)),
                            icons::LOGS,
                            "Rank Logs",
                            ButtonVariant::Secondary,
                            colors,
                            move |_, window, cx| on_rank_logs(group_clone.clone(), window, cx),
                        )),
                )
                .child(div().text_xs().text_color(colors.text_muted).child(format!(
                    "Pods: {}",
                    group
                        .pod_names
                        .iter()
                        .map(|name| pod_short_name(name))
                        .collect::<Vec<_>>()
                        .join(", ")
                ))),
        );
    }
    if !snapshot.pod_groups.is_empty() {
        let mut groups = div().flex().flex_col().gap_2();
        groups = groups.child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_muted)
                .child("Volcano PodGroups"),
        );
        for group in &snapshot.pod_groups {
            groups = groups.child(
                panel(colors)
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_sm()
                            .text_color(colors.text_primary)
                            .child(format!(
                                "{}/{} · minMember {}",
                                group.namespace, group.name, group.min_member
                            )),
                    )
                    .child(tone_badge(
                        group.phase.clone().unwrap_or_else(|| "Unknown".into()),
                        BadgeTone::Warning,
                        colors,
                    )),
            );
        }
        container = container.child(groups);
    }
    container.into_any_element()
}

fn render_data_view(
    snapshot: &DataSnapshot,
    colors: &ThemeColors,
    actions: &ExtensionViewActions,
    read_only: bool,
) -> AnyElement {
    if snapshot.cnpg_clusters.is_empty()
        && snapshot.database_pods.is_empty()
        && snapshot.kafkas.is_empty()
        && snapshot.kafka_topics.is_empty()
    {
        return render_empty_state(
            "No database or streaming workloads detected",
            "CloudNativePG, Strimzi Kafka and Valkey/Redis clusters appear here.",
            colors,
        );
    }
    let mut container = div().flex().flex_col().gap_4();
    if !snapshot.cnpg_clusters.is_empty() {
        let mut cards = div().flex().flex_col().gap_3();
        cards = cards.child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_muted)
                .child("CloudNativePG Clusters"),
        );
        for cluster in &snapshot.cnpg_clusters {
            let backup_cluster = cluster.clone();
            let reload_cluster = cluster.clone();
            let on_backup = actions.on_cnpg_backup.clone();
            let on_reload = actions.on_cnpg_reload.clone();
            cards = cards.child(
                panel(colors)
                    .child(
                        div().flex().items_center().justify_between().child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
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
                                                .child(format!(
                                                    "{}/{}",
                                                    cluster.namespace, cluster.name
                                                )),
                                        )
                                        .child(tone_badge(
                                            cluster.phase.clone(),
                                            BadgeTone::Success,
                                            colors,
                                        )),
                                )
                                .child(div().text_xs().text_color(colors.text_muted).child(
                                    format!(
                                        "ready {} · primary {} · last backup {}",
                                        cluster.ready_label(),
                                        cluster
                                            .current_primary
                                            .clone()
                                            .unwrap_or_else(|| "—".into()),
                                        cluster
                                            .last_successful_backup
                                            .clone()
                                            .unwrap_or_else(|| "none".into())
                                    ),
                                )),
                        ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(action_button(
                                SharedString::from(format!("cnpg-backup-{}", cluster.name)),
                                icons::DOWNLOAD,
                                "On-demand Backup",
                                !read_only,
                                ButtonVariant::Secondary,
                                colors,
                                move |_, window, cx| on_backup(backup_cluster.clone(), window, cx),
                            ))
                            .child(action_button(
                                SharedString::from(format!("cnpg-reload-{}", cluster.name)),
                                icons::REFRESH,
                                "Reload Config",
                                !read_only,
                                ButtonVariant::Secondary,
                                colors,
                                move |_, window, cx| on_reload(reload_cluster.clone(), window, cx),
                            )),
                    ),
            );
        }
        container = container.child(cards);
    }
    if !snapshot.database_pods.is_empty() {
        let mut pods = div().flex().flex_col().gap_2();
        pods = pods.child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_muted)
                .child("Database & Streaming Pods"),
        );
        for pod in &snapshot.database_pods {
            pods = pods.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .bg(colors.bg_panel)
                    .border_1()
                    .border_color(colors.border_subtle)
                    .child(
                        div()
                            .text_sm()
                            .text_color(colors.text_primary)
                            .child(format!("{}/{}", pod.namespace, pod.name)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().text_xs().text_color(colors.text_muted).child(format!(
                                "{} · {}",
                                pod.engine,
                                pod.cluster.clone().unwrap_or_else(|| "—".into())
                            )))
                            .when_some(pod.role.clone(), |row, role| {
                                let tone = if role.contains("Primary")
                                    || role.contains("Master")
                                    || role.contains("Controller")
                                {
                                    BadgeTone::Success
                                } else {
                                    BadgeTone::Info
                                };
                                row.child(tone_badge(role, tone, colors))
                            })
                            .child(tone_badge(
                                if pod.ready { "Ready" } else { "Not ready" },
                                if pod.ready {
                                    BadgeTone::Success
                                } else {
                                    BadgeTone::Warning
                                },
                                colors,
                            )),
                    ),
            );
        }
        container = container.child(pods);
    }
    if !snapshot.kafkas.is_empty() {
        let mut cards = div().flex().flex_col().gap_2();
        cards = cards.child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_muted)
                .child("Strimzi Kafka"),
        );
        for kafka in &snapshot.kafkas {
            cards = cards.child(
                panel(colors)
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(colors.text_primary)
                                    .child(format!("{}/{}", kafka.namespace, kafka.name)),
                            )
                            .child(div().text_xs().text_color(colors.text_muted).child(format!(
                                "bootstrap: {}",
                                if kafka.bootstrap_servers.is_empty() {
                                    "—".to_string()
                                } else {
                                    kafka.bootstrap_servers.join(", ")
                                }
                            ))),
                    )
                    .child(tone_badge(
                        if kafka.ready { "Ready" } else { "Not ready" },
                        if kafka.ready {
                            BadgeTone::Success
                        } else {
                            BadgeTone::Warning
                        },
                        colors,
                    )),
            );
        }
        container = container.child(cards);
    }
    if !snapshot.kafka_topics.is_empty() {
        let mut rows = div().flex().flex_col().gap_2();
        rows = rows.child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_muted)
                .child("Kafka Topics"),
        );
        for topic in &snapshot.kafka_topics {
            rows = rows.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .bg(colors.bg_panel)
                    .border_1()
                    .border_color(colors.border_subtle)
                    .child(
                        div()
                            .text_sm()
                            .text_color(colors.text_primary)
                            .child(format!("{}/{}", topic.namespace, topic.name)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().text_xs().text_color(colors.text_muted).child(format!(
                                    "partitions {} · replicas {} · under-replicated {}",
                                    topic
                                        .partitions
                                        .map(|v| v.to_string())
                                        .unwrap_or_else(|| "—".into()),
                                    topic
                                        .replicas
                                        .map(|v| v.to_string())
                                        .unwrap_or_else(|| "—".into()),
                                    topic.under_replicated_partitions
                                )))
                            .child(tone_badge(
                                if topic.isr_healthy {
                                    "ISR healthy"
                                } else {
                                    "ISR degraded"
                                },
                                if topic.isr_healthy {
                                    BadgeTone::Success
                                } else {
                                    BadgeTone::Warning
                                },
                                colors,
                            )),
                    ),
            );
        }
        container = container.child(rows);
    }
    container.into_any_element()
}

fn render_virtual_machines(
    vms: &[VirtualMachineInfo],
    colors: &ThemeColors,
    actions: &ExtensionViewActions,
    read_only: bool,
) -> AnyElement {
    if vms.is_empty() {
        return render_empty_state(
            "No virtual machines found",
            "KubeVirt VirtualMachines and VMIs appear here when KubeVirt is installed.",
            colors,
        );
    }
    let mut container = div().flex().flex_col().gap_3();
    for vm in vms {
        let mut actions_row = div().flex().flex_wrap().items_center().gap_2();
        let action_items = [
            (VmAction::Start, !vm.running),
            (VmAction::Stop, vm.running),
            (VmAction::Restart, vm.running),
            (VmAction::Pause, vm.running),
            (VmAction::Unpause, vm.running),
            (VmAction::LiveMigrate, vm.running),
        ];
        for (action, visible) in action_items {
            if !visible {
                continue;
            }
            let vm_clone = vm.clone();
            let on_vm_action = actions.on_vm_action.clone();
            let enabled = !read_only || !action.is_destructive();
            let action_icon = match action {
                VmAction::Start | VmAction::Unpause => icons::PLAY,
                VmAction::Stop => icons::STOP,
                VmAction::Restart => icons::RESTART,
                VmAction::Pause => icons::PAUSE,
                VmAction::LiveMigrate => icons::FLOWS,
            };
            actions_row = actions_row.child(action_button(
                SharedString::from(format!(
                    "vm-{}-{}-{}",
                    vm.namespace,
                    vm.name,
                    action.label()
                )),
                action_icon,
                action.label(),
                enabled,
                if action.is_destructive() {
                    ButtonVariant::Secondary
                } else {
                    ButtonVariant::Primary
                },
                colors,
                move |_, window, cx| on_vm_action(vm_clone.clone(), action, window, cx),
            ));
        }
        let serial_vm = vm.clone();
        let on_serial = actions.on_vm_serial.clone();
        actions_row = actions_row.child(ui_button_with_icon(
            SharedString::from(format!("vm-serial-{}-{}", vm.namespace, vm.name)),
            icons::TERMINAL,
            "Serial Console",
            ButtonVariant::Secondary,
            colors,
            move |_, window, cx| on_serial(serial_vm.clone(), window, cx),
        ));
        let vnc_vm = vm.clone();
        let on_vnc = actions.on_vm_vnc.clone();
        actions_row = actions_row.child(ui_button_with_icon(
            SharedString::from(format!("vm-vnc-{}-{}", vm.namespace, vm.name)),
            icons::VIRTUAL_MACHINE,
            "Open VNC",
            ButtonVariant::Secondary,
            colors,
            move |_, window, cx| on_vnc(vnc_vm.clone(), window, cx),
        ));
        container = container.child(
            panel(colors)
                .child(
                    div().flex().items_center().justify_between().gap_3().child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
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
                                            .child(format!("{}/{}", vm.namespace, vm.name)),
                                    )
                                    .child(tone_badge(
                                        vm.printable_status.clone(),
                                        if vm.running {
                                            BadgeTone::Success
                                        } else {
                                            BadgeTone::Warning
                                        },
                                        colors,
                                    )),
                            )
                            .child(div().text_xs().text_color(colors.text_muted).child(format!(
                                "{} · node {} · IP {} · guest {}",
                                vm.vcpu_memory_label(),
                                vm.node.clone().unwrap_or_else(|| "—".into()),
                                vm.ip.clone().unwrap_or_else(|| "—".into()),
                                vm.guest_os.clone().unwrap_or_else(|| "—".into())
                            ))),
                    ),
                )
                .child(actions_row),
        );
    }
    container.into_any_element()
}

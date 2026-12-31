use crate::kubernetes::admin::{format_cpu, format_memory, NodeMetric, PodMetric, PodResources};
use crate::kubernetes::{ResourceItem, ResourceKind};
use crate::modules::finops::{FinOpsSnapshot, WorkloadCost};
use crate::modules::snapshot::{GpuTableSnapshot, PodGpuTableRow};
use crate::settings::{ResourceTableSettings, SortDirection};
use crate::theme::{ThemeColors, FONT_SANS};
use crate::ui::components::TooltipExt;
use crate::ui::detail_view::AdminAction;
use crate::ui::glass::{GlassExt, GlassStyle};
use crate::ui::icons;
use crate::ui::sparkline::{sparkline, SPARKLINE_HEIGHT, SPARKLINE_WIDTH};
use gpui::component::input::{Input, InputState};
use gpui::component::menu::{PopupMenu, PopupMenuItem};
use gpui::component::table::{Column, ColumnSort, DataTable, TableDelegate, TableState};
use gpui::component::{Icon, Sizable, Size};
use gpui::prelude::*;
use gpui::*;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

/// Number of CPU/memory samples kept per Pod or Node row.
pub const MAX_ROW_HISTORY: usize = 32;

const COLUMN_NAME: &str = "name";
const COLUMN_NAMESPACE: &str = "namespace";
const COLUMN_STATUS: &str = "status";
const COLUMN_RESTARTS: &str = "restarts";
const COLUMN_CPU: &str = "cpu";
const COLUMN_MEMORY: &str = "memory";
const COLUMN_ALERTS: &str = "alerts";
const COLUMN_GPU_ALLOC: &str = "gpu_alloc";
const COLUMN_GPU_MODEL: &str = "gpu_model";
const COLUMN_GPU_UTIL: &str = "gpu_util";
const COLUMN_GPU_VRAM: &str = "gpu_vram";
const COLUMN_GPU_TEMP: &str = "gpu_temp_power";
const COLUMN_GPU_REQ: &str = "gpu_req";
const COLUMN_COST_RATE: &str = "cost_rate";
const COLUMN_PRICING_TIER: &str = "pricing_tier";
const COLUMN_EFFICIENCY: &str = "efficiency";
const COLUMN_COST_BURN: &str = "cost_burn";
const COLUMN_COST_WASTE: &str = "cost_waste";
const COLUMN_AGE: &str = "age";

const MIN_NAME_WIDTH: f32 = 120.0;
const DEFAULT_NAME_WIDTH: f32 = 320.0;
const DEFAULT_AVAILABLE_WIDTH: f32 = 1200.0;
/// DataTable reserves a trailing 12px filler column in the header and rows.
const LAST_EMPTY_COLUMN_WIDTH: f32 = 12.0;
const ROW_HEIGHT: f32 = 34.0;
const HEADER_HEIGHT: f32 = 30.0;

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

/// Stable identity for a resource row across sorting, filtering and reloads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceKey {
    pub kind: ResourceKind,
    pub namespace: Option<String>,
    pub name: String,
}

impl ResourceKey {
    pub fn from_resource(resource: &ResourceItem) -> Self {
        Self {
            kind: resource.kind.clone(),
            namespace: resource.namespace.clone(),
            name: resource.name.clone(),
        }
    }
}

fn resource_id(resource: &ResourceItem) -> String {
    format!(
        "{:?}|{}|{}",
        resource.kind,
        resource.namespace.as_deref().unwrap_or(""),
        resource.name
    )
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

/// Callback signature shared by row actions (inspect, logs, restart, delete).
pub type ResourceCallback = Rc<dyn Fn(ResourceItem, &mut Window, &mut App)>;
/// Callback signature for inspector-backed administrative actions.
pub type AdminCallback = Rc<dyn Fn(AdminAction, ResourceItem, &mut Window, &mut App)>;

/// App callbacks reused by the row context menu.
#[derive(Clone)]
pub struct ResourceTableActions {
    pub on_inspect: ResourceCallback,
    pub on_view_logs: ResourceCallback,
    pub on_restart: ResourceCallback,
    pub on_delete: ResourceCallback,
    pub on_force_delete: ResourceCallback,
    pub on_copy_yaml: ResourceCallback,
    pub on_copy_kubectl: ResourceCallback,
    pub on_admin: AdminCallback,
    pub on_cost: ResourceCallback,
    /// Handles Cmd/Ctrl-click and Shift-click multi-row selection in the table.
    pub on_modifier_select: Rc<dyn Fn(ResourceKey, bool, bool, &mut App)>,
}

/// Hook the delegate calls when the user changes the sort column or direction.
pub type SortChangeHandler = Rc<dyn Fn(Option<(String, ColumnSort)>, &mut App)>;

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

struct RowEntry {
    resource: ResourceItem,
    view: RowMetricView,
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

fn build_row_view(
    kind: Option<&ResourceKind>,
    resource: &ResourceItem,
    metrics: &ResourceRowMetrics,
    colors: &ThemeColors,
    show_metric_columns: bool,
) -> RowMetricView {
    if !show_metric_columns {
        return RowMetricView::default();
    }
    match kind {
        Some(ResourceKind::Pod) => build_pod_view(resource, metrics, colors),
        Some(ResourceKind::Node) => build_node_view(resource, metrics, colors),
        _ => RowMetricView::default(),
    }
}

fn active_column_keys(kind: Option<&ResourceKind>, show_metric_columns: bool) -> Vec<&'static str> {
    let Some(kind) = kind else {
        return Vec::new();
    };
    let is_pod = matches!(kind, ResourceKind::Pod);
    let is_node = matches!(kind, ResourceKind::Node);
    let mut keys = vec![COLUMN_NAME];
    if !is_node {
        keys.push(COLUMN_NAMESPACE);
    }
    keys.push(COLUMN_STATUS);
    if is_pod {
        keys.push(COLUMN_RESTARTS);
    }
    if show_metric_columns && (is_pod || is_node) {
        keys.push(COLUMN_CPU);
        keys.push(COLUMN_MEMORY);
        if is_pod {
            keys.push(COLUMN_ALERTS);
        }
    }
    keys.push(COLUMN_AGE);
    keys
}

fn ordered_column_keys(active: &[&str], preferred: &[String]) -> Vec<String> {
    if active.is_empty() {
        return Vec::new();
    }
    let mut ordered = Vec::with_capacity(active.len());
    if active.contains(&COLUMN_NAME) {
        ordered.push(COLUMN_NAME.to_string());
    }
    for key in preferred {
        if key == COLUMN_NAME || key == COLUMN_AGE {
            continue;
        }
        if active.contains(&key.as_str()) && !ordered.iter().any(|existing| existing == key) {
            ordered.push(key.clone());
        }
    }
    for key in active {
        if *key == COLUMN_NAME || *key == COLUMN_AGE {
            continue;
        }
        if !ordered.iter().any(|existing| existing == key) {
            ordered.push((*key).to_string());
        }
    }
    if active.contains(&COLUMN_AGE) {
        ordered.push(COLUMN_AGE.to_string());
    }
    ordered
}

fn column_display_name(key: &str) -> &'static str {
    match key {
        COLUMN_NAME => "Name",
        COLUMN_NAMESPACE => "Namespace",
        COLUMN_STATUS => "Status",
        COLUMN_RESTARTS => "Restarts",
        COLUMN_CPU => "CPU",
        COLUMN_MEMORY => "Memory",
        COLUMN_ALERTS => "Alerts",
        COLUMN_GPU_ALLOC => "GPU Alloc/Cap",
        COLUMN_GPU_MODEL => "GPU Model",
        COLUMN_GPU_UTIL => "GPU Util",
        COLUMN_GPU_VRAM => "VRAM",
        COLUMN_GPU_TEMP => "Temp/Power",
        COLUMN_GPU_REQ => "GPU Req",
        COLUMN_COST_RATE => "Rate",
        COLUMN_PRICING_TIER => "Pricing Tier",
        COLUMN_EFFICIENCY => "Efficiency",
        COLUMN_COST_BURN => "Burn ($/hr | $/mo)",
        COLUMN_COST_WASTE => "Waste ($/mo)",
        COLUMN_AGE => "Age",
        _ => "",
    }
}

fn default_column_width(key: &str) -> f32 {
    match key {
        COLUMN_NAME => DEFAULT_NAME_WIDTH,
        COLUMN_NAMESPACE => 112.0,
        COLUMN_STATUS => 124.0,
        COLUMN_RESTARTS => 84.0,
        COLUMN_CPU => 64.0,
        COLUMN_MEMORY => 80.0,
        COLUMN_ALERTS => 96.0,
        COLUMN_GPU_ALLOC => 104.0,
        COLUMN_GPU_MODEL => 148.0,
        COLUMN_GPU_UTIL => 74.0,
        COLUMN_GPU_VRAM => 72.0,
        COLUMN_GPU_TEMP => 110.0,
        COLUMN_GPU_REQ => 86.0,
        COLUMN_COST_RATE => 92.0,
        COLUMN_PRICING_TIER => 96.0,
        COLUMN_EFFICIENCY => 82.0,
        COLUMN_COST_BURN => 150.0,
        COLUMN_COST_WASTE => 112.0,
        COLUMN_AGE => 72.0,
        _ => 100.0,
    }
}

fn min_column_width(key: &str) -> f32 {
    match key {
        COLUMN_NAME => MIN_NAME_WIDTH,
        COLUMN_NAMESPACE => 88.0,
        COLUMN_STATUS => 100.0,
        COLUMN_RESTARTS => 72.0,
        COLUMN_CPU => 56.0,
        COLUMN_MEMORY => 64.0,
        COLUMN_ALERTS => 76.0,
        COLUMN_GPU_ALLOC => 88.0,
        COLUMN_GPU_MODEL => 110.0,
        COLUMN_GPU_UTIL => 64.0,
        COLUMN_GPU_VRAM => 64.0,
        COLUMN_GPU_TEMP => 92.0,
        COLUMN_GPU_REQ => 72.0,
        COLUMN_COST_RATE => 74.0,
        COLUMN_PRICING_TIER => 78.0,
        COLUMN_EFFICIENCY => 68.0,
        COLUMN_COST_BURN => 118.0,
        COLUMN_COST_WASTE => 86.0,
        COLUMN_AGE => 64.0,
        _ => 40.0,
    }
}

fn parse_age_seconds(age: &str) -> u64 {
    let value = age.trim();
    let (digits, multiplier) = match value.chars().last() {
        Some('d') => (&value[..value.len() - 1], 86_400),
        Some('h') => (&value[..value.len() - 1], 3_600),
        Some('m') => (&value[..value.len() - 1], 60),
        Some('s') => (&value[..value.len() - 1], 1),
        _ => (value, 1),
    };
    digits
        .parse::<u64>()
        .unwrap_or(0)
        .saturating_mul(multiplier)
}

fn workload_cost_for(resource: &ResourceItem, snapshot: &FinOpsSnapshot) -> Option<WorkloadCost> {
    let namespace = resource.namespace.clone().unwrap_or_default();
    let name = resource.name.as_str();
    if let Some(cost) = snapshot
        .workloads
        .iter()
        .find(|entry| entry.namespace == namespace && entry.workload == name)
    {
        return Some(cost.clone());
    }
    let matching: Vec<&WorkloadCost> = snapshot
        .workloads
        .iter()
        .filter(|entry| {
            entry.namespace == namespace
                && entry
                    .pod_names
                    .iter()
                    .any(|pod| pod == name || pod.starts_with(&format!("{name}-")))
        })
        .collect();
    if matching.is_empty() {
        return None;
    }
    let mut merged = WorkloadCost {
        namespace,
        workload: resource.name.clone(),
        reserved_hr: 0.0,
        active_hr: Some(0.0),
        waste_hr: Some(0.0),
        monthly_reserved_usd: 0.0,
        monthly_waste_usd: Some(0.0),
        idle_gpu_waste_hr: 0.0,
        pod_names: Vec::new(),
    };
    for entry in matching {
        merged.reserved_hr += entry.reserved_hr;
        merged.monthly_reserved_usd += entry.monthly_reserved_usd;
        merged.idle_gpu_waste_hr += entry.idle_gpu_waste_hr;
        merged.pod_names.extend(entry.pod_names.clone());
        merged.active_hr = match (merged.active_hr, entry.active_hr) {
            (Some(a), Some(b)) => Some(a + b),
            _ => None,
        };
        merged.waste_hr = match (merged.waste_hr, entry.waste_hr) {
            (Some(a), Some(b)) => Some(a + b),
            _ => None,
        };
    }
    merged.monthly_waste_usd = merged.waste_hr.map(|waste| waste * 730.0);
    Some(merged)
}

fn resource_cost_burn(resource: &ResourceItem, snapshot: &FinOpsSnapshot) -> Option<f64> {
    match resource.kind {
        ResourceKind::Pod => snapshot
            .pod_cost(resource.namespace.as_deref().unwrap_or(""), &resource.name)
            .map(|pod| pod.reserved_hr),
        ResourceKind::Namespace => snapshot
            .namespaces
            .iter()
            .find(|namespace| namespace.namespace == resource.name)
            .map(|namespace| namespace.reserved_hr),
        ResourceKind::Deployment
        | ResourceKind::StatefulSet
        | ResourceKind::DaemonSet
        | ResourceKind::ReplicaSet
        | ResourceKind::Job => workload_cost_for(resource, snapshot).map(|cost| cost.reserved_hr),
        ResourceKind::Node => snapshot
            .node_cost(&resource.name)
            .map(|node| node.net_rate_hr),
        _ => None,
    }
}

fn resource_cost_waste(resource: &ResourceItem, snapshot: &FinOpsSnapshot) -> Option<f64> {
    match resource.kind {
        ResourceKind::Pod => snapshot
            .pod_cost(resource.namespace.as_deref().unwrap_or(""), &resource.name)
            .and_then(|pod| pod.waste_hr),
        ResourceKind::Namespace => snapshot
            .namespaces
            .iter()
            .find(|namespace| namespace.namespace == resource.name)
            .and_then(|namespace| namespace.waste_hr),
        ResourceKind::Deployment
        | ResourceKind::StatefulSet
        | ResourceKind::DaemonSet
        | ResourceKind::ReplicaSet
        | ResourceKind::Job => workload_cost_for(resource, snapshot).and_then(|cost| cost.waste_hr),
        ResourceKind::Node => snapshot
            .node_cost(&resource.name)
            .and_then(|node| node.active_pods_hr)
            .map(|active| {
                (snapshot
                    .node_cost(&resource.name)
                    .map(|node| node.net_rate_hr)
                    .unwrap_or(0.0)
                    - active)
                    .max(0.0)
            }),
        _ => None,
    }
}

fn resource_efficiency(resource: &ResourceItem, snapshot: &FinOpsSnapshot) -> Option<f32> {
    match resource.kind {
        ResourceKind::Node => snapshot
            .node_cost(&resource.name)
            .and_then(|node| node.efficiency_pct),
        ResourceKind::Pod => snapshot
            .pod_cost(resource.namespace.as_deref().unwrap_or(""), &resource.name)
            .and_then(|pod| pod.efficiency_pct),
        ResourceKind::Namespace => {
            let namespace = snapshot
                .namespaces
                .iter()
                .find(|namespace| namespace.namespace == resource.name)?;
            let active = namespace.active_hr?;
            (namespace.reserved_hr > 0.0)
                .then(|| ((active / namespace.reserved_hr) * 100.0).clamp(0.0, 100.0) as f32)
        }
        ResourceKind::Deployment
        | ResourceKind::StatefulSet
        | ResourceKind::DaemonSet
        | ResourceKind::ReplicaSet
        | ResourceKind::Job => {
            let cost = workload_cost_for(resource, snapshot)?;
            let reserved = cost.reserved_hr;
            let active = cost.active_hr?;
            (reserved > 0.0).then(|| ((active / reserved) * 100.0).clamp(0.0, 100.0) as f32)
        }
        _ => None,
    }
}

fn format_cost_burn(resource: &ResourceItem, snapshot: &FinOpsSnapshot) -> String {
    match resource.kind {
        ResourceKind::Pod => {
            let Some(pod) =
                snapshot.pod_cost(resource.namespace.as_deref().unwrap_or(""), &resource.name)
            else {
                return "—".to_string();
            };
            if pod.unpriced {
                "Unpriced".to_string()
            } else {
                format!(
                    "${:.2}/hr | ${:.0}/mo",
                    pod.reserved_hr, pod.monthly_reserved_usd
                )
            }
        }
        ResourceKind::Namespace => {
            let Some(cost) = snapshot
                .namespaces
                .iter()
                .find(|namespace| namespace.namespace == resource.name)
            else {
                return "—".to_string();
            };
            format!(
                "${:.2}/hr | ${:.0}/mo",
                cost.reserved_hr, cost.monthly_reserved_usd
            )
        }
        ResourceKind::Deployment
        | ResourceKind::StatefulSet
        | ResourceKind::DaemonSet
        | ResourceKind::ReplicaSet
        | ResourceKind::Job => {
            let Some(cost) = workload_cost_for(resource, snapshot) else {
                return "—".to_string();
            };
            format!(
                "${:.2}/hr | ${:.0}/mo",
                cost.reserved_hr, cost.monthly_reserved_usd
            )
        }
        ResourceKind::Node => snapshot
            .node_cost(&resource.name)
            .map(|node| {
                if node.unpriced {
                    "Unpriced".to_string()
                } else {
                    format!(
                        "${:.2}/hr | ${:.0}/mo",
                        node.net_rate_hr,
                        node.net_rate_hr * 730.0
                    )
                }
            })
            .unwrap_or_else(|| "—".to_string()),
        _ => "—".to_string(),
    }
}

fn format_cost_waste(resource: &ResourceItem, snapshot: &FinOpsSnapshot) -> String {
    if resource.kind == ResourceKind::Pod {
        if let Some(pod) =
            snapshot.pod_cost(resource.namespace.as_deref().unwrap_or(""), &resource.name)
        {
            if pod.unpriced {
                return "—".to_string();
            }
            if pod.idle_gpu && pod.idle_gpu_waste_hr > 0.0 {
                return format!("${:.0}/mo GPU", pod.idle_gpu_waste_hr * 730.0);
            }
        }
    }
    let Some(waste_hr) = resource_cost_waste(resource, snapshot) else {
        return "—".to_string();
    };
    format!("${:.0}/mo", waste_hr * 730.0)
}

#[allow(clippy::too_many_arguments)]
fn compare_resources(
    key: &str,
    metrics: &ResourceRowMetrics,
    gpu: &GpuTableSnapshot,
    finops: Option<&FinOpsSnapshot>,
    a: &ResourceItem,
    a_view: &RowMetricView,
    b: &ResourceItem,
    b_view: &RowMetricView,
) -> Ordering {
    match key {
        COLUMN_NAME => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        COLUMN_NAMESPACE => a
            .namespace
            .as_deref()
            .unwrap_or("")
            .to_lowercase()
            .cmp(&b.namespace.as_deref().unwrap_or("").to_lowercase()),
        COLUMN_STATUS => a.status.to_lowercase().cmp(&b.status.to_lowercase()),
        COLUMN_RESTARTS => a
            .restart_count
            .unwrap_or(0)
            .cmp(&b.restart_count.unwrap_or(0)),
        COLUMN_CPU => resource_cpu_millicores(a, metrics).cmp(&resource_cpu_millicores(b, metrics)),
        COLUMN_MEMORY => resource_memory_bytes(a, metrics).cmp(&resource_memory_bytes(b, metrics)),
        COLUMN_ALERTS => a_view.flags.len().cmp(&b_view.flags.len()),
        COLUMN_GPU_ALLOC => {
            let a_alloc = gpu.nodes.get(&a.name).map(|row| row.allocated).unwrap_or(0);
            let b_alloc = gpu.nodes.get(&b.name).map(|row| row.allocated).unwrap_or(0);
            a_alloc.cmp(&b_alloc)
        }
        COLUMN_GPU_MODEL => {
            let a_model = gpu
                .nodes
                .get(&a.name)
                .and_then(|row| row.info.model.clone())
                .unwrap_or_default()
                .to_lowercase();
            let b_model = gpu
                .nodes
                .get(&b.name)
                .and_then(|row| row.info.model.clone())
                .unwrap_or_default()
                .to_lowercase();
            a_model.cmp(&b_model)
        }
        COLUMN_GPU_UTIL => {
            let a_util = gpu
                .pod_row(a.namespace.as_deref(), &a.name)
                .and_then(|row| row.util_pct)
                .unwrap_or(-1.0);
            let b_util = gpu
                .pod_row(b.namespace.as_deref(), &b.name)
                .and_then(|row| row.util_pct)
                .unwrap_or(-1.0);
            a_util.total_cmp(&b_util)
        }
        COLUMN_GPU_VRAM => {
            let value = |resource: &ResourceItem| {
                gpu.pod_row(resource.namespace.as_deref(), &resource.name)
                    .and_then(|row| row.vram_pct)
                    .or_else(|| {
                        if resource.kind == ResourceKind::Node {
                            gpu.dcgm
                                .iter()
                                .filter(|metrics| metrics.key.node == resource.name)
                                .filter_map(|metrics| metrics.vram_pct)
                                .max_by(|x, y| x.total_cmp(y))
                        } else {
                            None
                        }
                    })
                    .unwrap_or(-1.0)
            };
            value(a).total_cmp(&value(b))
        }
        COLUMN_GPU_TEMP => {
            let value = |resource: &ResourceItem| {
                gpu.dcgm
                    .iter()
                    .filter(|metrics| metrics.key.node == resource.name)
                    .filter_map(|metrics| metrics.temp_c)
                    .max_by(|x, y| x.total_cmp(y))
                    .unwrap_or(-1.0)
            };
            value(a).total_cmp(&value(b))
        }
        COLUMN_GPU_REQ => {
            let value = |resource: &ResourceItem| {
                gpu.pod_row(resource.namespace.as_deref(), &resource.name)
                    .map(|row| row.request.requested_gpus())
                    .unwrap_or(0)
            };
            value(a).cmp(&value(b))
        }
        COLUMN_COST_RATE => {
            let value = |resource: &ResourceItem| {
                finops
                    .and_then(|snapshot| resource_cost_burn(resource, snapshot))
                    .unwrap_or(-1.0)
            };
            value(a).total_cmp(&value(b))
        }
        COLUMN_PRICING_TIER => {
            let value = |resource: &ResourceItem| {
                finops
                    .and_then(|snapshot| snapshot.node_cost(&resource.name))
                    .map(|node| node.pricing_tier.clone())
                    .unwrap_or_default()
            };
            value(a).cmp(&value(b))
        }
        COLUMN_EFFICIENCY => {
            let value = |resource: &ResourceItem| {
                finops
                    .and_then(|snapshot| resource_efficiency(resource, snapshot))
                    .unwrap_or(-1.0)
            };
            value(a).total_cmp(&value(b))
        }
        COLUMN_COST_BURN => {
            let value = |resource: &ResourceItem| {
                finops
                    .and_then(|snapshot| resource_cost_burn(resource, snapshot))
                    .unwrap_or(-1.0)
            };
            value(a).total_cmp(&value(b))
        }
        COLUMN_COST_WASTE => {
            let value = |resource: &ResourceItem| {
                finops
                    .and_then(|snapshot| resource_cost_waste(resource, snapshot))
                    .unwrap_or(-1.0)
            };
            value(a).total_cmp(&value(b))
        }
        COLUMN_AGE => parse_age_seconds(&a.age).cmp(&parse_age_seconds(&b.age)),
        _ => Ordering::Equal,
    }
}

fn resource_cpu_millicores(resource: &ResourceItem, metrics: &ResourceRowMetrics) -> u64 {
    match resource.kind {
        ResourceKind::Pod => metrics
            .pods
            .get(&pod_row_key(resource.namespace.as_deref(), &resource.name))
            .map(|row| row.metric.cpu_millicores)
            .unwrap_or(0),
        ResourceKind::Node => metrics
            .nodes
            .get(&resource.name)
            .map(|row| row.metric.cpu_millicores)
            .unwrap_or(0),
        _ => 0,
    }
}

fn resource_memory_bytes(resource: &ResourceItem, metrics: &ResourceRowMetrics) -> u64 {
    match resource.kind {
        ResourceKind::Pod => metrics
            .pods
            .get(&pod_row_key(resource.namespace.as_deref(), &resource.name))
            .map(|row| row.metric.memory_bytes)
            .unwrap_or(0),
        ResourceKind::Node => metrics
            .nodes
            .get(&resource.name)
            .map(|row| row.metric.memory_bytes)
            .unwrap_or(0),
        _ => 0,
    }
}

fn node_is_unschedulable(resource: &ResourceItem) -> bool {
    resource
        .metadata
        .get("spec")
        .and_then(|spec| spec.get("unschedulable"))
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ResourceMenuAction {
    Inspect,
    ViewLogs,
    Restart,
    Exec,
    PortForward,
    Scale,
    RolloutUndo,
    Cordon,
    Drain,
    EditKeys,
    UpdateImage,
    EditYaml,
    CopyYaml,
    CopyKubectl,
    Delete,
    ForceDelete,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ResourceMenuEntry {
    Item {
        action: ResourceMenuAction,
        label: String,
        icon: &'static str,
        danger: bool,
    },
    Separator,
}

fn resource_menu_entries(resource: &ResourceItem) -> Vec<ResourceMenuEntry> {
    let mut entries = vec![ResourceMenuEntry::Item {
        action: ResourceMenuAction::Inspect,
        label: "Inspect".to_string(),
        icon: icons::INSPECT,
        danger: false,
    }];
    entries.push(ResourceMenuEntry::Separator);

    let mut push = |action: ResourceMenuAction, label: &str, icon: &'static str| {
        entries.push(ResourceMenuEntry::Item {
            action,
            label: label.to_string(),
            icon,
            danger: false,
        });
    };

    match resource.kind {
        ResourceKind::Pod => {
            push(ResourceMenuAction::ViewLogs, "View Pod Logs", icons::LOGS);
            push(ResourceMenuAction::Exec, "Exec Command", icons::TERMINAL);
            push(
                ResourceMenuAction::PortForward,
                "Port Forward",
                icons::PORT_FORWARD,
            );
        }
        ResourceKind::Service => {
            push(
                ResourceMenuAction::PortForward,
                "Port Forward",
                icons::PORT_FORWARD,
            );
        }
        ResourceKind::Deployment | ResourceKind::StatefulSet | ResourceKind::DaemonSet => {
            push(
                ResourceMenuAction::Restart,
                "Restart Rollout",
                icons::RESTART,
            );
        }
        _ => {}
    }

    match resource.kind {
        ResourceKind::Deployment | ResourceKind::StatefulSet | ResourceKind::ReplicaSet => {
            push(ResourceMenuAction::Scale, "Scale Replicas", icons::SCALE);
        }
        _ => {}
    }
    if resource.kind == ResourceKind::Deployment {
        push(
            ResourceMenuAction::RolloutUndo,
            "Rollback Revision",
            icons::ROLLBACK,
        );
    }
    if resource.kind == ResourceKind::Node {
        let cordon_label = if node_is_unschedulable(resource) {
            "Uncordon Node"
        } else {
            "Cordon Node"
        };
        push(ResourceMenuAction::Cordon, cordon_label, icons::CORDON);
        push(ResourceMenuAction::Drain, "Drain Node", icons::DRAIN);
    }

    if matches!(
        resource.kind,
        ResourceKind::ConfigMap | ResourceKind::Secret
    ) {
        push(ResourceMenuAction::EditKeys, "Edit Keys", icons::CONFIG);
    }
    if !crate::core::kv::container_images(resource).is_empty() {
        push(ResourceMenuAction::UpdateImage, "Update Image", icons::EDIT);
    }
    entries.push(ResourceMenuEntry::Separator);
    entries.push(ResourceMenuEntry::Item {
        action: ResourceMenuAction::EditYaml,
        label: "Edit YAML".to_string(),
        icon: icons::EDIT,
        danger: false,
    });
    entries.push(ResourceMenuEntry::Item {
        action: ResourceMenuAction::CopyYaml,
        label: "Copy clean YAML".to_string(),
        icon: icons::COPY,
        danger: false,
    });
    entries.push(ResourceMenuEntry::Item {
        action: ResourceMenuAction::CopyKubectl,
        label: "Copy as kubectl".to_string(),
        icon: icons::TERMINAL,
        danger: false,
    });
    entries.push(ResourceMenuEntry::Separator);
    entries.push(ResourceMenuEntry::Item {
        action: ResourceMenuAction::ForceDelete,
        label: "Force Delete (grace 0)".to_string(),
        icon: icons::TRASH,
        danger: true,
    });
    entries.push(ResourceMenuEntry::Item {
        action: ResourceMenuAction::Delete,
        label: "Delete Resource".to_string(),
        icon: icons::TRASH,
        danger: true,
    });
    entries
}

/// TableDelegate backing the resource DataTable. It owns the filtered and
/// sorted rows, renders the custom KubeSpark cells, and keeps sort/column
/// preferences in sync with the application.
pub struct ResourceTableDelegate {
    kind: Option<ResourceKind>,
    show_metric_columns: bool,
    entries: Vec<RowEntry>,
    default_rank: HashMap<String, usize>,
    metrics: ResourceRowMetrics,
    colors: ThemeColors,
    total: usize,
    has_query: bool,
    is_loading: bool,
    columns: Vec<String>,
    preferred_order: Vec<String>,
    widths: HashMap<String, f32>,
    name_manual: bool,
    available_width: Pixels,
    sort: Option<(String, ColumnSort)>,
    selected_key: Option<ResourceKey>,
    selected_keys: Vec<ResourceKey>,
    table_weak: Option<WeakEntity<TableState<ResourceTableDelegate>>>,
    gpu_snapshot: GpuTableSnapshot,
    finops: Option<Arc<FinOpsSnapshot>>,
    cost_lens_enabled: bool,
    mutation_blocked: bool,
    replay_playhead_pct: Option<f32>,
    actions: ResourceTableActions,
    on_sort_changed: SortChangeHandler,
}

impl ResourceTableDelegate {
    pub fn new(
        colors: ThemeColors,
        actions: ResourceTableActions,
        on_sort_changed: SortChangeHandler,
        settings: &ResourceTableSettings,
    ) -> Self {
        let widths: HashMap<String, f32> = settings
            .column_widths
            .iter()
            .map(|(key, width)| (key.clone(), *width))
            .collect();
        let name_manual = widths.contains_key(COLUMN_NAME);
        let sort = settings.sort.as_ref().map(|sort| {
            let direction = match sort.direction {
                SortDirection::Ascending => ColumnSort::Ascending,
                SortDirection::Descending => ColumnSort::Descending,
            };
            (sort.column.clone(), direction)
        });
        Self {
            kind: None,
            show_metric_columns: false,
            entries: Vec::new(),
            default_rank: HashMap::new(),
            metrics: ResourceRowMetrics::default(),
            colors,
            total: 0,
            has_query: false,
            is_loading: false,
            columns: Vec::new(),
            preferred_order: settings.column_order.clone(),
            widths,
            name_manual,
            available_width: px(DEFAULT_AVAILABLE_WIDTH),
            sort,
            selected_key: None,
            selected_keys: Vec::new(),
            table_weak: None,
            gpu_snapshot: GpuTableSnapshot::default(),
            finops: None,
            cost_lens_enabled: false,
            mutation_blocked: false,
            replay_playhead_pct: None,
            actions,
            on_sort_changed,
        }
    }

    pub fn set_table_weak(&mut self, weak: WeakEntity<TableState<ResourceTableDelegate>>) {
        self.table_weak = Some(weak);
    }

    pub fn set_selected_key(&mut self, key: Option<ResourceKey>) {
        self.selected_key = key;
    }

    pub fn set_selected_keys(&mut self, keys: Vec<ResourceKey>) {
        self.selected_keys = keys;
    }

    pub fn selected_keys(&self) -> &[ResourceKey] {
        &self.selected_keys
    }

    pub fn resource_keys(&self) -> Vec<ResourceKey> {
        self.entries
            .iter()
            .map(|entry| ResourceKey::from_resource(&entry.resource))
            .collect()
    }

    pub fn set_gpu_snapshot(&mut self, snapshot: GpuTableSnapshot) {
        self.gpu_snapshot = snapshot;
    }

    pub fn set_finops(&mut self, snapshot: Option<Arc<FinOpsSnapshot>>, enabled: bool) {
        self.finops = snapshot;
        self.cost_lens_enabled = enabled;
    }

    pub fn set_mutation_blocked(&mut self, blocked: bool) {
        self.mutation_blocked = blocked;
    }

    pub fn set_replay_playhead(&mut self, pct: Option<f32>) {
        self.replay_playhead_pct = pct;
    }

    pub fn set_colors(&mut self, colors: ThemeColors) {
        self.colors = colors;
        self.rebuild_views();
    }

    fn rebuild_views(&mut self) {
        let Self {
            entries,
            kind,
            show_metric_columns,
            metrics,
            colors,
            ..
        } = self;
        for entry in entries.iter_mut() {
            let resource = entry.resource.clone();
            entry.view = build_row_view(
                kind.as_ref(),
                &resource,
                metrics,
                colors,
                *show_metric_columns,
            );
        }
    }

    pub fn row(&self, row_ix: usize) -> Option<&ResourceItem> {
        self.entries.get(row_ix).map(|entry| &entry.resource)
    }

    pub fn row_index_by_key(&self, key: &ResourceKey) -> Option<usize> {
        self.entries.iter().position(|entry| {
            entry.resource.kind == key.kind
                && entry.resource.name == key.name
                && entry.resource.namespace == key.namespace
        })
    }

    pub fn visible_row_count(&self) -> usize {
        self.entries.len()
    }

    pub fn total(&self) -> usize {
        self.total
    }

    pub fn has_query(&self) -> bool {
        self.has_query
    }

    pub fn active_keys(&self) -> Vec<String> {
        self.columns.clone()
    }

    fn sort_for_key(&self, key: &str) -> ColumnSort {
        self.sort
            .as_ref()
            .filter(|(sorted_key, _)| sorted_key == key)
            .map(|(_, sort)| *sort)
            .unwrap_or(ColumnSort::Default)
    }

    fn auto_name_width(&self) -> Pixels {
        let other_width: f32 = self
            .columns
            .iter()
            .filter(|key| key.as_str() != COLUMN_NAME)
            .map(|key| {
                self.widths
                    .get(key)
                    .copied()
                    .unwrap_or_else(|| default_column_width(key))
            })
            .sum();
        let available = f32::from(self.available_width);
        px((available - other_width - LAST_EMPTY_COLUMN_WIDTH).max(MIN_NAME_WIDTH))
    }

    fn column_width_for_key(&self, key: &str) -> Pixels {
        if key == COLUMN_NAME && !self.name_manual {
            return self.auto_name_width();
        }
        self.widths
            .get(key)
            .copied()
            .map(px)
            .unwrap_or_else(|| px(default_column_width(key)))
    }

    /// Update the width available to the table (window, sidebar and inspector).
    /// Returns whether the auto-sized Name column changed and a refresh is needed.
    pub fn set_available_width(&mut self, width: Pixels) -> bool {
        if self.available_width == width {
            return false;
        }
        let old = self.auto_name_width();
        self.available_width = width;
        let new = self.auto_name_width();
        !self.name_manual && old != new
    }

    /// Record live widths from TableEvent::ColumnWidthsChanged. Returns the
    /// changed widths for persistence and whether the auto Name width changed.
    pub fn record_column_widths(&mut self, widths: &[Pixels]) -> (Vec<(String, f32)>, bool) {
        let old_widths: Vec<Pixels> = self
            .columns
            .iter()
            .map(|key| self.column_width_for_key(key))
            .collect();
        let old_auto = self.auto_name_width();
        let mut changed = Vec::new();
        for ((key, new_width), old_width) in self
            .columns
            .iter()
            .zip(widths.iter().copied())
            .zip(old_widths.iter().copied())
        {
            if (f32::from(new_width) - f32::from(old_width)).abs() > 0.01 {
                let value = f32::from(new_width);
                self.widths.insert(key.clone(), value);
                if key == COLUMN_NAME {
                    self.name_manual = true;
                }
                changed.push((key.clone(), value));
            }
        }
        let new_auto = self.auto_name_width();
        let refresh_needed =
            !self.name_manual && (f32::from(old_auto) - f32::from(new_auto)).abs() > 0.01;
        (changed, refresh_needed)
    }

    /// Replace the filtered rows and table metadata. Returns whether the
    /// column set/order changed and the TableState needs a refresh.
    #[allow(clippy::too_many_arguments)]
    pub fn sync_data(
        &mut self,
        kind: Option<ResourceKind>,
        show_metric_columns: bool,
        rows: Vec<ResourceItem>,
        total: usize,
        has_query: bool,
        is_loading: bool,
        metrics: ResourceRowMetrics,
        colors: ThemeColors,
    ) -> bool {
        let mut active = active_column_keys(kind.as_ref(), show_metric_columns);
        let kind_ref = kind.as_ref();
        let has_gpu_columns = match kind_ref {
            Some(ResourceKind::Node) => rows
                .iter()
                .any(|resource| self.gpu_snapshot.nodes.contains_key(&resource.name)),
            Some(ResourceKind::Pod) => rows.iter().any(|resource| {
                self.gpu_snapshot
                    .pod_row(resource.namespace.as_deref(), &resource.name)
                    .is_some()
            }),
            _ => false,
        };
        if has_gpu_columns {
            let age = active.pop();
            match kind_ref {
                Some(ResourceKind::Node) => active.extend([
                    COLUMN_GPU_ALLOC,
                    COLUMN_GPU_MODEL,
                    COLUMN_GPU_UTIL,
                    COLUMN_GPU_VRAM,
                    COLUMN_GPU_TEMP,
                ]),
                Some(ResourceKind::Pod) => {
                    active.extend([COLUMN_GPU_REQ, COLUMN_GPU_UTIL, COLUMN_GPU_VRAM])
                }
                _ => {}
            }
            if let Some(age) = age {
                active.push(age);
            }
        }
        if self.cost_lens_enabled {
            let cost_columns: &[&str] = match kind_ref {
                Some(ResourceKind::Node) => {
                    &[COLUMN_COST_RATE, COLUMN_PRICING_TIER, COLUMN_EFFICIENCY]
                }
                Some(ResourceKind::Pod)
                | Some(ResourceKind::Namespace)
                | Some(ResourceKind::Deployment)
                | Some(ResourceKind::StatefulSet)
                | Some(ResourceKind::DaemonSet)
                | Some(ResourceKind::ReplicaSet)
                | Some(ResourceKind::Job) => &[COLUMN_COST_BURN, COLUMN_COST_WASTE],
                _ => &[],
            };
            if !cost_columns.is_empty() {
                let age = active.pop();
                active.extend(cost_columns.iter().copied());
                if let Some(age) = age {
                    active.push(age);
                }
            }
        }
        let desired_columns = ordered_column_keys(&active, &self.preferred_order);
        let columns_changed = desired_columns != self.columns;
        if columns_changed {
            self.columns = desired_columns;
        }
        self.kind = kind;
        self.show_metric_columns = show_metric_columns;
        self.total = total;
        self.has_query = has_query;
        self.is_loading = is_loading;
        self.metrics = metrics;
        self.colors = colors;
        self.default_rank = rows
            .iter()
            .enumerate()
            .map(|(index, resource)| (resource_id(resource), index))
            .collect();
        self.entries = rows
            .into_iter()
            .map(|resource| {
                let view = build_row_view(
                    self.kind.as_ref(),
                    &resource,
                    &self.metrics,
                    &self.colors,
                    self.show_metric_columns,
                );
                RowEntry { resource, view }
            })
            .collect();
        self.apply_sort();
        columns_changed
    }

    fn apply_sort(&mut self) {
        let Some((key, sort)) = self.sort.clone() else {
            let ranks = &self.default_rank;
            self.entries.sort_by_key(|entry| {
                ranks
                    .get(&resource_id(&entry.resource))
                    .copied()
                    .unwrap_or(usize::MAX)
            });
            return;
        };
        let descending = sort == ColumnSort::Descending;
        let metrics = &self.metrics;
        let gpu = &self.gpu_snapshot;
        let finops = self.finops.as_deref();
        self.entries.sort_by(|a, b| {
            let order = compare_resources(
                &key,
                metrics,
                gpu,
                finops,
                &a.resource,
                &a.view,
                &b.resource,
                &b.view,
            );
            if descending {
                order.reverse()
            } else {
                order
            }
        });
    }

    fn measure_text(
        &self,
        text: &str,
        font_size: Pixels,
        weight: FontWeight,
        window: &mut Window,
    ) -> Pixels {
        if text.is_empty() {
            return px(0.0);
        }
        let label: SharedString = text.to_string().into();
        let run = TextRun {
            len: label.len(),
            font: Font {
                family: FONT_SANS.into(),
                weight,
                ..Font::default()
            },
            color: Hsla::transparent_black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        window
            .text_system()
            .shape_line(label, font_size, &[run], None)
            .width()
    }

    fn flags_width(&self, view: &RowMetricView, font_size: Pixels, window: &mut Window) -> Pixels {
        if view.flags.is_empty() {
            return self.measure_text("—", font_size, FontWeight::NORMAL, window);
        }
        let mut width = px(0.0);
        for (index, flag) in view.flags.iter().enumerate() {
            if index > 0 {
                width += px(4.0);
            }
            width +=
                self.measure_text(flag.label, font_size, FontWeight::MEDIUM, window) + px(12.0);
        }
        width
    }

    fn gpu_pod_row(&self, resource: &ResourceItem) -> Option<&PodGpuTableRow> {
        self.gpu_snapshot
            .pod_row(resource.namespace.as_deref(), &resource.name)
    }

    fn gpu_node_row(
        &self,
        resource: &ResourceItem,
    ) -> Option<&crate::modules::snapshot::NodeGpuTableRow> {
        self.gpu_snapshot.nodes.get(&resource.name)
    }

    fn gpu_node_metrics(&self, node_name: &str) -> Vec<&crate::modules::gpu::dcgm::DcgmGpuMetrics> {
        self.gpu_snapshot
            .dcgm
            .iter()
            .filter(|metrics| metrics.key.node == node_name)
            .collect()
    }

    fn gpu_node_util(&self, node_name: &str) -> Option<f32> {
        self.gpu_node_metrics(node_name)
            .into_iter()
            .filter_map(|metrics| metrics.gpu_util_pct)
            .max_by(|a, b| a.total_cmp(b))
    }

    fn gpu_node_vram(&self, node_name: &str) -> Option<f32> {
        self.gpu_node_metrics(node_name)
            .into_iter()
            .filter_map(|metrics| metrics.vram_pct)
            .max_by(|a, b| a.total_cmp(b))
    }

    fn gpu_node_temp_power(&self, node_name: &str) -> Option<(f32, f32)> {
        let metrics = self.gpu_node_metrics(node_name);
        let temp = metrics
            .iter()
            .filter_map(|metrics| metrics.temp_c)
            .max_by(|a, b| a.total_cmp(b));
        let power: f32 = metrics.iter().filter_map(|metrics| metrics.power_w).sum();
        let has_power = metrics.iter().any(|metrics| metrics.power_w.is_some());
        match (temp, has_power) {
            (Some(temp), true) => Some((temp, power)),
            (Some(temp), false) => Some((temp, 0.0)),
            (None, true) => Some((0.0, power)),
            (None, false) => None,
        }
    }

    fn gpu_pod_request_label(row: &PodGpuTableRow) -> String {
        if row.request.resources.is_empty() {
            if !row.request.dra_claims.is_empty() {
                return format!("{} DRA", row.request.dra_claims.len());
            }
            return "—".to_string();
        }
        let mig: Vec<String> = row
            .request
            .resources
            .iter()
            .filter(|(key, _)| key.starts_with("nvidia.com/mig-"))
            .map(|(key, count)| {
                let profile = key.trim_start_matches("nvidia.com/");
                format!("{profile} ×{count}")
            })
            .collect();
        if !mig.is_empty() {
            return mig.join(", ");
        }
        let total: u64 = row.request.resources.values().sum();
        format!("{total} GPU")
    }

    fn cell_text_for_column(
        &self,
        key: &str,
        resource: &ResourceItem,
        view: &RowMetricView,
    ) -> String {
        match key {
            COLUMN_NAME => resource.name.clone(),
            COLUMN_NAMESPACE => resource
                .namespace
                .clone()
                .unwrap_or_else(|| "—".to_string()),
            COLUMN_STATUS => resource.status.clone(),
            COLUMN_RESTARTS => resource.restart_count.unwrap_or(0).to_string(),
            COLUMN_CPU => match self.kind {
                Some(ResourceKind::Pod) | Some(ResourceKind::Node) => {
                    let value = resource_cpu_millicores(resource, &self.metrics);
                    let has_metric = view.cpu.is_some();
                    if has_metric {
                        format!("CPU {}", format_cpu(value))
                    } else {
                        "CPU no data".to_string()
                    }
                }
                _ => "CPU".to_string(),
            },
            COLUMN_MEMORY => match self.kind {
                Some(ResourceKind::Pod) | Some(ResourceKind::Node) => {
                    let value = resource_memory_bytes(resource, &self.metrics);
                    let has_metric = view.memory.is_some();
                    if has_metric {
                        format!("Memory {}", format_memory(value))
                    } else {
                        "Memory no data".to_string()
                    }
                }
                _ => "Memory".to_string(),
            },
            COLUMN_ALERTS => {
                if view.flags.is_empty() {
                    "No alerts".to_string()
                } else {
                    view.flags
                        .iter()
                        .map(|flag| flag.label)
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            }
            COLUMN_GPU_ALLOC => self
                .gpu_node_row(resource)
                .map(|row| format!("{}/{}", row.allocated, row.info.total_gpus))
                .unwrap_or_else(|| "—".to_string()),
            COLUMN_GPU_MODEL => self
                .gpu_node_row(resource)
                .map(|row| {
                    let model = row
                        .info
                        .model
                        .clone()
                        .unwrap_or_else(|| "Unknown".to_string());
                    match row.info.time_slicing_badge() {
                        Some(badge) => format!("{model} · {badge}"),
                        None => model,
                    }
                })
                .unwrap_or_else(|| "—".to_string()),
            COLUMN_GPU_UTIL => match self.kind {
                Some(ResourceKind::Node) => self
                    .gpu_node_util(&resource.name)
                    .map(|util| format!("GPU {util:.0}%"))
                    .unwrap_or_else(|| "GPU no data".to_string()),
                Some(ResourceKind::Pod) => self
                    .gpu_pod_row(resource)
                    .and_then(|row| row.util_pct)
                    .map(|util| format!("GPU {util:.0}%"))
                    .unwrap_or_else(|| "GPU no data".to_string()),
                _ => "GPU".to_string(),
            },
            COLUMN_GPU_VRAM => match self.kind {
                Some(ResourceKind::Node) => self
                    .gpu_node_vram(&resource.name)
                    .map(|vram| format!("VRAM {vram:.0}%"))
                    .unwrap_or_else(|| "VRAM no data".to_string()),
                Some(ResourceKind::Pod) => self
                    .gpu_pod_row(resource)
                    .and_then(|row| row.vram_pct)
                    .map(|vram| format!("VRAM {vram:.0}%"))
                    .unwrap_or_else(|| "VRAM no data".to_string()),
                _ => "VRAM".to_string(),
            },
            COLUMN_GPU_TEMP => self
                .gpu_node_temp_power(&resource.name)
                .map(|(temp, power)| {
                    if power > 0.0 {
                        format!("{temp:.0}°C, {power:.0}W")
                    } else {
                        format!("{temp:.0}°C")
                    }
                })
                .unwrap_or_else(|| "—".to_string()),
            COLUMN_GPU_REQ => self
                .gpu_pod_row(resource)
                .map(Self::gpu_pod_request_label)
                .unwrap_or_else(|| "—".to_string()),
            COLUMN_COST_RATE => self
                .finops
                .as_deref()
                .and_then(|snapshot| snapshot.node_cost(&resource.name))
                .map(|node| {
                    if node.unpriced {
                        "Unpriced".to_string()
                    } else {
                        format!("${:.2}/hr", node.net_rate_hr)
                    }
                })
                .unwrap_or_else(|| "—".to_string()),
            COLUMN_PRICING_TIER => self
                .finops
                .as_deref()
                .and_then(|snapshot| snapshot.node_cost(&resource.name))
                .map(|node| node.pricing_tier.clone())
                .unwrap_or_else(|| "—".to_string()),
            COLUMN_EFFICIENCY => self
                .finops
                .as_deref()
                .and_then(|snapshot| resource_efficiency(resource, snapshot))
                .map(|pct| format!("{pct:.0}%"))
                .unwrap_or_else(|| "—".to_string()),
            COLUMN_COST_BURN => self
                .finops
                .as_deref()
                .map(|snapshot| format_cost_burn(resource, snapshot))
                .unwrap_or_else(|| "—".to_string()),
            COLUMN_COST_WASTE => self
                .finops
                .as_deref()
                .map(|snapshot| format_cost_waste(resource, snapshot))
                .unwrap_or_else(|| "—".to_string()),
            COLUMN_AGE => resource.age.clone(),
            _ => String::new(),
        }
    }

    fn render_cost_cell(
        id: String,
        label: String,
        color: Rgba,
        resource: ResourceItem,
        on_cost: ResourceCallback,
    ) -> AnyElement {
        div()
            .id(SharedString::from(id))
            .w_full()
            .min_w_0()
            .truncate()
            .cursor(CursorStyle::PointingHand)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(color)
            .on_click(move |_, window, cx| {
                on_cost(resource.clone(), window, cx);
            })
            .child(label)
            .into_any_element()
    }

    fn render_spark_cell(
        id: String,
        series: Option<&SparkSeries>,
        colors: &ThemeColors,
        playhead_pct: Option<f32>,
    ) -> AnyElement {
        let cell = div().w_full().flex().items_center();
        match series {
            Some(series) => {
                let mut spark = div()
                    .id(SharedString::from(id))
                    .relative()
                    .flex()
                    .items_center()
                    .tooltip_content(series.title.clone(), series.detail.clone(), colors)
                    .child(sparkline(
                        &series.values,
                        series.max_value,
                        series.color,
                        series.baseline,
                        SPARKLINE_WIDTH,
                        SPARKLINE_HEIGHT,
                    ));
                if let Some(pct) = playhead_pct {
                    spark = spark.child(
                        div()
                            .absolute()
                            .left(relative(pct.clamp(0.0, 1.0)))
                            .top_0()
                            .w(px(1.5))
                            .h(px(SPARKLINE_HEIGHT))
                            .bg(colors.status_warning),
                    );
                }
                cell.child(spark).into_any_element()
            }
            None => cell
                .child(
                    div()
                        .text_xs()
                        .text_color(Hsla::from(colors.text_muted).alpha(0.6))
                        .child("—"),
                )
                .into_any_element(),
        }
    }

    fn render_flags_cell(row_ix: usize, flags: &[FlagView], colors: &ThemeColors) -> AnyElement {
        let mut cell = div().w_full().flex().items_center().gap_1();
        if flags.is_empty() {
            return cell
                .child(
                    div()
                        .text_xs()
                        .text_color(Hsla::from(colors.text_muted).alpha(0.6))
                        .child("—"),
                )
                .into_any_element();
        }
        for (flag_index, flag) in flags.iter().enumerate() {
            let accent = flag.accent;
            cell = cell.child(
                div()
                    .id(SharedString::from(format!(
                        "row-{row_ix}-flag-{flag_index}"
                    )))
                    .h(px(16.0))
                    .px_1p5()
                    .flex()
                    .items_center()
                    .rounded_md()
                    .bg(Hsla { a: 0.15, ..accent })
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(accent)
                    .tooltip_content(flag.title.clone(), flag.detail.clone(), colors)
                    .child(flag.label),
            );
        }
        cell.into_any_element()
    }

    fn render_gpu_spark_cell(id: String, value: Option<f32>, colors: &ThemeColors) -> AnyElement {
        match value {
            Some(value) => {
                let baseline = Hsla::from(colors.border).alpha(0.55);
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .id(SharedString::from(id))
                            .flex()
                            .items_center()
                            .tooltip_content("GPU utilization", format!("{value:.0}%"), colors)
                            .child(sparkline(
                                &[value],
                                Some(100.0),
                                Hsla::from(colors.accent),
                                baseline,
                                SPARKLINE_WIDTH,
                                SPARKLINE_HEIGHT,
                            )),
                    )
                    .into_any_element()
            }
            None => div()
                .text_xs()
                .text_color(Hsla::from(colors.text_muted).alpha(0.6))
                .child("—")
                .into_any_element(),
        }
    }

    fn render_status(status: &str, colors: &ThemeColors) -> AnyElement {
        let color = crate::theme::status_color(status, colors);
        let icon_path = if color == colors.status_ok {
            crate::ui::icons::CHECK
        } else if color == colors.status_error {
            crate::ui::icons::CLOSE
        } else if color == colors.status_warning {
            crate::ui::icons::ALERT
        } else {
            crate::ui::icons::INFO
        };
        div()
            .flex()
            .items_center()
            .gap_1p5()
            .min_w_0()
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(color)
            .child(crate::ui::icons::icon(icon_path, 12.0, color))
            .child(div().truncate().line_height(relative(1.0)).child(status.to_string()))
            .into_any_element()
    }
}

impl TableDelegate for ResourceTableDelegate {
    fn columns_count(&self, _cx: &App) -> usize {
        self.columns.len()
    }

    fn rows_count(&self, _cx: &App) -> usize {
        self.entries.len()
    }

    fn column(&self, col_ix: usize, _cx: &App) -> Column {
        let Some(key) = self.columns.get(col_ix) else {
            return Column::new("", "");
        };
        let mut column = Column::new(key.clone(), column_display_name(key))
            .width(self.column_width_for_key(key))
            .min_width(px(min_column_width(key)))
            .max_width(px(1200.0))
            .sort(self.sort_for_key(key))
            .resizable(true);
        match key.as_str() {
            COLUMN_NAME => {
                column = column.fixed_left().paddings(Edges {
                    left: px(20.0),
                    right: px(8.0),
                    top: px(4.0),
                    bottom: px(4.0),
                });
            }
            COLUMN_AGE => {
                column = column.fixed_right().paddings(Edges {
                    left: px(8.0),
                    right: px(20.0),
                    top: px(4.0),
                    bottom: px(4.0),
                });
            }
            _ => {}
        }
        column
    }

    fn perform_sort(
        &mut self,
        col_ix: usize,
        sort: ColumnSort,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        let Some(key) = self.columns.get(col_ix).cloned() else {
            return;
        };
        self.sort = if sort == ColumnSort::Default {
            None
        } else {
            Some((key, sort))
        };
        self.apply_sort();
        (self.on_sort_changed)(self.sort.clone(), &mut *cx);

        if let Some(selected_key) = self.selected_key.clone() {
            if let Some(new_index) = self.row_index_by_key(&selected_key) {
                if let Some(table) = self.table_weak.clone() {
                    window.defer(&mut *cx, move |_window, cx| {
                        if let Some(table) = table.upgrade() {
                            table.update(cx, |state, cx| {
                                if state.selected_row() != Some(new_index) {
                                    state.set_selected_row(new_index, cx);
                                }
                            });
                        }
                    });
                }
            }
        }
    }

    fn fit_column(
        &mut self,
        col_ix: usize,
        window: &mut Window,
        _cx: &mut Context<TableState<Self>>,
    ) -> Option<Pixels> {
        let key = self.columns.get(col_ix)?.clone();
        let rem = window.rem_size();
        let xs = rem * 0.75;
        let sm = rem * 0.875;
        let mut widest =
            self.measure_text(column_display_name(&key), xs, FontWeight::MEDIUM, window)
                + rem * 0.75
                + px(4.0);
        for entry in &self.entries {
            let width = match key.as_str() {
                COLUMN_NAME => {
                    self.measure_text(&entry.resource.name, sm, FontWeight::MEDIUM, window)
                }
                COLUMN_NAMESPACE => {
                    let namespace = entry
                        .resource
                        .namespace
                        .as_deref()
                        .filter(|namespace| !namespace.is_empty())
                        .unwrap_or("—");
                    self.measure_text(namespace, xs, FontWeight::NORMAL, window)
                }
                COLUMN_STATUS => {
                    self.measure_text(&entry.resource.status, xs, FontWeight::NORMAL, window)
                }
                COLUMN_RESTARTS => {
                    let count = entry.resource.restart_count.unwrap_or(0).to_string();
                    self.measure_text(&count, xs, FontWeight::NORMAL, window)
                }
                COLUMN_CPU => {
                    if entry.view.cpu.is_some() {
                        px(SPARKLINE_WIDTH)
                    } else {
                        self.measure_text("—", xs, FontWeight::NORMAL, window)
                    }
                }
                COLUMN_MEMORY => {
                    if entry.view.memory.is_some() {
                        px(SPARKLINE_WIDTH)
                    } else {
                        self.measure_text("—", xs, FontWeight::NORMAL, window)
                    }
                }
                COLUMN_ALERTS => self.flags_width(&entry.view, xs, window),
                COLUMN_GPU_ALLOC => {
                    let sample = self
                        .gpu_node_row(&entry.resource)
                        .map(|row| format!("{}/{}", row.allocated, row.info.total_gpus))
                        .unwrap_or_else(|| "—".into());
                    self.measure_text(&sample, xs, FontWeight::NORMAL, window)
                }
                COLUMN_GPU_MODEL => {
                    let sample = self
                        .gpu_node_row(&entry.resource)
                        .and_then(|row| row.info.model.clone())
                        .unwrap_or_else(|| "—".into());
                    self.measure_text(&sample, xs, FontWeight::NORMAL, window)
                }
                COLUMN_GPU_UTIL => match self.kind {
                    Some(ResourceKind::Node) => {
                        if self.gpu_node_util(&entry.resource.name).is_some() {
                            px(SPARKLINE_WIDTH)
                        } else {
                            self.measure_text("—", xs, FontWeight::NORMAL, window)
                        }
                    }
                    _ => self.measure_text("100%", xs, FontWeight::NORMAL, window),
                },
                COLUMN_GPU_VRAM => self.measure_text("100%", xs, FontWeight::NORMAL, window),
                COLUMN_GPU_TEMP => {
                    self.measure_text("100°C · 350W", xs, FontWeight::NORMAL, window)
                }
                COLUMN_GPU_REQ => {
                    let sample = self
                        .gpu_pod_row(&entry.resource)
                        .map(Self::gpu_pod_request_label)
                        .unwrap_or_else(|| "—".into());
                    self.measure_text(&sample, xs, FontWeight::NORMAL, window)
                }
                COLUMN_COST_RATE => self.measure_text("$98.32/hr", xs, FontWeight::NORMAL, window),
                COLUMN_PRICING_TIER => {
                    self.measure_text("On-Demand", xs, FontWeight::NORMAL, window)
                }
                COLUMN_EFFICIENCY => self.measure_text("100%", xs, FontWeight::NORMAL, window),
                COLUMN_COST_BURN => {
                    self.measure_text("$98.32/hr | $71,774/mo", xs, FontWeight::NORMAL, window)
                }
                COLUMN_COST_WASTE => {
                    self.measure_text("$28,400/mo", xs, FontWeight::NORMAL, window)
                }
                COLUMN_AGE => {
                    self.measure_text(&entry.resource.age, xs, FontWeight::NORMAL, window)
                }
                _ => px(0.0),
            };
            widest = widest.max(width);
        }
        Some(widest)
    }

    fn render_th(
        &mut self,
        col_ix: usize,
        _window: &mut Window,
        _cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let name = self
            .columns
            .get(col_ix)
            .map(|key| column_display_name(key))
            .unwrap_or("");
        let color = self.colors.text_muted;
        div()
            .w_full()
            .min_w_0()
            .truncate()
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(color)
            .child(name)
    }

    fn render_tr(
        &mut self,
        row_ix: usize,
        _window: &mut Window,
        _cx: &mut Context<TableState<Self>>,
    ) -> Stateful<Div> {
        let stripe = row_ix < self.entries.len() && row_ix % 2 == 1;
        let stripe_bg = Hsla::from(self.colors.bg_panel).alpha(0.45);
        let key = self
            .entries
            .get(row_ix)
            .map(|entry| ResourceKey::from_resource(&entry.resource));
        let extra_selected = key.as_ref().is_some_and(|key| {
            self.selected_keys.contains(key) && self.selected_key.as_ref() != Some(key)
        });
        let selected_bg = Hsla::from(self.colors.accent).alpha(0.10);
        let on_modifier = self.actions.on_modifier_select.clone();
        let key_for_click = key.clone();
        div()
            .id(("resource-row", row_ix))
            .cursor(CursorStyle::PointingHand)
            .when(extra_selected, |row| row.bg(selected_bg))
            .when(stripe && !extra_selected, |row| row.bg(stripe_bg))
            .when_some(
                key_for_click.zip(Some(on_modifier)),
                |row, (key, on_modifier)| {
                    row.on_mouse_down(MouseButton::Left, move |event, _window, app| {
                        let secondary = event.modifiers.secondary(app);
                        if secondary || event.modifiers.shift {
                            on_modifier(key.clone(), secondary, event.modifiers.shift, app);
                        }
                    })
                },
            )
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _window: &mut Window,
        _cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let Some(key) = self.columns.get(col_ix).cloned() else {
            return div().into_any_element();
        };
        let Some(entry) = self.entries.get(row_ix) else {
            return div().into_any_element();
        };
        let colors = self.colors.clone();
        let resource = &entry.resource;
        let view = &entry.view;
        match key.as_str() {
            COLUMN_NAME => div()
                .h_full()
                .flex()
                .items_center()
                .min_w_0()
                .w_full()
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .line_height(relative(1.0))
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_primary)
                        .child(resource.name.clone()),
                )
                .into_any_element(),
            COLUMN_NAMESPACE => div()
                .h_full()
                .flex()
                .items_center()
                .w_full()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .line_height(relative(1.0))
                        .text_xs()
                        .text_color(colors.text_secondary)
                        .child(
                            resource
                                .namespace
                                .clone()
                                .unwrap_or_else(|| "—".to_string()),
                        ),
                )
                .into_any_element(),
            COLUMN_STATUS => div()
                .h_full()
                .flex()
                .items_center()
                .child(Self::render_status(&resource.status, &colors))
                .into_any_element(),
            COLUMN_RESTARTS => div()
                .h_full()
                .flex()
                .items_center()
                .line_height(relative(1.0))
                .text_xs()
                .text_color(colors.text_secondary)
                .child(resource.restart_count.unwrap_or(0).to_string())
                .into_any_element(),
            COLUMN_CPU => Self::render_spark_cell(
                format!("row-{row_ix}-cpu"),
                view.cpu.as_ref(),
                &colors,
                self.replay_playhead_pct,
            ),
            COLUMN_MEMORY => Self::render_spark_cell(
                format!("row-{row_ix}-memory"),
                view.memory.as_ref(),
                &colors,
                self.replay_playhead_pct,
            ),
            COLUMN_ALERTS => Self::render_flags_cell(row_ix, &view.flags, &colors),
            COLUMN_GPU_ALLOC => {
                let label = self
                    .gpu_node_row(resource)
                    .map(|row| format!("{}/{}", row.allocated, row.info.total_gpus))
                    .unwrap_or_else(|| "—".into());
                div()
                    .text_xs()
                    .text_color(colors.text_secondary)
                    .child(label)
                    .into_any_element()
            }
            COLUMN_GPU_MODEL => {
                let model = self
                    .gpu_node_row(resource)
                    .map(|row| {
                        let model = row.info.model.clone().unwrap_or_else(|| "Unknown".into());
                        match row.info.time_slicing_badge() {
                            Some(badge) => format!("{model} · {badge}"),
                            None => model,
                        }
                    })
                    .unwrap_or_else(|| "—".into());
                div()
                    .w_full()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .text_color(colors.text_secondary)
                    .child(model)
                    .into_any_element()
            }
            COLUMN_GPU_UTIL => {
                if matches!(self.kind.as_ref(), Some(ResourceKind::Node)) {
                    Self::render_gpu_spark_cell(
                        format!("row-{row_ix}-gpu-util"),
                        self.gpu_node_util(&resource.name),
                        &colors,
                    )
                } else {
                    let value = self.gpu_pod_row(resource).and_then(|row| row.util_pct);
                    match value {
                        Some(util) => div()
                            .text_xs()
                            .text_color(colors.text_secondary)
                            .child(format!("{util:.0}%"))
                            .into_any_element(),
                        None => div()
                            .text_xs()
                            .text_color(Hsla::from(colors.text_muted).alpha(0.6))
                            .child("—")
                            .into_any_element(),
                    }
                }
            }
            COLUMN_GPU_VRAM => {
                let value = if matches!(self.kind.as_ref(), Some(ResourceKind::Node)) {
                    self.gpu_node_vram(&resource.name)
                } else {
                    self.gpu_pod_row(resource).and_then(|row| row.vram_pct)
                };
                match value {
                    Some(vram) => div()
                        .text_xs()
                        .text_color(colors.text_secondary)
                        .child(format!("{vram:.0}%"))
                        .into_any_element(),
                    None => div()
                        .text_xs()
                        .text_color(Hsla::from(colors.text_muted).alpha(0.6))
                        .child("—")
                        .into_any_element(),
                }
            }
            COLUMN_GPU_TEMP => {
                let label = self
                    .gpu_node_temp_power(&resource.name)
                    .map(|(temp, power)| {
                        if power > 0.0 {
                            format!("{temp:.0}°C · {power:.0}W")
                        } else {
                            format!("{temp:.0}°C")
                        }
                    })
                    .unwrap_or_else(|| "—".into());
                div()
                    .text_xs()
                    .text_color(colors.text_secondary)
                    .child(label)
                    .into_any_element()
            }
            COLUMN_GPU_REQ => {
                let label = self
                    .gpu_pod_row(resource)
                    .map(Self::gpu_pod_request_label)
                    .unwrap_or_else(|| "—".into());
                div()
                    .w_full()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .text_color(colors.text_secondary)
                    .child(label)
                    .into_any_element()
            }
            COLUMN_COST_RATE => {
                let (label, color) = self
                    .finops
                    .as_deref()
                    .and_then(|snapshot| snapshot.node_cost(&resource.name))
                    .map(|node| {
                        if node.unpriced {
                            ("Unpriced".to_string(), colors.text_muted)
                        } else {
                            (format!("${:.2}/hr", node.net_rate_hr), colors.text_primary)
                        }
                    })
                    .unwrap_or_else(|| ("—".to_string(), colors.text_muted));
                Self::render_cost_cell(
                    format!("row-{row_ix}-cost-cost_rate"),
                    label,
                    color,
                    resource.clone(),
                    self.actions.on_cost.clone(),
                )
            }
            COLUMN_PRICING_TIER => {
                let label = self
                    .finops
                    .as_deref()
                    .and_then(|snapshot| snapshot.node_cost(&resource.name))
                    .map(|node| node.pricing_tier.clone())
                    .unwrap_or_else(|| "—".to_string());
                div()
                    .text_xs()
                    .text_color(colors.text_secondary)
                    .child(label)
                    .into_any_element()
            }
            COLUMN_EFFICIENCY => {
                let value = self
                    .finops
                    .as_deref()
                    .and_then(|snapshot| resource_efficiency(resource, snapshot));
                let color = match value {
                    Some(pct) if pct >= 60.0 => colors.status_ok,
                    Some(pct) if pct >= 30.0 => colors.status_warning,
                    Some(_) => colors.status_error,
                    None => colors.text_muted,
                };
                let label = value
                    .map(|pct| format!("{pct:.0}%"))
                    .unwrap_or_else(|| "—".to_string());
                div()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(color)
                    .child(label)
                    .into_any_element()
            }
            COLUMN_COST_BURN => {
                let label = self
                    .finops
                    .as_deref()
                    .map(|snapshot| format_cost_burn(resource, snapshot))
                    .unwrap_or_else(|| "—".to_string());
                Self::render_cost_cell(
                    format!("row-{row_ix}-cost-burn"),
                    label,
                    colors.text_primary,
                    resource.clone(),
                    self.actions.on_cost.clone(),
                )
            }
            COLUMN_COST_WASTE => {
                let label = self
                    .finops
                    .as_deref()
                    .map(|snapshot| format_cost_waste(resource, snapshot))
                    .unwrap_or_else(|| "—".to_string());
                let efficiency = self
                    .finops
                    .as_deref()
                    .and_then(|snapshot| resource_efficiency(resource, snapshot));
                let idle_gpu = self
                    .finops
                    .as_deref()
                    .and_then(|snapshot| {
                        snapshot
                            .pod_cost(resource.namespace.as_deref().unwrap_or(""), &resource.name)
                    })
                    .is_some_and(|pod| pod.idle_gpu);
                let color = if idle_gpu || efficiency.is_some_and(|pct| pct < 30.0) {
                    colors.status_error
                } else if label != "—" && !label.starts_with("$0") {
                    colors.status_warning
                } else {
                    colors.text_secondary
                };
                Self::render_cost_cell(
                    format!("row-{row_ix}-cost-waste"),
                    label,
                    color,
                    resource.clone(),
                    self.actions.on_cost.clone(),
                )
            }
            COLUMN_AGE => div()
                .text_xs()
                .text_color(colors.text_muted)
                .child(resource.age.clone())
                .into_any_element(),
            _ => div().into_any_element(),
        }
    }

    fn context_menu(
        &mut self,
        row_ix: usize,
        menu: PopupMenu,
        _window: &mut Window,
        _cx: &mut Context<TableState<Self>>,
    ) -> PopupMenu {
        let Some(resource) = self.entries.get(row_ix).map(|entry| entry.resource.clone()) else {
            return menu;
        };
        let actions = self.actions.clone();
        let row_key = ResourceKey::from_resource(&resource);
        let multi = self.selected_keys.len() > 1 && self.selected_keys.contains(&row_key);
        let mut menu = menu.min_w(px(220.0)).accessibility_label(if multi {
            format!(
                "{} actions for {} selected resources",
                resource.name,
                self.selected_keys.len()
            )
        } else {
            format!("{} actions", resource.name)
        });
        for entry in resource_menu_entries(&resource) {
            match entry {
                ResourceMenuEntry::Separator => {
                    if !self.mutation_blocked {
                        menu = menu.separator();
                    }
                }
                ResourceMenuEntry::Item {
                    action,
                    label,
                    icon,
                    danger,
                } => {
                    if multi
                        && !matches!(
                            action,
                            ResourceMenuAction::Inspect
                                | ResourceMenuAction::CopyYaml
                                | ResourceMenuAction::CopyKubectl
                                | ResourceMenuAction::Delete
                                | ResourceMenuAction::ForceDelete
                        )
                    {
                        continue;
                    }
                    let blocked = matches!(
                        action,
                        ResourceMenuAction::Restart
                            | ResourceMenuAction::Exec
                            | ResourceMenuAction::PortForward
                            | ResourceMenuAction::Scale
                            | ResourceMenuAction::RolloutUndo
                            | ResourceMenuAction::Cordon
                            | ResourceMenuAction::Drain
                            | ResourceMenuAction::EditKeys
                            | ResourceMenuAction::UpdateImage
                            | ResourceMenuAction::EditYaml
                            | ResourceMenuAction::Delete
                            | ResourceMenuAction::ForceDelete
                    );
                    if self.mutation_blocked && blocked {
                        continue;
                    }
                    let actions = actions.clone();
                    let resource = resource.clone();
                    let mut item = PopupMenuItem::new(label).icon(Icon::default().path(icon));
                    if danger {
                        item = item.danger();
                    }
                    item = item.on_click(move |_, window, cx| {
                        let resource = resource.clone();
                        match action {
                            ResourceMenuAction::Inspect => {
                                (actions.on_inspect)(resource, window, cx)
                            }
                            ResourceMenuAction::ViewLogs => {
                                (actions.on_view_logs)(resource, window, cx)
                            }
                            ResourceMenuAction::Restart => {
                                (actions.on_restart)(resource, window, cx)
                            }
                            ResourceMenuAction::Exec => {
                                (actions.on_admin)(AdminAction::Exec, resource, window, cx)
                            }
                            ResourceMenuAction::PortForward => {
                                (actions.on_admin)(AdminAction::PortForward, resource, window, cx)
                            }
                            ResourceMenuAction::Scale => {
                                (actions.on_admin)(AdminAction::Scale, resource, window, cx)
                            }
                            ResourceMenuAction::RolloutUndo => {
                                (actions.on_admin)(AdminAction::RolloutUndo, resource, window, cx)
                            }
                            ResourceMenuAction::Cordon => {
                                (actions.on_admin)(AdminAction::Cordon, resource, window, cx)
                            }
                            ResourceMenuAction::Drain => {
                                (actions.on_admin)(AdminAction::Drain, resource, window, cx)
                            }
                            ResourceMenuAction::EditYaml => {
                                (actions.on_admin)(AdminAction::EditYaml, resource, window, cx)
                            }
                            ResourceMenuAction::EditKeys => {
                                (actions.on_admin)(AdminAction::EditKeys, resource, window, cx)
                            }
                            ResourceMenuAction::UpdateImage => {
                                (actions.on_admin)(AdminAction::UpdateImage, resource, window, cx)
                            }
                            ResourceMenuAction::CopyYaml => {
                                (actions.on_copy_yaml)(resource, window, cx)
                            }
                            ResourceMenuAction::CopyKubectl => {
                                (actions.on_copy_kubectl)(resource, window, cx)
                            }
                            ResourceMenuAction::Delete => (actions.on_delete)(resource, window, cx),
                            ResourceMenuAction::ForceDelete => {
                                (actions.on_force_delete)(resource, window, cx)
                            }
                        }
                    });
                    menu = menu.item(item);
                }
            }
        }
        menu
    }

    fn cell_label(&self, row_ix: usize, col_ix: usize, _cx: &App) -> Option<SharedString> {
        let key = self.columns.get(col_ix)?;
        let entry = self.entries.get(row_ix)?;
        Some(
            self.cell_text_for_column(key, &entry.resource, &entry.view)
                .into(),
        )
    }

    fn move_column(
        &mut self,
        col_ix: usize,
        to_ix: usize,
        _window: &mut Window,
        _cx: &mut Context<TableState<Self>>,
    ) {
        if col_ix >= self.columns.len() || to_ix >= self.columns.len() || col_ix == to_ix {
            return;
        }
        let key = self.columns.remove(col_ix);
        self.columns.insert(to_ix, key);
        self.preferred_order = self.columns.clone();
    }

    fn render_empty(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let (title, subtitle) = if self.is_loading {
            (
                "Loading Resources…",
                "Fetching the latest state from Kubernetes.",
            )
        } else if self.has_query {
            ("No Matches", "Nothing matches the current filter.")
        } else {
            (
                "No Resources",
                "No resources were found in the selected namespace.",
            )
        };
        let colors = self.colors.clone();
        div()
            .size_full()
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
                    .child(title),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(colors.text_muted)
                    .child(subtitle),
            )
    }
}

pub struct ResourceListView;

impl ResourceListView {
    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::new_ret_no_self)]
    pub fn new(
        kind: ResourceKind,
        table: &Entity<TableState<ResourceTableDelegate>>,
        count_label: String,
        glass_style: GlassStyle,
        filter: &Entity<InputState>,
        colors: &ThemeColors,
    ) -> impl IntoElement {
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
                    .border_color(colors.border_subtle)
                    .child(
                        div().flex_1().child(
                            Input::new(filter)
                                .id("resource-filter")
                                .h(px(28.0))
                                .w_full()
                                .bg(colors.bg_app)
                                .text_color(colors.text_primary)
                                .border_color(colors.border_subtle),
                        ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child(count_label),
                    ),
            )
            .child(
                div().flex_1().min_h_0().w_full().child(
                    DataTable::new(table)
                        .stripe(false)
                        .bordered(false)
                        .fixed_cols_border(false)
                        .header_row_height(px(HEADER_HEIGHT))
                        .with_size(Size::Size(px(ROW_HEIGHT)))
                        .scrollbar_visible(true, true)
                        .accessibility_label(format!("{} table", kind.display_name())),
                ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{
        active_column_keys, ordered_column_keys, parse_age_seconds, pod_row_key, push_row_sample,
        resource_menu_entries, row_series_values, ResourceKey, ResourceMenuAction,
        ResourceMenuEntry, ResourceTableActions, ResourceTableDelegate, RowSample, COLUMN_AGE,
        COLUMN_ALERTS, COLUMN_CPU, COLUMN_GPU_ALLOC, COLUMN_GPU_MODEL, COLUMN_GPU_REQ,
        COLUMN_GPU_UTIL, COLUMN_GPU_VRAM, COLUMN_MEMORY, COLUMN_NAME, COLUMN_NAMESPACE,
        COLUMN_RESTARTS, COLUMN_STATUS, MAX_ROW_HISTORY,
    };
    use crate::kubernetes::admin::PodMetric;
    use crate::kubernetes::{ResourceItem, ResourceKind};
    use crate::modules::finops::FinOpsSnapshot;
    use crate::settings::ResourceTableSettings;
    use crate::settings::Theme;
    use crate::theme::ThemeExt;
    use gpui::component::table::ColumnSort;
    use gpui::App;
    use std::rc::Rc;
    use std::sync::Arc;

    fn dummy_delegate(kind: Option<ResourceKind>, show_metrics: bool) -> ResourceTableDelegate {
        let colors = Theme::Dark.colors();
        let noop = Rc::new(|_: ResourceItem, _: &mut gpui::Window, _: &mut App| {});
        let noop_admin = Rc::new(
            |_: crate::ui::detail_view::AdminAction,
             _: ResourceItem,
             _: &mut gpui::Window,
             _: &mut App| {},
        );
        let actions = ResourceTableActions {
            on_inspect: noop.clone(),
            on_view_logs: noop.clone(),
            on_restart: noop.clone(),
            on_delete: noop.clone(),
            on_force_delete: noop.clone(),
            on_copy_yaml: noop.clone(),
            on_copy_kubectl: noop.clone(),
            on_admin: noop_admin,
            on_cost: noop.clone(),
            on_modifier_select: Rc::new(|_, _, _, _| {}),
        };
        let mut delegate = ResourceTableDelegate::new(
            colors.clone(),
            actions,
            Rc::new(|_, _| {}),
            &ResourceTableSettings::default(),
        );
        delegate.sync_data(
            kind,
            show_metrics,
            Vec::new(),
            0,
            false,
            false,
            Default::default(),
            colors,
        );
        delegate
    }

    fn resource(kind: ResourceKind, namespace: Option<&str>, name: &str) -> ResourceItem {
        ResourceItem {
            kind,
            name: name.to_string(),
            namespace: namespace.map(str::to_string),
            status: "Running".to_string(),
            age: "5m".to_string(),
            restart_count: Some(0),
            node_name: None,
            pod_ip: None,
            metadata: serde_json::json!({}),
        }
    }

    #[test]
    fn cost_lens_columns_appear_for_nodes_pods_and_workloads() {
        let mut delegate = dummy_delegate(Some(ResourceKind::Node), false);
        delegate.set_finops(Some(Arc::new(FinOpsSnapshot::default())), true);
        delegate.sync_data(
            Some(ResourceKind::Node),
            false,
            Vec::new(),
            0,
            false,
            false,
            Default::default(),
            Theme::Dark.colors(),
        );
        let keys = delegate.active_keys();
        assert!(keys.contains(&"cost_rate".to_string()));
        assert!(keys.contains(&"pricing_tier".to_string()));
        assert!(keys.contains(&"efficiency".to_string()));

        delegate.sync_data(
            Some(ResourceKind::Pod),
            false,
            Vec::new(),
            0,
            false,
            false,
            Default::default(),
            Theme::Dark.colors(),
        );
        let keys = delegate.active_keys();
        assert!(keys.contains(&"cost_burn".to_string()));
        assert!(keys.contains(&"cost_waste".to_string()));

        delegate.set_finops(None, false);
        delegate.sync_data(
            Some(ResourceKind::Pod),
            false,
            Vec::new(),
            0,
            false,
            false,
            Default::default(),
            Theme::Dark.colors(),
        );
        let keys = delegate.active_keys();
        assert!(!keys.contains(&"cost_burn".to_string()));
    }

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

    #[test]
    fn column_sets_match_resource_kind_and_metrics() {
        let pod_metrics = active_column_keys(Some(&ResourceKind::Pod), true);
        assert_eq!(
            pod_metrics,
            vec![
                COLUMN_NAME,
                COLUMN_NAMESPACE,
                COLUMN_STATUS,
                COLUMN_RESTARTS,
                COLUMN_CPU,
                COLUMN_MEMORY,
                COLUMN_ALERTS,
                COLUMN_AGE
            ]
        );
        let pod_no_metrics = active_column_keys(Some(&ResourceKind::Pod), false);
        assert!(!pod_no_metrics.contains(&COLUMN_CPU));
        assert!(!pod_no_metrics.contains(&COLUMN_ALERTS));

        let node_metrics = active_column_keys(Some(&ResourceKind::Node), true);
        assert_eq!(
            node_metrics,
            vec![
                COLUMN_NAME,
                COLUMN_STATUS,
                COLUMN_CPU,
                COLUMN_MEMORY,
                COLUMN_AGE
            ]
        );
        assert!(!node_metrics.contains(&COLUMN_NAMESPACE));
        assert!(!node_metrics.contains(&COLUMN_RESTARTS));

        let deployment = dummy_delegate(Some(ResourceKind::Deployment), true);
        assert_eq!(
            deployment.active_keys(),
            vec![
                COLUMN_NAME.to_string(),
                COLUMN_NAMESPACE.to_string(),
                COLUMN_STATUS.to_string(),
                COLUMN_AGE.to_string()
            ]
        );
    }

    #[test]
    fn preferred_order_keeps_name_first_and_age_last() {
        let active = active_column_keys(Some(&ResourceKind::Pod), false);
        let preferred = vec![
            COLUMN_STATUS.to_string(),
            COLUMN_NAMESPACE.to_string(),
            COLUMN_AGE.to_string(),
            COLUMN_NAME.to_string(),
            "unknown".to_string(),
        ];
        let ordered = ordered_column_keys(&active, &preferred);
        assert_eq!(
            ordered,
            vec![
                COLUMN_NAME.to_string(),
                COLUMN_STATUS.to_string(),
                COLUMN_NAMESPACE.to_string(),
                COLUMN_RESTARTS.to_string(),
                COLUMN_AGE.to_string()
            ]
        );
    }

    #[test]
    fn sorting_reorders_rows_and_restores_cluster_order() {
        let colors = Theme::Dark.colors();
        let noop = Rc::new(|_: ResourceItem, _: &mut gpui::Window, _: &mut App| {});
        let noop_admin = Rc::new(
            |_: crate::ui::detail_view::AdminAction,
             _: ResourceItem,
             _: &mut gpui::Window,
             _: &mut App| {},
        );
        let actions = ResourceTableActions {
            on_inspect: noop.clone(),
            on_view_logs: noop.clone(),
            on_restart: noop.clone(),
            on_delete: noop.clone(),
            on_force_delete: noop.clone(),
            on_copy_yaml: noop.clone(),
            on_copy_kubectl: noop.clone(),
            on_admin: noop_admin,
            on_cost: noop.clone(),
            on_modifier_select: Rc::new(|_, _, _, _| {}),
        };
        let mut delegate = ResourceTableDelegate::new(
            colors.clone(),
            actions,
            Rc::new(|_, _| {}),
            &ResourceTableSettings::default(),
        );
        let rows = vec![
            resource(ResourceKind::Deployment, Some("prod"), "zeta"),
            resource(ResourceKind::Deployment, Some("prod"), "alpha"),
            resource(ResourceKind::Deployment, Some("prod"), "mid"),
        ];
        delegate.sync_data(
            Some(ResourceKind::Deployment),
            false,
            rows,
            3,
            false,
            false,
            Default::default(),
            colors,
        );
        assert_eq!(delegate.row(0).unwrap().name, "zeta");

        delegate.sort = Some((COLUMN_NAME.to_string(), ColumnSort::Ascending));
        delegate.apply_sort();
        let names: Vec<_> = (0..3)
            .map(|ix| delegate.row(ix).unwrap().name.clone())
            .collect();
        assert_eq!(names, vec!["alpha", "mid", "zeta"]);

        delegate.sort = Some((COLUMN_NAME.to_string(), ColumnSort::Descending));
        delegate.apply_sort();
        let names: Vec<_> = (0..3)
            .map(|ix| delegate.row(ix).unwrap().name.clone())
            .collect();
        assert_eq!(names, vec!["zeta", "mid", "alpha"]);

        delegate.sort = None;
        delegate.apply_sort();
        let names: Vec<_> = (0..3)
            .map(|ix| delegate.row(ix).unwrap().name.clone())
            .collect();
        assert_eq!(names, vec!["zeta", "alpha", "mid"]);

        let body = [ResourceItem {
            kind: ResourceKind::Deployment,
            ..resource(ResourceKind::Deployment, Some("prod"), "alpha")
        }]
        .into_iter()
        .next()
        .unwrap();
        delegate.sync_data(
            Some(ResourceKind::Deployment),
            false,
            vec![body],
            1,
            false,
            false,
            Default::default(),
            Theme::Dark.colors(),
        );
        assert_eq!(delegate.visible_row_count(), 1);
        assert_eq!(delegate.total(), 1);
        assert!(!delegate.has_query());
        assert!(!delegate.is_loading);
    }

    #[test]
    fn selection_key_survives_sorting_and_row_updates() {
        let colors = Theme::Dark.colors();
        let noop = Rc::new(|_: ResourceItem, _: &mut gpui::Window, _: &mut App| {});
        let noop_admin = Rc::new(
            |_: crate::ui::detail_view::AdminAction,
             _: ResourceItem,
             _: &mut gpui::Window,
             _: &mut App| {},
        );
        let actions = ResourceTableActions {
            on_inspect: noop.clone(),
            on_view_logs: noop.clone(),
            on_restart: noop.clone(),
            on_delete: noop.clone(),
            on_force_delete: noop.clone(),
            on_copy_yaml: noop.clone(),
            on_copy_kubectl: noop.clone(),
            on_admin: noop_admin,
            on_cost: noop.clone(),
            on_modifier_select: Rc::new(|_, _, _, _| {}),
        };
        let mut delegate = ResourceTableDelegate::new(
            colors.clone(),
            actions,
            Rc::new(|_, _| {}),
            &ResourceTableSettings::default(),
        );
        let a = resource(ResourceKind::Pod, Some("prod"), "alpha");
        let b = resource(ResourceKind::Pod, Some("prod"), "beta");
        delegate.sync_data(
            Some(ResourceKind::Pod),
            false,
            vec![b.clone(), a.clone()],
            2,
            false,
            false,
            Default::default(),
            colors.clone(),
        );
        let key = ResourceKey::from_resource(&a);
        assert_eq!(delegate.row_index_by_key(&key), Some(1));
        delegate.sort = Some((COLUMN_NAME.to_string(), ColumnSort::Ascending));
        delegate.apply_sort();
        assert_eq!(delegate.row_index_by_key(&key), Some(0));
        assert_eq!(delegate.row(0).unwrap().name, "alpha");
        assert_eq!(delegate.row(1).unwrap().name, "beta");
    }

    #[test]
    fn age_sort_values_parse_units() {
        assert_eq!(parse_age_seconds("45s"), 45);
        assert_eq!(parse_age_seconds("5m"), 300);
        assert_eq!(parse_age_seconds("4h"), 14_400);
        assert_eq!(parse_age_seconds("3d"), 259_200);
        assert_eq!(parse_age_seconds("—"), 0);
    }

    #[test]
    fn context_menu_entries_follow_resource_kind() {
        let pod = resource(ResourceKind::Pod, Some("prod"), "api");
        let actions: Vec<_> = resource_menu_entries(&pod)
            .into_iter()
            .filter_map(|entry| match entry {
                ResourceMenuEntry::Item { action, .. } => Some(action),
                ResourceMenuEntry::Separator => None,
            })
            .collect();
        assert_eq!(actions.first(), Some(&ResourceMenuAction::Inspect));
        assert!(actions.contains(&ResourceMenuAction::ViewLogs));
        assert!(actions.contains(&ResourceMenuAction::Exec));
        assert!(actions.contains(&ResourceMenuAction::PortForward));
        assert!(actions.contains(&ResourceMenuAction::EditYaml));
        assert_eq!(actions.last(), Some(&ResourceMenuAction::Delete));

        let deployment = resource(ResourceKind::Deployment, Some("prod"), "web");
        let actions: Vec<_> = resource_menu_entries(&deployment)
            .into_iter()
            .filter_map(|entry| match entry {
                ResourceMenuEntry::Item { action, .. } => Some(action),
                ResourceMenuEntry::Separator => None,
            })
            .collect();
        assert!(actions.contains(&ResourceMenuAction::Restart));
        assert!(actions.contains(&ResourceMenuAction::Scale));
        assert!(actions.contains(&ResourceMenuAction::RolloutUndo));

        let node = resource(ResourceKind::Node, None, "node-1");
        let labels: Vec<String> = resource_menu_entries(&node)
            .into_iter()
            .filter_map(|entry| match entry {
                ResourceMenuEntry::Item { label, .. } => Some(label),
                ResourceMenuEntry::Separator => None,
            })
            .collect();
        assert!(labels.iter().any(|label| label == "Cordon Node"));
        assert!(labels.iter().any(|label| label == "Drain Node"));
    }

    #[test]
    fn gpu_columns_appear_only_when_gpu_data_exists() {
        use crate::modules::gpu::discovery::{NodeGpuInfo, PodGpuRequest};
        use crate::modules::snapshot::{GpuTableSnapshot, NodeGpuTableRow, PodGpuTableRow};
        let colors = Theme::Dark.colors();
        let noop = Rc::new(|_: ResourceItem, _: &mut gpui::Window, _: &mut App| {});
        let noop_admin = Rc::new(
            |_: crate::ui::detail_view::AdminAction,
             _: ResourceItem,
             _: &mut gpui::Window,
             _: &mut App| {},
        );
        let actions = ResourceTableActions {
            on_inspect: noop.clone(),
            on_view_logs: noop.clone(),
            on_restart: noop.clone(),
            on_delete: noop.clone(),
            on_force_delete: noop.clone(),
            on_copy_yaml: noop.clone(),
            on_copy_kubectl: noop.clone(),
            on_admin: noop_admin,
            on_cost: noop.clone(),
            on_modifier_select: Rc::new(|_, _, _, _| {}),
        };
        let mut delegate = ResourceTableDelegate::new(
            colors.clone(),
            actions,
            Rc::new(|_, _| {}),
            &ResourceTableSettings::default(),
        );
        let node = resource(ResourceKind::Node, None, "gpu-node");
        delegate.sync_data(
            Some(ResourceKind::Node),
            false,
            vec![node.clone()],
            1,
            false,
            false,
            Default::default(),
            colors.clone(),
        );
        assert!(!delegate
            .active_keys()
            .contains(&COLUMN_GPU_ALLOC.to_string()));

        let mut snapshot = GpuTableSnapshot::default();
        snapshot.nodes.insert(
            "gpu-node".to_string(),
            NodeGpuTableRow {
                info: NodeGpuInfo {
                    node_name: "gpu-node".into(),
                    model: Some("NVIDIA H100".into()),
                    total_gpus: 8,
                    ..Default::default()
                },
                allocated: 3,
            },
        );
        delegate.set_gpu_snapshot(snapshot);
        delegate.sync_data(
            Some(ResourceKind::Node),
            false,
            vec![node],
            1,
            false,
            false,
            Default::default(),
            colors.clone(),
        );
        assert!(delegate
            .active_keys()
            .contains(&COLUMN_GPU_ALLOC.to_string()));
        assert!(delegate
            .active_keys()
            .contains(&COLUMN_GPU_MODEL.to_string()));
        assert!(delegate
            .active_keys()
            .contains(&COLUMN_GPU_UTIL.to_string()));

        let pod = resource(ResourceKind::Pod, Some("ml"), "trainer-0");
        let mut snapshot = GpuTableSnapshot::default();
        snapshot.pods.insert(
            "ml/trainer-0".to_string(),
            PodGpuTableRow {
                request: PodGpuRequest {
                    total_extended: 2,
                    resources: std::collections::BTreeMap::from([(
                        "nvidia.com/gpu".to_string(),
                        2,
                    )]),
                    ..Default::default()
                },
                util_pct: Some(55.0),
                vram_pct: Some(40.0),
                ..Default::default()
            },
        );
        delegate.set_gpu_snapshot(snapshot);
        delegate.sync_data(
            Some(ResourceKind::Pod),
            false,
            vec![pod],
            1,
            false,
            false,
            Default::default(),
            colors,
        );
        assert!(delegate.active_keys().contains(&COLUMN_GPU_REQ.to_string()));
        assert!(delegate
            .active_keys()
            .contains(&COLUMN_GPU_UTIL.to_string()));
        assert!(delegate
            .active_keys()
            .contains(&COLUMN_GPU_VRAM.to_string()));
    }
}

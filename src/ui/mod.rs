pub mod components;
pub mod dashboard;
pub mod detail_view;
pub mod dvr_bar;
pub mod glass;
pub mod icons;
pub mod logs;
pub mod resource_list;
pub mod sidebar;
pub mod sparkline;
pub mod views;
pub mod yaml_completion;
pub mod yaml_schema;

pub use dashboard::DashboardView;
pub use detail_view::{DetailView, InspectorTab};
pub use glass::GlassStyle;
pub use logs::LogView;
pub use resource_list::ResourceListView;
pub use sidebar::Sidebar;

use crate::kubernetes::ResourceKind;

#[derive(Clone, Debug, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum ActiveView {
    Dashboard,
    Resources(ResourceKind),
    Logs(LogView), // Component struct, not View handle
    Accelerators,
    Inference,
    Training,
    Data,
    VirtualMachines,
    CiCd,
    ObservabilityHub,
    AgentOps,
    DataPipelines,
    LlmOps,
    Plugins,
}

impl ActiveView {
    pub fn extension_kind(&self) -> Option<crate::modules::snapshot::ExtensionViewKind> {
        match self {
            ActiveView::Accelerators => {
                Some(crate::modules::snapshot::ExtensionViewKind::Accelerators)
            }
            ActiveView::Inference => Some(crate::modules::snapshot::ExtensionViewKind::Inference),
            ActiveView::Training => Some(crate::modules::snapshot::ExtensionViewKind::Training),
            ActiveView::Data => Some(crate::modules::snapshot::ExtensionViewKind::Data),
            ActiveView::VirtualMachines => {
                Some(crate::modules::snapshot::ExtensionViewKind::VirtualMachines)
            }
            _ => None,
        }
    }
}

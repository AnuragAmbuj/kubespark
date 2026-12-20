pub mod components;
pub mod dashboard;
pub mod detail_view;
pub mod glass;
pub mod icons;
pub mod logs;
pub mod resource_list;
pub mod sidebar;
pub mod sparkline;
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
pub enum ActiveView {
    Dashboard,
    Resources(ResourceKind),
    Logs(LogView), // Component struct, not View handle
}

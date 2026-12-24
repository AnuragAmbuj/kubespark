#![allow(dead_code)]

use anyhow::Result;
use gpui::{px, svg, AssetSource, Rgba, SharedString, Styled, Svg};
use std::borrow::Cow;

pub const SIDEBAR: &str = "icons/sidebar.svg";
pub const SETTINGS: &str = "icons/settings.svg";
pub const CLOSE: &str = "icons/close.svg";
pub const LOGS: &str = "icons/logs.svg";
pub const EDIT: &str = "icons/edit.svg";
pub const TRASH: &str = "icons/trash.svg";
pub const RESTART: &str = "icons/restart.svg";
pub const SCALE: &str = "icons/scale.svg";
pub const ROLLBACK: &str = "icons/rollback.svg";
pub const CORDON: &str = "icons/cordon.svg";
pub const DRAIN: &str = "icons/drain.svg";
pub const PORT_FORWARD: &str = "icons/port-forward.svg";
pub const CHEVRON_DOWN: &str = "icons/chevron-down.svg";
pub const CHEVRON_UP: &str = "icons/chevron-up.svg";
pub const DASHBOARD: &str = "icons/dashboard.svg";
pub const POD: &str = "icons/pod.svg";
pub const DEPLOYMENT: &str = "icons/deployment.svg";
pub const STATEFULSET: &str = "icons/statefulset.svg";
pub const DAEMONSET: &str = "icons/daemonset.svg";
pub const REPLICASET: &str = "icons/replicaset.svg";
pub const JOB: &str = "icons/job.svg";
pub const CRONJOB: &str = "icons/cronjob.svg";
pub const HPA: &str = "icons/hpa.svg";
pub const PDB: &str = "icons/pdb.svg";
pub const SERVICE: &str = "icons/service.svg";
pub const INGRESS: &str = "icons/ingress.svg";
pub const NETWORK_POLICY: &str = "icons/networkpolicy.svg";
pub const CONFIG: &str = "icons/config.svg";
pub const SECRET: &str = "icons/secret.svg";
pub const STORAGE: &str = "icons/storage.svg";
pub const PERSISTENT_VOLUME: &str = "icons/persistentvolume.svg";
pub const PERSISTENT_VOLUME_CLAIM: &str = "icons/persistentvolumeclaim.svg";
pub const STORAGE_CLASS: &str = "icons/storageclass.svg";
pub const SERVICE_ACCOUNT: &str = "icons/serviceaccount.svg";
pub const ROLE: &str = "icons/role.svg";
pub const ROLE_BINDING: &str = "icons/rolebinding.svg";
pub const CLUSTER_ROLE: &str = "icons/clusterrole.svg";
pub const CLUSTER_ROLE_BINDING: &str = "icons/clusterrolebinding.svg";
pub const EVENT: &str = "icons/event.svg";
pub const CRD: &str = "icons/crd.svg";
pub const CATALOG: &str = "icons/catalog.svg";
pub const NODE: &str = "icons/node.svg";
pub const NAMESPACE: &str = "icons/namespace.svg";
pub const THEME: &str = "icons/theme.svg";
pub const TERMINAL: &str = "icons/terminal.svg";
pub const SEARCH: &str = "icons/search.svg";
pub const TELEMETRY: &str = "icons/telemetry.svg";
pub const ACCELERATORS: &str = "icons/accelerators.svg";
pub const INFERENCE: &str = "icons/inference.svg";
pub const TRAINING: &str = "icons/training.svg";
pub const VIRTUAL_MACHINE: &str = "icons/virtualmachine.svg";
pub const REFRESH: &str = "icons/refresh.svg";
pub const PLUS: &str = "icons/plus.svg";
pub const MENU: &str = "icons/menu.svg";
pub const CHEVRON_LEFT: &str = "icons/chevron-left.svg";
pub const CHEVRON_RIGHT: &str = "icons/chevron-right.svg";
pub const SPLIT: &str = "icons/split.svg";
pub const CHECK: &str = "icons/check.svg";
pub const STAR: &str = "icons/star.svg";
pub const STAR_FILLED: &str = "icons/star-filled.svg";
pub const MINUS: &str = "icons/minus.svg";
pub const PLAY: &str = "icons/play.svg";
pub const PAUSE: &str = "icons/pause.svg";
pub const STOP: &str = "icons/stop.svg";
pub const HISTORY: &str = "icons/history.svg";
pub const COPY: &str = "icons/copy.svg";
pub const INSPECT: &str = "icons/inspect.svg";
pub const DOWNLOAD: &str = "icons/download.svg";
pub const COST: &str = "icons/cost.svg";
pub const INFO: &str = "icons/info.svg";
pub const CODE: &str = "icons/code.svg";
pub const FLOWS: &str = "icons/flows.svg";
pub const ACTIVITY: &str = "icons/activity.svg";
pub const ALERT: &str = "icons/alert.svg";
pub const CLOUD: &str = "icons/cloud.svg";

pub struct EmbeddedAssets;

/// The application asset source: the interface icons in this crate first, then
/// GPUI Kit's bundled icon set so every kit component can draw its glyphs.
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(bytes) = EmbeddedAssets.load(path)? {
            return Ok(Some(bytes));
        }
        gpui::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = EmbeddedAssets.list(path)?;
        paths.extend(gpui::assets::Assets.list(path)?);
        Ok(paths)
    }
}

impl AssetSource for EmbeddedAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let bytes: Option<&'static [u8]> = match path {
            SIDEBAR => Some(include_bytes!("../../assets/icons/sidebar.svg")),
            SETTINGS => Some(include_bytes!("../../assets/icons/settings.svg")),
            CLOSE => Some(include_bytes!("../../assets/icons/close.svg")),
            LOGS => Some(include_bytes!("../../assets/icons/logs.svg")),
            EDIT => Some(include_bytes!("../../assets/icons/edit.svg")),
            TRASH => Some(include_bytes!("../../assets/icons/trash.svg")),
            RESTART => Some(include_bytes!("../../assets/icons/restart.svg")),
            SCALE => Some(include_bytes!("../../assets/icons/scale.svg")),
            ROLLBACK => Some(include_bytes!("../../assets/icons/rollback.svg")),
            CORDON => Some(include_bytes!("../../assets/icons/cordon.svg")),
            DRAIN => Some(include_bytes!("../../assets/icons/drain.svg")),
            PORT_FORWARD => Some(include_bytes!("../../assets/icons/port-forward.svg")),
            CHEVRON_DOWN => Some(include_bytes!("../../assets/icons/chevron-down.svg")),
            CHEVRON_UP => Some(include_bytes!("../../assets/icons/chevron-up.svg")),
            DASHBOARD => Some(include_bytes!("../../assets/icons/dashboard.svg")),
            POD => Some(include_bytes!("../../assets/icons/pod.svg")),
            DEPLOYMENT => Some(include_bytes!("../../assets/icons/deployment.svg")),
            STATEFULSET => Some(include_bytes!("../../assets/icons/statefulset.svg")),
            DAEMONSET => Some(include_bytes!("../../assets/icons/daemonset.svg")),
            REPLICASET => Some(include_bytes!("../../assets/icons/replicaset.svg")),
            JOB => Some(include_bytes!("../../assets/icons/job.svg")),
            CRONJOB => Some(include_bytes!("../../assets/icons/cronjob.svg")),
            HPA => Some(include_bytes!("../../assets/icons/hpa.svg")),
            PDB => Some(include_bytes!("../../assets/icons/pdb.svg")),
            SERVICE => Some(include_bytes!("../../assets/icons/service.svg")),
            INGRESS => Some(include_bytes!("../../assets/icons/ingress.svg")),
            NETWORK_POLICY => Some(include_bytes!("../../assets/icons/networkpolicy.svg")),
            CONFIG => Some(include_bytes!("../../assets/icons/config.svg")),
            SECRET => Some(include_bytes!("../../assets/icons/secret.svg")),
            STORAGE => Some(include_bytes!("../../assets/icons/storage.svg")),
            PERSISTENT_VOLUME => Some(include_bytes!("../../assets/icons/persistentvolume.svg")),
            PERSISTENT_VOLUME_CLAIM => Some(include_bytes!(
                "../../assets/icons/persistentvolumeclaim.svg"
            )),
            STORAGE_CLASS => Some(include_bytes!("../../assets/icons/storageclass.svg")),
            SERVICE_ACCOUNT => Some(include_bytes!("../../assets/icons/serviceaccount.svg")),
            ROLE => Some(include_bytes!("../../assets/icons/role.svg")),
            ROLE_BINDING => Some(include_bytes!("../../assets/icons/rolebinding.svg")),
            CLUSTER_ROLE => Some(include_bytes!("../../assets/icons/clusterrole.svg")),
            CLUSTER_ROLE_BINDING => {
                Some(include_bytes!("../../assets/icons/clusterrolebinding.svg"))
            }
            EVENT => Some(include_bytes!("../../assets/icons/event.svg")),
            CRD => Some(include_bytes!("../../assets/icons/crd.svg")),
            CATALOG => Some(include_bytes!("../../assets/icons/catalog.svg")),
            NODE => Some(include_bytes!("../../assets/icons/node.svg")),
            NAMESPACE => Some(include_bytes!("../../assets/icons/namespace.svg")),
            THEME => Some(include_bytes!("../../assets/icons/theme.svg")),
            TERMINAL => Some(include_bytes!("../../assets/icons/terminal.svg")),
            SEARCH => Some(include_bytes!("../../assets/icons/search.svg")),
            TELEMETRY => Some(include_bytes!("../../assets/icons/telemetry.svg")),
            ACCELERATORS => Some(include_bytes!("../../assets/icons/accelerators.svg")),
            INFERENCE => Some(include_bytes!("../../assets/icons/inference.svg")),
            TRAINING => Some(include_bytes!("../../assets/icons/training.svg")),
            VIRTUAL_MACHINE => Some(include_bytes!("../../assets/icons/virtualmachine.svg")),
            REFRESH => Some(include_bytes!("../../assets/icons/refresh.svg")),
            PLUS => Some(include_bytes!("../../assets/icons/plus.svg")),
            MENU => Some(include_bytes!("../../assets/icons/menu.svg")),
            CHEVRON_LEFT => Some(include_bytes!("../../assets/icons/chevron-left.svg")),
            CHEVRON_RIGHT => Some(include_bytes!("../../assets/icons/chevron-right.svg")),
            SPLIT => Some(include_bytes!("../../assets/icons/split.svg")),
            CHECK => Some(include_bytes!("../../assets/icons/check.svg")),
            STAR => Some(include_bytes!("../../assets/icons/star.svg")),
            STAR_FILLED => Some(include_bytes!("../../assets/icons/star-filled.svg")),
            MINUS => Some(include_bytes!("../../assets/icons/minus.svg")),
            PLAY => Some(include_bytes!("../../assets/icons/play.svg")),
            PAUSE => Some(include_bytes!("../../assets/icons/pause.svg")),
            STOP => Some(include_bytes!("../../assets/icons/stop.svg")),
            HISTORY => Some(include_bytes!("../../assets/icons/history.svg")),
            COPY => Some(include_bytes!("../../assets/icons/copy.svg")),
            INSPECT => Some(include_bytes!("../../assets/icons/inspect.svg")),
            DOWNLOAD => Some(include_bytes!("../../assets/icons/download.svg")),
            COST => Some(include_bytes!("../../assets/icons/cost.svg")),
            INFO => Some(include_bytes!("../../assets/icons/info.svg")),
            CODE => Some(include_bytes!("../../assets/icons/code.svg")),
            FLOWS => Some(include_bytes!("../../assets/icons/flows.svg")),
            ACTIVITY => Some(include_bytes!("../../assets/icons/activity.svg")),
            ALERT => Some(include_bytes!("../../assets/icons/alert.svg")),
            CLOUD => Some(include_bytes!("../../assets/icons/cloud.svg")),
            _ => None,
        };
        Ok(bytes.map(Cow::Borrowed))
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(vec![
            SIDEBAR.into(),
            SETTINGS.into(),
            CLOSE.into(),
            LOGS.into(),
            EDIT.into(),
            TRASH.into(),
            RESTART.into(),
            SCALE.into(),
            ROLLBACK.into(),
            CORDON.into(),
            DRAIN.into(),
            PORT_FORWARD.into(),
            CHEVRON_DOWN.into(),
            CHEVRON_UP.into(),
            DASHBOARD.into(),
            POD.into(),
            DEPLOYMENT.into(),
            STATEFULSET.into(),
            DAEMONSET.into(),
            REPLICASET.into(),
            JOB.into(),
            CRONJOB.into(),
            HPA.into(),
            PDB.into(),
            SERVICE.into(),
            INGRESS.into(),
            NETWORK_POLICY.into(),
            CONFIG.into(),
            SECRET.into(),
            STORAGE.into(),
            PERSISTENT_VOLUME.into(),
            PERSISTENT_VOLUME_CLAIM.into(),
            STORAGE_CLASS.into(),
            SERVICE_ACCOUNT.into(),
            ROLE.into(),
            ROLE_BINDING.into(),
            CLUSTER_ROLE.into(),
            CLUSTER_ROLE_BINDING.into(),
            EVENT.into(),
            CRD.into(),
            CATALOG.into(),
            NODE.into(),
            NAMESPACE.into(),
            THEME.into(),
            TERMINAL.into(),
            SEARCH.into(),
            TELEMETRY.into(),
            ACCELERATORS.into(),
            INFERENCE.into(),
            TRAINING.into(),
            VIRTUAL_MACHINE.into(),
            REFRESH.into(),
            PLUS.into(),
            MENU.into(),
            CHEVRON_LEFT.into(),
            CHEVRON_RIGHT.into(),
            SPLIT.into(),
            CHECK.into(),
            STAR.into(),
            STAR_FILLED.into(),
            MINUS.into(),
            PLAY.into(),
            PAUSE.into(),
            STOP.into(),
            HISTORY.into(),
            COPY.into(),
            INSPECT.into(),
            DOWNLOAD.into(),
            COST.into(),
            INFO.into(),
            CODE.into(),
            FLOWS.into(),
            ACTIVITY.into(),
            ALERT.into(),
            CLOUD.into(),
        ])
    }
}

/// Render an embedded planar SVG icon at `size_px` points, tinted with `color`.
pub fn icon(path: &'static str, size_px: f32, color: Rgba) -> Svg {
    svg()
        .flex_none()
        .path(path)
        .size(px(size_px))
        .text_color(color)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn all_embedded_icons_load_valid_svg() {
        let assets = EmbeddedAssets;
        let paths = assets.list("").expect("list should succeed");
        assert_eq!(paths.len(), 75);
        for path in paths {
            let bytes = assets
                .load(path.as_ref())
                .expect("load should succeed")
                .unwrap_or_else(|| panic!("missing icon asset: {}", path));
            let text = std::str::from_utf8(&bytes).expect("icon should be valid UTF-8");
            assert!(text.contains("<svg"), "icon {} missing <svg tag", path);
        }
    }
}

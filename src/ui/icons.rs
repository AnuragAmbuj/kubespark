#![allow(dead_code)]

use anyhow::Result;
use gpui::{px, svg, AssetSource, Rgba, SharedString, Styled, Svg};
use std::borrow::Cow;

pub const SIDEBAR: &str = "icons/sidebar.svg";
pub const SETTINGS: &str = "icons/settings.svg";
pub const CLOSE: &str = "icons/close.svg";
pub const CHEVRON_DOWN: &str = "icons/chevron-down.svg";
pub const CHEVRON_UP: &str = "icons/chevron-up.svg";
pub const DASHBOARD: &str = "icons/dashboard.svg";
pub const POD: &str = "icons/pod.svg";
pub const DEPLOYMENT: &str = "icons/deployment.svg";
pub const SERVICE: &str = "icons/service.svg";
pub const INGRESS: &str = "icons/ingress.svg";
pub const CONFIG: &str = "icons/config.svg";
pub const SECRET: &str = "icons/secret.svg";
pub const STORAGE: &str = "icons/storage.svg";
pub const NODE: &str = "icons/node.svg";
pub const NAMESPACE: &str = "icons/namespace.svg";
pub const THEME: &str = "icons/theme.svg";
pub const TERMINAL: &str = "icons/terminal.svg";
pub const SEARCH: &str = "icons/search.svg";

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
            CHEVRON_DOWN => Some(include_bytes!("../../assets/icons/chevron-down.svg")),
            CHEVRON_UP => Some(include_bytes!("../../assets/icons/chevron-up.svg")),
            DASHBOARD => Some(include_bytes!("../../assets/icons/dashboard.svg")),
            POD => Some(include_bytes!("../../assets/icons/pod.svg")),
            DEPLOYMENT => Some(include_bytes!("../../assets/icons/deployment.svg")),
            SERVICE => Some(include_bytes!("../../assets/icons/service.svg")),
            INGRESS => Some(include_bytes!("../../assets/icons/ingress.svg")),
            CONFIG => Some(include_bytes!("../../assets/icons/config.svg")),
            SECRET => Some(include_bytes!("../../assets/icons/secret.svg")),
            STORAGE => Some(include_bytes!("../../assets/icons/storage.svg")),
            NODE => Some(include_bytes!("../../assets/icons/node.svg")),
            NAMESPACE => Some(include_bytes!("../../assets/icons/namespace.svg")),
            THEME => Some(include_bytes!("../../assets/icons/theme.svg")),
            TERMINAL => Some(include_bytes!("../../assets/icons/terminal.svg")),
            SEARCH => Some(include_bytes!("../../assets/icons/search.svg")),
            _ => None,
        };
        Ok(bytes.map(Cow::Borrowed))
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(vec![
            SIDEBAR.into(),
            SETTINGS.into(),
            CLOSE.into(),
            CHEVRON_DOWN.into(),
            CHEVRON_UP.into(),
            DASHBOARD.into(),
            POD.into(),
            DEPLOYMENT.into(),
            SERVICE.into(),
            INGRESS.into(),
            CONFIG.into(),
            SECRET.into(),
            STORAGE.into(),
            NODE.into(),
            NAMESPACE.into(),
            THEME.into(),
            TERMINAL.into(),
            SEARCH.into(),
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
        assert_eq!(paths.len(), 18);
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

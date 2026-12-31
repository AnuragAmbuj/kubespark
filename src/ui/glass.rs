#![allow(dead_code)]

use gpui::prelude::*;
use gpui::{px, Div};

/// Vibrancy / translucency configuration (Apple HIG: navigation & control layer only)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassStyle {
    pub enabled: bool,
    pub blur_intensity: f32,
    pub opacity: f32,
    pub border_opacity: f32,
}

impl Default for GlassStyle {
    fn default() -> Self {
        Self {
            enabled: true,
            blur_intensity: 30.0,
            opacity: 0.78,
            border_opacity: 0.15,
        }
    }
}

impl GlassStyle {
    pub fn new(enabled: bool, blur_intensity: f32, opacity: f32) -> Self {
        Self {
            enabled,
            blur_intensity,
            opacity,
            border_opacity: 0.18,
        }
    }

    pub fn disabled() -> Self {
        Self {
            enabled: false,
            blur_intensity: 0.0,
            opacity: 1.0,
            border_opacity: 1.0,
        }
    }

    /// Sidebar: frosted, high contrast (>= 0.88 alpha)
    pub fn apply_to_sidebar(&self, base_color: gpui::Hsla) -> gpui::Hsla {
        if !self.enabled {
            return base_color;
        }
        let alpha = self.opacity.clamp(0.88, 0.95);
        gpui::Hsla {
            a: base_color.a * alpha,
            ..base_color
        }
    }

    /// Popover/modal: slightly more opaque
    pub fn apply_to_popover(&self, base_color: gpui::Hsla) -> gpui::Hsla {
        if !self.enabled {
            return base_color;
        }
        gpui::Hsla {
            a: (self.opacity + 0.14).min(0.96),
            ..base_color
        }
    }
}

pub trait GlassExt: Sized {
    /// Translucent macOS source-list sidebar
    fn glass_sidebar(self, glass_style: GlassStyle, colors: &crate::theme::ThemeColors) -> Self;

    /// Solid, calm content surface (no glass on content per Apple HIG)
    fn glass_panel(self, glass_style: GlassStyle, colors: &crate::theme::ThemeColors) -> Self;

    /// Clean 1px-bordered content card (no glass on cards)
    fn glass_card(self, glass_style: GlassStyle, colors: &crate::theme::ThemeColors) -> Self;

    /// Unified toolbar / header surface
    fn glass_titlebar(self, glass_style: GlassStyle, colors: &crate::theme::ThemeColors) -> Self;

    /// Subtle semantic status capsule
    fn glass_pill(self, glass_style: GlassStyle, tint: gpui::Hsla) -> Self;
}

impl GlassExt for Div {
    /// Only the navigation layer may use the translucent sidebar material.
    fn glass_sidebar(self, glass_style: GlassStyle, colors: &crate::theme::ThemeColors) -> Self {
        if !glass_style.enabled {
            return self
                .bg(colors.bg_sidebar)
                .border_r_1()
                .border_color(colors.border_subtle);
        }
        self.bg(colors.glass_bg)
            .border_r_1()
            .border_color(colors.glass_border)
    }

    /// Content surfaces stay on the solid theme surface (Liquid Glass is for
    /// navigation and control chrome only).
    fn glass_panel(self, _glass_style: GlassStyle, colors: &crate::theme::ThemeColors) -> Self {
        self.bg(colors.bg_app)
    }

    /// Content cards use an opaque panel surface and a neutral 1px hairline.
    fn glass_card(self, _glass_style: GlassStyle, colors: &crate::theme::ThemeColors) -> Self {
        self.bg(colors.bg_panel)
            .border_1()
            .border_color(colors.border_subtle)
            .rounded(px(8.0))
    }

    /// Toolbar/header surfaces are solid so they never stack glass.
    fn glass_titlebar(self, _glass_style: GlassStyle, colors: &crate::theme::ThemeColors) -> Self {
        self.bg(colors.bg_app)
            .border_b_1()
            .border_color(colors.border_subtle)
    }

    fn glass_pill(self, _glass_style: GlassStyle, tint: gpui::Hsla) -> Self {
        self.bg(gpui::Hsla { a: 0.14, ..tint }).rounded(px(6.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn glass_style_disabled_preserves_full_opacity() {
        let style = GlassStyle::disabled();
        let base = gpui::hsla(0.5, 0.5, 0.5, 1.0);
        assert_eq!(style.apply_to_sidebar(base).a, 1.0);
        assert_eq!(style.apply_to_popover(base).a, 1.0);
    }

    #[::core::prelude::v1::test]
    fn glass_style_enabled_applies_translucency() {
        let style = GlassStyle::new(true, 30.0, 0.75);
        let base = gpui::hsla(0.5, 0.5, 0.5, 1.0);
        let sidebar_alpha = style.apply_to_sidebar(base).a;
        assert!((0.88..1.0).contains(&sidebar_alpha));
        assert!(style.apply_to_popover(base).a > 0.75);
    }
}

#![allow(dead_code)]

use crate::theme::ThemeColors;
use crate::ui::glass::GlassStyle;
use gpui::prelude::*;
use gpui::*;

// Helper to create Rgba with custom alpha
fn with_alpha(color: Rgba, alpha: f32) -> Rgba {
    Rgba { a: alpha, ..color }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Destructive,
    Danger,
    Ghost,
}

fn button_palette(variant: ButtonVariant, colors: &ThemeColors) -> (Rgba, Rgba, Rgba, Rgba) {
    match variant {
        ButtonVariant::Primary => (
            colors.accent,
            colors.accent_hover,
            colors.text_inverse,
            colors.accent,
        ),
        ButtonVariant::Secondary => (
            colors.bg_element,
            colors.bg_element_hover,
            colors.text_primary,
            colors.border,
        ),
        ButtonVariant::Destructive => (
            colors.destructive,
            colors.destructive_hover,
            colors.text_inverse,
            colors.destructive,
        ),
        ButtonVariant::Danger => (
            colors.destructive,
            colors.destructive_hover,
            colors.text_inverse,
            colors.destructive,
        ),
        ButtonVariant::Ghost => (
            colors.bg_app,
            colors.bg_element_hover,
            colors.text_secondary,
            colors.bg_app,
        ),
    }
}

fn styled_button(
    id: impl Into<SharedString>,
    variant: ButtonVariant,
    colors: &ThemeColors,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (bg, hover_bg, fg, border) = button_palette(variant, colors);
    let accent = colors.accent;
    let is_filled = matches!(
        variant,
        ButtonVariant::Primary | ButtonVariant::Destructive | ButtonVariant::Danger
    );
    let focus_border = if is_filled {
        colors.text_primary
    } else {
        accent
    };
    let focus_bg = if is_filled {
        Hsla::from(bg)
    } else {
        Hsla::from(colors.accent).alpha(0.14)
    };
    let el = div()
        .id(id.into())
        .role(Role::Button)
        .tab_index(0)
        .flex()
        .items_center()
        .justify_center()
        .gap_1p5()
        .h(px(28.0))
        .px_3()
        .rounded(px(6.0))
        .text_sm()
        .font_weight(FontWeight::MEDIUM)
        .text_color(fg)
        .cursor(CursorStyle::PointingHand)
        .focus_visible(move |s| s.border_color(focus_border).bg(focus_bg))
        .on_click(on_click);

    if variant == ButtonVariant::Ghost {
        el.bg(bg).hover(|s| s.bg(hover_bg))
    } else {
        el.bg(bg)
            .border_1()
            .border_color(border)
            .hover(|s| s.bg(hover_bg).border_color(hover_bg))
    }
}

/// Reusable button component with consistent styling
pub fn ui_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    variant: ButtonVariant,
    colors: &ThemeColors,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let label = label.into();
    styled_button(id, variant, colors, on_click)
        .aria_label(label.clone())
        .child(div().line_height(relative(1.0)).child(label))
}

/// Reusable button with a leading icon and label.
pub fn ui_button_with_icon(
    id: impl Into<SharedString>,
    icon_path: &'static str,
    label: impl Into<SharedString>,
    variant: ButtonVariant,
    colors: &ThemeColors,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let (_, _, fg, _) = button_palette(variant, colors);
    let label = label.into();
    styled_button(id, variant, colors, on_click)
        .aria_label(label.clone())
        .child(crate::ui::icons::icon(icon_path, 14.0, fg))
        .child(div().line_height(relative(1.0)).child(label))
}

/// Compact icon-only action button with a descriptive hover tooltip.
///
/// The visible glyph keeps toolbars compact; the tooltip and aria-label carry
/// the full action name and a one-line explanation of what it does.
pub fn ui_symbol_button(
    id: impl Into<SharedString>,
    icon: impl IntoElement + 'static,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    variant: ButtonVariant,
    colors: &ThemeColors,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let title = title.into();
    let description = description.into();
    let (bg, hover_bg, border, hover_border) = match variant {
        ButtonVariant::Primary => (
            colors.accent,
            colors.accent_hover,
            colors.accent,
            colors.accent_hover,
        ),
        ButtonVariant::Secondary | ButtonVariant::Ghost => (
            colors.bg_element,
            colors.bg_element_hover,
            colors.border,
            colors.border,
        ),
        ButtonVariant::Destructive | ButtonVariant::Danger => (
            with_alpha(colors.destructive, 0.08),
            with_alpha(colors.destructive, 0.18),
            with_alpha(colors.destructive, 0.4),
            colors.destructive,
        ),
    };

    div()
        .id(id.into())
        .role(Role::Button)
        .aria_label(title.clone())
        .flex()
        .items_center()
        .justify_center()
        .w(px(28.0))
        .h(px(28.0))
        .flex_none()
        .rounded(px(6.0))
        .bg(bg)
        .border_1()
        .border_color(border)
        .cursor(CursorStyle::PointingHand)
        .hover(move |s| s.bg(hover_bg).border_color(hover_border))
        .on_click(on_click)
        .tooltip_content(title, description, colors)
        .child(icon)
}

/// Reusable status/tag badge using a clean tonal surface (no dotted chips).
pub fn ui_badge(
    label: impl Into<SharedString>,
    tint: Rgba,
    _with_dot: bool,
    _glass_style: GlassStyle,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_center()
        .gap_1p5()
        .px_2()
        .py_0p5()
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(tint)
        .rounded(px(6.0))
        .bg(with_alpha(tint, 0.14))
        .child(div().line_height(relative(1.0)).child(label.into()))
}

/// Status badge with semantic mineral tones and standalone vector icon (no dotted chips).
pub fn ui_status_badge(
    label: impl Into<SharedString>,
    status: StatusKind,
    colors: &ThemeColors,
) -> impl IntoElement {
    let (tint, bg, icon_path) = match status {
        StatusKind::Success | StatusKind::Running => (
            colors.status_ok,
            colors.accent_subtle,
            crate::ui::icons::CHECK,
        ),
        StatusKind::Error => (
            colors.status_error,
            with_alpha(colors.status_error, 0.14),
            crate::ui::icons::CLOSE,
        ),
        StatusKind::Warning => (
            colors.status_warning,
            with_alpha(colors.status_warning, 0.14),
            crate::ui::icons::ALERT,
        ),
        StatusKind::Info => (
            colors.status_info,
            with_alpha(colors.status_info, 0.14),
            crate::ui::icons::INFO,
        ),
        StatusKind::Pending => (
            colors.status_warning,
            with_alpha(colors.status_warning, 0.14),
            crate::ui::icons::HISTORY,
        ),
        StatusKind::Unknown => (
            colors.text_muted,
            colors.bg_element,
            crate::ui::icons::INFO,
        ),
    };

    div()
        .flex()
        .items_center()
        .justify_center()
        .gap_1()
        .px_2()
        .py_0p5()
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(tint)
        .bg(bg)
        .rounded(px(6.0))
        .child(crate::ui::icons::icon(icon_path, 12.0, tint))
        .child(div().line_height(relative(1.0)).child(label.into()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusKind {
    Success,
    Error,
    Warning,
    Info,
    Pending,
    Running,
    Unknown,
}

/// Reusable uppercase section header
pub fn ui_section_header(title: impl Into<SharedString>, colors: &ThemeColors) -> impl IntoElement {
    div()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colors.text_muted)
        .child(title.into().to_uppercase())
}

/// Reusable key-value metadata row
pub fn ui_kv_row(
    key: impl Into<SharedString>,
    value: impl Into<SharedString>,
    colors: &ThemeColors,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .py_2()
        .child(
            div()
                .text_sm()
                .text_color(colors.text_muted)
                .child(key.into()),
        )
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_primary)
                .child(value.into()),
        )
}

/// Divider with optional label
pub fn ui_divider(label: Option<&str>, colors: &ThemeColors) -> impl IntoElement {
    if let Some(text) = label {
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(div().flex_1().h(px(1.0)).bg(colors.border_subtle))
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.text_muted)
                    .child(text.to_uppercase()),
            )
            .child(div().flex_1().h(px(1.0)).bg(colors.border_subtle))
    } else {
        div().h(px(1.0)).bg(colors.border_subtle)
    }
}

struct RichTooltip {
    title: SharedString,
    description: SharedString,
    bg: Rgba,
    border: Rgba,
    title_color: Rgba,
    description_color: Rgba,
}

impl Render for RichTooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        // A max-width-only tooltip lets wrapped text overflow the popup's
        // measured height. Pin the width whenever the copy is long enough to
        // wrap so the popup grows to contain every line.
        let wraps = self.title.chars().count() > 34 || self.description.chars().count() > 46;
        let mut tip = div()
            .flex()
            .flex_col()
            .gap_1()
            .px_2p5()
            .py_2()
            .rounded_md()
            .bg(self.bg)
            .border_1()
            .border_color(self.border)
            .shadow_md()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(self.title_color)
                    .whitespace_normal()
                    .child(self.title.clone()),
            );
        tip = if wraps {
            tip.w(px(340.0))
        } else {
            tip.max_w(px(340.0))
        };
        if !self.description.is_empty() {
            tip = tip.child(
                div()
                    .text_xs()
                    .text_color(self.description_color)
                    .whitespace_normal()
                    .child(self.description.clone()),
            );
        }
        tip
    }
}

/// Descriptive hover tooltip for compact symbol-only controls.
///
/// The tooltip names the control on its first line and explains what it does
/// on the second, so icon-only actions stay discoverable without visible labels.
pub trait TooltipExt: StatefulInteractiveElement + Sized {
    fn tooltip_content(
        self,
        title: impl Into<SharedString>,
        description: impl Into<SharedString>,
        colors: &ThemeColors,
    ) -> Self {
        let title = title.into();
        let description = description.into();
        let bg = colors.bg_panel;
        let border = colors.border;
        let title_color = colors.text_primary;
        let description_color = colors.text_secondary;
        self.tooltip_show_delay(std::time::Duration::from_millis(250))
            .tooltip(move |_window, cx| {
                cx.new(|_| RichTooltip {
                    title: title.clone(),
                    description: description.clone(),
                    bg,
                    border,
                    title_color,
                    description_color,
                })
                .into()
            })
    }
}

impl<E: StatefulInteractiveElement> TooltipExt for E {}

/// Empty state component
pub fn ui_empty_state(
    icon: impl IntoElement + 'static,
    title: &str,
    description: &str,
    action: Option<(
        impl Into<SharedString>,
        impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    )>,
    colors: &ThemeColors,
) -> impl IntoElement {
    let title_owned = title.to_string();
    let description_owned = description.to_string();
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_4()
        .p_8()
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .w(px(56.0))
                .h(px(56.0))
                .rounded(px(12.0))
                .bg(colors.bg_panel)
                .border_1()
                .border_color(colors.border_subtle)
                .child(icon),
        )
        .child(
            div()
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_primary)
                .child(title_owned),
        )
        .child(
            div()
                .text_sm()
                .text_color(colors.text_secondary)
                .max_w(px(300.0))
                .child(description_owned),
        )
        .when(action.is_some(), |el| {
            let (label, on_click) = action.unwrap();
            el.child(ui_button(
                "empty-state-action",
                label,
                ButtonVariant::Primary,
                colors,
                on_click,
            ))
        })
}

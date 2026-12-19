use crate::settings::Theme;
use gpui::component::{Theme as ComponentTheme, ThemeMode};
use gpui::{Hsla, Rgba};

/// Sans-serif stack used by every screen.
pub const FONT_SANS: &str =
    "'SF Pro Display', 'Inter', 'Segoe UI', system-ui, -apple-system, sans-serif";
/// Monospace stack used for manifests, logs and commands.
pub const FONT_MONO: &str = "'JetBrains Mono', 'Fira Code', 'SF Mono', Menlo, monospace";

/// Map a Kubernetes status string to its semantic colour.
pub fn status_color(status: &str, colors: &ThemeColors) -> Rgba {
    match status {
        "Running" | "Ready" | "Active" | "Bound" | "Available" | "Succeeded" | "Completed"
        | "Healthy" => colors.status_ok,
        "Pending"
        | "ContainerCreating"
        | "PodInitializing"
        | "Terminating"
        | "NotReady"
        | "Suspended"
        | "Unknown"
        | "ContainerStatusUnknown" => colors.status_warning,
        "Failed"
        | "Error"
        | "CrashLoopBackOff"
        | "ImagePullBackOff"
        | "ErrImagePull"
        | "ErrImageNeverPull"
        | "InvalidImageName"
        | "CreateContainerConfigError"
        | "CreateContainerError"
        | "OOMKilled"
        | "Evicted"
        | "NodeLost" => colors.status_error,
        _ => colors.text_muted,
    }
}

// Helper to create Rgba with custom alpha from hex values
fn rgba(hex: u32, a: f32) -> Rgba {
    Rgba {
        r: ((hex >> 16) & 0xFF) as f32 / 255.0,
        g: ((hex >> 8) & 0xFF) as f32 / 255.0,
        b: (hex & 0xFF) as f32 / 255.0,
        a,
    }
}

#[derive(Debug, Clone)]
pub struct ThemeColors {
    // Core backgrounds
    pub bg_app: Rgba,
    pub bg_sidebar: Rgba,
    pub bg_panel: Rgba,
    pub bg_element: Rgba,
    pub bg_element_hover: Rgba,
    pub bg_element_active: Rgba,

    // Text
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_muted: Rgba,
    pub text_inverse: Rgba,

    // Borders
    pub border: Rgba,
    pub border_subtle: Rgba,

    // Accent & Status
    pub accent: Rgba,
    pub accent_hover: Rgba,
    pub accent_subtle: Rgba,
    pub status_ok: Rgba,
    pub status_error: Rgba,
    pub status_warning: Rgba,
    pub status_info: Rgba,
    pub destructive: Rgba,
    pub destructive_hover: Rgba,

    // Glass
    pub glass_bg: Rgba,
    pub glass_border: Rgba,
    pub glass_hover: Rgba,

    // Overlay
    pub overlay: Rgba,

    // Traffic lights (macOS)
    pub traffic_light_close: Rgba,
    pub traffic_light_minimize: Rgba,
    pub traffic_light_maximize: Rgba,
}

pub trait ThemeExt {
    fn colors(&self) -> ThemeColors;
}

impl ThemeExt for Theme {
    fn colors(&self) -> ThemeColors {
        match self {
            Theme::Dark => ThemeColors {
                // Core backgrounds - Dark Mode OLED (slate-950 base)
                bg_app: rgba(0x0f172a, 1.0),
                bg_sidebar: rgba(0x111827, 1.0),
                bg_panel: rgba(0x1e293b, 1.0),
                bg_element: rgba(0x334155, 1.0),
                bg_element_hover: rgba(0x475569, 1.0),
                bg_element_active: rgba(0x166534, 1.0),

                // Text
                text_primary: rgba(0xf8fafc, 1.0),
                text_secondary: rgba(0xcbd5e1, 1.0),
                text_muted: rgba(0x64748b, 1.0),
                text_inverse: rgba(0x0f172a, 1.0),

                // Borders
                border: rgba(0x475569, 1.0),
                border_subtle: rgba(0x334155, 1.0),

                // Accent & Status - Green accent (run green)
                accent: rgba(0x22c55e, 1.0),
                accent_hover: rgba(0x16a34a, 1.0),
                accent_subtle: rgba(0x14532d, 1.0),
                status_ok: rgba(0x22c55e, 1.0),
                status_error: rgba(0xef4444, 1.0),
                status_warning: rgba(0xf59e0b, 1.0),
                status_info: rgba(0x38bdf8, 1.0),
                destructive: rgba(0xef4444, 1.0),
                destructive_hover: rgba(0xdc2626, 1.0),

                // Glass
                glass_bg: rgba(0x0f172a, 0.85),
                glass_border: rgba(0x475569, 0.3),
                glass_hover: rgba(0x475569, 0.5),

                // Overlay
                overlay: rgba(0x000000, 0.6),

                // Traffic lights (macOS native colors)
                traffic_light_close: rgba(0xff5f57, 1.0),
                traffic_light_minimize: rgba(0xfebc2e, 1.0),
                traffic_light_maximize: rgba(0x28c840, 1.0),
            },
            Theme::Light => ThemeColors {
                bg_app: rgba(0xf8fafc, 1.0),
                bg_sidebar: rgba(0xf1f5f9, 1.0),
                bg_panel: rgba(0xffffff, 1.0),
                bg_element: rgba(0xe2e8f0, 1.0),
                bg_element_hover: rgba(0xcbd5e1, 1.0),
                bg_element_active: rgba(0xdcfce7, 1.0),
                text_primary: rgba(0x0f172a, 1.0),
                text_secondary: rgba(0x334155, 1.0),
                text_muted: rgba(0x64748b, 1.0),
                text_inverse: rgba(0xffffff, 1.0),
                border: rgba(0xe2e8f0, 1.0),
                border_subtle: rgba(0xcbd5e1, 1.0),
                accent: rgba(0x16a34a, 1.0),
                accent_hover: rgba(0x15803d, 1.0),
                accent_subtle: rgba(0xdcfce7, 1.0),
                status_ok: rgba(0x16a34a, 1.0),
                status_error: rgba(0xdc2626, 1.0),
                status_warning: rgba(0xd97706, 1.0),
                status_info: rgba(0x0284c7, 1.0),
                destructive: rgba(0xdc2626, 1.0),
                destructive_hover: rgba(0xb91c1c, 1.0),
                glass_bg: rgba(0xf8fafc, 0.85),
                glass_border: rgba(0xe2e8f0, 0.3),
                glass_hover: rgba(0xcbd5e1, 0.5),
                overlay: rgba(0x000000, 0.5),
                traffic_light_close: rgba(0xff5f57, 1.0),
                traffic_light_minimize: rgba(0xfebc2e, 1.0),
                traffic_light_maximize: rgba(0x28c840, 1.0),
            },
            Theme::CatppuccinLatte => ThemeColors {
                // Catppuccin Latte — soft warm light palette
                bg_app: rgba(0xeff1f5, 1.0),
                bg_sidebar: rgba(0xe6e9ef, 1.0),
                bg_panel: rgba(0xffffff, 1.0),
                bg_element: rgba(0xdce0e8, 1.0),
                bg_element_hover: rgba(0xccd0da, 1.0),
                bg_element_active: rgba(0xe8ddfb, 1.0),
                text_primary: rgba(0x4c4f69, 1.0),
                text_secondary: rgba(0x5c5f77, 1.0),
                text_muted: rgba(0x6c6f85, 1.0),
                text_inverse: rgba(0xffffff, 1.0),
                border: rgba(0xccd0da, 1.0),
                border_subtle: rgba(0xdce0e8, 1.0),
                accent: rgba(0x8839ef, 1.0),
                accent_hover: rgba(0x6f2bd6, 1.0),
                accent_subtle: rgba(0xe8ddfb, 1.0),
                status_ok: rgba(0x40a02b, 1.0),
                status_error: rgba(0xd20f39, 1.0),
                status_warning: rgba(0xdf8e1d, 1.0),
                status_info: rgba(0x1e66f5, 1.0),
                destructive: rgba(0xd20f39, 1.0),
                destructive_hover: rgba(0xb01c30, 1.0),
                glass_bg: rgba(0xeff1f5, 0.85),
                glass_border: rgba(0x9ca0b0, 0.35),
                glass_hover: rgba(0xbcc0cc, 0.5),
                overlay: rgba(0x000000, 0.4),
                traffic_light_close: rgba(0xff5f57, 1.0),
                traffic_light_minimize: rgba(0xfebc2e, 1.0),
                traffic_light_maximize: rgba(0x28c840, 1.0),
            },
            Theme::SolarizedLight => ThemeColors {
                // Solarized Light — warm cream paper with teal accent
                bg_app: rgba(0xfdf6e3, 1.0),
                bg_sidebar: rgba(0xeee8d5, 1.0),
                bg_panel: rgba(0xfffdf4, 1.0),
                bg_element: rgba(0xeee8d5, 1.0),
                bg_element_hover: rgba(0xe4ddc8, 1.0),
                bg_element_active: rgba(0xd9ebe7, 1.0),
                text_primary: rgba(0x073642, 1.0),
                text_secondary: rgba(0x586e75, 1.0),
                text_muted: rgba(0x657b83, 1.0),
                text_inverse: rgba(0xfdf6e3, 1.0),
                border: rgba(0xd8d0b8, 1.0),
                border_subtle: rgba(0xeee8d5, 1.0),
                accent: rgba(0x2aa198, 1.0),
                accent_hover: rgba(0x238b84, 1.0),
                accent_subtle: rgba(0xd9ebe7, 1.0),
                status_ok: rgba(0x859900, 1.0),
                status_error: rgba(0xdc322f, 1.0),
                status_warning: rgba(0xb58900, 1.0),
                status_info: rgba(0x268bd2, 1.0),
                destructive: rgba(0xdc322f, 1.0),
                destructive_hover: rgba(0xbf2a27, 1.0),
                glass_bg: rgba(0xfdf6e3, 0.85),
                glass_border: rgba(0x93a1a1, 0.35),
                glass_hover: rgba(0x93a1a1, 0.5),
                overlay: rgba(0x000000, 0.4),
                traffic_light_close: rgba(0xff5f57, 1.0),
                traffic_light_minimize: rgba(0xfebc2e, 1.0),
                traffic_light_maximize: rgba(0x28c840, 1.0),
            },
            Theme::GitHubLight => ThemeColors {
                // GitHub Light — crisp white surfaces with Primer blue accent
                bg_app: rgba(0xf6f8fa, 1.0),
                bg_sidebar: rgba(0xeef1f4, 1.0),
                bg_panel: rgba(0xffffff, 1.0),
                bg_element: rgba(0xeaeef2, 1.0),
                bg_element_hover: rgba(0xd8dee4, 1.0),
                bg_element_active: rgba(0xddf4ff, 1.0),
                text_primary: rgba(0x1f2328, 1.0),
                text_secondary: rgba(0x424a53, 1.0),
                text_muted: rgba(0x656d76, 1.0),
                text_inverse: rgba(0xffffff, 1.0),
                border: rgba(0xd0d7de, 1.0),
                border_subtle: rgba(0xe6eaef, 1.0),
                accent: rgba(0x0969da, 1.0),
                accent_hover: rgba(0x0550ae, 1.0),
                accent_subtle: rgba(0xddf4ff, 1.0),
                status_ok: rgba(0x1a7f37, 1.0),
                status_error: rgba(0xcf222e, 1.0),
                status_warning: rgba(0x9a6700, 1.0),
                status_info: rgba(0x0969da, 1.0),
                destructive: rgba(0xcf222e, 1.0),
                destructive_hover: rgba(0xa40e26, 1.0),
                glass_bg: rgba(0xffffff, 0.85),
                glass_border: rgba(0xd0d7de, 0.5),
                glass_hover: rgba(0xafb8c1, 0.5),
                overlay: rgba(0x000000, 0.4),
                traffic_light_close: rgba(0xff5f57, 1.0),
                traffic_light_minimize: rgba(0xfebc2e, 1.0),
                traffic_light_maximize: rgba(0x28c840, 1.0),
            },
            Theme::TokyoNight => ThemeColors {
                bg_app: rgba(0x1a1b26, 1.0),
                bg_sidebar: rgba(0x16161e, 1.0),
                bg_panel: rgba(0x1f2335, 1.0),
                bg_element: rgba(0x292e42, 1.0),
                bg_element_hover: rgba(0x3b4261, 1.0),
                bg_element_active: rgba(0x3d4a7c, 1.0),
                text_primary: rgba(0xc0caf5, 1.0),
                text_secondary: rgba(0xa9b1d6, 1.0),
                text_muted: rgba(0x565f89, 1.0),
                text_inverse: rgba(0x1a1b26, 1.0),
                border: rgba(0x292e42, 1.0),
                border_subtle: rgba(0x24283b, 1.0),
                accent: rgba(0x7aa2f7, 1.0),
                accent_hover: rgba(0x89b4fa, 1.0),
                accent_subtle: rgba(0x2d3a5e, 1.0),
                status_ok: rgba(0x9ece6a, 1.0),
                status_error: rgba(0xf7768e, 1.0),
                status_warning: rgba(0xe0af68, 1.0),
                status_info: rgba(0x7dcfff, 1.0),
                destructive: rgba(0xf7768e, 1.0),
                destructive_hover: rgba(0xff9aa5, 1.0),
                glass_bg: rgba(0x1a1b26, 0.85),
                glass_border: rgba(0x414b6f, 0.3),
                glass_hover: rgba(0x414b6f, 0.5),
                overlay: rgba(0x000000, 0.6),
                traffic_light_close: rgba(0xf7768e, 1.0),
                traffic_light_minimize: rgba(0xe0af68, 1.0),
                traffic_light_maximize: rgba(0x9ece6a, 1.0),
            },
            Theme::CatppuccinMocha => ThemeColors {
                bg_app: rgba(0x1e1e2e, 1.0),
                bg_sidebar: rgba(0x181825, 1.0),
                bg_panel: rgba(0x242437, 1.0),
                bg_element: rgba(0x313244, 1.0),
                bg_element_hover: rgba(0x45475a, 1.0),
                bg_element_active: rgba(0x5b5f7d, 1.0),
                text_primary: rgba(0xcdd6f4, 1.0),
                text_secondary: rgba(0xbac2de, 1.0),
                text_muted: rgba(0x6c7086, 1.0),
                text_inverse: rgba(0x1e1e2e, 1.0),
                border: rgba(0x313244, 1.0),
                border_subtle: rgba(0x2a2b3d, 1.0),
                accent: rgba(0xcba6f7, 1.0),
                accent_hover: rgba(0xdcb8ff, 1.0),
                accent_subtle: rgba(0x4a4e6f, 1.0),
                status_ok: rgba(0xa6e3a1, 1.0),
                status_error: rgba(0xf38ba8, 1.0),
                status_warning: rgba(0xf9e2af, 1.0),
                status_info: rgba(0x89dceb, 1.0),
                destructive: rgba(0xf38ba8, 1.0),
                destructive_hover: rgba(0xfb4934, 1.0),
                glass_bg: rgba(0x1e1e2e, 0.85),
                glass_border: rgba(0x7c7d9c, 0.3),
                glass_hover: rgba(0x7c7d9c, 0.5),
                overlay: rgba(0x000000, 0.6),
                traffic_light_close: rgba(0xf38ba8, 1.0),
                traffic_light_minimize: rgba(0xf9e2af, 1.0),
                traffic_light_maximize: rgba(0xa6e3a1, 1.0),
            },
            Theme::Dracula => ThemeColors {
                bg_app: rgba(0x282a36, 1.0),
                bg_sidebar: rgba(0x21222c, 1.0),
                bg_panel: rgba(0x2d303e, 1.0),
                bg_element: rgba(0x44475a, 1.0),
                bg_element_hover: rgba(0x52566d, 1.0),
                bg_element_active: rgba(0x6272a4, 1.0),
                text_primary: rgba(0xf8f8f2, 1.0),
                text_secondary: rgba(0xe2e2dc, 1.0),
                text_muted: rgba(0x6272a4, 1.0),
                text_inverse: rgba(0x282a36, 1.0),
                border: rgba(0x44475a, 1.0),
                border_subtle: rgba(0x343746, 1.0),
                accent: rgba(0xbd93f9, 1.0),
                accent_hover: rgba(0xc68ae6, 1.0),
                accent_subtle: rgba(0x4a415d, 1.0),
                status_ok: rgba(0x50fa7b, 1.0),
                status_error: rgba(0xff5555, 1.0),
                status_warning: rgba(0xf1fa8c, 1.0),
                status_info: rgba(0x8be9fd, 1.0),
                destructive: rgba(0xff5555, 1.0),
                destructive_hover: rgba(0xff6e6e, 1.0),
                glass_bg: rgba(0x282a36, 0.85),
                glass_border: rgba(0xbd93f9, 0.3),
                glass_hover: rgba(0xbd93f9, 0.5),
                overlay: rgba(0x000000, 0.6),
                traffic_light_close: rgba(0xff5555, 1.0),
                traffic_light_minimize: rgba(0xf1fa8c, 1.0),
                traffic_light_maximize: rgba(0x50fa7b, 1.0),
            },
            Theme::Nord => ThemeColors {
                bg_app: rgba(0x2e3440, 1.0),
                bg_sidebar: rgba(0x272c36, 1.0),
                bg_panel: rgba(0x3b4252, 1.0),
                bg_element: rgba(0x434c5e, 1.0),
                bg_element_hover: rgba(0x4c566a, 1.0),
                bg_element_active: rgba(0x5e6a82, 1.0),
                text_primary: rgba(0xeceff4, 1.0),
                text_secondary: rgba(0xd8dee9, 1.0),
                text_muted: rgba(0x81a1c1, 1.0),
                text_inverse: rgba(0x2e3440, 1.0),
                border: rgba(0x434c5e, 1.0),
                border_subtle: rgba(0x3b4252, 1.0),
                accent: rgba(0x88c0d0, 1.0),
                accent_hover: rgba(0x8fbcbb, 1.0),
                accent_subtle: rgba(0x4a5468, 1.0),
                status_ok: rgba(0xa3be8c, 1.0),
                status_error: rgba(0xbf616a, 1.0),
                status_warning: rgba(0xebcb8b, 1.0),
                status_info: rgba(0x81a1c1, 1.0),
                destructive: rgba(0xbf616a, 1.0),
                destructive_hover: rgba(0xd07771, 1.0),
                glass_bg: rgba(0x2e3440, 0.85),
                glass_border: rgba(0x88c0d0, 0.3),
                glass_hover: rgba(0x88c0d0, 0.5),
                overlay: rgba(0x000000, 0.6),
                traffic_light_close: rgba(0xbf616a, 1.0),
                traffic_light_minimize: rgba(0xebcb8b, 1.0),
                traffic_light_maximize: rgba(0xa3be8c, 1.0),
            },
            Theme::HighContrast => ThemeColors {
                bg_app: rgba(0x000000, 1.0),
                bg_sidebar: rgba(0x000000, 1.0),
                bg_panel: rgba(0x000000, 1.0),
                bg_element: rgba(0x1a1a1a, 1.0),
                bg_element_hover: rgba(0x333333, 1.0),
                bg_element_active: rgba(0xffffff, 1.0),
                text_primary: rgba(0xffffff, 1.0),
                text_secondary: rgba(0xffffff, 1.0),
                text_muted: rgba(0xcccccc, 1.0),
                text_inverse: rgba(0x000000, 1.0),
                border: rgba(0xffffff, 1.0),
                border_subtle: rgba(0x888888, 1.0),
                accent: rgba(0xffff00, 1.0),
                accent_hover: rgba(0xfff000, 1.0),
                accent_subtle: rgba(0x333300, 1.0),
                status_ok: rgba(0x00ff00, 1.0),
                status_error: rgba(0xff0000, 1.0),
                status_warning: rgba(0xffff00, 1.0),
                status_info: rgba(0x00ffff, 1.0),
                destructive: rgba(0xff0000, 1.0),
                destructive_hover: rgba(0xff3333, 1.0),
                glass_bg: rgba(0x000000, 1.0),
                glass_border: rgba(0xffff00, 0.5),
                glass_hover: rgba(0xffff00, 0.75),
                overlay: rgba(0x000000, 0.8),
                traffic_light_close: rgba(0xff0000, 1.0),
                traffic_light_minimize: rgba(0xffff00, 1.0),
                traffic_light_maximize: rgba(0x00ff00, 1.0),
            },
        }
    }
}

/// Keep gpui-component widgets (inputs, scrollbars, focus rings) in the same
/// light/dark family as the app's own theme palette.
pub fn sync_component_theme(theme: Theme, cx: &mut gpui::App) {
    let mode = if theme.is_light() {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    };
    ComponentTheme::change(mode, None, cx);

    // Keep gpui-component's chart palette and axis ink aligned with the
    // KubeSpark theme so charts, gauges and tooltips sit inside the same look.
    let colors = theme.colors();
    let component = ComponentTheme::global_mut(cx);
    component.chart_1 = Hsla::from(colors.accent);
    component.chart_2 = Hsla::from(colors.status_info);
    component.chart_3 = Hsla::from(colors.status_warning);
    component.chart_4 = Hsla::from(colors.status_error);
    component.chart_5 = Hsla::from(colors.text_secondary);
    component.chart_grid = Hsla::from(colors.border_subtle);
    component.border = Hsla::from(colors.border_subtle);
    component.foreground = Hsla::from(colors.text_primary);
    component.muted_foreground = Hsla::from(colors.text_muted);
}

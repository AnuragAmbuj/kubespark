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
                // Core backgrounds - Quiet Obsidian (Quiet Instrument v0.2)
                bg_app: rgba(0x131518, 1.0),
                bg_sidebar: rgba(0x16191D, 1.0),
                bg_panel: rgba(0x1B1E23, 1.0),
                bg_element: rgba(0x23272E, 1.0),
                bg_element_hover: rgba(0x2A2F38, 1.0),
                bg_element_active: rgba(0x1A2922, 1.0),

                // Text (WCAG AA verified against canvas/surface/elevated)
                text_primary: rgba(0xECEEF1, 1.0),
                text_secondary: rgba(0xB4BAC4, 1.0),
                text_muted: rgba(0x8A929E, 1.0),
                text_inverse: rgba(0x0F1713, 1.0),

                // Borders (neutral hairlines only)
                border: rgba(0x3B414B, 1.0),
                border_subtle: rgba(0x2D323A, 1.0),

                // Accent & Status (mineral pine / ochre / terracotta / slate)
                accent: rgba(0x6BB08C, 1.0),
                accent_hover: rgba(0x7DC09D, 1.0),
                accent_subtle: rgba(0x1A2922, 1.0),
                status_ok: rgba(0x6BB08C, 1.0),
                status_error: rgba(0xDA7B75, 1.0),
                status_warning: rgba(0xD4A359, 1.0),
                status_info: rgba(0x7FA8CB, 1.0),
                destructive: rgba(0xDA7B75, 1.0),
                destructive_hover: rgba(0xC56761, 1.0),

                // Glass (sidebar-only translucency)
                glass_bg: rgba(0x16191D, 0.88),
                glass_border: rgba(0x2D323A, 0.9),
                glass_hover: rgba(0x2A2F38, 0.6),

                // Overlay
                overlay: rgba(0x000000, 0.6),

                // Traffic lights (macOS native colors)
                traffic_light_close: rgba(0xff5f57, 1.0),
                traffic_light_minimize: rgba(0xfebc2e, 1.0),
                traffic_light_maximize: rgba(0x28c840, 1.0),
            },
            Theme::Light => ThemeColors {
                // Core backgrounds - Alabaster Paper (Quiet Instrument v0.2)
                bg_app: rgba(0xF5F6F7, 1.0),
                bg_sidebar: rgba(0xECEEF0, 1.0),
                bg_panel: rgba(0xFFFFFF, 1.0),
                bg_element: rgba(0xE9ECEF, 1.0),
                bg_element_hover: rgba(0xE2E6EA, 1.0),
                bg_element_active: rgba(0xE4EFE9, 1.0),
                text_primary: rgba(0x17191C, 1.0),
                text_secondary: rgba(0x454B54, 1.0),
                text_muted: rgba(0x5F6670, 1.0),
                text_inverse: rgba(0xFFFFFF, 1.0),
                border: rgba(0xC6CBD1, 1.0),
                border_subtle: rgba(0xDCDFE3, 1.0),
                accent: rgba(0x2F6E4E, 1.0),
                accent_hover: rgba(0x265A40, 1.0),
                accent_subtle: rgba(0xE4EFE9, 1.0),
                status_ok: rgba(0x2F6E4E, 1.0),
                status_error: rgba(0x9E3430, 1.0),
                status_warning: rgba(0x8C5D12, 1.0),
                status_info: rgba(0x2E5E82, 1.0),
                destructive: rgba(0x9E3430, 1.0),
                destructive_hover: rgba(0x842A27, 1.0),
                glass_bg: rgba(0xECEEF0, 0.90),
                glass_border: rgba(0xDCDFE3, 0.9),
                glass_hover: rgba(0xE2E6EA, 0.6),
                overlay: rgba(0x000000, 0.45),
                traffic_light_close: rgba(0xff5f57, 1.0),
                traffic_light_minimize: rgba(0xfebc2e, 1.0),
                traffic_light_maximize: rgba(0x28c840, 1.0),
            },
            Theme::HighContrastLight => ThemeColors {
                // High Contrast Light — maximum legibility on white with electric blue accents
                bg_app: rgba(0xffffff, 1.0),
                bg_sidebar: rgba(0xf3f4f6, 1.0),
                bg_panel: rgba(0xffffff, 1.0),
                bg_element: rgba(0xe5e7eb, 1.0),
                bg_element_hover: rgba(0xd1d5db, 1.0),
                bg_element_active: rgba(0xcce0ff, 1.0),
                text_primary: rgba(0x000000, 1.0),
                text_secondary: rgba(0x111827, 1.0),
                text_muted: rgba(0x374151, 1.0),
                text_inverse: rgba(0xffffff, 1.0),
                border: rgba(0x111827, 1.0),
                border_subtle: rgba(0x6b7280, 1.0),
                accent: rgba(0x0044cc, 1.0),
                accent_hover: rgba(0x003399, 1.0),
                accent_subtle: rgba(0xdbeafe, 1.0),
                status_ok: rgba(0x006b2e, 1.0),
                status_error: rgba(0xb00020, 1.0),
                status_warning: rgba(0x8a4b00, 1.0),
                status_info: rgba(0x0044cc, 1.0),
                destructive: rgba(0xb00020, 1.0),
                destructive_hover: rgba(0x8a0018, 1.0),
                glass_bg: rgba(0xffffff, 0.9),
                glass_border: rgba(0x111827, 0.35),
                glass_hover: rgba(0x6b7280, 0.5),
                overlay: rgba(0x000000, 0.5),
                traffic_light_close: rgba(0xff5f57, 1.0),
                traffic_light_minimize: rgba(0xfebc2e, 1.0),
                traffic_light_maximize: rgba(0x28c840, 1.0),
            },
            Theme::Parchment => ThemeColors {
                // Parchment — warm, low-glare paper light for long reading sessions
                bg_app: rgba(0xf7f1e3, 1.0),
                bg_sidebar: rgba(0xefe7d5, 1.0),
                bg_panel: rgba(0xfbf7ec, 1.0),
                bg_element: rgba(0xe8dfcc, 1.0),
                bg_element_hover: rgba(0xddd2ba, 1.0),
                bg_element_active: rgba(0xcfe0d0, 1.0),
                text_primary: rgba(0x3d352a, 1.0),
                text_secondary: rgba(0x5a5042, 1.0),
                text_muted: rgba(0x7a6f5d, 1.0),
                text_inverse: rgba(0xfbf7ec, 1.0),
                border: rgba(0xcfc3ac, 1.0),
                border_subtle: rgba(0xe3d9c5, 1.0),
                accent: rgba(0x4f7a5b, 1.0),
                accent_hover: rgba(0x3f654a, 1.0),
                accent_subtle: rgba(0xd7e5d5, 1.0),
                status_ok: rgba(0x3f7d4e, 1.0),
                status_error: rgba(0xa94438, 1.0),
                status_warning: rgba(0x9a6a1c, 1.0),
                status_info: rgba(0x3e6f8f, 1.0),
                destructive: rgba(0xa94438, 1.0),
                destructive_hover: rgba(0x8f362c, 1.0),
                glass_bg: rgba(0xf7f1e3, 0.88),
                glass_border: rgba(0xb9ab91, 0.35),
                glass_hover: rgba(0xb9ab91, 0.5),
                overlay: rgba(0x2a2118, 0.45),
                traffic_light_close: rgba(0xff5f57, 1.0),
                traffic_light_minimize: rgba(0xfebc2e, 1.0),
                traffic_light_maximize: rgba(0x28c840, 1.0),
            },
            Theme::SageMist => ThemeColors {
                // Sage Mist — desaturated green-grey light with a calm, low-glare feel
                bg_app: rgba(0xeef2ec, 1.0),
                bg_sidebar: rgba(0xe5ebe2, 1.0),
                bg_panel: rgba(0xf7f9f5, 1.0),
                bg_element: rgba(0xdde5d9, 1.0),
                bg_element_hover: rgba(0xcfdaca, 1.0),
                bg_element_active: rgba(0xc9dccd, 1.0),
                text_primary: rgba(0x26332c, 1.0),
                text_secondary: rgba(0x3e5146, 1.0),
                text_muted: rgba(0x61766a, 1.0),
                text_inverse: rgba(0xf7f9f5, 1.0),
                border: rgba(0xb9c7ba, 1.0),
                border_subtle: rgba(0xd7e0d6, 1.0),
                accent: rgba(0x3d6e58, 1.0),
                accent_hover: rgba(0x2f5846, 1.0),
                accent_subtle: rgba(0xcfe1d7, 1.0),
                status_ok: rgba(0x2f7a4f, 1.0),
                status_error: rgba(0xa4453c, 1.0),
                status_warning: rgba(0x8a6417, 1.0),
                status_info: rgba(0x326988, 1.0),
                destructive: rgba(0xa4453c, 1.0),
                destructive_hover: rgba(0x8a372f, 1.0),
                glass_bg: rgba(0xf2f6f1, 0.88),
                glass_border: rgba(0x90a696, 0.35),
                glass_hover: rgba(0x90a696, 0.5),
                overlay: rgba(0x142018, 0.45),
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
            Theme::HighContrastBlue => ThemeColors {
                // High Contrast Blue — deep navy-black with electric sky accents
                bg_app: rgba(0x020617, 1.0),
                bg_sidebar: rgba(0x000000, 1.0),
                bg_panel: rgba(0x0b1220, 1.0),
                bg_element: rgba(0x111c33, 1.0),
                bg_element_hover: rgba(0x1c2b4a, 1.0),
                bg_element_active: rgba(0x1e3a8a, 1.0),
                text_primary: rgba(0xffffff, 1.0),
                text_secondary: rgba(0xe0f2fe, 1.0),
                text_muted: rgba(0xb8c7e0, 1.0),
                text_inverse: rgba(0x020617, 1.0),
                border: rgba(0x60a5fa, 1.0),
                border_subtle: rgba(0x1e40af, 1.0),
                accent: rgba(0x38bdf8, 1.0),
                accent_hover: rgba(0x7dd3fc, 1.0),
                accent_subtle: rgba(0x0c4a6e, 1.0),
                status_ok: rgba(0x4ade80, 1.0),
                status_error: rgba(0xff6b6b, 1.0),
                status_warning: rgba(0xfde047, 1.0),
                status_info: rgba(0x38bdf8, 1.0),
                destructive: rgba(0xff6b6b, 1.0),
                destructive_hover: rgba(0xff8f8f, 1.0),
                glass_bg: rgba(0x020617, 0.9),
                glass_border: rgba(0x60a5fa, 0.4),
                glass_hover: rgba(0x93c5fd, 0.6),
                overlay: rgba(0x000000, 0.75),
                traffic_light_close: rgba(0xff6b6b, 1.0),
                traffic_light_minimize: rgba(0xfde047, 1.0),
                traffic_light_maximize: rgba(0x4ade80, 1.0),
            },
            Theme::EmberContrast => ThemeColors {
                // Ember Contrast — warm near-black with bright amber accents
                bg_app: rgba(0x120c08, 1.0),
                bg_sidebar: rgba(0x0c0805, 1.0),
                bg_panel: rgba(0x1c130c, 1.0),
                bg_element: rgba(0x2b1d12, 1.0),
                bg_element_hover: rgba(0x3f2b1a, 1.0),
                bg_element_active: rgba(0x5a3410, 1.0),
                text_primary: rgba(0xfff7ed, 1.0),
                text_secondary: rgba(0xf5e6d3, 1.0),
                text_muted: rgba(0xd6bfa6, 1.0),
                text_inverse: rgba(0x1a0f05, 1.0),
                border: rgba(0xf59e0b, 1.0),
                border_subtle: rgba(0x7c2d12, 1.0),
                accent: rgba(0xff9f1c, 1.0),
                accent_hover: rgba(0xffb84d, 1.0),
                accent_subtle: rgba(0x4a2500, 1.0),
                status_ok: rgba(0x6ee7b7, 1.0),
                status_error: rgba(0xff6b6b, 1.0),
                status_warning: rgba(0xfde047, 1.0),
                status_info: rgba(0x7dd3fc, 1.0),
                destructive: rgba(0xff5a5f, 1.0),
                destructive_hover: rgba(0xff7b7f, 1.0),
                glass_bg: rgba(0x120c08, 0.9),
                glass_border: rgba(0xf59e0b, 0.45),
                glass_hover: rgba(0xfbbf24, 0.6),
                overlay: rgba(0x000000, 0.75),
                traffic_light_close: rgba(0xff6b6b, 1.0),
                traffic_light_minimize: rgba(0xfde047, 1.0),
                traffic_light_maximize: rgba(0x6ee7b7, 1.0),
            },
            Theme::TwilightSlate => ThemeColors {
                // Twilight Slate — soft blue-grey dark with gentle contrast for night work
                bg_app: rgba(0x1c222b, 1.0),
                bg_sidebar: rgba(0x202731, 1.0),
                bg_panel: rgba(0x252d38, 1.0),
                bg_element: rgba(0x2e3845, 1.0),
                bg_element_hover: rgba(0x3a4655, 1.0),
                bg_element_active: rgba(0x33495f, 1.0),
                text_primary: rgba(0xe8edf3, 1.0),
                text_secondary: rgba(0xc2ccd8, 1.0),
                text_muted: rgba(0x8c99a8, 1.0),
                text_inverse: rgba(0x141a21, 1.0),
                border: rgba(0x435063, 1.0),
                border_subtle: rgba(0x323d4b, 1.0),
                accent: rgba(0x7ea8c9, 1.0),
                accent_hover: rgba(0x93bad8, 1.0),
                accent_subtle: rgba(0x2d4358, 1.0),
                status_ok: rgba(0x7fb38a, 1.0),
                status_error: rgba(0xd98a85, 1.0),
                status_warning: rgba(0xd6b46a, 1.0),
                status_info: rgba(0x82b3d1, 1.0),
                destructive: rgba(0xd98a85, 1.0),
                destructive_hover: rgba(0xe6a29d, 1.0),
                glass_bg: rgba(0x1c222b, 0.88),
                glass_border: rgba(0x6b7d93, 0.35),
                glass_hover: rgba(0x7e91a8, 0.45),
                overlay: rgba(0x070a0e, 0.65),
                traffic_light_close: rgba(0xff5f57, 1.0),
                traffic_light_minimize: rgba(0xfebc2e, 1.0),
                traffic_light_maximize: rgba(0x28c840, 1.0),
            },
            Theme::Cinder => ThemeColors {
                // Cinder — warm dim charcoal with soft amber accents
                bg_app: rgba(0x201b18, 1.0),
                bg_sidebar: rgba(0x251f1b, 1.0),
                bg_panel: rgba(0x2b241f, 1.0),
                bg_element: rgba(0x352c26, 1.0),
                bg_element_hover: rgba(0x42362e, 1.0),
                bg_element_active: rgba(0x4a3a2a, 1.0),
                text_primary: rgba(0xefe6dc, 1.0),
                text_secondary: rgba(0xcfc0b0, 1.0),
                text_muted: rgba(0x9c8b7a, 1.0),
                text_inverse: rgba(0x1a1512, 1.0),
                border: rgba(0x4d4036, 1.0),
                border_subtle: rgba(0x3a3029, 1.0),
                accent: rgba(0xd69a62, 1.0),
                accent_hover: rgba(0xe3ae7b, 1.0),
                accent_subtle: rgba(0x453324, 1.0),
                status_ok: rgba(0x93b88a, 1.0),
                status_error: rgba(0xd9897d, 1.0),
                status_warning: rgba(0xd6b56a, 1.0),
                status_info: rgba(0x8fb3c4, 1.0),
                destructive: rgba(0xd9897d, 1.0),
                destructive_hover: rgba(0xe49e94, 1.0),
                glass_bg: rgba(0x201b18, 0.88),
                glass_border: rgba(0x9a7f63, 0.35),
                glass_hover: rgba(0xb08e6d, 0.45),
                overlay: rgba(0x090604, 0.65),
                traffic_light_close: rgba(0xff5f57, 1.0),
                traffic_light_minimize: rgba(0xfebc2e, 1.0),
                traffic_light_maximize: rgba(0x28c840, 1.0),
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

    // Keep gpui-component's palette, table tokens and chart ink aligned with
    // the KubeSpark theme so charts, menus, tables and tooltips sit inside the
    // same look in every one of the app's palettes.
    let colors = theme.colors();
    ComponentTheme::update(cx, |component| {
        let accent = Hsla::from(colors.accent);
        let panel = Hsla::from(colors.bg_panel);
        let border = Hsla::from(colors.border);

        component.background = Hsla::from(colors.bg_app);
        component.foreground = Hsla::from(colors.text_primary);
        component.border = Hsla::from(colors.border_subtle);
        component.muted = Hsla::from(colors.bg_element);
        component.muted_foreground = Hsla::from(colors.text_muted);
        component.secondary = Hsla::from(colors.bg_element);
        component.secondary_hover = Hsla::from(colors.bg_element_hover);
        component.secondary_active = Hsla::from(colors.bg_element_active);
        component.secondary_foreground = Hsla::from(colors.text_secondary);
        component.primary = accent;
        component.primary_foreground = Hsla::from(colors.text_inverse);
        component.popover = panel;
        component.popover_foreground = Hsla::from(colors.text_primary);
        component.accent = Hsla::from(colors.bg_element_hover);
        component.accent_foreground = Hsla::from(colors.text_primary);
        component.danger = Hsla::from(colors.destructive);
        component.selection = accent.alpha(0.35);
        component.ring = accent;

        component.chart_1 = accent;
        component.chart_2 = Hsla::from(colors.status_info);
        component.chart_3 = Hsla::from(colors.status_warning);
        component.chart_4 = Hsla::from(colors.status_error);
        component.chart_5 = Hsla::from(colors.text_secondary);
        component.chart_grid = Hsla::from(colors.border_subtle);

        // DataTable paints from the legacy table tokens. Map them onto the
        // editorial surface: transparent body over the glass panel, quiet
        // panel header, subtle row rules, accent-tinted selection and the
        // app's hover colour.
        component.table = Hsla::transparent_black();
        component.table_active = accent.alpha(0.14);
        component.table_active_border = accent.alpha(0.55);
        component.table_even = panel.alpha(0.45);
        component.table_head = panel;
        component.table_head_foreground = Hsla::from(colors.text_muted);
        component.table_foot = panel;
        component.table_foot_foreground = Hsla::from(colors.text_muted);
        component.table_hover = Hsla::from(colors.bg_element_hover);
        component.table_row_border = border.alpha(0.35);
        component.list.active_highlight = true;
    });
}

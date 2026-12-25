# KubeSpark Design System - Master

## Product Identity
- **Name**: KubeSpark
- **Type**: Kubernetes Developer Tool / IDE Dashboard
- **Platform**: macOS (GPUI native)
- **Primary Mode**: Dark (OLED-optimized)
- **Target**: Developers, DevOps, Platform Engineers

## Visual Language
- **Style**: Dark Mode OLED with optional sidebar navigation translucency; content surfaces stay opaque
- **Mood**: Technical, Precise, Developer-focused, Clean
- **Keywords**: Code, Terminal, Dashboard, Kubernetes, Infrastructure

## Color Palette (Dark Mode - Primary)

### Core Semantic Colors
| Token | Hex | Usage |
|-------|-----|-------|
| `--color-background` | #0F172A | App background (slate-950) |
| `--color-surface` | #1E293B | Cards, panels (slate-800) |
| `--color-surface-elevated` | #334155 | Modals, popovers (slate-700) |
| `--color-border` | #475569 | Borders, dividers (slate-600) |
| `--color-border-subtle` | #334155 | Subtle borders (slate-700) |

### Text Colors
| Token | Hex | Usage |
|-------|-----|-------|
| `--color-text-primary` | #F8FAFC | Primary text (slate-50) |
| `--color-text-secondary` | #CBD5E1 | Secondary text (slate-300) |
| `--color-text-muted` | #64748B | Muted text (slate-500) |
| `--color-text-inverse` | #0F172A | On accent/colored backgrounds |

### Accent & Status
| Token | Hex | Usage |
|-------|-----|-------|
| `--color-accent` | #22C55E | Primary actions, links (green-500) |
| `--color-accent-hover` | #16A34A | Hover state (green-600) |
| `--color-accent-subtle` | #166534 | Subtle backgrounds (green-900) |
| `--color-destructive` | #EF4444 | Delete, errors (red-500) |
| `--color-destructive-hover` | #DC2626 | Hover state (red-600) |
| `--color-warning` | #F59E0B | Warnings (amber-500) |
| `--color-info` | #38BDF8 | Info (sky-500) |
| `--color-success` | #22C55E | Success states (green-500) |

### Glass & Overlay
| Token | Hex | Usage |
|-------|-----|-------|
| `--color-glass-bg` | rgba(15, 23, 42, 0.85) | Glass panels |
| `--color-glass-border` | rgba(71, 85, 105, 0.3) | Glass borders |
| `--color-glass-hover` | rgba(71, 85, 105, 0.5) | Glass hover |
| `--color-overlay` | rgba(0, 0, 0, 0.6) | Modal overlays |

## Typography

### Font Families
- **UI Font**: `IBM Plex Sans` (300, 400, 500, 600, 700)
- **Mono Font**: `JetBrains Mono` (400, 500, 600, 700)

### Type Scale
| Style | Size | Weight | Line Height | Usage |
|-------|------|--------|-------------|-------|
| Display | 28px | 600 | 1.2 | Page titles |
| H1 | 22px | 600 | 1.3 | Section headers |
| H2 | 18px | 600 | 1.4 | Subsection headers |
| H3 | 15px | 600 | 1.4 | Card titles |
| Body Large | 14px | 400 | 1.6 | Primary body text |
| Body | 13px | 400 | 1.6 | Default body text |
| Body Small | 12px | 400 | 1.5 | Secondary text |
| Caption | 11px | 400 | 1.5 | Labels, hints |
| Mono | 12px | 400 | 1.6 | Code, YAML, logs |
| Mono Small | 11px | 400 | 1.5 | Inline code |

## Spacing System (4px base)
| Token | Value | Usage |
|-------|-------|-------|
| `--space-1` | 4px | Tight gaps |
| `--space-2` | 8px | Default gaps |
| `--space-3` | 12px | Medium gaps |
| `--space-4` | 16px | Standard padding |
| `--space-5` | 20px | Large padding |
| `--space-6` | 24px | Section gaps |
| `--space-8` | 32px | Major sections |
| `--space-10` | 40px | Page margins |
| `--space-12` | 48px | Hero sections |

## Border Radius
| Token | Value | Usage |
|-------|-------|-------|
| `--radius-sm` | 4px | Buttons, badges, pills |
| `--radius-md` | 8px | Cards, inputs, dropdowns |
| `--radius-lg` | 12px | Modals, popovers |
| `--radius-xl` | 16px | Large modals |
| `--radius-full` | 9999px | Pills, avatars |

## Shadows & Elevation
| Level | Shadow | Usage |
|-------|--------|-------|
| 1 | 0 1px 2px rgba(0,0,0,0.3) | Cards, inline elements |
| 2 | 0 4px 8px rgba(0,0,0,0.4) | Dropdowns, tooltips |
| 3 | 0 8px 24px rgba(0,0,0,0.5) | Modals, popovers |
| 4 | 0 16px 48px rgba(0,0,0,0.6) | Large modals, drawers |

## Material Spec
| Surface | Treatment |
|---------|-----------|
| Content panels, cards, tables, inspector, editors | Opaque theme surfaces (`bg_app` / `bg_panel`) with 1px standard borders |
| Sidebar navigation | Optional translucent material when enabled; disabled by Reduce Transparency |
| Toolbar/header | Solid theme surface; never stacked glass |
| Popovers/tooltips | Opaque theme panel with subtle elevation |

## Animation & Transitions
| Type | Duration | Easing | Usage |
|------|----------|--------|-------|
| Micro | 100ms | ease-out | Hover, focus, press |
| Standard | 200ms | ease-out | Transitions, expansions |
| Macro | 300ms | ease-out | Modals, drawers, page transitions |
| Spring | 400ms | cubic-bezier(0.34, 1.56, 0.64, 1) | Bouncy expansions |

### Motion Principles
- Exit faster than enter (exit: 150ms, enter: 200ms)
- Respect `prefers-reduced-motion`
- Spatial continuity: elements move along logical paths
- Stagger: 30ms per item in lists

## Component Specifications

### Buttons
| Variant | Height | Padding | Radius | Font |
|---------|--------|---------|--------|------|
| Primary | 36px | 16px | 8px | 13px Medium |
| Secondary | 36px | 16px | 8px | 13px Medium |
| Ghost | 36px | 16px | 8px | 13px Medium |
| Destructive | 36px | 16px | 8px | 13px Medium |
| Icon | 32px | 32px | 8px | - |
| Small | 28px | 12px | 6px | 12px Medium |

### Inputs
| Property | Value |
|----------|-------|
| Height | 36px |
| Padding | 0 12px |
| Radius | 8px |
| Border | 1px solid `--color-border` |
| Focus Ring | 2px `--color-accent` |
| Placeholder | `--color-text-muted` |

### Tables
| Property | Value |
|----------|-------|
| Row Height | 40px |
| Header Height | 36px |
| Cell Padding | 12px 16px |
| Hover | `--color-surface-elevated` |
| Striped | Alternate rows at 4% opacity |

### Badges / Pills
| Property | Value |
|----------|-------|
| Height | 24px |
| Padding | 0 10px |
| Radius | Full (9999px) |
| Font | 11px Medium |

### Sidebar
| Property | Value |
|----------|-------|
| Width (expanded) | 240px |
| Width (collapsed) | 56px |
| Item Height | 36px |
| Icon Size | 18px |
| Group Gap | 8px |

## Icon System
- **Style**: Custom KubeSpark SVG family — modern, minimal, accurate, expertly crafted
- **Grid**: 24×24 viewBox with uniform `stroke-width="2"`
- **Sizes**: 12–14px (chips, buttons, stat cards), 15–16px (sidebar, toolbar, panel headers), 18px (Settings, modal and empty-state headers)
- **Color**: Inherit from theme tokens; muted at rest, accent for active or semantic states

## Responsive Breakpoints (for future web)
| Breakpoint | Width | Layout |
|------------|-------|--------|
| Mobile | < 768px | Collapsed sidebar, stacked |
| Tablet | 768-1024px | Collapsible sidebar |
| Desktop | 1024-1440px | Expanded sidebar |
| Wide | > 1440px | Expanded + extra panel |

## Accessibility
- **Contrast**: Minimum 4.5:1 for text, 3:1 for UI elements
- **Focus**: Visible 2px ring with `--color-accent`, offset 2px
- **Motion**: Respect `prefers-reduced-motion` (disable non-essential)
- **Keyboard**: All interactive elements reachable, logical tab order
- **Screen Reader**: Semantic HTML, ARIA labels on icon-only buttons

## Theme Variants (17 Shipped)
| Theme | Background | Accent |
|-------|------------|--------|
| Obsidian Dark (Default) | #0F172A | #22C55E |
| Alabaster Light | #F8FAFC | #16A34A |
| Parchment | #F3EBDD | sage green |
| Tokyo Night | #1A1B26 | #7AA2F7 |
| Catppuccin Mocha | #1E1E2E | #CBA6F7 |
| Dracula | #282A36 | #BD93F9 |
| Nord | #2E3440 | #88C0D0 |
| High Contrast | #000000 | #FFFF00 |

All 17 palettes also express semantic status colors and are previewed live in the dedicated Settings window. System appearance follows macOS/Linux by default.

## Materials
- **Content** — opaque solid theme surfaces for panels, cards, tables, inspector and editors.
- **Navigation** — only the optional sidebar may use a translucent navigation material; never stack glass on cards or toolbars.
- **Chrome behavior** — custom title bar/sidebar/inspector chrome dims when the window is inactive; Reduce Motion and Reduce Transparency are respected.

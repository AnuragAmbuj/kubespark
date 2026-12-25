# KubeSpark Visual Preview

## Window Layout (1400×900 default, min 800×600)

```
┌────────────────────────────────────────────────────────────────┐
│ ● ○ ○  ◧ ‹ ›  [ Cluster Overview × ]  +  Split     $ ⌕ + ◫ ⟳ ☼ ⚙ │ ← Titlebar (44px)
├──────────────────────┬─────────────────────────────────────────┤
│                      │                                         │
│  CLUSTER             │  Pods                        🔄   12/45 │
│  ▸ Namespaces        │  ───────────────────────────────────── │
│  ▸ Nodes             │  NAME          NS       STATUS   AGE   │
│                      │  ───────────────────────────────────── │
│  WORKLOADS           │  nginx-pod     default    Running  2h  │
│  ▸ Pods              │  api-server    kube-system Running  3d  │
│  ▸ Deployments       │                                         │
│  ▸ StatefulSets      │  [Detail Panel / Inspector]            │
│  ▸ DaemonSets        │  ┌─────────────────────────────────┐   │
│  ▸ Jobs              │  │ Summary │ YAML │ Logs │ Telemetry│ │
│  ▸ CronJobs          │  │            │ Flows (with Cilium) │   │
│  ▸ HPAs              │  ├─────────────────────────────────┤   │
│  ▸ PDBs              │  │ Metadata + SVG icon actions     │   │
│                      │  │ [Scale] [Edit YAML] [Delete]    │   │
│  NETWORK             │  └─────────────────────────────────┘   │
│  ▸ Services          │                                         │
│  ▸ Ingresses         │                                         │
│  ▸ NetworkPolicies   │                                         │
│  CONFIG & STORAGE    │                                         │
│  ▸ ConfigMaps        │                                         │
│  ▸ Secrets           │                                         │
│  ▸ PVs / PVCs        │                                         │
│  ▸ StorageClasses    │                                         │
│  ACCESS CONTROL      │                                         │
│  ▸ ServiceAccounts   │                                         │
│  ▸ Roles / Bindings  │                                         │
│  ▸ ClusterRoles      │                                         │
│  CLUSTER             │                                         │
│  ▸ Events            │                                         │
│  ▸ CRDs              │                                         │
├──────────────────────┴─────────────────────────────────────────┤
│ ● Connected                              Refresh  ⚙️          │ ← Sidebar footer
└────────────────────────────────────────────────────────────────┘
```

### Collapsed Sidebar (52px rail)
```
┌──┬────────────────────────────────────────────────────────────┐
│● │ ◧ ‹ ›  [ Cluster Overview × ]  +  Split   $ ⌕ + ◫ ⟳ ☼ ⚙ │ ← Titlebar
├──┤                                                            │
│◈ │                                                            │  ← Dashboard
│☰ │                                                            │
│◎ │                                                            │  ← Pods (selected)
│⚙ │                                                            │
│▦ │                                                            │
│☸ │                                                            │
│⟳ │                                                            │
│⌛ │                                                            │
│📋│                                                            │
│🔑│                                                            │
│🛡│                                                            │
│🏷│                                                            │
│☁ │                                                            │
│⚖ │                                                            │
│📦│                                                            │
│☰ │                                                            │
│● │ Connected  ⟳  ⚙️                                         │  ← Footer
└──┴────────────────────────────────────────────────────────────┘
```

## Color Scheme (Obsidian Dark — default)

### Primary Palette (OLED Slate)
| Token | Hex | Swatch |
|-------|-----|--------|
| App background | `#0F172A` | ████████ |
| Panel | `#1E293B` | ██████████ |
| Element | `#334155` | ████████████ |
| Border | `#475569` | ██████████████ |
| Accent (green) | `#22C55E` | ████████████████ |
| Accent hover | `#16A34A` | ████████████████ |
| Destructive (red) | `#EF4444` | ██████████████ |
| Text primary | `#F8FAFC` | ████████ (White) |
| Text secondary | `#94A3B8` | ████████ (Light Grey) |
| Text muted | `#64748B` | ████████ (Medium Grey) |

### Status Colors
| State | Hex | Swatch |
|-------|-----|--------|
| Running/Success | `#22C55E` | ████████ (Green) |
| Pending/Warning | `#F59E0B` | ████████ (Amber) |
| Failed/Error | `#EF4444` | ████████ (Red) |
| Completed | `#89D185` | ████████ (Light Green) |

## Typography Examples

### UI Text (SF Pro Display / Inter)
```
CLUSTER            ← 11px, Semibold, #64748B (muted)
Namespaces         ← 13px, Regular, #94A3B8 → #F8FAFC (hover)
Pods (selected)    ← 13px, Medium,    #F8FAFC + bg #334155
KubeSpark          ← 13px, Semibold,   #F8FAFC
```

### Code/YAML (JetBrains Mono)
```yaml
apiVersion: v1      ← 12px, Monospace, #94A3B8
kind: Deployment    ← Line height: 1.6
metadata:
  name: web
```

### Manifest Editor (with completions)
```yaml
apiVersion: apps/v1
kind: Deployment
metadata:
  name: web
spec:
  replicas: 2
  template:
    spec:
      containers:
      - name: web
        image: nginx:alpine
        ports:
        - containerPort: 80
        █← completion menu: env, resources, probes, volumeMounts…
```

## Interactive Elements

### Titlebar Tabs and Buttons (28px controls, icon-only with wrapping tooltips)
Workspace tabs sit in the title bar beside back/forward history arrows and a `+` new-tab button. The active tab is a neutral matte pill with a soft shadow and no border; long titles ellipsize.

| Button | SVG Icon | Shortcut | Tooltip |
|--------|----------|----------|---------|
| Cost Lens | `cost` | ⌘$ / Ctrl+$ | Toggle live $/hr & $/mo FinOps overlay |
| Search | `search` | ⇧⇧ / ⌘K | Command palette |
| Create | `plus` | — | Apply a new Kubernetes manifest |
| Namespace | `namespace` | — | Switch the namespace filter |
| Refresh | `refresh` | — | Reload the current view from the cluster |
| Theme | `theme` | — | Cycle through available appearance themes |
| Settings | `settings` | ⌘, | Open appearance, behavior and telemetry settings |

### Sidebar Nav Rows (28px height)
```
Pods           ← Normal: #94A3B8, bg transparent
Pods (hover)   ← #F8FAFC, bg #334155 (rounded_md)
Pods (active)  ← #F8FAFC, bg #334155, bold, accent-tinted icon
```

### Collapsed Rail Icons (52px wide, centered)
- Icons: custom SVG family at 15–16px, family-tinted per group and accented on the active row
- Hover: bg #334155, tooltip shows name + description and wraps long copy inside the popup

### Status Badges (inline)
```
Running  ← ● #22C55E  text #22C55E
Pending  ← ● #F59E0B  text #F59E0B
Failed   ← ● #EF4444  text #EF4444
```

### Table Rows (34px height)
- Alternating: even rows bg `#334155` @ 45% opacity
- Hover: bg `#334155` @ 70% opacity
- Click: selects row, opens inspector

## Layout Dimensions

| Element | Size |
|---------|------|
| Window (default) | 1400×900px |
| Window (minimum) | 800×600px |
| Titlebar | Full width × 44px |
| Sidebar (expanded) | 220px (persisted, draggable 180–420px) |
| Sidebar (collapsed) | 96px |
| Detail panel | 400px fixed |
| Sidebar footer | Full sidebar width × ~60px |
| Table header | Full width × 30px |
| Table row | Full width × 34px |
| Modal (Create/API Catalog) | 720px wide, max-h 90vh |

## Spacing System (4px base grid)

| Token | Value | Use |
|-------|-------|-----|
| `gap_1` / `p_1` | 4px | Tight gaps, icon padding |
| `gap_2` / `p_2` | 8px | Standard gaps, button padding |
| `gap_3` / `p_3` | 12px | Section spacing, card padding |
| `gap_4` / `p_4` | 16px | Large gaps, modal padding |
| `gap_5` | 20px | Content insets |
| `gap_6` | 24px | Major section breaks |

## Border Radii

| Token | Value | Use |
|-------|-------|-----|
| `rounded_sm` | 4px | Badges, small chips |
| `rounded_md` | 8px | Buttons, inputs, cards, nav rows, modals |
| `rounded_lg` | 12px | Large cards, dropdown menus |
| `rounded_full` | 9999px | Connection dots, avatar circles |

## Shadows & Effects

- **Opaque content**: panels, cards, tables and editors use solid theme surfaces; only the optional sidebar navigation material may be translucent
- **Hover**: Background color transition (150ms; suppressed with Reduce Motion / animations off)
- **Active**: Neutral matte tab surface with one soft shadow; accent reserved for semantic state/focus
- **Focus**: Accent ring (keyboard navigation)
- **Inactive window**: custom titlebar/sidebar/inspector chrome dims until the window regains focus
- **Matte tab shadow** — active title-bar tab uses one soft shadow (`y=1`, `blur=4`, `spread=-1`, 14% black); tooltips and modals add subtle elevation
- **Custom icon family** — 75 SVG icons on a 24×24 viewBox with a consistent 2px stroke across chrome, tables, inspector and dialogs

## Responsive Behavior

- Window resizable ≥ 800×600
- Sidebar width persisted (drag divider handle)
- Detail panel fixed 400px, shown when resource selected
- Collapsed sidebar: 96px rail, hover expands tooltip
- All layouts flex-based, adapt to window size
- Titlebar grouped toolbar buttons stay over their columns; tooltips on hover end with shortcuts

## Key Screenshots (in `docs/assets/screenshots/`)

| File | Description |
|------|-------------|
| dashboard.jpg | Cluster overview — health gauges, live trend, title-bar tabs and DVR timeline |
| dashboard-metrics.jpg | Application Health — Prometheus RED, Beyla HTTP/database metrics and direct pod metrics |
| light-theme.jpg | Dashboard in the Parchment light theme |
| settings.jpg | Dedicated Settings window — topic tabs, System appearance and visual theme picker (dark) |
| theme-picker-light.jpg | Dedicated Settings window — light palette selected |
| command-palette.jpg | Command Palette — scoped search, result count and fuzzy results |
| pods.jpg | Pods list with filter, status badges, sparklines and new icons |
| pods-filter.jpg | Filtered pod list (instant client-side) |
| pod-detail.jpg | Inspector — Summary tab with SVG actions and related resources |
| deployment-detail.jpg | Deployment inspector — Restart, Scale, Rollback |
| deployments.jpg | Deployments list |
| collapsed.jpg | Collapsed sidebar rail with custom SVG icons and title-bar tabs |
| services.jpg | Services list |
| exec.jpg | Exec Command modal |
| port-forward.jpg | Port Forward dialog |
| api-catalog.jpg | API Catalog — discovered types |
| catalog-objects.jpg | Objects of a type across namespaces |
| command-palette.jpg | Search palette filtering |
| manifest-editor.jpg | Create Resources — YAML editor with completions |
| dvr-replay.jpg | Time-Travel replay with amber viewport border and DVR controls |
| finops.jpg | FinOps Cost Lens summary drawer |
```
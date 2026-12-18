# KubeSpark Visual Preview

## Window Layout (1400×900 default, min 800×600)

```
┌────────────────────────────────────────────────────────────────┐
│ ● ○ ○  KubeSpark                              🔍 + 🌐 ⟳ 🎨 ⚙️ │ ← Titlebar (44px)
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
│  ▸ Jobs              │  │ Summary │ YAML │ Logs │ Telemetry│   │
│  ▸ CronJobs          │  ├─────────────────────────────────┤   │
│  ▸ HPAs              │  │ Metadata, status, actions       │   │
│  ▸ PDBs              │  │ [View Logs] [Exec] [Port Fwd]   │   │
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
│● │ 🔍 + 🌐 ⟳ 🎨 ⚙️                                        │ ← Titlebar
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

### Titlebar Buttons (28×28px, symbol-only, tooltips)
| Button | Symbol | Shortcut | Tooltip |
|--------|--------|----------|---------|
| Search | 🔍 | ⇧⇧ / ⌘K | Command palette |
| Create | + | — | Apply a new Kubernetes manifest |
| Namespace | 🌐 | — | Switch the namespace filter |
| Refresh | ⟳ | — | Reload the current view from the cluster |
| Theme | 🎨 | — | Cycle through available appearance themes |
| Settings | ⚙️ | ⌘, | Open appearance, behavior and telemetry settings |

### Sidebar Nav Rows (28px height)
```
Pods           ← Normal: #94A3B8, bg transparent
Pods (hover)   ← #F8FAFC, bg #334155 (rounded_md)
Pods (active)  ← #F8FAFC, bg #334155, bold, accent-tinted icon
```

### Collapsed Rail Icons (52px wide, centered)
- Icons: 16px, family-tinted (Workloads=blue, Network=cyan, Config=green, Access=purple, Cluster=orange)
- Hover: bg #334155, tooltip shows name + description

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
| Sidebar (expanded) | 220px (persisted, draggable 160–420px) |
| Sidebar (collapsed) | 52px |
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

- **Glassmorphism** (toggleable): `backdrop-filter: blur(20px)` + `bg opacity 0.85` on sidebar, panels, cards
- **Hover**: Background color transition (150ms)
- **Active**: Accent-tinted background, bold text
- **Focus**: Accent ring (keyboard navigation)
- **No drop shadows** — flat, layered design

## Responsive Behavior

- Window resizable ≥ 800×600
- Sidebar width persisted (drag divider handle)
- Detail panel fixed 400px, shown when resource selected
- Collapsed sidebar: 52px rail, hover expands tooltip
- All layouts flex-based, adapt to window size
- Titlebar toolbar buttons always visible, tooltips on hover

## Key Screenshots (in `docs/assets/screenshots/`)

| File | Description |
|------|-------------|
| dashboard.jpg | Cluster overview — health gauges, trend, Top Pods/Node Usage |
| pods.jpg | Pods list with filter, status badges, namespace column |
| pods-filter.jpg | Filtered pod list (instant client-side) |
| pod-detail.jpg | Inspector — Summary tab with actions |
| deployment-detail.jpg | Deployment inspector — Restart, Scale, Rollback |
| deployments.jpg | Deployments list |
| collapsed.jpg | Collapsed sidebar rail with bold icons |
| services.jpg | Services list |
| exec.jpg | Exec Command modal |
| port-forward.jpg | Port Forward dialog |
| api-catalog.jpg | API Catalog — discovered types |
| catalog-objects.jpg | Objects of a type across namespaces |
| command-palette.jpg | Search palette filtering |
| manifest-editor.jpg | Create Resources — YAML editor with completions |
| settings.jpg | Settings panel — Appearance tab
```
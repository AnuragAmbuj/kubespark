# Application Walkthrough

This guide explains how to use the specific features of KubeSpark.

## 1. The Interface Layout

- **Left Sidebar**: Primary navigation. Contains the Context Switcher at the top, resource categories (Cluster, Workloads, Network, Config & Storage, Access Control, Cluster), a collapsible icon rail, and a footer with connection status, Refresh and Settings buttons (all with hover tooltips).
- **Top Titlebar**: 44px native macOS traffic lights (centered), anchored sidebar toggle, workspace tabs with back/forward history, a new-tab `+` and Split control, plus grouped icon-only toolbar buttons for Cost Lens, Search (Command Palette), Create Resources, Namespace picker, Refresh and Inspector — each with a shortcut-ending tooltip. Settings opens from the app menu or `Cmd+,`.
- **Main Content**: Dashboard overview, resource lists, or inspector/detail panel.
- **Bottom Status Bar** (sidebar footer): Connection indicator with tooltip, Refresh, Settings.

## 2. Managing Clusters (Contexts)

### Switching Contexts
1. Look at the top of the Sidebar. You will see the name of the current cluster (e.g., `minikube` or `docker-desktop`).
2. Click on the name. A dropdown menu will appear listing all contexts found in your `~/.kube/config`.
3. Select a new context.
   - The UI immediately updates the name.
   - The connection status shows "Connecting" while the new context initializes.
   - Once connected, all resource views and the dashboard refresh automatically.

## 3. Viewing Resources

### Dashboard
The landing screen summarises the selected context with counts for nodes, pods, namespaces and recent events, then **Cluster Health** donut gauges for pod readiness, node readiness, container readiness, stable pods and cluster CPU/memory against allocatable capacity. A **Cluster Usage Trend** area chart plots CPU and memory across recent refreshes. When **metrics-server** is available, **Top Pods** and **Node Usage** gradient bar charts plot live CPU and memory with hover tooltips; otherwise they show a clear empty state. Data refreshes automatically on the interval chosen in Settings. Recent Cluster Events are sorted newest-first and update immediately through the Kubernetes Event watch API.

### Resource Browser
The sidebar organises **26 built-in resource kinds** into five groups:
- **Workloads** — Pods, Deployments, StatefulSets, DaemonSets, ReplicaSets, Jobs, CronJobs, HorizontalPodAutoscalers, PodDisruptionBudgets
- **Network** — Services, Ingresses, NetworkPolicies
- **Config & Storage** — ConfigMaps, Secrets, PersistentVolumes, PersistentVolumeClaims, StorageClasses
- **Access Control** — ServiceAccounts, Roles, RoleBindings, ClusterRoles, ClusterRoleBindings
- **Cluster** — Namespaces, Nodes, Events, CustomResourceDefinitions

Pick a **context** from the kubeconfig and a **namespace** (or _All Namespaces_) in the sidebar. The resource filter searches by name, namespace or status and resets when you switch kinds. Every resource kind uses the custom KubeSpark SVG icon family (75 icons on a 24px grid with a 2px stroke). The sidebar scrolls, collapses into a compact icon rail, and its width can be dragged and is persisted.

### Inspector & Actions
Selecting a row opens a right-hand inspector with these tabs:
- **Summary** — metadata, labels, status, related resource chips and SVG icon actions
- **YAML** — the live object rendered as YAML with clean copy/export and Copy as kubectl
- **Logs** — container logs for pods, with follow support, JSON parsing and Errors-only filtering
- **Telemetry** — resource-scoped Prometheus RED metrics, Beyla database client metrics, direct pod samples and OTel events
- **Flows** — live Cilium Hubble network flows for pods when Hubble is available, with a Dropped-only filter

Actions adapt to the selected kind: **View Pod Logs**, **Exec Command**, **Port Forward**, **Scale Replicas**, **Edit YAML** and **Delete Resource** (with an explicit confirmation step). Deployments additionally expose **Restart Rollout**, **Scale Replicas** and **Rollback Revision**. Node operations include **Cordon**, **Uncordon** and **Drain** with a structured drain report.

## 4. Manifest Editing

### Create Resources
Click the **+** button in the titlebar (or press `Ctrl+K` and search "Create") to open the Create Resources modal. It opens a **syntax-highlighted YAML editor** pre-filled with a Deployment example, with line numbers, code folding and Kubernetes-aware completions for keys, kinds, API versions, enum values and scalar list items. Suggestions appear while typing and `Ctrl+Space` reopens them. Paste or write one or more documents, then apply with `⌘↵` / `Ctrl+↵`. KubeSpark parses each document, validates identity fields, shows a summary of what will be created or updated, and surfaces API server validation errors without closing the editor.

### Edit YAML
Use **Edit YAML** on any resource to modify it in place — the same editor with completions and validation.

### API Catalog
The API Catalog discovers every resource type the current cluster serves — including CustomResourceDefinitions — using Kubernetes API discovery. Browse types, drill into objects across all namespaces, filter by name, namespace or kind, and open any object in the YAML editor. This makes custom resources first-class even though the sidebar lists the built-in kinds.

## 5. Command Palette & Search

Press **Double Shift**, or `⌘K` (macOS) / `Ctrl+K`, to open the search palette. It fuzzy-filters screens, actions, namespaces and contexts; use `↑`/`↓` to move, `↵` to run, and `Esc` to close. The palette button in the toolbar (magnifier) opens the same overlay.

## 6. Themes & Layout

System appearance follows your Mac/Linux desktop by default, with seventeen explicit palettes available: seven light and ten dark, including **Obsidian Dark**, **Alabaster Light**, **Parchment**, **Sage Mist**, **Tokyo Night**, **Catppuccin Mocha**, **Dracula**, **Nord**, **Twilight Slate**, **Cinder**, high-contrast options and **Ember Contrast**. The dedicated Settings window has six topic tabs; Appearance shows System plus each palette as a miniature window preview and click-to-apply cards. Use `View > Next Theme` (`⌥⌘T` / `Ctrl+Alt+T`) to cycle. Content panels/cards are opaque and solid; only the optional sidebar navigation material may be translucent. The design uses a 4px spacing grid, 8px radii, 28px controls, 13px UI type and JetBrains Mono for YAML/code. Sidebar groups collapse and rows can be hidden/reordered from their context menu. Table rows support multi-select for bulk actions. Window frame, tabs, selection and inspector restore on relaunch (1400×900 default, minimum 800×600).

## 7. Keyboard Shortcuts

| Action | macOS | Linux / Windows |
|---|---|---|
| Command palette / search | `Double Shift`, `⌘K`, `⌘F` or `⌥⌘F` | `Double Shift`, `Ctrl+K`, `Ctrl+F` or `Ctrl+Alt+F` |
| Settings | `⌘,` | `Ctrl+,` |
| Create resource | `⌘N` | `Ctrl+N` |
| Namespace picker | `⇧⌘N` | `Ctrl+Shift+N` |
| Toggle sidebar / inspector | `⌃⌘S` / `⌃⌘I` | `Ctrl+Alt+S` / `Ctrl+Shift+I` |
| Next theme | `⌥⌘T` | `Ctrl+Alt+T` |
| Cost Lens | `⌘$` | `Ctrl+$` |
| Quit | `⌘Q` | `Ctrl+Q` |
| Apply manifest | `⌘↵` | `Ctrl+↵` |
| Show YAML completions | `Ctrl+Space` | `Ctrl+Space` |
| Palette move / open | `↑` `↓` / `↵` | `↑` `↓` / `↵` |
| Close palette, dialog or editor | `Esc` | `Esc` |

See [SETTINGS.md](SETTINGS.md) for the full settings schema and defaults.

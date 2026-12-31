# KubeSpark UI Features

## Window Design

KubeSpark uses a custom titlebar for a consistent, theme-aware look across macOS, Linux, and Windows.

### Titlebar (44px height)
- **macOS**: Native traffic lights centered; custom background; sidebar toggle stays anchored over the sidebar column in both expanded and collapsed states (collapsed rail is 96px wide to make room beside the traffic lights).
- **Linux/Windows**: Custom window chrome with minimize/maximize/close buttons; the platform app-menu button appears at the leading edge.
- **Workspace tabs**: open views live in the titlebar tab strip with an icon, title and close button; `+` creates a tab and `Split` toggles side-by-side panes; back/forward history arrows sit at the leading edge of the strip. The active tab is a neutral matte surface with one soft shadow and no border.
- **Toolbar groups** (at most three visual groups): sidebar zone, content/tab navigation, and trailing actions. Controls are icon-only 28×28px custom SVG buttons with wrapping tooltips that end in shortcuts.
- **Trailing toolbar buttons** (Grouped):
  - Cost Lens (`$`) with optional FinOps burn pill — `⌘$` / `Ctrl+$`
  - Search (Command Palette) — `Double Shift`, `⌘K`, or `⌘F` / `Option+⌘F`
  - Create (+) — opens Create Resources manifest editor (`⌘N` / `Ctrl+N`)
  - Namespace — opens namespace picker (`⇧⌘N` / `Ctrl+Shift+N`)
  - Refresh — reloads current view (`⌘R` / `Ctrl+R`)
  - Inspector toggle — shows/hides inspector (`⌃⌘I` / `Ctrl+Shift+I`)
- No Theme button and no Settings gear in the toolbar; theme cycling lives in View > Next Theme (`⌥⌘T`) and Settings opens from `KubeSpark > Settings…` with `⌘,`.

### Window Chrome
- Minimum size: 800×600
- Default size: 1400×900 (persisted)
- Draggable titlebar area

## Typography

### UI Font Stack
```
'SF Pro Display', 'Inter', 'Segoe UI', system-ui, sans-serif
```
- **SF Pro Display**: Apple's system font (primary on macOS)
- **Inter**: Clean fallback for Linux/Windows
- **Segoe UI**: Windows native font
- **system-ui**: Platform default

### Code/YAML Font Stack
```
'JetBrains Mono', 'Fira Code', 'SF Mono', Menlo, monospace
```
- **JetBrains Mono**: Excellent for code with ligature support
- **Fira Code**: Popular developer font
- **SF Mono**: macOS developer font
- **Menlo**: macOS alternative
- **monospace**: Generic fallback

### Sizes & Line Heights
- UI text: 13px
- Code/YAML: 12px, line-height 1.6
- Sidebar nav rows: 28px height
- Table rows: 34px height
- Table header: 30px height

## Design System (Quiet Obsidian — default, Quiet Instrument v0.2)

### Palette (Mineral / Slate, WCAG AA verified)
| Token | Hex | Role |
|-------|-----|------|
| App background | `#131518` | Window root (`bg/canvas`) |
| Sidebar | `#16191D` | Source-list rail (`bg/sidebar`) |
| Surface | `#1B1E23` | Cards, panels, inspector (`bg/surface`) |
| Elevated | `#23272E` | Inputs, buttons, active tab (`bg/elevated`) |
| Hairline | `#2D323A` | Neutral 1px dividers (`border/hairline`) |
| Accent (pine) | `#6BB08C` | Primary actions, active states |
| Accent hover | `#7DC09D` | Hover on primary |
| Destructive (terracotta) | `#DA7B75` | Danger actions |
| Text primary | `#ECEEF1` | Headings, body |
| Text secondary | `#B4BAC4` | Labels, metadata |
| Text muted | `#8A929E` | Captions, hints |

Light mode (**Alabaster Paper**) uses `#F5F6F7` canvas, `#ECEEF0` sidebar, `#FFFFFF` surface, `#DCDFE3` hairline, and deep pine `#2F6E4E`.

### Status Colors
- **Running/Success**: `#6BB08C` (pine, standalone vector icon — zero dotted chips)
- **Pending/Warning**: `#D4A359` (ochre)
- **Failed/Error**: `#DA7B75` (terracotta)
- **Info**: `#7FA8CB` (slate)

### Spacing & Shape
- **Grid**: 4px base (`gap_1`=4, `gap_2`=8, `gap_3`=12, `gap_4`=16)
- **Radii**: 8px cards, 6px controls/badges, 12px windows/modals
- **Titlebar**: 44px
- **Nav row**: 28px
- **Table row**: 34px (header 30px)
- **Content insets**: 20px
- **Sidebar width**: 224px default (persisted, draggable, min 160px, max 420px)
- **Collapsed sidebar**: 96px icon rail across all platforms
- **Detail panel**: 396px
- **DVR bottom bar**: 34px

## Layout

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
│  ▸ PDBs              │  │ Metadata, status, SVG actions   │   │
│                      │  └─────────────────────────────────┘   │
│  NETWORK             │                                         │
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

## Component Highlights

### Sidebar
- **Groups**: AI & Platform, Workloads, Network, Config & Storage, Access Control, Cluster — each heading is a disclosure control with chevron that collapses/expands the group; state persists.
- **Customization**: Right-click any resource row to hide it from the sidebar or move it up/down. A “Show N hidden items” row restores hidden rows; order and hidden state persist in settings.
- **Icons**: Custom SVG icon family (75 icons on a 24×24 viewBox with a consistent 2px stroke), family-tinted per group and accented on active rows
- **Collapse rail**: 96px wide, icons only, hover tooltip shows name + description; status shows an icon + accessible label rather than color alone.
- **Context picker**: Dropdown at top with connection indicator and a compact provider badge (EKS, GKE, AKS, DOKS, OCI, local K8s, other); menu rows show provider badges with provider/cluster/API-server tooltips and a **Connect cluster…** entry.
- **Connect Cluster dialog**: AWS EKS / Google GKE / Azure AKS tabs import clusters to kubeconfig via the installed `aws`, `gcloud` or `az` CLI, or connect any existing kubeconfig path (with `~` expansion); saved path and context persist.
- **Footer**: Connection status now shows a colored dot and visible word (`Connected`, `Connecting…`, or `Connection issue`) plus tooltip; Refresh button with shortcut tooltip. Settings is no longer duplicated in the footer.

### Workspace Tabs
- Title-bar tabs keep multiple views open: dashboard, resource lists, extension modules, logs and inspectors
- `⌘T` / `Ctrl+T` opens a tab, `⌘W` / `Ctrl+W` closes it, `⌘⇧[` / `⌘⇧]` cycles tabs, and `⌘\` / `Ctrl+\` splits the current view side by side
- Back and forward arrows navigate history collected from Cmd/Ctrl+Click resource references
- Each tab carries the target module or resource icon, long titles truncate with ellipsis, and the active tab uses a calm matte surface with a soft shadow

### Resource List
- Built on `gpui-component`'s `DataTable` with a custom `TableDelegate`; sparkline, alert, status and name cells stay fully custom while gaining grid semantics, row/cell labels and ARIA counts
- Filter input (name, namespace, status) — clears on kind switch
- Alternating row backgrounds
- Status badges with colored dots (Running=green, Pending=amber, Failed=red)
- Columns: Name, Namespace, Status, Restarts (pods), CPU and Memory sparklines (pods and nodes), Alerts (pods), Age
- **Inline metrics**: GPU-painted sparklines from metrics-server, refreshed on the auto-refresh interval with per-row history; hover tooltips show usage, request, limit and percentage
- **Alerts**: **OOM risk** (red pill and red memory sparkline when memory usage is ≥90% of the limit) and **No req** (amber pill when CPU and/or memory requests are missing), each with an explanatory tooltip
- **Sorting**: click a column's sort control to cycle descending → ascending → default (cluster order); the active column and direction persist in `settings.json`
- **Keyboard navigation**: once focused, Up/Down/Home/End/PageUp/PageDown move row selection and sync the inspector; Esc clears selection; programmatic selection remaps by stable resource key (kind + namespace + name) across sort/filter/watch updates
- **Multi-selection and bulk actions**: Cmd/Ctrl-click toggles rows, Shift-click selects a visible range, and the header count includes `N selected`. Context menus reduce to supported bulk actions while multiple rows are selected; Copy clean YAML, Copy as kubectl and Delete/Force Delete apply to every selected row. Bulk delete opens a counted confirmation; after deletion selection moves to the next row. The menu bar Resource menu mirrors every context-menu and inspector action with disabled states for read-only/Time-Travel mode.
- **Column management**: drag column edges to resize, double-click an edge to fit content, drag headers to reorder, with **Name** fixed left and **Age** fixed right while middle columns scroll; widths and order persist in `settings.json`
- **Row context menu**: right-click any row for Inspect, View Pod Logs, Restart Rollout, Exec Command, Port Forward, Scale Replicas, Rollback Revision, Cordon/Uncordon, Drain, Edit YAML and Delete Resource — reusing the app's existing overlays and confirmations
- Table tokens and context-menu colors follow all 17 KubeSpark palettes through `sync_component_theme`

### AI, GPU & Platform Modules
- **Foundation**: `CapabilityRegistry` discovers API groups/preferred CRD versions once per context and degrades on 403/404; `MetricsProxy` scrapes pod/service proxy `/metrics` through the API server with 3s timeouts, global 6-scrape semaphore, RBAC session denial and 10/30/60s circuit-breaker backoff; `TimeSeriesRingBuffer` keeps fixed 60-sample histories with counter-reset rate math; `EphemeralPortForwardGuard` binds 127.0.0.1:0 and cancels on drop with 5m idle TTL; `WorkloadInspector` is the shared badge extension trait.
- **Accelerators**: GPU/MIG/time-slicing discovery from node metadata; DRA v1/v1beta2/v1beta1 DeviceClass/ResourceSlice/ResourceClaim join and pending diagnosis; DCGM exporter discovery/scrape/join; Idle GPU state machine (5% / 15m default, configurable, optional 30s background watcher); GPU columns added to Pod/Node tables only on GPU clusters; Accelerators view with Nodes & Topology, Idle Waste and DRA Claims.
- **Inference**: vLLM/SGLang/Triton/TGI/Ollama detection with model, port and TP/PP extraction; CRD detection for LWS, InferencePool/Model/Objective, KServe and Ray; normalized KV-cache/running/waiting/token-throughput metrics and sparklines; startup tracker for init weight downloads, PVCs and pull events; Smoke Test drawer with ephemeral PF, `/v1/models`, streaming SSE TTFT/TPOT, Embeddings mode and clean guard teardown.
- **Training**: Kueue ClusterQueue quota bars and pending Workload diagnosis with verbatim quota reasons/admission checks; Volcano Queue/PodGroup; logical grouping for PyTorchJob, TrainJob, Ray, JobSet and Indexed Jobs with rank-0/head and GPU totals; Rank Logs split view (rank-0 tail + 16 capped prioritized worker streams, error regex filter toggle, 10k-line capped panes).
- **Data & Streaming**: CloudNativePG cluster/backup health and Primary/Replica badges with confirm + dry-run gated On-demand Backup and Reload Config; Strimzi Kafka/NodePool/Topic readiness and ISR health with controller/broker roles; Valkey/Redis pod and role detection.
- **GitOps**: ArgoCD tracking-id/instance-label and Flux kustomize/helm label matching; owner/sync badges in inspector; persistent Drift Guard banner in YAML and manifest editor; confirm + dry-run gated Flux reconcile and ArgoCD hard refresh patches.
- **KubeVirt**: VM/VMI table with printable status, vCPU/memory, node, IP and guest OS; confirm + dry-run lifecycle actions for start/stop/restart/pause/unpause/migrate; serial console WebSocket view and local VNC RFB bridge with "Open in System VNC Viewer".
- **Cilium network and service metrics**: when the `cilium.io` API group is present, `ClusterCapabilities::CILIUM_EBPF` starts a bounded read-only scrape of Cilium agent `/metrics` through kube-rs `MetricsProxy` (8 agents max, 5 drop reasons, 4 protocols, 5 destination ports). The dashboard **Network & Service Metrics** panel shows Forwarded, Throughput, Dropped, Drop Rate, Endpoints, Policies, Policy Revision, Connections (conntrack + GC), Map Operations and errors, Map/Program Memory, runtime overhead, Hubble Observed Flows, DNS, HTTP, ICMP, TCP Resets, Lost Events, Top Destination Ports and drop reasons.
- **Cilium Hubble**: `hubble-relay` discovery, vendored `observer.Observer/GetFlows` proto/prost definitions, gRPC streaming over an ephemeral port-forward; Pod inspector **Flows** tab with time/direction/source/destination/proto-port/L7/verdict/drop-reason columns, 5,000-flow buffer and client-side DROPPED filter; leaving the tab cancels the stream and drops the forward.
- **Beyla HTTP and database metrics**: reads OpenTelemetry `http_server_request_duration_seconds` and `db_client_operation_duration_seconds` histograms from Prometheus with service and namespace label fallbacks (`service` / `service_name`; `namespace` / `k8s_namespace_name` / `namespace_name`), surfacing request rate, error rate and p95 latency plus database operation rate and p95 in Application Health and the inspector Telemetry tab.
- **Read-only lock** in Settings > Kubernetes blocks mutating actions; existing mutating paths guard at execution, new API mutations run server-side dry-run and present an action summary confirmation before live execution.

### Local Incident DVR & Instant Live FinOps
- **DVR storage** — per-context SQLite WAL at `{app_data_dir}/kubespark/dvr/{sha256(context)[0..16]}.sqlite` with `resource_versions` temporal intervals, `dvr_events`, `metric_samples` and `recording_gaps`; single dedicated writer thread fed by a bounded 2048-item channel batching 250 items or 1000ms into one transaction; separate read-only pool; noise stripping (managedFields/resourceVersion/lastHeartbeatTime), Secret omission and env value redaction before xxHash64 dedupe and zstd compression; 15s gap detector closes open versions; 60s pruner evicts by retention and disk cap with WAL checkpoint/VACUUM.
- **DVR bar** — 36px collapsible bottom bar: green LIVE pill / amber REPLAY timestamp-offset pill, Pause/Resume, Clear, DVR Paused (Disk Error) status, canvas timeline with hatched sleep gaps, amber Warning ticks and tall red Critical ticks (hover summary, click snaps to tick−5s), Prev/Next incident, Return to Live, redacted Markdown Export Snapshot, and collapse toggle. Scrubbing is throttled to 30Hz with monotonic sequence cancellation; playhead is drawn on the track and as an amber cursor on table sparklines.
- **Time-Travel Mode** — 2px amber viewport border, `· REPLAY HH:MM:SS` title suffix, reconstructed Pods/Nodes/Deployments/StatefulSets/DaemonSets/ReplicaSets/HPAs/Events tables (including deleted resources) and inspector, replay snapshot for Accelerators/Inference resources, and a global read-only safety lock with the exact tooltip `Read-only in Time-Travel Mode. Click 'Return to Live' to act.` (row context menu mutating actions are hidden; backend guards cover every mutation, Exec, Port-Forward, Edit YAML and Create).
- **FinOps Cost Lens** — `⌘$` or toolbar `$` toggle; header burn pill; dynamic DataTable columns: Nodes (Rate, Pricing Tier, Efficiency) and Pods/Namespaces/Workloads (Burn, Waste); GPU Burn/Idle GPU Waste strip in Accelerators/Inference; clickable cost cells open the Reserved/Active/Waste breakdown popover with CPU/RAM/GPU/PVC split, idle GPU waste and 2-hour DVR Peak/P95 right-sizing hint; header pill opens the FinOps Summary Drawer (cluster stats, Top 5 namespaces bars, Top 5 waste workloads with Jump, Orphaned Bound PVCs, Pricing Config, Refresh).
- **Pricing engine** — embedded zstd catalog with AWS/GCP/Azure/GPU-cloud entries; provider detection via providerID/labels; spot label detection; GCP attached GPU rate addition; 35% spot fallback; per-cluster discount; CPU-only 0.65/0.35 and GPU 0.80/0.14/0.06 component split; MIG slice 1/7 weights; time-slicing replicas; requests-based Reserved cost, live-usage Active cost, Waste with idle GPU floor; no-requests live fallback; 730h monthly projection; PVC storage + orphaned bound PVC detection; unallocated node slack reconciliation; bare-metal/Kind Unpriced state with custom fallback unit-rate steppers and AWS simulation preset.
- **Settings sections** — Incident DVR (enable, retention 30m/2h/6h/24h, disk cap 64MB/250MB/1GB) and FinOps & Pricing (weekly catalog refresh, EDP discount presets, fallback CPU/RAM/GPU/PVC rates, presets) with live save and immediate watcher reload.

### Detail Panel (Inspector)
- Tabs: **Summary**, **YAML**, **Logs**, **Telemetry**, plus **Flows** for Pods when Cilium Hubble is available
- **Summary**: Metadata K/V, status badge, age, restarts (pods), compact SVG icon action row (each with a hover tooltip naming the action and what it does), related resource chips
- **YAML**: Live object as YAML (read-only), clean manifest copy/export and Copy as kubectl
- **Logs**: Container selector, follow toggle, structured JSON view, errors-only filter, live tail
- **Telemetry**: Service RED metrics, Beyla database client metrics, direct pod samples and OTel events (scoped to resource)
- **Flows**: Cilium Hubble time, direction, source, destination, protocol and port, L7 details, verdict and drop reason with a Dropped-only filter

### Manifest Editor (Create Resources / Edit YAML / API Catalog)
- gpui-kit `Editor` with `EditorState`
- **YAML syntax highlighting** via `syntect`
- **Line numbers**, code folding, auto-close pairs
- **Smart indentation**: Enter increases indent after keys ending in `:`, block scalars (`|`, `>`), sequence items (`-`)
- **Kubernetes-aware completions**:
  - Keys (root and nested) filtered by prefix
  - `kind` suggestions compatible with current `apiVersion`
  - `apiVersion` recommendations per kind
  - Enum values: Service types, Secret types, restart policies, probe schemes, booleans
  - Scalar list items: `accessModes`, RBAC verbs/resources, Linux capabilities
  - Workload pod specs, Services, Ingress, NetworkPolicy, RBAC, HPA, PDB, PVC/PV, StorageClass
- `Ctrl+Space` reopens completion menu
- Apply with `⌘↵` / `Ctrl+↵`; `Esc` closes (first closes completions, then modal)

### Icon System, Tooltips & Controls
- 75 hand-crafted SVG icons on a 24×24 viewBox with a uniform `stroke-width="2"` and consistent optical weight
- Used across the sidebar, title-bar tabs, panel headers, stat cards, inspector tabs, modal headers, toolbar, DVR bar and primary/secondary buttons; text-glyph icons were replaced app-wide
- Contextual sizes: 12–13px in chips/cards, 14px on text buttons, 15–16px in panel headers, 18px in Settings and modal headers
- Standard buttons, symbol controls, inputs and filter fields use 28px control height (symbol buttons 28×28); sidebar/top-bar controls are 28px.
- Rich tooltips use an explicit bounded width, wrap long descriptions and grow vertically; icon-only controls carry roles and accessibility labels, and tooltip descriptions end with shortcuts when one exists.

### Command Palette
- `Double Shift`, `⌘K` / `Ctrl+K`, or `⌘F` / `Ctrl+F` and `Option+⌘F` / `Ctrl+Alt+F`
- Fuzzy filters: screens, resources, actions, namespaces, contexts
- Shows live result count and `Scope: All`; remembers up to five recent searches as clickable chips; no-results message echoes the query
- `↑/↓` navigate, `↵` run, `Esc` close; list filter is explicitly scoped to the current resource list

### Settings Window (`⌘,` / `Ctrl+,` or KubeSpark > Settings…)
- Dedicated window opened from the app menu / shortcut; native title follows the active tab and reopens on the last-used tab
- Seven topic tabs: **Appearance**, **Kubernetes**, **Observability**, **DVR**, **FinOps**, **Editor**, and **AI & Privacy**; each tab is a centered 520px grouped form with no Done/Save step (changes save immediately). A fixed footer shows auto-save status and Reset to Defaults on every tab.
- Appearance starts with a **System** card that follows macOS/Linux light/dark appearance, followed by the 17-palette visual picker with miniature previews and check mark; **Sidebar** (translucent sidebar, sidebar icons) and **Motion** (Interface animations) groups
- Reset to Defaults uses a destructive two-step confirmation with Cancel and keeps local DVR history
- Collapsible sidebar groups, hidden/reordered sidebar items, sidebar width; Remember Window restores frame, tabs, selection and inspector state
- Editor lists platform-aware keyboard shortcuts and exposes editor preferences; Window includes Remember Window; Reduce Motion and Reduce Transparency are respected. Tabs and controls are keyboard reachable (Tab/Shift+Tab, arrow keys on tabs, Enter/Space) with focus rings, switch/radio semantics and full-row toggle targets
- Auto-refresh interval, watch mode, system namespaces, read-only mode and Kubeconfig & Context summary
- Prometheus/Loki auto-discovery + explicit URL overrides; DVR and FinOps sections as before

## Themes (17 built-in)

| Name | Serialized | Mood |
|------|------------|------|
| Obsidian Dark | `Dark` | Default. Slate-950 OLED surfaces, green accent (`#22C55E`) |
| Alabaster Light | `Light` | Light slate surfaces, same green accent |
| Catppuccin Latte | `CatppuccinLatte` | Soft warm light palette with mauve accent |
| Solarized Light | `SolarizedLight` | Warm cream paper surfaces with teal accent |
| GitHub Light | `GitHubLight` | Crisp white surfaces with Primer blue accent |
| Parchment | `Parchment` | Warm, low-glare paper light with sage-green accent |
| Sage Mist | `SageMist` | Desaturated green-grey light for calm reading |
| High Contrast Light | `HighContrastLight` | Pure white, black text, electric blue accents |
| Tokyo Night | `TokyoNight` | Deep navy, blue accent |
| Catppuccin Mocha | `CatppuccinMocha` | Soft mauve dark palette |
| Dracula | `Dracula` | Purple-tinted dark palette |
| Nord | `Nord` | Arctic blue-grey palette |
| Twilight Slate | `TwilightSlate` | Soft blue-grey dark with gentle contrast |
| Cinder | `Cinder` | Warm dim charcoal with soft amber accents |
| High Contrast | `HighContrast` | Maximum legibility, yellow accent |
| High Contrast Blue | `HighContrastBlue` | Deep navy-black with bright sky accents |
| Ember Contrast | `EmberContrast` | Warm near-black with vivid amber accents |

## Accessibility

- Sufficient contrast ratios (WCAG AA)
- Clear hover/focus states
- Cursor feedback (pointer on clickable)
- Keyboard navigation: `Tab` traversal, `Esc` closes, `↵` activates
- VoiceOver roles and labels on icon-only controls; wrapping tooltips ending in shortcuts
- Full keyboard shortcut coverage: sidebar (`⌃⌘S`), inspector (`⌃⌘I`), create (`⌘N`), namespace (`⇧⌘N`), theme (`⌥⌘T`), search (`⌘F` / `⌥⌘F`), plus tab/split/DVR/Cost Lens
- Custom titlebar, sidebar, footer and inspector chrome dim when the window is inactive; Reduce Motion and Reduce Transparency are respected
- Consistent 2px-stroke SVG icon family at readable sizes across light and dark palettes
- Native macOS traffic lights; custom chrome on Linux/Windows; Linux-friendly Ctrl shortcuts and tooltip labels

## Platform Responsiveness

- Window resizable with minimum 800×600
- Sidebar width persisted (drag divider)
- Detail panel fixed 400px, toggled via selection
- All layouts flex-based, adapt to window size

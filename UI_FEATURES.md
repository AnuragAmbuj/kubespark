# KubeSpark UI Features

## Window Design

KubeSpark uses a custom titlebar for a consistent, theme-aware look across macOS, Linux, and Windows.

### Titlebar (44px height)
- **macOS**: Native traffic lights centered; custom background; 80px leading inset for lights.
- **Linux/Windows**: Custom window chrome with minimize/maximize/close buttons.
- **Toolbar buttons** (symbol-only, 28×28px, with tooltips):
  - Search (Command Palette) — `Double Shift` / `⌘K` / `Ctrl+K`
  - Create (+) — opens Create Resources manifest editor
  - Namespace — cycles `All Namespaces` → specific namespace
  - Refresh — reloads current view
  - Theme — cycles through 17 built-in themes
  - Settings (gear) — opens Settings panel (`⌘,` / `Ctrl+,`)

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

## Design System (Obsidian Dark — default)

### Palette (OLED Slate)
| Token | Hex | Role |
|-------|-----|------|
| App background | `#0F172A` | Window root |
| Panel | `#1E293B` | Sidebar, cards, modals |
| Element | `#334155` | Inputs, buttons, dividers |
| Border | `#475569` | Borders, dividers |
| Accent (green) | `#22C55E` | Primary actions, active states |
| Accent hover | `#16A34A` | Hover on primary |
| Destructive (red) | `#EF4444` | Danger actions |
| Text primary | `#F8FAFC` | Headings, body |
| Text secondary | `#94A3B8` | Labels, placeholders |
| Text muted | `#64748B` | Captions, hints |

### Status Colors
- **Running/Success**: `#22C55E` (green)
- **Pending/Warning**: `#F59E0B` (amber)
- **Failed/Error**: `#EF4444` (red)
- **Completed**: `#89D185` (light green)

### Spacing & Shape
- **Grid**: 4px base (`gap_1`=4, `gap_2`=8, `gap_3`=12, `gap_4`=16)
- **Radii**: 8px (`rounded_md`), 4px (`rounded_sm`), full (`rounded_full`)
- **Titlebar**: 44px
- **Nav row**: 28px
- **Table row**: 34px
- **Content insets**: 20px
- **Sidebar width**: 220px default (persisted, draggable, min 160px, max 420px)
- **Collapsed sidebar**: 52px (icon rail)
- **Detail panel**: 400px

## Layout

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
│  ▸ PDBs              │  │ [≡] [>_] [⇄] [✎] [🗑]  (tools)  │   │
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
- **Groups**: Cluster, Workloads, Network, Config & Storage, Access Control, Cluster
- **Icons**: Bold, family-tinted SVG glyph per resource kind (26 kinds)
- **Collapse rail**: 52px wide, icons only, hover tooltip shows name + description
- **Context picker**: Dropdown at top with connection indicator and a compact provider badge (EKS, GKE, AKS, DOKS, OCI, local K8s, other); menu rows show provider badges with provider/cluster/API-server tooltips and a **Connect cluster…** entry
- **Connect Cluster dialog**: AWS EKS / Google GKE / Azure AKS tabs import clusters to kubeconfig via the installed `aws`, `gcloud` or `az` CLI, or connect any existing kubeconfig path (with `~` expansion); saved path and context persist
- **Footer**: Connection status (colored dot + tooltip), Refresh, Settings — all symbol-only with tooltips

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
- **Cilium Hubble**: `hubble-relay` discovery, vendored `observer.Observer/GetFlows` proto/prost definitions, gRPC streaming over an ephemeral port-forward; Pod inspector **Flows** tab with time/direction/source/destination/proto-port/L7/verdict/drop-reason columns, 5,000-flow buffer and client-side DROPPED filter; leaving the tab cancels the stream and drops the forward.
- **Read-only lock** in Settings > Kubernetes blocks mutating actions; existing mutating paths guard at execution, new API mutations run server-side dry-run and present an action summary confirmation before live execution.

### Local Incident DVR & Instant Live FinOps
- **DVR storage** — per-context SQLite WAL at `{app_data_dir}/kubespark/dvr/{sha256(context)[0..16]}.sqlite` with `resource_versions` temporal intervals, `dvr_events`, `metric_samples` and `recording_gaps`; single dedicated writer thread fed by a bounded 2048-item channel batching 250 items or 1000ms into one transaction; separate read-only pool; noise stripping (managedFields/resourceVersion/lastHeartbeatTime), Secret omission and env value redaction before xxHash64 dedupe and zstd compression; 15s gap detector closes open versions; 60s pruner evicts by retention and disk cap with WAL checkpoint/VACUUM.
- **DVR bar** — 36px collapsible bottom bar: green LIVE pill / amber REPLAY timestamp-offset pill, Pause/Resume, Clear, DVR Paused (Disk Error) status, canvas timeline with hatched sleep gaps, amber Warning ticks and tall red Critical ticks (hover summary, click snaps to tick−5s), Prev/Next incident, Return to Live, redacted Markdown Export Snapshot, and collapse toggle. Scrubbing is throttled to 30Hz with monotonic sequence cancellation; playhead is drawn on the track and as an amber cursor on table sparklines.
- **Time-Travel Mode** — 2px amber viewport border, `· REPLAY HH:MM:SS` title suffix, reconstructed Pods/Nodes/Deployments/StatefulSets/DaemonSets/ReplicaSets/HPAs/Events tables (including deleted resources) and inspector, replay snapshot for Accelerators/Inference resources, and a global read-only safety lock with the exact tooltip `Read-only in Time-Travel Mode. Click 'Return to Live' to act.` (row context menu mutating actions are hidden; backend guards cover every mutation, Exec, Port-Forward, Edit YAML and Create).
- **FinOps Cost Lens** — `⌘$` or toolbar `$` toggle; header burn pill; dynamic DataTable columns: Nodes (Rate, Pricing Tier, Efficiency) and Pods/Namespaces/Workloads (Burn, Waste); GPU Burn/Idle GPU Waste strip in Accelerators/Inference; clickable cost cells open the Reserved/Active/Waste breakdown popover with CPU/RAM/GPU/PVC split, idle GPU waste and 2-hour DVR Peak/P95 right-sizing hint; header pill opens the FinOps Summary Drawer (cluster stats, Top 5 namespaces bars, Top 5 waste workloads with Jump, Orphaned Bound PVCs, Pricing Config, Refresh).
- **Pricing engine** — embedded zstd catalog with AWS/GCP/Azure/GPU-cloud entries; provider detection via providerID/labels; spot label detection; GCP attached GPU rate addition; 35% spot fallback; per-cluster discount; CPU-only 0.65/0.35 and GPU 0.80/0.14/0.06 component split; MIG slice 1/7 weights; time-slicing replicas; requests-based Reserved cost, live-usage Active cost, Waste with idle GPU floor; no-requests live fallback; 730h monthly projection; PVC storage + orphaned bound PVC detection; unallocated node slack reconciliation; bare-metal/Kind Unpriced state with custom fallback unit-rate steppers and AWS simulation preset.
- **Settings sections** — Incident DVR (enable, retention 30m/2h/6h/24h, disk cap 64MB/250MB/1GB) and FinOps & Pricing (weekly catalog refresh, EDP discount presets, fallback CPU/RAM/GPU/PVC rates, presets) with live save and immediate watcher reload.

### Detail Panel (Inspector)
- Four tabs: **Summary**, **YAML**, **Logs**, **Telemetry**
- **Summary**: Metadata K/V, status badge, age, restarts (pods), compact symbol action row (each with a hover tooltip naming the action and what it does)
- **YAML**: Live object as YAML (read-only)
- **Logs**: Container selector, follow toggle, live tail
- **Telemetry**: Service RED metrics, direct pod samples, OTel events (scoped to resource)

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

### Command Palette
- `Double Shift`, `⌘K` / `Ctrl+K`
- Fuzzy filters: screens, actions, namespaces, contexts
- `↑/↓` navigate, `↵` run, `Esc` close

### Settings Panel (`⌘,` / `Ctrl+,`)
- Single scrollable panel with Theme, Sidebar & Window, Kubernetes, Observability, Incident DVR and FinOps & Pricing sections
- Live theme switching (17 themes, including seven light palettes and eye-comfort options), glassmorphism toggles/sliders
- Auto-refresh interval, watch mode, system namespaces, and a read-only Kubeconfig & Context summary with a hint to Connect Cluster
- Prometheus/Loki auto-discovery + explicit URL overrides
- Editor: syntax highlighting, line numbers, YAML validation, word wrap, tab size
- Window: remember state, fullscreen, traffic lights, transparent titlebar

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
- Tooltips on all icon-only controls
- Native macOS traffic lights; custom chrome on Linux/Windows

## Platform Responsiveness

- Window resizable with minimum 800×600
- Sidebar width persisted (drag divider)
- Detail panel fixed 400px, toggled via selection
- All layouts flex-based, adapt to window size

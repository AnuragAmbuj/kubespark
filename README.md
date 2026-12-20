<p align="center">
  <img src="assets/app-icon/png/kubespark-256.png" width="132" alt="KubeSpark logo">
</p>

<h1 align="center">KubeSpark</h1>

<p align="center">
  <strong>A fast, native Kubernetes client for macOS, Linux and Windows.</strong><br>
  Built in Rust with <a href="https://www.gpui.rs/">GPUI</a>, <a href="https://github.com/longbridge/gpui-component">gpui-component</a> and <a href="https://kube.rs/">kube-rs</a>.
</p>

<p align="center">
  <a href="https://github.com/AnuragAmbuj/kubespark/blob/master/LICENSE"><img src="https://img.shields.io/badge/license-MIT-3282F6?style=flat-square" alt="MIT License"></a>
  <img src="https://img.shields.io/badge/platform-macOS%20%7C%20Linux%20%7C%20Windows-334155?style=flat-square" alt="Platforms">
  <img src="https://img.shields.io/badge/Rust-2021%20edition-FF8800?style=flat-square" alt="Rust 2021">
</p>

---

## Overview

**KubeSpark** is a Kubernetes cluster management application designed for day-to-day operations. It gives you a GPU-accelerated native window with instant resource browsing, a live cluster overview, an inspector with YAML and logs, and the admin actions you reach for most — without a browser or a heavyweight dashboard.

- **Native & fast** — rendered by GPUI (the UI framework behind Zed), running on a Tokio async runtime with a kube-rs API layer.
- **Complete resource coverage** — 26 built-in Kubernetes resource kinds plus an API Catalog that discovers every type (including CRDs) the cluster serves.
- **Do, not just view** — create and edit manifests, scale workloads, restart/rollback, exec into containers, port-forward, follow logs, cordon/drain nodes and delete resources.
- **Live cluster & app insight** — health gauges and workload charts, **inline GPU-painted CPU/memory sparklines** in Pod and Node rows with OOM-risk and missing-request alerts, Prometheus RED metrics, Loki/OpenTelemetry events, and direct `/metrics` scrapes from annotated pods.
- **Any cluster, any cloud** — connects through your kubeconfig (KUBECONFIG or a configured path) with provider badges for EKS, GKE, AKS, DOKS, OCI and local contexts, and one-click cloud import via installed `aws`, `gcloud` or `az` CLIs.
- **Keyboard-first** — a command palette (Double Shift, or ⌘K / Ctrl+K) to jump to any screen, namespace or context, plus instant list filtering.
- **Polished by default** — seventeen built-in themes including seven light palettes and eye-comfort options, a collapsible resizable sidebar with a bold, family-tinted icon for every resource kind, symbol-only toolbar and footer controls with descriptive tooltips, native macOS traffic lights centered in a 44px title bar, and app icons for every platform.
- **Planned** — inline terminal sessions (local PTY and interactive Pod exec); see [`.docs/terminal_plan.md`](.docs/terminal_plan.md).

## Screenshots

<p align="center">
  <img src="assets/screenshots/dashboard.png" alt="KubeSpark Cluster Overview dashboard" width="100%">
  <br><em>Cluster Overview — health gauges, recent events and live Top Pods / Node Usage charts from metrics-server</em>
</p>

<p align="center">
  <img src="assets/screenshots/collapsed.png" alt="KubeSpark collapsed sidebar with bold resource icons" width="100%">
  <br><em>Collapsed sidebar — every resource kind keeps its own bold, family-tinted icon</em>
</p>

## Features

### Cluster Overview
- Node, pod, namespace and recent event counts for the selected context.
- **Cluster Health** donut gauges for pod readiness, node readiness, container readiness, stable pods, and cluster CPU/memory against allocatable capacity.
- **Cluster Usage Trend** area chart plotting cluster CPU and memory across recent refreshes, alongside **Top Pods** and **Node Usage** charts with live `metrics-server` data, hover details and formatted tooltips.
- **Application Health** discovers Prometheus and Loki, shows request rate, error rate and p95 latency by service, consumes recent OpenTelemetry-style events, and scrapes annotated pod `/metrics` endpoints through the Kubernetes API proxy.
- Recent cluster events are newest-first and update immediately through the Kubernetes Event watch API.
- Auto-refreshes on the interval configured in Settings (Off / 5s / 15s / 30s / 60s).

### Resource Browser
- **26 built-in kinds** grouped for quick scanning:
  - *Workloads* — Pods, Deployments, StatefulSets, DaemonSets, ReplicaSets, Jobs, CronJobs, HorizontalPodAutoscalers, PodDisruptionBudgets
  - *Network* — Services, Ingresses, NetworkPolicies
  - *Config & Storage* — ConfigMaps, Secrets, PersistentVolumes, PersistentVolumeClaims, StorageClasses
  - *Access Control* — ServiceAccounts, Roles, RoleBindings, ClusterRoles, ClusterRoleBindings
  - *Cluster* — Namespaces, Nodes, Events, CustomResourceDefinitions
- Kubeconfig **context picker** and **namespace picker** (or _All Namespaces_) in the sidebar. Each context shows a compact provider badge (EKS, GKE, AKS, DOKS, OCI, local K8s, other) with a provider/cluster/API-server tooltip.
- **Connect Cluster…** (context menu or Command Palette) lists and imports **AWS EKS**, **Google GKE** and **Azure AKS** clusters by invoking your installed cloud CLI's kubeconfig import, or connects any existing kubeconfig via an explicit path (supports `~`; empty uses `KUBECONFIG` / `~/.kube/config`). Saved kubeconfig path and context are restored on launch; Settings shows the active values.
- **Inline metrics sparklines** in Pod and Node rows come from metrics-server and refresh with the auto-refresh interval. Hovering shows usage, requests, limits and percentages; pods near their memory limit (**OOM risk**, ≥90%) turn red, and pods missing CPU or memory requests show a **No req** pill with details.
- **Resource table** is built on `gpui-component`'s `DataTable` with custom KubeSpark cells. Click a column's sort control to cycle **descending → ascending → default**; focus the table and use **↑/↓/Home/End/PageUp/PageDown** to move selection (the inspector follows the selected row) and **Esc** to clear it. Drag column edges to resize, double-click an edge to fit its content, drag headers to reorder, and keep **Name** pinned left and **Age** pinned right while middle columns scroll horizontally. Sort choice, column widths and order persist in `settings.json` under `resources_table`.
- **Right-click any row** for its actions — Inspect, View Pod Logs, Restart Rollout, Exec Command, Port Forward, Scale Replicas, Rollback Revision, Cordon/Uncordon, Drain, Edit YAML and Delete Resource — reusing the inspector's overlays and confirmations.
- Filter box searches by name, namespace or status and clears when switching resource kinds.
- Scrollable navigation, collapsible icon rail, and a draggable sidebar whose width is persisted.
- A persistent bottom bar uses compact symbols for connection state, **Refresh** and **Settings**, each with a descriptive hover tooltip.
- Every resource kind has its own bold icon, tinted by family; hover any navigation row or collapsed rail icon to see its name and description.

### AI, GPU & Platform Modules
All optional modules are capability-gated from cluster API discovery and degrade silently when CRDs are absent or RBAC denies access. No module shells out to `kubectl`, `helm`, `virtctl` or `hubble`; everything goes through kubeconfig API calls, the Pod/Service metrics proxy and ephemeral port-forwards.
- **Accelerators** — static NVIDIA/AMD/Intel/Habana GPU and MIG allocation discovered from node labels and extended resources (plus `nvidia.com/gpu.replicas` time-slicing); DRA v1/v1beta2/v1beta1 DeviceClass/ResourceSlice/ResourceClaim resolution and pending-claim diagnosis; live **DCGM exporter** scraping through the API proxy with 3s timeouts, circuit breaker backoff and bounded 60-sample history; **Idle GPU detector** flags pods below 5% for 15 minutes. GPU columns are added to Pod/Node tables only when GPU data exists. The **Accelerators** view shows Nodes & Topology, Idle Waste and DRA Claims.
- **Inference** — detects **vLLM, SGLang, Triton, TGI and Ollama** from container images/args/env plus LeaderWorkerSet, InferencePool/InferenceModel/InferenceObjective, KServe and Ray CRDs. Live KV-cache, running/waiting requests and token/request throughput are normalized across vLLM v0/v1, SGLang and Triton metric drift into 60-sample ring buffers; startup tracking reads init-container progress logs (tqdm/% patterns), PVC mounts and image pull events. **Smoke Test** opens an ephemeral port-forward, discovers models with `/v1/models`, runs streaming Chat Completions (SSE TTFT/TPOT) or Embeddings, and tears down the forward when closed.
- **Training** — Kueue ClusterQueue/LocalQueue/Workload quota bars with verbatim `QuotaReserved` reasons and admission checks; Volcano Queue/PodGroup status; logical grouping for PyTorchJob, TrainJob, RayJob/RayCluster, JobSet and Indexed Jobs with rank-0 identification, GPU totals and elaboration; split **Rank Logs** view pins rank-0 and multiplexes at most 16 prioritized failing workers with an error regex filter and 10,000-line capped buffers.
- **Data & Streaming, GitOps, KubeVirt, Hubble** — CloudNativePG cluster/backup health and role badges with dry-run-gated backup/reload actions; Strimzi Kafka/topic ISR health and Valkey/Redis roles; ArgoCD/Flux ownership badges, YAML Drift Guard banner and reconcile/hard-refresh actions with confirmation; KubeVirt VM table with confirm-gated start/stop/restart/pause/unpause/live-migrate subresources, serial console WebSocket stream and local VNC bridge; Cilium Hubble `GetFlows` gRPC over port-forward in an inspector **Flows** tab with client-side DROPPED filter.
- **Read-only mode** — global lock in Settings or `kubernetes.read_only` blocks every mutating action; new API mutations execute server-side `?dryRun=All` before a human-readable confirmation modal.

### Local Incident DVR & Instant Live FinOps
- **Incident DVR (Time-Travel Scrubbing)** — a background Tokio recorder persists resource lifecycle versions, cluster events, 5-second CPU/RAM/GPU/cost telemetry and recording gaps into a per-context embedded SQLite WAL database under `{app_data_dir}/kubespark/dvr/{sha256(context)[0..16]}.sqlite`. Temporal validity intervals `[valid_from_ms, valid_to_ms)` reconstruct deleted pods, warning/critical incident markers and events at any past timestamp. Noise fields (`managedFields`, `resourceVersion`, `conditions[].lastHeartbeatTime`), Secret objects and container `env[].value` entries are never stored. Retention (30m / 2h / 6h / 24h, default 2h), per-context disk cap (default 250 MB) and a 60-second pruner with WAL checkpoint/VACUUM keep storage bounded. Laptop-sleep/network gaps over 15s create hatched gap intervals and close open versions instead of claiming stale state.
- **DVR Timeline Bar** — bottom 36px collapsible bar with LIVE / REPLAY pill, Pause/Resume, Clear, timeline with hatched gaps and amber Warning / tall red Critical ticks (click a tick to snap to `tick_ts - 5s`), Prev/Next incident, Return to Live (Esc / ⌘L) and redacted Markdown **Export Snapshot**. Drag or click anywhere on the track (throttled to 30Hz with stale-query cancellation) or press `[` / `]` to step 10s (Shift+`[` / `]` for 1m). Replay mode adds a 2px amber viewport border, a REPLAY title/pill with offset, a sparkline playhead, reconstructed Pods/Nodes/Events tables and inspector, an Accelerators/Inference replay snapshot, and blocks every mutating action, Exec, Port-Forward and Edit YAML with `Read-only in Time-Travel Mode. Click 'Return to Live' to act.` Clearing history is one click; disk write errors auto-pause with a "DVR Paused (Disk Error)" pill.
- **FinOps ($ Cost Lens)** — press `⌘$` (or click the `$` toolbar button) for a zero-agent cost overlay: a header burn pill (Cluster Burn $/hr and ~$/mo, estimated waste and %), inline **Rate / Pricing Tier / Efficiency** columns on Nodes, **Burn ($/hr | $/mo) / Waste ($/mo)** columns on Pods, Namespaces and workload tables, and GPU Burn / Idle GPU Waste strips in Accelerators and Inference. The embedded zstd pricing catalog (`assets/pricing_catalog.json.zst`, ~1.3 KB, under the 300 KB budget) covers AWS, GCP, Azure and GPU clouds; provider/region/instance/spot resolution follows the deterministic PRD pipeline including GCP attached GPUs, MIG 1g–7g slice weights, time-slicing replicas, 35% spot fallback, cluster EDP discount, PVC storage and node slack reconciliation. Unrecognized local/Kind/on-prem nodes stay **Unpriced (Local/On-Prem)** (never fake AWS prices) until custom fallback unit rates or the "Simulate AWS us-east-1" preset are configured in Settings → FinOps & Pricing.
- **Cost Breakdown & Summary Drawer** — click any `$` cell for a Reserved / Active / Waste popover with CPU + RAM + GPU + PVC split, Idle GPU waste and a right-sizing hint that queries the DVR's 2-hour Peak/P95 samples (e.g. "Requested 0.25 vCPU, Peak 0.01 vCPU (2h DVR)…"). Clicking the header pill opens the FinOps drawer with cluster stats, Top 5 Most Expensive Namespaces bar chart, Top 5 Highest-Waste Workloads with Jump, Orphaned Bound PVCs, pricing config and refresh. Missing metrics-server/DCGM keeps reserved cost accurate and shows `—` for active/waste with an explanatory hint.

### Inspector & Resource Actions
- **Summary / YAML / Logs / Telemetry** tabs; pod logs can follow live output, and Telemetry scopes service RED metrics, direct pod samples and OTel events to the selected resource.
- Context-aware actions: **View Pod Logs**, **Exec Command**, **Port Forward**, **Scale Replicas**, **Edit YAML**, **Delete Resource** (with confirmation). Each renders as a compact symbol button with a hover tooltip naming the action and what it does.
- Deployment actions include **Restart Rollout**, **Scale Replicas** and **Rollback Revision**.
- Node operations: cordon, uncordon and drain with a structured drain report.

### Manifests & API Catalog
- **Create Resources** opens a syntax-highlighted YAML editor pre-filled with a Deployment example, with line numbers, code folding and Kubernetes-aware completions for keys, kinds, API versions, enum values and list items. Completions appear as you type (Ctrl+Space reopens them). Paste any manifest(s) — multi-document YAML is split, validated and applied document by document, with API server errors shown inline. Apply with ⌘↵ / Ctrl+↵.
- **Edit YAML** round-trips any resource through the editor.
- **API Catalog** uses Kubernetes discovery to list every API type the cluster exposes (core, groups and CRDs), lets you drill into objects across all namespaces, filter them, and edit their manifests.

### Command Palette & Themes
- **Search palette** (double-tap Shift, or ⌘K / Ctrl+K) fuzzy-filters screens, actions, namespaces and contexts; navigate with ↑/↓, open with ↵, close with Esc.
- **17 built-in themes**: Obsidian Dark (default, slate + green accent); light palettes (Alabaster Light, Parchment, Sage Mist, Catppuccin Latte, Solarized Light, GitHub Light, High Contrast Light); dark palettes (Tokyo Night, Catppuccin Mocha, Dracula, Nord, Twilight Slate, Cinder, High Contrast, High Contrast Blue, Ember Contrast). Switch from Settings or the toolbar theme button.
- **Settings panel** (⌘, / Ctrl+,): theme picker, translucent sidebar, sidebar icons, show system namespaces, auto-refresh interval, telemetry discovery/direct scraping and telemetry refresh interval; changes save automatically and **Reset to Defaults** restores everything.

## Getting Started

### Prerequisites
- **Rust** 1.70+ (2021 edition) and Cargo.
- **kubectl** configured with access to a cluster, or a valid kubeconfig at `~/.kube/config` (or set a custom path in Connect Cluster / `settings.json`).
- Network access to the Kubernetes API server and RBAC permissions for the resources/actions you use.
- Optional for cloud import: **AWS CLI** (`aws`), **Google Cloud SDK** (`gcloud`) or **Azure CLI** (`az`), authenticated for the clusters you want to add. Existing local/cloud kubeconfigs work without these CLIs.
- Optional: **metrics-server** for CPU/memory metrics, **Prometheus** for service RED metrics, and **Loki** for OpenTelemetry/log event consumption.

### Build & run with the launchers
The launcher scripts build a complete native application bundle with the KubeSpark icon and platform metadata, then run it. All launchers support `--no-run` (Windows: `-NoRun`) to package without launching.

**macOS** — produces `dist/macos/<mode>/KubeSpark.app` (Info.plist, Apple HIG `AppIcon.icns`, PkgInfo, ad-hoc signed):

```bash
./run-app-mac.sh debug            # build debug and launch
./run-app-mac.sh release          # build release and launch
./run-app-mac.sh release --open   # launch through LaunchServices
```

**Linux** — stages `dist/linux/<mode>/KubeSpark` with the binary, `.desktop` entry and hicolor/scalable icons:

```bash
./run-app-linux.sh debug
./run-app-linux.sh release
```

Install the required system libraries first — see **[INSTALL.md](INSTALL.md)** (Ubuntu/Debian, Fedora/RHEL and Arch commands).

**Windows** — produces `dist\windows\<mode>\KubeSpark\KubeSpark.exe` with the icon and version metadata embedded via `build.rs`:

```powershell
.\run-app-windows.ps1 debug
.\run-app-windows.ps1 release
# or from Command Prompt:
run-app-windows.cmd debug
```

### Plain Cargo

```bash
cargo build
cargo run
cargo build --release
```

## Configuration

KubeSpark reads your kubeconfig (`~/.kube/config` or `KUBECONFIG` when set, or a custom path saved in `settings.json` / entered through **Connect Cluster…**) and lets you switch contexts from the sidebar. Cloud clusters imported with **Connect Cluster…** add native exec credential entries to that kubeconfig; the selected context and kubeconfig path are remembered across launches.

Settings are stored as JSON at `<config_dir>/kubespark/settings.json`. Telemetry backends are discovered from cluster Services by default; set `observability.prometheus_url` or `observability.loki_url` to use an explicit reachable URL instead. DVR retention/disk cap live under `dvr` (`enabled`, `retention_minutes`, `disk_cap_mb`) and FinOps pricing under `finops` (`discount_pct`, `fallback_vcpu_hr`, `fallback_gib_hr`, `fallback_gpu_hr`, `fallback_gpu_model_rates`, `storage_rate_per_gib_mo`, `catalog_refresh_enabled`, `catalog_last_checked_ms`). DVR data is stored per context at `<data_dir>/kubespark/dvr/{sha256(context)[0..16]}.sqlite` (WAL mode); snapshots export to `dvr/exports/`:

| Platform | Path |
|---|---|
| macOS | `~/Library/Application Support/kubespark/settings.json` |
| Linux | `~/.config/kubespark/settings.json` |
| Windows | `%APPDATA%\kubespark\settings.json` |

### Keyboard shortcuts

| Action | macOS | Linux / Windows |
|---|---|---|
| Command palette / search | `Double Shift` or `⌘K` | `Double Shift` or `Ctrl+K` |
| Settings | `⌘,` | `Ctrl+,` |
| Quit | `⌘Q` | `Ctrl+Q` |
| Apply manifest | `⌘↵` | `Ctrl+↵` |
| Show YAML completions | `Ctrl+Space` | `Ctrl+Space` |
| Palette move / open | `↑` `↓` / `↵` | `↑` `↓` / `↵` |
| Close palette, dialog or editor | `Esc` | `Esc` |
| Toggle Cost Lens | `⌘$` / `⌘⇧4` | `Ctrl+$` / `Ctrl+⇧4` |
| DVR step back / forward 10s | `[` / `]` | `[` / `]` |
| DVR step back / forward 1m | `Shift+[` / `Shift+]` | `Shift+[` / `Shift+]` |
| DVR return to live | `Esc` or `⌘L` | `Esc` or `Ctrl+L` |

See [SETTINGS.md](SETTINGS.md) for the full settings schema and defaults.

## App Icon

The app icons are generated from the KubeSpark vector logo in [`assets/app-icon/`](assets/app-icon/):

- `kubespark-logo.svg` — supplied logo lockup (mark, wordmark and subtitle).
- `kubespark-macos.svg` — macOS icon following Apple's HIG icon grid (824 × 824 rounded square on a 1024 × 1024 canvas, soft shadow, mark-only).
- `kubespark.svg` — square, full-bleed mark for Linux and Windows.
- Generated: `AppIcon.icns`, `kubespark.ico` (16–256 px) and `png/kubespark-*.png` (16–1024 px).

Regenerate after editing the SVG sources:

```bash
./scripts/generate-app-icons.sh   # requires rsvg-convert, iconutil (macOS), python3
```

## Development

```bash
cargo fmt --check
cargo clippy --all-targets

# Unit tests
cargo test

# All targets
cargo test --all-targets

# Live-cluster integration tests (needs a reachable cluster)
KUBESPARK_LIVE_TESTS=1 cargo test --test integration_live_cluster -- --test-threads=1
```

An optional `driver` feature enables scripted UI verification against the running app:

```bash
GPUI_KIT_DRIVER=stdin GPUI_KIT_DRIVER_SIZE=1400x900 cargo run --features driver
```

### Project structure

```text
src/
├── main.rs              # GPUI bootstrap, window options, actions, keybindings
├── app.rs               # root app state, overlays, title bar, actions
├── theme.rs             # theme colors and component-theme sync
├── ui/                  # sidebar, dashboard, resource list, inspector, logs, glass, icons
├── kubernetes/          # kube-rs client, admin operations, resource model
├── core/                # capability registry, metrics proxy, ring buffer, port-forward guard, Incident DVR (SQLite WAL)
├── modules/             # GPU/DRA/DCGM, inference, training, extensions, FinOps engine + pricing
└── settings/            # settings schema, JSON manager, settings UI
assets/
├── app-icon/            # SVG logo sources + .icns, .ico, PNG icon set
├── icons/               # embedded SVG UI icons
├── pricing_catalog.json.zst  # embedded FinOps list-price catalog
└── screenshots/         # README screenshots
packaging/linux/         # desktop entry
scripts/                 # icon generation
tests/                   # live-cluster integration tests
```

## License

MIT

## Resources

- [GPUI Framework](https://www.gpui.rs/)
- [gpui-component](https://github.com/longbridge/gpui-component)
- [Zed Editor](https://github.com/zed-industries/zed)
- [kube-rs Documentation](https://docs.rs/kube/latest/kube/)
- [Kubernetes API Reference](https://kubernetes.io/docs/reference/kubernetes-api/)

## Acknowledgments

- Zed team for the GPUI framework
- kube-rs contributors for the Rust Kubernetes client
- The Kubernetes community

---

**Status**: Active Development | **Version**: 0.1.0 | **Language**: Rust
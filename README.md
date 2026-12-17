<p align="center">
  <img src="assets/app-icon/png/kubespark-256.png" width="132" alt="KubeSpark logo">
</p>

<h1 align="center">KubeSpark</h1>

<p align="center">
  <strong>A fast, native Kubernetes client for macOS, Linux and Windows.</strong><br>
  Built in Rust with <a href="https://www.gpui.rs/">GPUI</a>, <a href="https://github.com/longbridge/gpui-component">gpui-component</a> and <a href="https://kube.rs/">kube-rs</a>.
</p>

<p align="center">
  <a href="https://anuragambuj.github.io/kubespark/"><img src="https://img.shields.io/badge/docs-GitHub%20Pages-22C55E?style=flat-square" alt="Documentation"></a>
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
- **Keyboard-first** — a command palette (⌘K / Ctrl+K) to jump to any screen, namespace or context, plus instant list filtering.
- **Polished by default** — seven built-in themes, a collapsible resizable sidebar, native macOS traffic lights centered in a 44px title bar, and app icons for every platform.

**Full documentation website:** <https://anuragambuj.github.io/kubespark/> (source in [`docs/`](docs/))

## Screenshots

<p align="center">
  <img src="assets/screenshots/dashboard.png" alt="KubeSpark Cluster Overview dashboard" width="100%">
  <br><em>Cluster Overview — counts, activity, recent events, Top Pods and Top Nodes by CPU from metrics-server</em>
</p>

| | |
|---|---|
| ![Pods list](assets/screenshots/pods.png) **Pods** — workloads across namespaces with status, restarts and age | ![Filtered pods](assets/screenshots/pods-filter.png) **Filter** — instant client-side search by name, namespace or status |
| ![Pod inspector](assets/screenshots/pod-detail.png) **Inspector** — Summary, YAML and Logs tabs with pod actions | ![Deployments](assets/screenshots/deployments.png) **Deployments** — workloads view |
| ![Deployment inspector](assets/screenshots/deployment-detail.png) **Deployment actions** — Restart Rollout, Scale Replicas, Rollback Revision | ![Services](assets/screenshots/services.png) **Services** — network resources |
| ![Exec dialog](assets/screenshots/exec.png) **Exec Command** — run a command in a container and capture output | ![Port forward](assets/screenshots/port-forward.png) **Port Forward** — bind a local port through the API server |
| ![API Catalog types](assets/screenshots/api-catalog.png) **API Catalog** — every API type reported by the server, including CRDs | ![API Catalog objects](assets/screenshots/catalog-objects.png) **Catalog objects** — browse and filter objects of any type |
| ![Command palette](assets/screenshots/command-palette.png) **Command Palette** — jump to screens, namespaces and contexts (⌘K) | ![Manifest editor](assets/screenshots/manifest-editor.png) **Create Resources** — apply single or multi-document YAML with validation |
| ![Settings panel](assets/screenshots/settings.png) **Settings** — themes, sidebar options and Kubernetes preferences | ![Collapsed sidebar](assets/screenshots/collapsed.png) **Collapsed sidebar** — compact icon rail preserves quick navigation |

## Features

### Cluster Overview
- Node readiness, pod counts, namespaces and recent event summary for the selected context.
- **Top Pods by CPU** and **Top Nodes by CPU** with CPU/memory values when `metrics-server` is available.
- Auto-refreshes on the interval configured in Settings (Off / 5s / 15s / 30s / 60s).

### Resource Browser
- **26 built-in kinds** grouped for quick scanning:
  - *Workloads* — Pods, Deployments, StatefulSets, DaemonSets, ReplicaSets, Jobs, CronJobs, HorizontalPodAutoscalers, PodDisruptionBudgets
  - *Network* — Services, Ingresses, NetworkPolicies
  - *Config & Storage* — ConfigMaps, Secrets, PersistentVolumes, PersistentVolumeClaims, StorageClasses
  - *Access Control* — ServiceAccounts, Roles, RoleBindings, ClusterRoles, ClusterRoleBindings
  - *Cluster* — Namespaces, Nodes, Events, CustomResourceDefinitions
- Kubeconfig **context picker** and **namespace picker** (or _All Namespaces_) in the sidebar.
- Filter box searches by name, namespace or status and clears when switching resource kinds.
- Scrollable navigation, collapsible icon rail, and a draggable sidebar whose width is persisted.

### Inspector & Resource Actions
- **Summary / YAML / Logs** tabs; pod logs can follow live output.
- Context-aware actions: **View Pod Logs**, **Exec Command**, **Port Forward**, **Scale Replicas**, **Edit YAML**, **Delete Resource** (with confirmation).
- Deployment actions include **Restart Rollout**, **Scale Replicas** and **Rollback Revision**.
- Node operations: cordon, uncordon and drain with a structured drain report.

### Manifests & API Catalog
- **Create Resources** opens a YAML editor pre-filled with a Deployment example. Paste any manifest(s) — multi-document YAML is split, validated and applied document by document, with API server errors shown inline. Apply with ⌘↵ / Ctrl+↵.
- **Edit YAML** round-trips any resource through the editor.
- **API Catalog** uses Kubernetes discovery to list every API type the cluster exposes (core, groups and CRDs), lets you drill into objects across all namespaces, filter them, and edit their manifests.

### Command Palette & Themes
- **Search palette** (⌘K / Ctrl+K) fuzzy-filters screens, actions, namespaces and contexts; navigate with ↑/↓, open with ↵, close with Esc.
- **7 built-in themes**: Obsidian Dark (default, slate + green accent), Alabaster Light, Tokyo Night, Catppuccin Mocha, Dracula, Nord, High Contrast. Switch from Settings or the toolbar theme button.
- **Settings panel** (⌘, / Ctrl+,): theme picker, translucent sidebar, sidebar icons, show system namespaces, auto-refresh interval; changes save automatically and **Reset to Defaults** restores everything.

## Getting Started

### Prerequisites
- **Rust** 1.70+ (2021 edition) and Cargo.
- **kubectl** configured with access to a cluster, or a valid kubeconfig at `~/.kube/config`.
- Network access to the Kubernetes API server and RBAC permissions for the resources/actions you use.
- Optional: **metrics-server** in the cluster for CPU/memory metrics.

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

Install the required system libraries first — see **[INSTALL.md](INSTALL.md)** or the [installation guide](https://anuragambuj.github.io/kubespark/installation.html) (Ubuntu/Debian, Fedora/RHEL and Arch commands).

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

KubeSpark reads your default kubeconfig (`~/.kube/config`, or `KUBECONFIG` when set) and lets you switch contexts from the sidebar.

Settings are stored as JSON at `<config_dir>/kubespark/settings.json`:

| Platform | Path |
|---|---|
| macOS | `~/Library/Application Support/kubespark/settings.json` |
| Linux | `~/.config/kubespark/settings.json` |
| Windows | `%APPDATA%\kubespark\settings.json` |

### Keyboard shortcuts

| Action | macOS | Linux / Windows |
|---|---|---|
| Command palette / search | `⌘K` | `Ctrl+K` |
| Settings | `⌘,` | `Ctrl+,` |
| Quit | `⌘Q` | `Ctrl+Q` |
| Apply manifest | `⌘↵` | `Ctrl+↵` |
| Palette move / open | `↑` `↓` / `↵` | `↑` `↓` / `↵` |
| Close palette, dialog or editor | `Esc` | `Esc` |

See the [configuration reference](https://anuragambuj.github.io/kubespark/configuration.html) for the full settings schema and defaults.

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
└── settings/            # settings schema, JSON manager, settings UI
assets/
├── app-icon/            # SVG logo sources + .icns, .ico, PNG icon set
├── icons/               # embedded SVG UI icons
└── screenshots/         # README screenshots
docs/                    # GitHub Pages documentation site
packaging/linux/         # desktop entry
scripts/                 # icon generation
tests/                   # live-cluster integration tests
```

### Documentation site

The product website and detailed guides live in [`docs/`](docs/) and are deployed to GitHub Pages by [`.github/workflows/pages.yml`](.github/workflows/pages.yml):

- [Home](https://anuragambuj.github.io/kubespark/)
- [Features](https://anuragambuj.github.io/kubespark/features.html)
- [Installation](https://anuragambuj.github.io/kubespark/installation.html)
- [Configuration](https://anuragambuj.github.io/kubespark/configuration.html)
- [Architecture](https://anuragambuj.github.io/kubespark/architecture.html)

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
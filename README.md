# Kubespark - Kubernetes GUI Client

<p align="center">
  <img src="assets/app-icon/png/kubespark-256.png" width="120" alt="KubeSpark app icon">
</p>

A modern, sleek Kubernetes UI.

### Overview

Kubespark is a Kubernetes cluster management application that provides a beautiful, performant interface for interacting with Kubernetes resources. Built using:

- **GPUI Framework**: The high-performance GPU-accelerated UI framework from Zed
- **gpui-component**: Community components for GPUI
- **kube-rs**: Native Rust Kubernetes client library
- **Tokio**: Async runtime for handling concurrent operations

### Screenshots

<div align="center">
  <img src="assets/screenshots/overview.png" alt="KubeSpark Overview" width="100%" />
  <p><em>Cluster Overview showing Nodes and System Status</em></p>
</div>
<br/>
<div align="center">
  <img src="assets/screenshots/podslist.png" alt="KubeSpark Pods List" width="100%" />
  <p><em>Workloads View - Pods List</em></p>
</div>

### Getting Started

#### Prerequisites

- Rust 1.70+ (2021 edition)
- kubectl configured with access to a Kubernetes cluster
- macOS, Linux or Windows (Windows packaging is best effort)

#### Building and running

The launcher scripts build a complete application bundle with the KubeSpark
icon and platform metadata, then run it.

macOS:

```bash
./run-app-mac.sh debug      # build debug and run
./run-app-mac.sh release    # build release and run
# Bundle: dist/macos/<mode>/KubeSpark.app
```

Linux:

```bash
./run-app-linux.sh debug
./run-app-linux.sh release
# Staged app: dist/linux/<mode>/KubeSpark
```

Windows (PowerShell; the `.cmd` wrapper is provided for Command Prompt):

```powershell
.\run-app-windows.ps1 debug
.\run-app-windows.ps1 release
# Staged app: dist\windows\<mode>\KubeSpark\KubeSpark.exe
```

All launchers accept `--no-run` (Windows: `-NoRun`) to package without
launching. The macOS script also accepts `--open` to launch through
LaunchServices.

Plain Cargo still works too:

```bash
cargo build
cargo run
cargo build --release
```

The app icon sources and generated `.icns`, `.ico` and Linux PNGs live in
`assets/app-icon/`; regenerate them with `scripts/generate-app-icons.sh`.

#### Configuration

KubeSpark uses your default kubeconfig file (`~/.kube/config`) to connect to clusters. Ensure you have:

1. A valid kubeconfig file
2. Network access to your Kubernetes API server
3. Proper RBAC permissions for listing resources

### License

MIT

### Resources

- [GPUI Framework](https://www.gpui.rs/)
- [GPUI Components](https://github.com/longbridge/gpui-component)
- [Zed Editor](https://github.com/zed-industries/zed)
- [kube-rs Documentation](https://docs.rs/kube/latest/kube/)
- [Kubernetes API Reference](https://kubernetes.io/docs/reference/kubernetes-api/)

### Acknowledgments

- Zed team for the amazing GPUI framework
- kube-rs contributors for the Rust Kubernetes client
- Kubernetes community

---

**Status**: Active Development | **Version**: 0.1.0 | **Language**: Rust

# Kubespark - Kubernetes GUI Client

A modern, sleek Kubernetes UI.

### Overview

Kubespark is a Kubernetes cluster management application that provides a beautiful, performant interface for interacting with Kubernetes resources. Built using:

- **GPUI Framework**: The high-performance GPU-accelerated UI framework from Zed
- **gpui-component**: Community components for GPUI
- **kube-rs**: Native Rust Kubernetes client library
- **Tokio**: Async runtime for handling concurrent operations

### Screenshots

<div align="center">
  <img src="assets/screenshots/overview.png" alt="KubeSpark cluster overview" width="100%" />
  <p><em>Cluster overview with health, namespace and workload metrics</em></p>
</div>
<br/>
<div align="center">
  <img src="assets/screenshots/podslist.png" alt="KubeSpark pod list" width="100%" />
  <p><em>Resource browser with filtering, live status and inline usage</em></p>
</div>

### Getting Started

#### Prerequisites

- Rust 1.70+ (2021 edition)
- kubectl configured with access to a Kubernetes cluster
- Linux and macOS
- Windows (even with WSL/WSL2) is not supported, and will not be supported in the future

#### Building

```bash
# Install dependencies (this will take a while for first build)
cargo build

# Run the application
cargo run

# Build optimized release version
cargo build --release
```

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

**Status**: Active development · **Version**: 0.1.0 · **Language**: Rust
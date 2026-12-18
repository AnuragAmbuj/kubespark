# Getting Started

## Prerequisites

Before trying to build KubeSpark, ensure you have the following installed:

1. **Rust Toolchain**: You need the latest stable Rust (1.70+).
   ```bash
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```

2. **Kubernetes Environment**:
   - `kubectl` installed.
   - A valid `~/.kube/config` file (or `KUBECONFIG` env var).
   - Access to at least one cluster (local like Minikube, Kind, Docker Desktop, or remote).

3. **System Dependencies (Linux)**:
   ```bash
   # Ubuntu / Debian
   sudo apt-get update && sudo apt-get install -y \
     libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev libvulkan-dev \
     libwayland-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
     libfontconfig1-dev libssl-dev pkg-config

   # Fedora / RHEL
   sudo dnf install -y libxcb-devel libxkbcommon-devel libxkbcommon-x11-devel \
     vulkan-devel wayland-devel fontconfig-devel openssl-devel pkg-config

   # Arch Linux
   sudo pacman -S libxcb libxkbcommon libxkbcommon-x11 vulkan-icd-loader \
     wayland fontconfig openssl pkg-config
   ```
   *(macOS requires Xcode Command Line Tools; Windows requires MSVC toolchain.)*

## Installation

### Using the launchers (recommended — produces native bundles with icons)

```bash
git clone https://github.com/AnuragAmbuj/kubespark.git
cd kubespark

# macOS → dist/macos/<mode>/KubeSpark.app
./run-app-mac.sh release

# Linux → dist/linux/<mode>/KubeSpark
./run-app-linux.sh release

# Windows → dist\windows\<mode>\KubeSpark\KubeSpark.exe
.\run-app-windows.ps1 release
```
All launchers support `--no-run` (Windows: `-NoRun`) to package without launching.

### Plain Cargo

```bash
cargo build --release
cargo run --release
```

## Running the Application

```bash
cargo run
```

### Logging
KubeSpark uses `env_logger`. For detailed logs:

```bash
RUST_LOG=info cargo run
# or
RUST_LOG=debug cargo run
```

## Troubleshooting

**"Reactor not running" Panic**
Ensure `src/main.rs` initializes the Tokio runtime before `Application::new()`.

**Linker errors on Linux**
Install the system libraries listed above — missing `libxcb`, `libxkbcommon` or `libvulkan` are the usual cause.

**Kubernetes connection issues**
```bash
kubectl cluster-info
kubectl get pods --all-namespaces
RUST_LOG=debug cargo run
```

**Display / rendering issues (Linux)**
KubeSpark renders with Vulkan. Install `mesa-vulkan-drivers` for Intel/AMD or the proprietary NVIDIA driver.

**Settings not persisting**
Check that the settings directory is writable and `settings.json` is valid JSON — see [Configuration](configuration.html#settings-file) for paths. Delete the file to regenerate defaults.

# Installation Instructions

## Homebrew (macOS & Linux)

Install via the [`AnuragAmbuj/homebrew-tap`](https://github.com/AnuragAmbuj/homebrew-tap) tap:

```bash
# macOS (KubeSpark.app)
brew install --cask anuragambuj/tap/kubespark

# Linux (kubespark)
brew install anuragambuj/tap/kubespark
```

## macOS first launch (not notarized)

Public macOS builds are ad-hoc signed and **not notarized by Apple**, so Gatekeeper may block the first launch. Do one of the following:

1. Open KubeSpark once, then approve it in **System Settings → Privacy & Security → Open Anyway** and confirm.
2. Clear the quarantine flag and launch from Terminal:

```bash
xattr -dr com.apple.quarantine /Applications/KubeSpark.app
open /Applications/KubeSpark.app
```

The public release does not install a signing certificate or bypass Gatekeeper automatically. On Linux, install the runtime libraries listed under System Dependencies if launching KubeSpark.

## System Dependencies

KubeSpark requires certain system libraries to build and run. Install them based on your operating system:

### Ubuntu/Debian
```bash
sudo apt-get update && sudo apt-get install -y \
    libxcb1-dev \
    libxkbcommon-dev \
    libxkbcommon-x11-dev \
    libvulkan-dev \
    libwayland-dev \
    libxcb-render0-dev \
    libxcb-shape0-dev \
    libxcb-xfixes0-dev \
    libfontconfig1-dev \
    libssl-dev \
    pkg-config
```

### Fedora/RHEL
```bash
sudo dnf install -y \
    libxcb-devel \
    libxkbcommon-devel \
    libxkbcommon-x11-devel \
    vulkan-devel \
    wayland-devel \
    fontconfig-devel \
    openssl-devel \
    pkg-config
```

### Arch Linux
```bash
sudo pacman -S \
    libxcb \
    libxkbcommon \
    libxkbcommon-x11 \
    vulkan-icd-loader \
    wayland \
    fontconfig \
    openssl \
    pkg-config
```

## Building & Running

### Using the launchers (recommended — produces native bundles with icons)

```bash
git clone https://github.com/AnuragAmbuj/kubespark.git
cd kubespark

# macOS → dist/macos/<mode>/KubeSpark.app
./run-app-mac.sh release

# Linux → dist/linux/<mode>/KubeSpark
./run-app-linux.sh release

# Windows → dist\\windows\\<mode>\\KubeSpark\\KubeSpark.exe
.\\run-app-windows.ps1 release
```
All launchers support `--no-run` (Windows: `-NoRun`) to package without launching.

### Plain Cargo

```bash
# Build the project
cargo build --release

# Run the application
cargo run --release
```

## Running

Make sure you have:
1. A valid kubeconfig file at `~/.kube/config` (or `KUBECONFIG` env var)
2. Access to a Kubernetes cluster
3. Proper RBAC permissions to list resources

Then simply run:
```bash
./target/release/kubespark
```

Or during development:
```bash
cargo run
```

## Troubleshooting

### Linker Errors
If you see errors about missing libraries like `libxcb`, `libxkbcommon`, etc., make sure you've installed all the system dependencies listed above.

### Kubernetes Connection Issues
- Verify your kubeconfig: `kubectl cluster-info`
- Test cluster access: `kubectl get pods --all-namespaces`
- Check logs: `RUST_LOG=debug cargo run`

### Display Issues
KubeSpark uses GPU acceleration via Vulkan. If you encounter display issues:
- Ensure Vulkan drivers are installed
- For Intel: `sudo apt-get install mesa-vulkan-drivers`
- For NVIDIA: Install proprietary NVIDIA drivers
- For AMD: `sudo apt-get install mesa-vulkan-drivers`

### Settings not persisting
Check that the settings directory is writable and `settings.json` is valid JSON — see [SETTINGS.md](SETTINGS.md) for paths. Delete the file to regenerate defaults.
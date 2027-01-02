<p align="center">
  <img src="assets/app-icon/png/kubespark-256.png" width="128" alt="KubeSpark logo">
</p>

<h1 align="center">KubeSpark</h1>

<p align="center"><strong>A fast, native Kubernetes desktop client with local Incident DVR, live FinOps Cost Lens and GPU/AI workflows.</strong> Zero agents in your cluster.</p>

<p align="center">
  <a href="https://anuragambuj.github.io/kubespark/">Website &amp; Docs</a> ·
  <a href="https://github.com/AnuragAmbuj/kubespark/releases/tag/v0.2.0-alpha.1">Download v0.2.0-alpha.1</a> ·
  <a href="https://github.com/AnuragAmbuj/homebrew-tap">Homebrew Tap</a>
</p>

<p align="center">
  <img src="assets/screenshots/dashboard.png" alt="KubeSpark cluster overview with health gauges, usage trend and local Incident DVR timeline" width="100%">
</p>

> **Latest alpha release: [v0.2.0-alpha.1](https://github.com/AnuragAmbuj/kubespark/releases/tag/v0.2.0-alpha.1)** &mdash; **Quiet Instrument v0.2** redesign: dual-mode **Quiet Obsidian** (Dark) and **Alabaster Paper** (Light) mineral palettes, WCAG AA `>= 4.5:1` across all 17 themes, zero dotted chips, neutral `1px` hairlines, compact linear Dashboard capacity bars, horizontally scrollable titlebar tabs, updated Page 28 overlay modals, 7-tab Settings with **AI & Privacy**, multi-monitor window restoration (`#12`), and new local-first modules for CI/CD, Observability Hub (loopback OTLP), AgentOps, Data Pipelines & MLOps, LLMOps, Inline AI, and Local Plugins (`#21`).

## Highlights

- **Local Incident DVR and time travel** &mdash; records cluster state, events and telemetry per context, with incident markers, redacted snapshots and a Time-Travel lock on mutations. Secrets and container env values are never recorded.
- **Instant FinOps Cost Lens** &mdash; live hourly and monthly burn, efficiency and waste across nodes, pods, namespaces and workloads, with GPU waste, right-sizing hints and honest local pricing.
- **GPU, AI and training operations** &mdash; accelerators and DRA, DCGM telemetry, vLLM/SGLang/Triton/TGI/Ollama discovery, smoke tests, Kueue/Volcano queues and grouped training rank logs.
- **Cloud-native platforms without extra tools** &mdash; CloudNativePG, Strimzi Kafka, Valkey/Redis, ArgoCD and Flux drift checks, KubeVirt consoles, Cilium network and service metrics, Cilium Hubble flows and L7 counters, and Beyla HTTP and database latency when the cluster supports them.
- **macOS-native workspace polish** &mdash; dedicated tabbed Settings window with System appearance, collapsible/reorderable sidebar sections, multi-select bulk actions, complete keyboard shortcuts, VoiceOver labels, inactive chrome dimming and sidebar-only translucency.
- **Connected observability** &mdash; automatic Prometheus and Loki discovery, RED service metrics, direct pod metrics, Cilium agent metrics through the Kubernetes API proxy, and OpenTelemetry-style events.
- **Focused desktop workspace** &mdash; workspace tabs in the title bar, split panes, a visual theme picker with miniature previews of all 17 palettes, and a custom 75-icon SVG family across every surface.
- **Safe, local and zero-agent** &mdash; direct Kubernetes APIs, temporary localhost port-forwards, read-only mode, dry-run validation, confirmations and no cluster-side components. Works with any kubeconfig.

## Platform support

- **macOS** &mdash; Apple silicon and Intel releases. Public builds are ad-hoc signed and **not notarized by Apple**; see [Running on macOS](#running-on-macos-not-notarized).
- **Linux** &mdash; x86_64 and arm64 releases.
- **Windows** &mdash; build from source with the included launcher.
- Optional integrations appear when available: metrics-server, Prometheus, Loki, DCGM Exporter and GPU device plugins.

## Install

**Homebrew (macOS & Linux):**

```sh
# macOS (KubeSpark.app)
brew install --cask anuragambuj/tap/kubespark

# Linux (kubespark)
brew install anuragambuj/tap/kubespark
```

Or download [v0.2.0-alpha.1](https://github.com/AnuragAmbuj/kubespark/releases/tag/v0.2.0-alpha.1) directly for **macOS** (Apple silicon & Intel), or [v0.1.3-alpha.1](https://github.com/AnuragAmbuj/kubespark/releases/tag/v0.1.3-alpha.1) for **Linux** (`x86_64` & `arm64`).

### Running on macOS (not notarized)

KubeSpark is ad-hoc signed and **not notarized by Apple**, so macOS Gatekeeper may block the first launch. Clear the quarantine flag before opening, or open KubeSpark once and approve it in **System Settings → Privacy & Security → Open Anyway**:

```sh
xattr -dr com.apple.quarantine /Applications/KubeSpark.app
open /Applications/KubeSpark.app
```

The public release does not install a signing certificate or bypass Gatekeeper automatically. See the [installation guide](https://anuragambuj.github.io/kubespark/installation.html) for full macOS, Linux, source-build and troubleshooting steps.

## Documentation

Full guides live at [anuragambuj.github.io/kubespark](https://anuragambuj.github.io/kubespark/) in English, [हिन्दी](https://anuragambuj.github.io/kubespark/hi/) and [ಕನ್ನಡ](https://anuragambuj.github.io/kubespark/kn/):

- [Installation guide](https://anuragambuj.github.io/kubespark/installation.html)
- [Feature guide](https://anuragambuj.github.io/kubespark/features.html)
- [Configuration guide](https://anuragambuj.github.io/kubespark/configuration.html)
- [Architecture and design](https://anuragambuj.github.io/kubespark/architecture.html)
- [Releases](https://github.com/AnuragAmbuj/kubespark/releases) · [Latest alpha](https://github.com/AnuragAmbuj/kubespark/releases/tag/v0.2.0-alpha.1) · [Homebrew tap](https://github.com/AnuragAmbuj/homebrew-tap)

## License

KubeSpark is open source under the MIT License.
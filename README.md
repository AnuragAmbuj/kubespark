<p align="center">
  <img src="assets/app-icon/png/kubespark-256.png" width="128" alt="KubeSpark logo">
</p>

## KubeSpark

KubeSpark is a fast, native desktop application for Kubernetes. It gives you a clear view of cluster health, a focused workspace for daily operations, and a local safety net for understanding what happened when things go wrong.

<p align="center">
  <img src="assets/screenshots/dashboard.png" alt="KubeSpark cluster overview with health gauges, usage trend and local Incident DVR timeline" width="100%">
</p>

## Platform support

- **macOS** &mdash; Apple silicon and Intel, published as ready-to-run releases.
- **Linux** &mdash; x86_64 and arm64, published as ready-to-run releases.
- **Windows** &mdash; build from source with the included launcher.
- Works with any kubeconfig: local clusters, EKS, GKE, AKS, DigitalOcean, OCI and other managed or on-premises Kubernetes.
- Optional integrations enhance the experience when available: metrics-server, Prometheus, Loki, DCGM Exporter and GPU device plugins. Nothing needs to be installed in your cluster for KubeSpark to work.

## What makes KubeSpark different

### Local Incident DVR and time-travel replay

Kubernetes is good at showing the present and bad at showing what happened five minutes ago. KubeSpark keeps a local flight recorder for each cluster context, so you can scrub backward through recent cluster state, events and telemetry and see pods that were OOMKilled, evicted or deleted exactly as they were. Incident markers take you straight to trouble, replay mode locks every mutating action, and Secrets and container environment values are never recorded.

### Instant FinOps with a live Cost Lens

Press Cmd+$ on macOS or Ctrl+$ on Linux and Windows to see real-time hourly and monthly cost across the whole application. Nodes, pods, namespaces and workloads show burn, efficiency and waste; GPU pods show GPU burn and idle GPU waste; and clicking any cost opens a breakdown with right-sizing hints based on your local two-hour history. No OpenCost, Kubecost or cluster-side cost agent is required, and local or bare-metal clusters stay honestly marked Unpriced until you add custom rates.

### GPU, AI and training operations built in

KubeSpark understands the systems modern platform teams run. Explore GPU and MIG allocation, DRA claims and DCGM telemetry, spot idle accelerators, discover vLLM, SGLang, Triton, TGI and Ollama servers, smoke-test an inference endpoint, and follow Kueue and Volcano queues along with grouped training jobs and multi-worker rank logs.

### Modern cloud-native platforms without extra tools

Bring CloudNativePG, Strimzi Kafka, Valkey and Redis, ArgoCD and Flux, KubeVirt virtual machines and Cilium Hubble network flows into the same desktop workspace. GitOps drift warnings, virtual machine consoles, VNC bridges and pod flow inspection all appear only when your cluster supports them.

### Safe, local and zero-agent

KubeSpark installs nothing in your cluster. There are no Helm charts, DaemonSets, operators or CRDs. It uses your kubeconfig, temporary localhost port-forwards and direct Kubernetes API calls. Read-only mode, dry-run validation, clear confirmations and a dedicated Time-Travel lock help prevent accidental changes, while your cluster data stays on your machine.

## Essential features

- **Cluster overview** with health gauges, usage trends, top pods and nodes, recent events and connected observability.
- **26 built-in resource kinds** plus an API Catalog that discovers every resource type the cluster serves, including custom resources.
- **Inspector with summary, YAML, logs and telemetry**, including live log following and resource-scoped metrics.
- **Safe everyday actions**: scale, restart, rollback, exec, port-forward, cordon, drain, delete, and create or edit YAML with Kubernetes-aware completions.
- **Observability integrations**: automatic Prometheus and Loki discovery, service request rate, error rate and p95 latency, OpenTelemetry-style events and direct pod metric scraping.
- **Command palette and keyboard-first flow** with quick search, table navigation and global shortcuts.
- **Seventeen themes**, including light, dark, high-contrast and eye-comfort palettes such as Parchment, Sage Mist, Twilight Slate and Cinder.
- **Multi-cloud contexts** with provider badges and cluster import through installed AWS, Google Cloud or Azure tools.

## Download and documentation

- [Download releases](https://github.com/AnuragAmbuj/kubespark/releases)
- [Installation guide](https://anuragambuj.github.io/kubespark/installation.html)
- [Configuration guide](https://anuragambuj.github.io/kubespark/configuration.html)
- [Complete feature guide](https://anuragambuj.github.io/kubespark/features.html)
- [Design and architecture](https://anuragambuj.github.io/kubespark/architecture.html)

The documentation website is available in English, Hindi and Kannada:

- [English](https://anuragambuj.github.io/kubespark/)
- [हिन्दी](https://anuragambuj.github.io/kubespark/hi/)
- [ಕನ್ನಡ](https://anuragambuj.github.io/kubespark/kn/)

## License

KubeSpark is open source under the MIT License.

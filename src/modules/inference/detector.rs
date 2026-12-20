use crate::core::capabilities::{CapabilityRegistry, ClusterCapabilities};
use k8s_openapi::api::core::v1::{Container, Pod};
use serde_json::Value;

pub const DEFAULT_VLLM_PORT: u16 = 8000;
pub const DEFAULT_SGLANG_PORT: u16 = 30000;
pub const DEFAULT_TRITON_HTTP_PORT: u16 = 8000;
pub const DEFAULT_TRITON_METRICS_PORT: u16 = 8002;
pub const DEFAULT_TGI_PORT: u16 = 80;
pub const DEFAULT_OLLAMA_PORT: u16 = 11434;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InferenceEngine {
    Vllm,
    Sglang,
    Triton,
    Tgi,
    Ollama,
}

impl InferenceEngine {
    pub fn label(self) -> &'static str {
        match self {
            InferenceEngine::Vllm => "vLLM",
            InferenceEngine::Sglang => "SGLang",
            InferenceEngine::Triton => "Triton",
            InferenceEngine::Tgi => "TGI",
            InferenceEngine::Ollama => "Ollama",
        }
    }

    pub fn default_api_port(self) -> u16 {
        match self {
            InferenceEngine::Vllm => DEFAULT_VLLM_PORT,
            InferenceEngine::Sglang => DEFAULT_SGLANG_PORT,
            InferenceEngine::Triton => DEFAULT_TRITON_HTTP_PORT,
            InferenceEngine::Tgi => DEFAULT_TGI_PORT,
            InferenceEngine::Ollama => DEFAULT_OLLAMA_PORT,
        }
    }

    pub fn default_metrics_port(self) -> u16 {
        match self {
            InferenceEngine::Vllm => DEFAULT_VLLM_PORT,
            InferenceEngine::Sglang => DEFAULT_SGLANG_PORT,
            InferenceEngine::Triton => DEFAULT_TRITON_METRICS_PORT,
            InferenceEngine::Tgi => DEFAULT_TGI_PORT,
            InferenceEngine::Ollama => DEFAULT_OLLAMA_PORT,
        }
    }

    pub fn metrics_path(self) -> &'static str {
        match self {
            InferenceEngine::Ollama => "",
            _ => "/metrics",
        }
    }

    pub fn has_prometheus_metrics(self) -> bool {
        self != InferenceEngine::Ollama
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InferenceWorkload {
    pub namespace: String,
    pub pod: String,
    pub workload_name: String,
    pub container: String,
    pub image: String,
    pub engine: InferenceEngine,
    pub model: Option<String>,
    pub metrics_port: u16,
    pub metrics_path: String,
    pub api_port: u16,
    pub tensor_parallel: Option<u32>,
    pub pipeline_parallel: Option<u32>,
}

impl InferenceWorkload {
    pub fn parallelism_label(&self) -> Option<String> {
        let tp = self.tensor_parallel?;
        let pp = self.pipeline_parallel.unwrap_or(1);
        Some(format!("TP={tp}, PP={pp}"))
    }
}

pub fn detect_engine(image: &str) -> Option<InferenceEngine> {
    let image = image.to_lowercase();
    if image.contains("vllm/vllm") || image.contains("vllm-openai") {
        Some(InferenceEngine::Vllm)
    } else if image.contains("lmsysorg/sglang") || image.contains("sglang") {
        Some(InferenceEngine::Sglang)
    } else if image.contains("tritonserver") {
        Some(InferenceEngine::Triton)
    } else if image.contains("text-generation-inference") {
        Some(InferenceEngine::Tgi)
    } else if image.contains("ollama/ollama") {
        Some(InferenceEngine::Ollama)
    } else {
        None
    }
}

fn combined_args(container: &Container) -> Vec<String> {
    let mut args = Vec::new();
    if let Some(command) = &container.command {
        args.extend(command.iter().cloned());
    }
    if let Some(container_args) = &container.args {
        args.extend(container_args.iter().cloned());
    }
    args
}

fn arg_value(args: &[String], names: &[&str]) -> Option<String> {
    for (index, arg) in args.iter().enumerate() {
        for name in names {
            if arg == name {
                if let Some(value) = args.get(index + 1) {
                    return Some(value.clone());
                }
            }
            let prefix = format!("{name}=");
            if let Some(value) = arg.strip_prefix(&prefix) {
                if !value.is_empty() {
                    return Some(value.to_string());
                }
            }
        }
    }
    None
}

fn env_value(container: &Container, name: &str) -> Option<String> {
    container.env.as_ref()?.iter().find_map(|env| {
        (env.name == name)
            .then(|| env.value.clone())
            .flatten()
            .filter(|value| !value.is_empty())
    })
}

fn parse_port_arg(args: &[String], names: &[&str]) -> Option<u16> {
    arg_value(args, names)
        .and_then(|value| value.trim().parse::<u16>().ok())
        .filter(|port| *port > 0)
}

fn container_ports(container: &Container) -> (Option<u16>, Option<u16>) {
    let mut metrics = None;
    let mut api = None;
    if let Some(ports) = &container.ports {
        for port in ports {
            if port.container_port <= 0 || port.container_port > i32::from(u16::MAX) {
                continue;
            }
            let container_port = port.container_port as u16;
            let name = port.name.as_deref().unwrap_or("").to_lowercase();
            if name.contains("metric") {
                metrics.get_or_insert(container_port);
            } else if api.is_none() && !name.contains("health") && !name.contains("probe") {
                api = Some(container_port);
            }
        }
    }
    (api, metrics)
}

fn extract_model(
    engine: InferenceEngine,
    args: &[String],
    container: &Container,
) -> Option<String> {
    match engine {
        InferenceEngine::Vllm => arg_value(args, &["--model", "--served-model-name"])
            .or_else(|| env_value(container, "MODEL_NAME")),
        InferenceEngine::Sglang => arg_value(args, &["--model-path", "--served-model-name"])
            .or_else(|| env_value(container, "MODEL_NAME")),
        InferenceEngine::Triton => arg_value(args, &["--model-repository"]),
        InferenceEngine::Tgi => {
            arg_value(args, &["--model-id"]).or_else(|| env_value(container, "MODEL_ID"))
        }
        InferenceEngine::Ollama => {
            arg_value(args, &["--model"]).or_else(|| env_value(container, "OLLAMA_MODEL"))
        }
    }
}

fn parse_parallel(args: &[String], names: &[&str]) -> Option<u32> {
    arg_value(args, names)
        .and_then(|value| value.trim().parse::<u32>().ok())
        .filter(|value| *value > 0)
}

fn workload_name(pod: &Pod) -> String {
    pod.metadata
        .owner_references
        .as_ref()
        .and_then(|owners| owners.first())
        .map(|owner| owner.name.clone())
        .filter(|name| !name.is_empty())
        .or_else(|| pod.metadata.generate_name.clone())
        .or_else(|| pod.metadata.name.clone())
        .unwrap_or_else(|| "unknown".to_string())
}

pub fn detect_pod(pod: &Pod) -> Option<InferenceWorkload> {
    let spec = pod.spec.as_ref()?;
    let namespace = pod.metadata.namespace.clone().unwrap_or_default();
    let pod_name = pod.metadata.name.clone()?;
    for container in &spec.containers {
        let image = container.image.clone().unwrap_or_default();
        let Some(engine) = detect_engine(&image) else {
            continue;
        };
        let args = combined_args(container);
        let (container_api_port, container_metrics_port) = container_ports(container);
        let flag_port = parse_port_arg(&args, &["--port", "-p", "--http-port"]);
        let flag_metrics_port = parse_port_arg(&args, &["--metrics-port"]);
        let api_port = flag_port
            .or(container_api_port)
            .unwrap_or_else(|| engine.default_api_port());
        let metrics_port = if engine == InferenceEngine::Ollama {
            DEFAULT_OLLAMA_PORT
        } else if flag_metrics_port.is_some() || container_metrics_port.is_some() {
            flag_metrics_port
                .or(container_metrics_port)
                .unwrap_or(metrics_port_default_for(engine, api_port))
        } else {
            metrics_port_default_for(engine, api_port)
        };
        return Some(InferenceWorkload {
            namespace,
            pod: pod_name,
            workload_name: workload_name(pod),
            container: container.name.clone(),
            image,
            engine,
            model: extract_model(engine, &args, container),
            metrics_port,
            metrics_path: engine.metrics_path().to_string(),
            api_port,
            tensor_parallel: parse_parallel(&args, &["--tensor-parallel-size", "-tp"]),
            pipeline_parallel: parse_parallel(&args, &["--pipeline-parallel-size", "-pp"]),
        });
    }
    None
}

fn metrics_port_default_for(engine: InferenceEngine, api_port: u16) -> u16 {
    match engine {
        InferenceEngine::Triton => DEFAULT_TRITON_METRICS_PORT,
        _ => api_port,
    }
}

pub fn detect_pods(pods: &[Pod]) -> Vec<InferenceWorkload> {
    pods.iter().filter_map(detect_pod).collect()
}

// ---------------------------------------------------------------------------
// CRD-based inference detection
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InferenceCrdKind {
    LeaderWorkerSet,
    InferencePool,
    InferenceModel,
    InferenceObjective,
    InferenceService,
    RayService,
}

impl InferenceCrdKind {
    pub fn label(self) -> &'static str {
        match self {
            InferenceCrdKind::LeaderWorkerSet => "LeaderWorkerSet",
            InferenceCrdKind::InferencePool => "InferencePool",
            InferenceCrdKind::InferenceModel => "InferenceModel",
            InferenceCrdKind::InferenceObjective => "InferenceObjective",
            InferenceCrdKind::InferenceService => "InferenceService",
            InferenceCrdKind::RayService => "RayService",
        }
    }
}

/// CRD kinds enabled by the discovered capability registry.
pub fn detected_crd_kinds(registry: &CapabilityRegistry) -> Vec<InferenceCrdKind> {
    let caps = registry.capabilities;
    let mut kinds = Vec::new();
    if caps.contains(ClusterCapabilities::LWS) {
        kinds.push(InferenceCrdKind::LeaderWorkerSet);
    }
    if caps.contains(ClusterCapabilities::INFERENCE_EXT) {
        if registry.gvk("inference_pool").is_some() {
            kinds.push(InferenceCrdKind::InferencePool);
        }
        if registry.gvk("inference_model").is_some() {
            kinds.push(InferenceCrdKind::InferenceModel);
        }
        if registry.gvk("inference_objective").is_some() {
            kinds.push(InferenceCrdKind::InferenceObjective);
        }
    }
    if caps.contains(ClusterCapabilities::KSERVE) {
        kinds.push(InferenceCrdKind::InferenceService);
    }
    if caps.contains(ClusterCapabilities::KUBERAY) {
        kinds.push(InferenceCrdKind::RayService);
    }
    kinds
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InferenceCrdWorkload {
    pub kind: InferenceCrdKind,
    pub namespace: String,
    pub name: String,
    pub ready: bool,
    pub status: String,
    pub detail: Option<String>,
}

fn condition_ready(value: &Value) -> (bool, String) {
    let conditions = value
        .pointer("/status/conditions")
        .and_then(Value::as_array);
    if let Some(conditions) = conditions {
        if let Some(ready) = conditions
            .iter()
            .find(|condition| condition.get("type").and_then(Value::as_str) == Some("Ready"))
        {
            let status = ready
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("Unknown");
            let message = ready
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or_default();
            return (status == "True", message.to_string());
        }
    }
    (false, String::new())
}

/// Parse a discovered CRD object into a compact workload card.
pub fn parse_inference_crd(value: &Value) -> Option<InferenceCrdWorkload> {
    let kind = value.get("kind").and_then(Value::as_str)?;
    let crd_kind = match kind {
        "LeaderWorkerSet" => InferenceCrdKind::LeaderWorkerSet,
        "InferencePool" => InferenceCrdKind::InferencePool,
        "InferenceModel" => InferenceCrdKind::InferenceModel,
        "InferenceObjective" => InferenceCrdKind::InferenceObjective,
        "InferenceService" => InferenceCrdKind::InferenceService,
        "RayService" => InferenceCrdKind::RayService,
        _ => return None,
    };
    let metadata = value.get("metadata")?;
    let name = metadata.get("name").and_then(Value::as_str)?.to_string();
    let namespace = metadata
        .get("namespace")
        .and_then(Value::as_str)
        .unwrap_or("default")
        .to_string();
    let (ready, condition_message) = condition_ready(value);
    let status = match crd_kind {
        InferenceCrdKind::InferenceService => value
            .pointer("/status/url")
            .and_then(Value::as_str)
            .map(|url| format!("URL {url}"))
            .or_else(|| {
                value
                    .pointer("/status/components/predictor/status")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .unwrap_or_else(|| {
                if ready {
                    "Ready".into()
                } else {
                    "Not ready".into()
                }
            }),
        InferenceCrdKind::LeaderWorkerSet => {
            let replicas = value
                .pointer("/status/replicas")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let ready_replicas = value
                .pointer("/status/readyReplicas")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            format!("{ready_replicas}/{replicas} groups ready")
        }
        InferenceCrdKind::RayService => value
            .pointer("/status/serviceStatus/health")
            .and_then(Value::as_str)
            .map(|health| format!("Service {health}"))
            .unwrap_or_else(|| {
                if ready {
                    "Ready".into()
                } else {
                    "Not ready".into()
                }
            }),
        _ => {
            if ready {
                "Ready".to_string()
            } else {
                "Not ready".to_string()
            }
        }
    };
    let detail = if condition_message.is_empty() {
        None
    } else {
        Some(condition_message)
    };
    Some(InferenceCrdWorkload {
        kind: crd_kind,
        namespace,
        name,
        ready,
        status,
        detail,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pod_from(container: Value) -> Pod {
        serde_json::from_value(serde_json::json!({
            "metadata": {
                "name": "infer-0",
                "namespace": "ml",
                "ownerReferences": [{"apiVersion": "apps/v1", "kind": "ReplicaSet", "name": "infer-rs", "uid": "1"}]
            },
            "spec": {"containers": [container]},
            "status": {"phase": "Running"}
        }))
        .unwrap()
    }

    #[test]
    fn detects_all_supported_engines_from_images() {
        assert_eq!(
            detect_engine("vllm/vllm-openai:v0.6.3"),
            Some(InferenceEngine::Vllm)
        );
        assert_eq!(
            detect_engine("lmsysorg/sglang:latest"),
            Some(InferenceEngine::Sglang)
        );
        assert_eq!(
            detect_engine("nvcr.io/nvidia/tritonserver:24.08"),
            Some(InferenceEngine::Triton)
        );
        assert_eq!(
            detect_engine("ghcr.io/huggingface/text-generation-inference:2.3"),
            Some(InferenceEngine::Tgi)
        );
        assert_eq!(
            detect_engine("ollama/ollama:latest"),
            Some(InferenceEngine::Ollama)
        );
        assert_eq!(detect_engine("nginx:latest"), None);
    }

    #[test]
    fn detects_vllm_model_args_ports_and_parallelism() {
        let pod = pod_from(serde_json::json!({
            "name": "vllm",
            "image": "vllm/vllm-openai:v0.6",
            "args": [
                "--model", "meta-llama/Llama-3-8B",
                "--port=8100",
                "--tensor-parallel-size", "4",
                "-pp=2",
                "--served-model-name", "llama3"
            ],
            "ports": [{"name": "http", "containerPort": 8100}]
        }));
        let workload = detect_pod(&pod).unwrap();
        assert_eq!(workload.engine, InferenceEngine::Vllm);
        assert_eq!(workload.model.as_deref(), Some("meta-llama/Llama-3-8B"));
        assert_eq!(workload.api_port, 8100);
        assert_eq!(workload.metrics_port, 8100);
        assert_eq!(workload.metrics_path, "/metrics");
        assert_eq!(workload.tensor_parallel, Some(4));
        assert_eq!(workload.pipeline_parallel, Some(2));
        assert_eq!(workload.parallelism_label().as_deref(), Some("TP=4, PP=2"));
        assert_eq!(workload.workload_name, "infer-rs");
    }

    #[test]
    fn port_flag_metrics_port_and_container_ports_override_defaults() {
        let pod = pod_from(serde_json::json!({
            "name": "triton",
            "image": "tritonserver:24.08",
            "args": ["--model-repository=/models", "--http-port", "9000", "--metrics-port", "9400"],
            "env": [{"name": "MODEL_NAME", "value": "ignored"}],
            "ports": [{"name": "metrics", "containerPort": 9401}]
        }));
        let workload = detect_pod(&pod).unwrap();
        assert_eq!(workload.engine, InferenceEngine::Triton);
        assert_eq!(workload.metrics_port, 9400);
        assert_eq!(workload.api_port, 9000);
        assert_eq!(workload.model.as_deref(), Some("/models"));
    }

    #[test]
    fn sglang_and_tgi_extract_model_from_env_fallbacks() {
        let pod = pod_from(serde_json::json!({
            "name": "sgl",
            "image": "lmsysorg/sglang:latest",
            "args": ["--model-path", "/models/qwen"],
            "env": [{"name": "MODEL_NAME", "value": "ignored"}]
        }));
        assert_eq!(
            detect_pod(&pod).unwrap().model.as_deref(),
            Some("/models/qwen")
        );

        let pod = pod_from(serde_json::json!({
            "name": "tgi",
            "image": "text-generation-inference:2.3",
            "env": [{"name": "MODEL_ID", "value": "mistral-7b"}]
        }));
        let workload = detect_pod(&pod).unwrap();
        assert_eq!(workload.engine, InferenceEngine::Tgi);
        assert_eq!(workload.model.as_deref(), Some("mistral-7b"));
        assert_eq!(workload.api_port, 80);
    }

    #[test]
    fn ollama_has_no_prometheus_metrics_path() {
        let pod = pod_from(serde_json::json!({
            "name": "ollama",
            "image": "ollama/ollama:latest"
        }));
        let workload = detect_pod(&pod).unwrap();
        assert_eq!(workload.engine, InferenceEngine::Ollama);
        assert!(!workload.engine.has_prometheus_metrics());
        assert_eq!(workload.metrics_path, "");
        assert_eq!(workload.api_port, 11434);
    }

    #[test]
    fn parses_kserve_and_ray_services() {
        let kserve = parse_inference_crd(&serde_json::json!({
            "kind": "InferenceService",
            "metadata": {"name": "llama", "namespace": "ml"},
            "status": {
                "url": "http://llama.ml.example",
                "conditions": [{"type": "Ready", "status": "True"}]
            }
        }))
        .unwrap();
        assert_eq!(kserve.kind, InferenceCrdKind::InferenceService);
        assert!(kserve.ready);
        assert_eq!(kserve.status, "URL http://llama.ml.example");

        let ray = parse_inference_crd(&serde_json::json!({
            "kind": "RayService",
            "metadata": {"name": "ray-serve", "namespace": "ml"},
            "status": {"serviceStatus": {"health": "HEALTHY"}}
        }))
        .unwrap();
        assert_eq!(ray.kind, InferenceCrdKind::RayService);
        assert_eq!(ray.status, "Service HEALTHY");
    }
}

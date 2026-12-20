use anyhow::{Context, Result};
use futures::{SinkExt, StreamExt};
use http::Request;
use kube::Client;
use serde_json::{json, Value};
use std::net::SocketAddr;
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message;
use tokio_util::sync::CancellationToken;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VirtualMachineInfo {
    pub name: String,
    pub namespace: String,
    pub printable_status: String,
    pub vcpu: Option<u32>,
    pub memory: Option<String>,
    pub node: Option<String>,
    pub ip: Option<String>,
    pub guest_os: Option<String>,
    pub vmi_name: Option<String>,
    pub running: bool,
}

impl VirtualMachineInfo {
    pub fn vcpu_memory_label(&self) -> String {
        let vcpu = self
            .vcpu
            .map(|vcpu| format!("{vcpu} vCPU"))
            .unwrap_or_else(|| "—".to_string());
        let memory = self.memory.clone().unwrap_or_else(|| "—".to_string());
        format!("{vcpu} / {memory}")
    }
}

fn string_at(value: &Value, pointer: &str) -> Option<String> {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn cpu_count(value: &Value) -> Option<u32> {
    let cpu = value
        .pointer("/spec/template/spec/domain/cpu")
        .or_else(|| value.pointer("/spec/domain/cpu"))?;
    let sockets = cpu.get("sockets").and_then(Value::as_u64).unwrap_or(1) as u32;
    let cores = cpu.get("cores").and_then(Value::as_u64).unwrap_or(1) as u32;
    let threads = cpu.get("threads").and_then(Value::as_u64).unwrap_or(1) as u32;
    let total = sockets.saturating_mul(cores).saturating_mul(threads);
    (total > 0).then_some(total)
}

fn memory_string(value: &Value) -> Option<String> {
    value
        .pointer("/spec/template/spec/domain/memory/guest")
        .or_else(|| value.pointer("/spec/domain/memory/guest"))
        .and_then(Value::as_str)
        .map(str::to_string)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VmiSummary {
    pub name: String,
    pub namespace: String,
    pub phase: Option<String>,
    pub node: Option<String>,
    pub ip: Option<String>,
    pub guest_os: Option<String>,
    pub vcpu: Option<u32>,
    pub memory: Option<String>,
    pub ready: bool,
}

pub fn parse_vmi(value: &Value) -> Option<VmiSummary> {
    let metadata = value.get("metadata")?;
    let name = string_at(metadata, "/name")?;
    let namespace = string_at(metadata, "/namespace").unwrap_or_else(|| "default".into());
    let phase = string_at(value, "/status/phase");
    let ready = value
        .pointer("/status/conditions")
        .and_then(Value::as_array)
        .is_some_and(|conditions| {
            conditions.iter().any(|condition| {
                condition.get("type").and_then(Value::as_str) == Some("Ready")
                    && condition.get("status").and_then(Value::as_str) == Some("True")
            })
        });
    let ip = value
        .pointer("/status/interfaces/0/ipAddress")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| {
            value
                .pointer("/status/interfaces/0/ipAddresses/0")
                .and_then(Value::as_str)
                .map(str::to_string)
        });
    Some(VmiSummary {
        name,
        namespace,
        phase,
        node: string_at(value, "/status/nodeName"),
        ip,
        guest_os: string_at(value, "/status/guestOSInfo/name"),
        vcpu: cpu_count(value),
        memory: memory_string(value),
        ready,
    })
}

pub fn join_vms_with_vmis(vms: &[Value], vmis: &[Value]) -> Vec<VirtualMachineInfo> {
    let parsed_vmis: Vec<VmiSummary> = vmis.iter().filter_map(parse_vmi).collect();
    let mut rows = Vec::new();
    for vm in vms {
        let Some(metadata) = vm.get("metadata") else {
            continue;
        };
        let Some(name) = string_at(metadata, "/name") else {
            continue;
        };
        let namespace = string_at(metadata, "/namespace").unwrap_or_else(|| "default".into());
        let printable_status =
            string_at(vm, "/status/printableStatus").unwrap_or_else(|| "Unknown".into());
        let vmi = parsed_vmis
            .iter()
            .find(|vmi| vmi.name == name && vmi.namespace == namespace);
        let running = printable_status.eq_ignore_ascii_case("Running")
            || vmi.and_then(|vmi| vmi.phase.as_deref()) == Some("Running");
        rows.push(VirtualMachineInfo {
            vcpu: vmi.and_then(|vmi| vmi.vcpu).or_else(|| cpu_count(vm)),
            memory: vmi
                .and_then(|vmi| vmi.memory.clone())
                .or_else(|| memory_string(vm)),
            node: vmi.and_then(|vmi| vmi.node.clone()),
            ip: vmi.and_then(|vmi| vmi.ip.clone()),
            guest_os: vmi.and_then(|vmi| vmi.guest_os.clone()),
            vmi_name: vmi.map(|vmi| vmi.name.clone()),
            running,
            name,
            namespace,
            printable_status,
        });
    }
    rows.sort_by(|a, b| {
        a.namespace
            .cmp(&b.namespace)
            .then_with(|| a.name.cmp(&b.name))
    });
    rows
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VmAction {
    Start,
    Stop,
    Restart,
    Pause,
    Unpause,
    LiveMigrate,
}

impl VmAction {
    pub fn label(self) -> &'static str {
        match self {
            VmAction::Start => "Start",
            VmAction::Stop => "Stop",
            VmAction::Restart => "Restart",
            VmAction::Pause => "Pause",
            VmAction::Unpause => "Unpause",
            VmAction::LiveMigrate => "Live Migrate",
        }
    }

    pub fn is_destructive(self) -> bool {
        matches!(
            self,
            VmAction::Stop | VmAction::Restart | VmAction::Pause | VmAction::LiveMigrate
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ApiRequestSpec {
    pub method: String,
    pub path: String,
    pub body: Option<Value>,
}

/// Build the Kubernetes API request for a KubeVirt lifecycle action.
/// Callers must execute a dry-run/confirmation flow before sending the live
/// request (per the KubeSpark mutation invariant).
pub fn vm_action_request(
    action: VmAction,
    namespace: &str,
    vm_name: &str,
    vmi_name: Option<&str>,
) -> ApiRequestSpec {
    let vmi_name = vmi_name.unwrap_or(vm_name);
    match action {
        VmAction::Start => ApiRequestSpec {
            method: "PUT".into(),
            path: format!(
                "/apis/subresources.kubevirt.io/v1/namespaces/{namespace}/virtualmachines/{vm_name}/start"
            ),
            body: None,
        },
        VmAction::Stop => ApiRequestSpec {
            method: "PUT".into(),
            path: format!(
                "/apis/subresources.kubevirt.io/v1/namespaces/{namespace}/virtualmachines/{vm_name}/stop"
            ),
            body: None,
        },
        VmAction::Restart => ApiRequestSpec {
            method: "PUT".into(),
            path: format!(
                "/apis/subresources.kubevirt.io/v1/namespaces/{namespace}/virtualmachines/{vm_name}/restart"
            ),
            body: None,
        },
        VmAction::Pause => ApiRequestSpec {
            method: "PUT".into(),
            path: format!(
                "/apis/subresources.kubevirt.io/v1/namespaces/{namespace}/virtualmachineinstances/{vmi_name}/pause"
            ),
            body: None,
        },
        VmAction::Unpause => ApiRequestSpec {
            method: "PUT".into(),
            path: format!(
                "/apis/subresources.kubevirt.io/v1/namespaces/{namespace}/virtualmachineinstances/{vmi_name}/unpause"
            ),
            body: None,
        },
        VmAction::LiveMigrate => ApiRequestSpec {
            method: "POST".into(),
            path: format!(
                "/apis/kubevirt.io/v1/namespaces/{namespace}/virtualmachineinstancemigrations"
            ),
            body: Some(json!({
                "apiVersion": "kubevirt.io/v1",
                "kind": "VirtualMachineInstanceMigration",
                "metadata": {
                    "generateName": format!("{vmi_name}-migrate-"),
                    "namespace": namespace
                },
                "spec": {"vmiName": vmi_name}
            })),
        },
    }
}

pub fn serial_console_path(namespace: &str, vmi_name: &str) -> String {
    format!(
        "/apis/subresources.kubevirt.io/v1/namespaces/{namespace}/virtualmachineinstances/{vmi_name}/console"
    )
}

pub fn vnc_websocket_path(namespace: &str, vmi_name: &str) -> String {
    format!(
        "/apis/subresources.kubevirt.io/v1/namespaces/{namespace}/virtualmachineinstances/{vmi_name}/vnc"
    )
}

pub fn websocket_request(path: &str) -> Result<Request<Vec<u8>>> {
    Request::get(path)
        .body(Vec::new())
        .context("Invalid KubeVirt websocket request")
}

/// Binary frames from the KubeVirt VMI serial console WebSocket.
pub type SerialConsoleStream = futures::stream::BoxStream<'static, Result<Vec<u8>, String>>;

pub async fn connect_serial_console(
    client: &Client,
    namespace: &str,
    vmi_name: &str,
) -> Result<SerialConsoleStream> {
    let path = serial_console_path(namespace, vmi_name);
    let ws = client
        .connect(websocket_request(&path)?)
        .await
        .context("Unable to open KubeVirt serial console")?;
    let (_, mut read) = ws.split();
    let stream = async_stream::stream! {
        while let Some(message) = read.next().await {
            match message {
                Ok(Message::Binary(data)) => yield Ok(data.to_vec()),
                Ok(Message::Text(text)) => yield Ok(text.as_bytes().to_vec()),
                Ok(Message::Close(_)) => break,
                Ok(_) => {}
                Err(error) => {
                    yield Err(error.to_string());
                    break;
                }
            }
        }
    };
    Ok(Box::pin(stream))
}

pub struct VncBridgeGuard {
    pub local_addr: SocketAddr,
    cancel: CancellationToken,
    task: JoinHandle<()>,
}

impl Drop for VncBridgeGuard {
    fn drop(&mut self) {
        self.cancel.cancel();
        self.task.abort();
    }
}

/// Bind a local TCP RFB proxy that bridges raw bytes to the KubeVirt VNC
/// WebSocket endpoint. Dropping the guard closes the listener.
pub async fn start_vnc_bridge(
    client: Client,
    namespace: &str,
    vmi_name: &str,
) -> Result<VncBridgeGuard> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let local_addr = listener.local_addr()?;
    let cancel = CancellationToken::new();
    let task_cancel = cancel.clone();
    let namespace = namespace.to_string();
    let vmi_name = vmi_name.to_string();
    let task = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = task_cancel.cancelled() => break,
                accepted = listener.accept() => {
                    let Ok((socket, _)) = accepted else { continue; };
                    let client = client.clone();
                    let namespace = namespace.clone();
                    let vmi_name = vmi_name.clone();
                    let cancel = task_cancel.clone();
                    tokio::spawn(async move {
                        let _ = bridge_vnc_connection(client, &namespace, &vmi_name, socket, cancel).await;
                    });
                }
            }
        }
    });
    Ok(VncBridgeGuard {
        local_addr,
        cancel,
        task,
    })
}

async fn bridge_vnc_connection(
    client: Client,
    namespace: &str,
    vmi_name: &str,
    socket: TcpStream,
    cancel: CancellationToken,
) -> Result<()> {
    let path = vnc_websocket_path(namespace, vmi_name);
    let ws = client.connect(websocket_request(&path)?).await?;
    let (mut ws_write, mut ws_read) = ws.split();
    let (mut tcp_read, mut tcp_write) = socket.into_split();
    let mut buf = vec![0u8; 8192];
    loop {
        tokio::select! {
            _ = cancel.cancelled() => break,
            read = tokio::io::AsyncReadExt::read(&mut tcp_read, &mut buf) => {
                let n = match read { Ok(0) | Err(_) => break, Ok(n) => n };
                ws_write.send(Message::binary(buf[..n].to_vec())).await?;
            }
            message = ws_read.next() => {
                let Some(message) = message else { break; };
                match message? {
                    Message::Binary(data) => {
                        tokio::io::AsyncWriteExt::write_all(&mut tcp_write, &data).await?;
                    }
                    Message::Text(text) => {
                        tokio::io::AsyncWriteExt::write_all(&mut tcp_write, text.as_bytes()).await?;
                    }
                    Message::Close(_) => break,
                    _ => {}
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_vm_and_vmi_table_fields() {
        let vm = json!({
            "metadata": {"name": "ubuntu", "namespace": "vms"},
            "spec": {"template": {"spec": {"domain": {"cpu": {"cores": 4}, "memory": {"guest": "8Gi"}}}}},
            "status": {"printableStatus": "Running"}
        });
        let vmi = json!({
            "metadata": {"name": "ubuntu", "namespace": "vms"},
            "status": {
                "phase": "Running",
                "nodeName": "node-a",
                "interfaces": [{"ipAddress": "10.0.1.5"}],
                "guestOSInfo": {"name": "Ubuntu 24.04"},
                "conditions": [{"type": "Ready", "status": "True"}]
            }
        });
        let rows = join_vms_with_vmis(&[vm], &[vmi]);
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert_eq!(row.printable_status, "Running");
        assert_eq!(row.vcpu, Some(4));
        assert_eq!(row.memory.as_deref(), Some("8Gi"));
        assert_eq!(row.node.as_deref(), Some("node-a"));
        assert_eq!(row.ip.as_deref(), Some("10.0.1.5"));
        assert_eq!(row.guest_os.as_deref(), Some("Ubuntu 24.04"));
        assert!(row.running);
        assert_eq!(row.vcpu_memory_label(), "4 vCPU / 8Gi");
        assert_eq!(row.vmi_name.as_deref(), Some("ubuntu"));
    }

    #[test]
    fn builds_lifecycle_requests_for_subresources_and_migration() {
        let start = vm_action_request(VmAction::Start, "vms", "ubuntu", None);
        assert_eq!(start.method, "PUT");
        assert_eq!(
            start.path,
            "/apis/subresources.kubevirt.io/v1/namespaces/vms/virtualmachines/ubuntu/start"
        );
        let pause = vm_action_request(VmAction::Pause, "vms", "ubuntu", Some("ubuntu-vmi"));
        assert_eq!(
            pause.path,
            "/apis/subresources.kubevirt.io/v1/namespaces/vms/virtualmachineinstances/ubuntu-vmi/pause"
        );
        let migrate = vm_action_request(VmAction::LiveMigrate, "vms", "ubuntu", None).unwrap_body();
        assert_eq!(migrate["kind"], "VirtualMachineInstanceMigration");
        assert_eq!(migrate["spec"]["vmiName"], "ubuntu");
    }

    #[test]
    fn console_paths_and_websocket_request_are_well_formed() {
        assert_eq!(
            serial_console_path("vms", "ubuntu"),
            "/apis/subresources.kubevirt.io/v1/namespaces/vms/virtualmachineinstances/ubuntu/console"
        );
        assert_eq!(
            vnc_websocket_path("vms", "ubuntu"),
            "/apis/subresources.kubevirt.io/v1/namespaces/vms/virtualmachineinstances/ubuntu/vnc"
        );
        let request = websocket_request(&serial_console_path("vms", "ubuntu")).unwrap();
        assert_eq!(request.method(), http::Method::GET);
    }

    trait UnwrapBody {
        fn unwrap_body(self) -> Value;
    }

    impl UnwrapBody for ApiRequestSpec {
        fn unwrap_body(self) -> Value {
            self.body.expect("body")
        }
    }
}

use anyhow::{anyhow, Context, Result};
use k8s_openapi::api::core::v1::Pod;
use kube::{Api, Client};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

/// Default idle TTL for an ephemeral port-forward.
pub const DEFAULT_IDLE_TTL: Duration = Duration::from_secs(300);

/// Handle to an ephemeral 127.0.0.1 port-forward. Dropping it cancels the
/// listener and all active forwarded connections immediately.
pub struct PortForwardGuard {
    pub local_addr: SocketAddr,
    cancel: CancellationToken,
    task: JoinHandle<()>,
    idle_ttl: Duration,
}

impl std::fmt::Debug for PortForwardGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PortForwardGuard")
            .field("local_addr", &self.local_addr)
            .field("idle_ttl", &self.idle_ttl)
            .finish()
    }
}

impl PortForwardGuard {
    pub fn local_port(&self) -> u16 {
        self.local_addr.port()
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }

    pub fn idle_ttl(&self) -> Duration {
        self.idle_ttl
    }
}

impl Drop for PortForwardGuard {
    fn drop(&mut self) {
        self.cancel.cancel();
        self.task.abort();
    }
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// Opens ephemeral port-forwards to Pods, with clean cancellation and idle
/// cleanup. Uses kube's PortForward API directly (no kubectl/virtctl).
pub struct EphemeralPortForwarder;

impl EphemeralPortForwarder {
    pub async fn start(
        client: Client,
        namespace: &str,
        pod: &str,
        remote_port: u16,
    ) -> Result<PortForwardGuard> {
        Self::start_with_ttl(client, namespace, pod, remote_port, DEFAULT_IDLE_TTL).await
    }

    pub async fn start_with_ttl(
        client: Client,
        namespace: &str,
        pod: &str,
        remote_port: u16,
        idle_ttl: Duration,
    ) -> Result<PortForwardGuard> {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .context("Unable to bind a local port for port-forward")?;
        let local_addr = listener.local_addr()?;

        // Verify that the Pod accepts the requested port before returning.
        {
            let api: Api<Pod> = Api::namespaced(client.clone(), namespace);
            let mut forwarder = api
                .portforward(pod, &[remote_port])
                .await
                .with_context(|| format!("Unable to port-forward to pod {namespace}/{pod}"))?;
            if forwarder.take_stream(remote_port).is_none() {
                return Err(anyhow!(
                    "Pod {namespace}/{pod} did not accept port {remote_port}"
                ));
            }
        }

        let cancel = CancellationToken::new();
        let task_cancel = cancel.clone();
        let last_activity = Arc::new(AtomicU64::new(now_millis()));
        let ns = namespace.to_string();
        let pod_name = pod.to_string();
        let idle_ttl = idle_ttl.max(Duration::from_secs(1));

        let task = tokio::spawn(async move {
            let idle_task = {
                let cancel = task_cancel.clone();
                let last_activity = last_activity.clone();
                tokio::spawn(async move {
                    let tick = (idle_ttl / 4).max(Duration::from_millis(250));
                    loop {
                        tokio::select! {
                            _ = cancel.cancelled() => break,
                            _ = tokio::time::sleep(tick) => {}
                        }
                        let last = last_activity.load(Ordering::Relaxed);
                        if now_millis().saturating_sub(last) >= idle_ttl.as_millis() as u64 {
                            cancel.cancel();
                            break;
                        }
                    }
                })
            };

            loop {
                tokio::select! {
                    _ = task_cancel.cancelled() => break,
                    accepted = listener.accept() => {
                        let Ok((socket, _peer)) = accepted else { continue; };
                        last_activity.store(now_millis(), Ordering::Relaxed);
                        let client = client.clone();
                        let ns = ns.clone();
                        let pod_name = pod_name.clone();
                        let conn_cancel = task_cancel.clone();
                        let conn_activity = last_activity.clone();
                        tokio::spawn(async move {
                            let _ = forward_connection(
                                client,
                                ns,
                                pod_name,
                                remote_port,
                                socket,
                                conn_cancel,
                                conn_activity,
                            )
                            .await;
                        });
                    }
                }
            }
            idle_task.abort();
        });

        Ok(PortForwardGuard {
            local_addr,
            cancel,
            task,
            idle_ttl,
        })
    }
}

async fn forward_connection(
    client: Client,
    namespace: String,
    pod: String,
    remote_port: u16,
    socket: TcpStream,
    cancel: CancellationToken,
    last_activity: Arc<AtomicU64>,
) -> Result<()> {
    let api: Api<Pod> = Api::namespaced(client, &namespace);
    let mut forwarder = api.portforward(&pod, &[remote_port]).await?;
    let stream = forwarder
        .take_stream(remote_port)
        .ok_or_else(|| anyhow!("Pod did not accept port {remote_port}"))?;
    let (mut socket_read, mut socket_write) = socket.into_split();
    let (mut stream_read, mut stream_write) = tokio::io::split(stream);

    let upstream = copy_activity(&mut socket_read, &mut stream_write, &cancel, &last_activity);
    let downstream = copy_activity(&mut stream_read, &mut socket_write, &cancel, &last_activity);
    tokio::select! {
        _ = cancel.cancelled() => {}
        _ = async {
            let _ = futures::future::join(upstream, downstream).await;
        } => {}
    }
    Ok(())
}

async fn copy_activity<R, W>(
    reader: &mut R,
    writer: &mut W,
    cancel: &CancellationToken,
    last_activity: &Arc<AtomicU64>,
) -> std::io::Result<u64>
where
    R: AsyncReadExt + Unpin,
    W: AsyncWriteExt + Unpin,
{
    let mut buf = [0u8; 8192];
    let mut total = 0u64;
    loop {
        let n = tokio::select! {
            _ = cancel.cancelled() => break,
            read = reader.read(&mut buf) => read?,
        };
        if n == 0 {
            break;
        }
        writer.write_all(&buf[..n]).await?;
        writer.flush().await?;
        total += n as u64;
        last_activity.store(now_millis(), Ordering::Relaxed);
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_ttl_default_is_five_minutes() {
        assert_eq!(DEFAULT_IDLE_TTL, Duration::from_secs(300));
    }
}

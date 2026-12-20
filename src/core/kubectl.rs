//! "Copy as kubectl" command generation.
use crate::kubernetes::{ResourceItem, ResourceKind};

pub fn shell_quote(value: &str) -> String {
    if !value.is_empty()
        && value.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '-' | '_' | '.' | '/' | ':' | '@' | '=' | ',' | '+' | '%')
        })
    {
        return value.to_string();
    }
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn namespace_flag(resource: &ResourceItem) -> String {
    if resource.kind.is_namespaced() {
        let namespace = resource.namespace.as_deref().unwrap_or("default");
        format!(" -n {}", shell_quote(namespace))
    } else {
        String::new()
    }
}

fn resource_target(resource: &ResourceItem) -> String {
    format!(
        "{} {}{}",
        resource.kind.plural(),
        shell_quote(&resource.name),
        namespace_flag(resource)
    )
}

pub fn kubectl_get(resource: &ResourceItem) -> String {
    format!("kubectl get {} -o yaml", resource_target(resource))
}

pub fn kubectl_describe(resource: &ResourceItem) -> String {
    format!("kubectl describe {}", resource_target(resource))
}

pub fn kubectl_delete(resource: &ResourceItem, force: bool) -> String {
    if force {
        format!(
            "kubectl delete {} --grace-period=0 --force",
            resource_target(resource)
        )
    } else {
        format!("kubectl delete {}", resource_target(resource))
    }
}

pub fn kubectl_scale(resource: &ResourceItem, replicas: i32) -> String {
    format!(
        "kubectl scale {} --replicas={}",
        resource_target(resource),
        replicas.max(0)
    )
}

pub fn kubectl_restart(resource: &ResourceItem) -> String {
    format!("kubectl rollout restart {}", resource_target(resource))
}

pub fn kubectl_edit(resource: &ResourceItem) -> String {
    format!("kubectl edit {}", resource_target(resource))
}

pub fn kubectl_set_image(resource: &ResourceItem, container: &str, image: &str) -> String {
    format!(
        "kubectl set image {} {}={}",
        resource_target(resource),
        shell_quote(container),
        shell_quote(image)
    )
}

pub fn kubectl_logs(namespace: &str, pod: &str, container: Option<&str>, previous: bool) -> String {
    let mut command = format!(
        "kubectl logs {} -n {}",
        shell_quote(pod),
        shell_quote(namespace)
    );
    if let Some(container) = container {
        command.push_str(&format!(" -c {}", shell_quote(container)));
    }
    if previous {
        command.push_str(" --previous");
    }
    command
}

pub fn kubectl_exec(
    namespace: &str,
    pod: &str,
    container: Option<&str>,
    command: &[String],
) -> String {
    let mut line = format!(
        "kubectl exec {} -n {}",
        shell_quote(pod),
        shell_quote(namespace)
    );
    if let Some(container) = container {
        line.push_str(&format!(" -c {}", shell_quote(container)));
    }
    line.push_str(" --");
    for arg in command {
        line.push(' ');
        line.push_str(&shell_quote(arg));
    }
    line
}

pub fn kubectl_port_forward(resource: &ResourceItem, local_port: u16, remote_port: u16) -> String {
    format!(
        "kubectl port-forward {} {local_port}:{remote_port}",
        resource_target(resource)
    )
}

/// The primary "Copy as kubectl" command for a resource.
pub fn kubectl_resource(resource: &ResourceItem) -> String {
    kubectl_get(resource)
}

pub fn kubectl_kind_command(kind: &ResourceKind) -> String {
    format!("kubectl get {} -A -o wide", kind.plural())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn item(kind: ResourceKind, name: &str, namespace: Option<&str>) -> ResourceItem {
        ResourceItem {
            kind,
            name: name.into(),
            namespace: namespace.map(str::to_string),
            status: String::new(),
            age: String::new(),
            restart_count: None,
            node_name: None,
            pod_ip: None,
            metadata: Value::Null,
        }
    }

    #[test]
    fn builds_common_resource_commands() {
        let pod = item(ResourceKind::Pod, "api-7f9", Some("prod"));
        assert_eq!(
            kubectl_get(&pod),
            "kubectl get pods api-7f9 -n prod -o yaml"
        );
        assert_eq!(
            kubectl_describe(&pod),
            "kubectl describe pods api-7f9 -n prod"
        );
        assert_eq!(
            kubectl_delete(&pod, true),
            "kubectl delete pods api-7f9 -n prod --grace-period=0 --force"
        );
        assert_eq!(
            kubectl_scale(&pod, 3),
            "kubectl scale pods api-7f9 -n prod --replicas=3"
        );
        assert_eq!(
            kubectl_restart(&pod),
            "kubectl rollout restart pods api-7f9 -n prod"
        );
    }

    #[test]
    fn cluster_scoped_resources_omit_namespace() {
        let node = item(ResourceKind::Node, "node-1", None);
        assert_eq!(kubectl_get(&node), "kubectl get nodes node-1 -o yaml");
    }

    #[test]
    fn logs_exec_and_quotes_are_shell_safe() {
        assert_eq!(
            kubectl_logs("prod", "api", Some("app"), true),
            "kubectl logs api -n prod -c app --previous"
        );
        assert_eq!(
            kubectl_exec(
                "prod",
                "api",
                None,
                &["sh".into(), "-c".into(), "echo hi".into()]
            ),
            "kubectl exec api -n prod -- sh -c 'echo hi'"
        );
        assert_eq!(shell_quote("a b'c"), "'a b'\\''c'");
        let tricky = item(ResourceKind::Pod, "api;rm", Some("prod"));
        assert_eq!(
            kubectl_get(&tricky),
            "kubectl get pods 'api;rm' -n prod -o yaml"
        );
    }
}

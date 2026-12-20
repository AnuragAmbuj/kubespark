use k8s_openapi::api::core::v1::Pod;
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DatabaseRole {
    Primary,
    Replica,
    Controller,
    Broker,
    Master,
    Slave,
}

impl DatabaseRole {
    pub fn label(self) -> &'static str {
        match self {
            DatabaseRole::Primary => "Primary",
            DatabaseRole::Replica => "Replica",
            DatabaseRole::Controller => "Controller",
            DatabaseRole::Broker => "Broker",
            DatabaseRole::Master => "Master",
            DatabaseRole::Slave => "Slave",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConditionInfo {
    pub condition_type: String,
    pub status: String,
    pub reason: Option<String>,
    pub message: Option<String>,
}

fn parse_conditions(value: &Value, pointer: &str) -> Vec<ConditionInfo> {
    value
        .pointer(pointer)
        .and_then(Value::as_array)
        .map(|conditions| {
            conditions
                .iter()
                .filter_map(|condition| {
                    let condition_type = condition.get("type").and_then(Value::as_str)?.to_string();
                    let status = condition
                        .get("status")
                        .and_then(Value::as_str)
                        .unwrap_or("Unknown")
                        .to_string();
                    Some(ConditionInfo {
                        condition_type,
                        status,
                        reason: condition
                            .get("reason")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                        message: condition
                            .get("message")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn string_at(value: &Value, pointer: &str) -> Option<String> {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn label<'a>(labels: Option<&'a BTreeMap<String, String>>, key: &str) -> Option<&'a str> {
    labels
        .and_then(|labels| labels.get(key))
        .map(String::as_str)
        .filter(|value| !value.is_empty())
}

// ---------------------------------------------------------------------------
// CloudNativePG
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CnpgClusterInfo {
    pub name: String,
    pub namespace: String,
    pub phase: String,
    pub current_primary: Option<String>,
    pub ready_instances: i64,
    pub instances: i64,
    pub last_successful_backup: Option<String>,
    pub conditions: Vec<ConditionInfo>,
}

impl CnpgClusterInfo {
    pub fn ready_label(&self) -> String {
        format!("{}/{}", self.ready_instances, self.instances)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CnpgBackupInfo {
    pub name: String,
    pub namespace: String,
    pub cluster: String,
    pub phase: String,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
}

pub fn cnpg_pod_role(labels: Option<&BTreeMap<String, String>>) -> Option<DatabaseRole> {
    match label(labels, "cnpg.io/instanceRole")?
        .to_lowercase()
        .as_str()
    {
        "primary" => Some(DatabaseRole::Primary),
        "replica" => Some(DatabaseRole::Replica),
        _ => None,
    }
}

pub fn parse_cnpg_cluster(value: &Value) -> Option<CnpgClusterInfo> {
    let metadata = value.get("metadata")?;
    let name = string_at(metadata, "/name")?;
    let namespace = string_at(metadata, "/namespace").unwrap_or_else(|| "default".into());
    let status = value.get("status");
    let conditions = parse_conditions(value, "/status/conditions");
    let phase = string_at(value, "/status/phase")
        .or_else(|| {
            conditions
                .iter()
                .find(|condition| condition.condition_type == "Ready")
                .map(|condition| {
                    if condition.status == "True" {
                        "Ready".to_string()
                    } else {
                        "NotReady".to_string()
                    }
                })
        })
        .unwrap_or_else(|| "Unknown".to_string());
    Some(CnpgClusterInfo {
        name,
        namespace,
        phase,
        current_primary: string_at(value, "/status/currentPrimary"),
        ready_instances: status
            .and_then(|status| status.get("readyInstances"))
            .and_then(Value::as_i64)
            .unwrap_or(0),
        instances: status
            .and_then(|status| status.get("instances"))
            .and_then(Value::as_i64)
            .unwrap_or(0),
        last_successful_backup: None,
        conditions,
    })
}

pub fn parse_cnpg_backup(value: &Value) -> Option<CnpgBackupInfo> {
    let metadata = value.get("metadata")?;
    let name = string_at(metadata, "/name")?;
    let namespace = string_at(metadata, "/namespace").unwrap_or_else(|| "default".into());
    let cluster = string_at(value, "/spec/cluster/name").unwrap_or_default();
    let phase = string_at(value, "/status/phase").unwrap_or_else(|| "Pending".into());
    Some(CnpgBackupInfo {
        name,
        namespace,
        cluster,
        phase,
        started_at: string_at(value, "/status/startedAt"),
        completed_at: string_at(value, "/status/completedAt")
            .or_else(|| string_at(value, "/status.stoppedAt")),
    })
}

/// Attach the most recent completed backup timestamp to a CNPG cluster view.
pub fn attach_latest_backup(cluster: &mut CnpgClusterInfo, backups: &[CnpgBackupInfo]) {
    let latest = backups
        .iter()
        .filter(|backup| {
            backup.cluster == cluster.name
                && backup.namespace == cluster.namespace
                && backup.phase == "Completed"
        })
        .max_by(|a, b| {
            let a_time = a
                .completed_at
                .as_deref()
                .or(a.started_at.as_deref())
                .unwrap_or("");
            let b_time = b
                .completed_at
                .as_deref()
                .or(b.started_at.as_deref())
                .unwrap_or("");
            a_time.cmp(b_time)
        })
        .and_then(|backup| {
            backup
                .completed_at
                .clone()
                .or_else(|| backup.started_at.clone())
        });
    cluster.last_successful_backup = latest;
}

/// Create a CloudNativePG Backup manifest with metadata.generateName.
pub fn cnpg_backup_manifest(cluster_name: &str, namespace: &str) -> Value {
    json!({
        "apiVersion": "postgresql.cnpg.io/v1",
        "kind": "Backup",
        "metadata": {
            "generateName": format!("{cluster_name}-manual-"),
            "namespace": namespace
        },
        "spec": {
            "cluster": {"name": cluster_name}
        }
    })
}

/// Merge patch annotation used to reload CNPG configuration.
pub fn cnpg_reload_patch(timestamp_rfc3339: &str) -> Value {
    json!({
        "metadata": {
            "annotations": {
                "cnpg.io/reloadedAt": timestamp_rfc3339
            }
        }
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CnpgPodInfo {
    pub name: String,
    pub namespace: String,
    pub role: Option<DatabaseRole>,
    pub phase: Option<String>,
    pub ready: bool,
}

pub fn group_cnpg_pods(pods: &[Pod]) -> BTreeMap<String, Vec<CnpgPodInfo>> {
    let mut grouped: BTreeMap<String, Vec<CnpgPodInfo>> = BTreeMap::new();
    for pod in pods {
        let labels = pod.metadata.labels.as_ref();
        let Some(cluster) = label(labels, "cnpg.io/cluster") else {
            continue;
        };
        let ready = pod
            .status
            .as_ref()
            .and_then(|status| status.conditions.as_ref())
            .is_some_and(|conditions| {
                conditions
                    .iter()
                    .any(|condition| condition.type_ == "Ready" && condition.status == "True")
            });
        grouped
            .entry(cluster.to_string())
            .or_default()
            .push(CnpgPodInfo {
                name: pod.metadata.name.clone().unwrap_or_default(),
                namespace: pod.metadata.namespace.clone().unwrap_or_default(),
                role: cnpg_pod_role(labels),
                phase: pod.status.as_ref().and_then(|status| status.phase.clone()),
                ready,
            });
    }
    grouped
}

// ---------------------------------------------------------------------------
// Strimzi Kafka
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StrimziKafkaInfo {
    pub name: String,
    pub namespace: String,
    pub ready: bool,
    pub conditions: Vec<ConditionInfo>,
    pub bootstrap_servers: Vec<String>,
    pub node_pools: Vec<String>,
}

pub fn parse_strimzi_kafka(value: &Value) -> Option<StrimziKafkaInfo> {
    let metadata = value.get("metadata")?;
    let name = string_at(metadata, "/name")?;
    let namespace = string_at(metadata, "/namespace").unwrap_or_else(|| "default".into());
    let conditions = parse_conditions(value, "/status/conditions");
    let ready = conditions
        .iter()
        .find(|condition| condition.condition_type == "Ready")
        .is_some_and(|condition| condition.status == "True");
    let mut bootstrap_servers = Vec::new();
    if let Some(listeners) = value.pointer("/status/listeners").and_then(Value::as_array) {
        for listener in listeners {
            if let Some(addresses) = listener.get("addresses").and_then(Value::as_array) {
                for address in addresses {
                    let host = address.get("host").and_then(Value::as_str).unwrap_or("");
                    let port = address
                        .get("port")
                        .and_then(Value::as_u64)
                        .or_else(|| listener.get("port").and_then(Value::as_u64))
                        .unwrap_or(9092);
                    if !host.is_empty() {
                        bootstrap_servers.push(format!("{host}:{port}"));
                    }
                }
            }
        }
    }
    let node_pools = value
        .pointer("/spec/kafka/nodePools")
        .and_then(Value::as_array)
        .map(|pools| {
            pools
                .iter()
                .filter_map(|pool| pool.get("name").and_then(Value::as_str).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    Some(StrimziKafkaInfo {
        name,
        namespace,
        ready,
        conditions,
        bootstrap_servers,
        node_pools,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StrimziTopicInfo {
    pub name: String,
    pub namespace: String,
    pub cluster: String,
    pub partitions: Option<i64>,
    pub replicas: Option<i64>,
    pub isr_healthy: bool,
    pub ready: bool,
    pub under_replicated_partitions: i64,
}

pub fn parse_strimzi_topic(value: &Value) -> Option<StrimziTopicInfo> {
    let metadata = value.get("metadata")?;
    let name = string_at(metadata, "/name")?;
    let namespace = string_at(metadata, "/namespace").unwrap_or_else(|| "default".into());
    let cluster = string_at(metadata, "/labels/strimzi.io/cluster").unwrap_or_default();
    let conditions = parse_conditions(value, "/status/conditions");
    let ready = conditions
        .iter()
        .find(|condition| condition.condition_type == "Ready")
        .is_some_and(|condition| condition.status == "True");
    let partitions = value
        .pointer("/spec/partitions")
        .and_then(Value::as_i64)
        .or_else(|| value.pointer("/status/partitions").and_then(Value::as_i64));
    let replicas = value
        .pointer("/spec/replicas")
        .and_then(Value::as_i64)
        .or_else(|| value.pointer("/status/replicas").and_then(Value::as_i64));
    let under_replicated_partitions = value
        .pointer("/status/underReplicatedPartitions")
        .and_then(Value::as_i64)
        .or_else(|| {
            value
                .pointer("/status/under-replicated-partitions")
                .and_then(Value::as_i64)
        })
        .unwrap_or(0);
    Some(StrimziTopicInfo {
        name,
        namespace,
        cluster,
        partitions,
        replicas,
        isr_healthy: ready && under_replicated_partitions == 0,
        ready,
        under_replicated_partitions,
    })
}

pub fn strimzi_pod_roles(labels: Option<&BTreeMap<String, String>>) -> (bool, bool) {
    let is_true = |key: &str| label(labels, key) == Some("true");
    (
        is_true("strimzi.io/controller-role"),
        is_true("strimzi.io/broker-role"),
    )
}

// ---------------------------------------------------------------------------
// Valkey / Redis
// ---------------------------------------------------------------------------

pub fn detect_valkey_redis_pod(labels: Option<&BTreeMap<String, String>>) -> bool {
    matches!(
        label(labels, "app.kubernetes.io/name")
            .map(str::to_lowercase)
            .as_deref(),
        Some("redis") | Some("valkey")
    ) || label(labels, "redis_setup_type").is_some()
}

pub fn valkey_redis_role(labels: Option<&BTreeMap<String, String>>) -> Option<DatabaseRole> {
    let role = label(labels, "role")
        .or_else(|| label(labels, "redis-role"))?
        .to_lowercase();
    match role.as_str() {
        "master" | "primary" => Some(DatabaseRole::Master),
        "replica" | "slave" => Some(DatabaseRole::Slave),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cnpg_cluster_backup_and_role() {
        let cluster = serde_json::json!({
            "metadata": {"name": "pg-main", "namespace": "db"},
            "status": {
                "phase": "Cluster in healthy state",
                "currentPrimary": "pg-main-1",
                "readyInstances": 3,
                "instances": 3,
                "conditions": [{"type": "Ready", "status": "True"}]
            }
        });
        let mut parsed = parse_cnpg_cluster(&cluster).unwrap();
        assert_eq!(parsed.current_primary.as_deref(), Some("pg-main-1"));
        assert_eq!(parsed.ready_label(), "3/3");
        let backup = parse_cnpg_backup(&serde_json::json!({
            "metadata": {"name": "pg-main-manual-abc", "namespace": "db"},
            "spec": {"cluster": {"name": "pg-main"}},
            "status": {"phase": "Completed", "startedAt": "2026-01-01T00:00:00Z", "completedAt": "2026-01-01T00:05:00Z"}
        }))
        .unwrap();
        attach_latest_backup(&mut parsed, &[backup]);
        assert_eq!(
            parsed.last_successful_backup.as_deref(),
            Some("2026-01-01T00:05:00Z")
        );

        let labels = BTreeMap::from([("cnpg.io/instanceRole".to_string(), "primary".to_string())]);
        assert_eq!(cnpg_pod_role(Some(&labels)), Some(DatabaseRole::Primary));
        labels.get("cnpg.io/instanceRole");
        let replica = BTreeMap::from([("cnpg.io/instanceRole".to_string(), "replica".to_string())]);
        assert_eq!(cnpg_pod_role(Some(&replica)), Some(DatabaseRole::Replica));

        let manifest = cnpg_backup_manifest("pg-main", "db");
        assert_eq!(manifest["kind"], "Backup");
        assert_eq!(manifest["metadata"]["generateName"], "pg-main-manual-");
        assert_eq!(manifest["spec"]["cluster"]["name"], "pg-main");
        assert_eq!(
            cnpg_reload_patch("2026-01-01T00:00:00Z")["metadata"]["annotations"]
                ["cnpg.io/reloadedAt"],
            "2026-01-01T00:00:00Z"
        );
    }

    #[test]
    fn groups_cnpg_pods_by_cluster() {
        let pods: Vec<Pod> = serde_json::from_value(serde_json::json!([
            {
                "metadata": {"name": "pg-1", "namespace": "db", "labels": {"cnpg.io/cluster": "pg-main", "cnpg.io/instanceRole": "primary"}},
                "status": {"phase": "Running", "conditions": [{"type": "Ready", "status": "True"}]}
            },
            {
                "metadata": {"name": "pg-2", "namespace": "db", "labels": {"cnpg.io/cluster": "pg-main", "cnpg.io/instanceRole": "replica"}},
                "status": {"phase": "Running", "conditions": [{"type": "Ready", "status": "True"}]}
            }
        ]))
        .unwrap();
        let grouped = group_cnpg_pods(&pods);
        assert_eq!(grouped["pg-main"].len(), 2);
        assert_eq!(grouped["pg-main"][0].role, Some(DatabaseRole::Primary));
    }

    #[test]
    fn parses_strimzi_kafka_and_topic_health() {
        let kafka = serde_json::json!({
            "metadata": {"name": "events", "namespace": "kafka"},
            "spec": {"kafka": {"nodePools": [{"name": "dual-role"}]}},
            "status": {
                "conditions": [{"type": "Ready", "status": "True"}],
                "listeners": [{"addresses": [{"host": "events-kafka-bootstrap.kafka.svc", "port": 9092}]}]
            }
        });
        let info = parse_strimzi_kafka(&kafka).unwrap();
        assert!(info.ready);
        assert_eq!(
            info.bootstrap_servers,
            vec!["events-kafka-bootstrap.kafka.svc:9092"]
        );
        assert_eq!(info.node_pools, vec!["dual-role"]);

        let topic = serde_json::json!({
            "metadata": {"name": "orders", "namespace": "kafka", "labels": {"strimzi.io/cluster": "events"}},
            "spec": {"partitions": 6, "replicas": 3},
            "status": {
                "conditions": [{"type": "Ready", "status": "True"}],
                "underReplicatedPartitions": 1
            }
        });
        let topic = parse_strimzi_topic(&topic).unwrap();
        assert_eq!(topic.partitions, Some(6));
        assert!(!topic.isr_healthy);
        assert_eq!(topic.under_replicated_partitions, 1);

        let labels = BTreeMap::from([
            ("strimzi.io/controller-role".to_string(), "true".to_string()),
            ("strimzi.io/broker-role".to_string(), "true".to_string()),
        ]);
        assert_eq!(strimzi_pod_roles(Some(&labels)), (true, true));
    }

    #[test]
    fn detects_valkey_redis_pods_and_roles() {
        let labels = BTreeMap::from([
            ("app.kubernetes.io/name".to_string(), "valkey".to_string()),
            ("role".to_string(), "primary".to_string()),
        ]);
        assert!(detect_valkey_redis_pod(Some(&labels)));
        assert_eq!(valkey_redis_role(Some(&labels)), Some(DatabaseRole::Master));
        let replica = BTreeMap::from([
            ("redis_setup_type".to_string(), "replication".to_string()),
            ("redis-role".to_string(), "replica".to_string()),
        ]);
        assert!(detect_valkey_redis_pod(Some(&replica)));
        assert_eq!(valkey_redis_role(Some(&replica)), Some(DatabaseRole::Slave));
    }
}

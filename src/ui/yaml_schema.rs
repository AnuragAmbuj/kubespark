//! Kubernetes field, value and resource-kind tables used by the YAML editor.
//!
//! The tables intentionally model the authoring surface of the common built-in
//! resources rather than every field in every API version. That keeps the
//! suggestions focused on what people write in manifests while still covering
//! workloads, networking, configuration, storage, RBAC and autoscaling.

/// A mapping key suggestion.
#[derive(Clone, Copy, Debug)]
pub struct Field {
    pub name: &'static str,
    pub detail: &'static str,
    pub doc: &'static str,
}

/// A fixed scalar value suggestion.
#[derive(Clone, Copy, Debug)]
pub struct Choice {
    pub value: &'static str,
    pub detail: &'static str,
    pub doc: &'static str,
}

/// A Kubernetes resource kind and its preferred API version.
#[derive(Clone, Copy, Debug)]
pub struct KindInfo {
    pub name: &'static str,
    pub api_version: &'static str,
    pub doc: &'static str,
}

const fn field(name: &'static str, detail: &'static str, doc: &'static str) -> Field {
    Field { name, detail, doc }
}

const fn choice(value: &'static str, detail: &'static str, doc: &'static str) -> Choice {
    Choice { value, detail, doc }
}

macro_rules! choices {
    ($($value:literal => $detail:literal : $doc:literal),+ $(,)?) => {
        &[$(choice($value, $detail, $doc)),+]
    };
}

macro_rules! fields {
    ($($name:literal => $detail:literal : $doc:literal),+ $(,)?) => {
        &[$(field($name, $detail, $doc)),+]
    };
}

pub const ROOT_FIELDS: &[Field] = fields![
    "apiVersion" => "string" : "Kubernetes API group and version, such as apps/v1.",
    "kind" => "string" : "Resource kind, such as Deployment or Service.",
    "metadata" => "object" : "Name, namespace, labels and annotations for the resource.",
    "spec" => "object" : "Desired state of the resource.",
    "data" => "map" : "Key/value data stored by this resource.",
    "stringData" => "map" : "Write-only UTF-8 data merged into a Secret when applied.",
    "binaryData" => "map" : "Base64-encoded binary data stored by a ConfigMap.",
    "type" => "string" : "Type of the Secret, such as Opaque or kubernetes.io/tls.",
    "immutable" => "boolean" : "Reject updates to this resource's stored data.",
    "rules" => "list" : "RBAC policy rules.",
    "subjects" => "list" : "Users, groups or service accounts bound by a RoleBinding.",
    "roleRef" => "object" : "Role or ClusterRole granted by this binding.",
    "aggregationRule" => "object" : "Label selectors used to aggregate ClusterRole rules.",
    "provisioner" => "string" : "Storage provisioner that creates volumes for this class.",
    "parameters" => "map" : "Provisioner-specific parameters.",
    "reclaimPolicy" => "string" : "PersistentVolume reclaim policy.",
    "volumeBindingMode" => "string" : "When a PersistentVolume should be bound and provisioned.",
    "allowVolumeExpansion" => "boolean" : "Allow users to expand PersistentVolumeClaims.",
    "mountOptions" => "list" : "Mount options applied to volumes of this class.",
    "allowedTopologies" => "list" : "Restrict which node topologies can provision volumes.",
    "secrets" => "list" : "Secrets mounted into pods that use this ServiceAccount.",
    "imagePullSecrets" => "list" : "Secret references used to pull private images.",
    "automountServiceAccountToken" => "boolean" : "Automatically mount an API token into pods.",
];

pub const WORKLOAD_ROOT_FIELDS: &[Field] = fields![
    "apiVersion" => "string" : "Kubernetes API version, such as apps/v1.",
    "kind" => "string" : "Workload kind, such as Deployment or StatefulSet.",
    "metadata" => "object" : "Name, namespace, labels and annotations.",
    "spec" => "object" : "Desired replicas, selector and pod template.",
];

pub const CONFIGMAP_ROOT_FIELDS: &[Field] = fields![
    "apiVersion" => "string" : "ConfigMap API version (v1).",
    "kind" => "string" : "Resource kind (ConfigMap).",
    "metadata" => "object" : "Name, namespace, labels and annotations.",
    "data" => "map" : "UTF-8 key/value pairs exposed to pods.",
    "binaryData" => "map" : "Base64-encoded binary key/value pairs.",
    "immutable" => "boolean" : "Reject updates to this ConfigMap's data.",
];

pub const SECRET_ROOT_FIELDS: &[Field] = fields![
    "apiVersion" => "string" : "Secret API version (v1).",
    "kind" => "string" : "Resource kind (Secret).",
    "metadata" => "object" : "Name, namespace, labels and annotations.",
    "type" => "string" : "Secret type, such as Opaque or kubernetes.io/tls.",
    "data" => "map" : "Base64-encoded secret values.",
    "stringData" => "map" : "Plain UTF-8 values encoded and merged into data on apply.",
    "immutable" => "boolean" : "Reject updates to this Secret's data.",
];

pub const SERVICE_ACCOUNT_ROOT_FIELDS: &[Field] = fields![
    "apiVersion" => "string" : "ServiceAccount API version (v1).",
    "kind" => "string" : "Resource kind (ServiceAccount).",
    "metadata" => "object" : "Name, namespace, labels and annotations.",
    "secrets" => "list" : "Legacy secret references for this account.",
    "imagePullSecrets" => "list" : "Secret references used to pull private images.",
    "automountServiceAccountToken" => "boolean" : "Automatically mount an API token into pods.",
];

pub const RBAC_ROLE_ROOT_FIELDS: &[Field] = fields![
    "apiVersion" => "string" : "RBAC API version (rbac.authorization.k8s.io/v1).",
    "kind" => "string" : "Role or ClusterRole.",
    "metadata" => "object" : "Name, namespace and labels.",
    "rules" => "list" : "Permissions granted by this role.",
    "aggregationRule" => "object" : "ClusterRole label selectors for aggregation.",
];

pub const RBAC_BINDING_ROOT_FIELDS: &[Field] = fields![
    "apiVersion" => "string" : "RBAC API version (rbac.authorization.k8s.io/v1).",
    "kind" => "string" : "RoleBinding or ClusterRoleBinding.",
    "metadata" => "object" : "Name, namespace and labels.",
    "subjects" => "list" : "Users, groups or service accounts receiving the role.",
    "roleRef" => "object" : "Role or ClusterRole granted by this binding.",
];

pub const STORAGE_CLASS_ROOT_FIELDS: &[Field] = fields![
    "apiVersion" => "string" : "StorageClass API version (storage.k8s.io/v1).",
    "kind" => "string" : "Resource kind (StorageClass).",
    "metadata" => "object" : "Name and annotations for the class.",
    "provisioner" => "string" : "Volume provisioner, such as kubernetes.io/aws-ebs.",
    "parameters" => "map" : "Provisioner-specific parameters.",
    "reclaimPolicy" => "string" : "Reclaim policy for dynamically provisioned volumes.",
    "volumeBindingMode" => "string" : "When a volume is bound and provisioned.",
    "allowVolumeExpansion" => "boolean" : "Allow PersistentVolumeClaims to be expanded.",
    "mountOptions" => "list" : "Mount options for provisioned volumes.",
    "allowedTopologies" => "list" : "Restrict provisioned volume topologies.",
];

pub const METADATA_FIELDS: &[Field] = fields![
    "name" => "string" : "Name of the resource within its namespace.",
    "generateName" => "string" : "Prefix for a server-generated name.",
    "namespace" => "string" : "Namespace that owns the resource.",
    "labels" => "map" : "Key/value labels used by selectors.",
    "annotations" => "map" : "Arbitrary non-identifying metadata.",
    "finalizers" => "list" : "Controllers that must finish before deletion completes.",
    "ownerReferences" => "list" : "Resources that own and garbage-collect this object.",
];

pub const LABEL_FIELDS: &[Field] = fields![
    "app" => "label" : "Short application name.",
    "app.kubernetes.io/name" => "label" : "Recommended application name label.",
    "app.kubernetes.io/instance" => "label" : "Unique instance of the application.",
    "app.kubernetes.io/version" => "label" : "Application version.",
    "app.kubernetes.io/component" => "label" : "Component within the architecture.",
    "app.kubernetes.io/part-of" => "label" : "Higher-level application or system.",
    "app.kubernetes.io/managed-by" => "label" : "Tool that manages the application.",
    "app.kubernetes.io/created-by" => "label" : "Controller that created the resource.",
];

pub const OWNER_REFERENCE_FIELDS: &[Field] = fields![
    "apiVersion" => "string" : "API version of the owner.",
    "kind" => "string" : "Kind of the owner.",
    "name" => "string" : "Name of the owner.",
    "uid" => "string" : "UID of the owner.",
    "controller" => "boolean" : "Whether this reference is the managing controller.",
    "blockOwnerDeletion" => "boolean" : "Block deletion of the owner until this object is gone.",
];

pub const DEPLOYMENT_SPEC_FIELDS: &[Field] = fields![
    "replicas" => "integer" : "Number of desired pod replicas.",
    "selector" => "object" : "Label selector matching pods managed by this Deployment.",
    "template" => "object" : "Pod template used to create replicas.",
    "strategy" => "object" : "Rolling update or recreate strategy.",
    "revisionHistoryLimit" => "integer" : "Old ReplicaSets to retain for rollback.",
    "minReadySeconds" => "integer" : "Seconds a pod must be ready before it is available.",
    "progressDeadlineSeconds" => "integer" : "Deadline before a stalled rollout is reported.",
    "paused" => "boolean" : "Pause rollouts for this Deployment.",
];

pub const STATEFULSET_SPEC_FIELDS: &[Field] = fields![
    "replicas" => "integer" : "Number of desired pod replicas.",
    "selector" => "object" : "Label selector matching pods managed by this StatefulSet.",
    "template" => "object" : "Pod template used to create replicas.",
    "serviceName" => "string" : "Headless Service governing this StatefulSet.",
    "podManagementPolicy" => "string" : "OrderedReady or Parallel pod creation.",
    "updateStrategy" => "object" : "Rolling update or on-delete strategy.",
    "revisionHistoryLimit" => "integer" : "Controller revisions to retain.",
    "minReadySeconds" => "integer" : "Seconds a pod must be ready before it is available.",
    "volumeClaimTemplates" => "list" : "PersistentVolumeClaims provisioned per replica.",
    "persistentVolumeClaimRetentionPolicy" => "object" : "When claims are deleted.",
    "ordinals" => "object" : "Starting ordinal for replicas.",
];

pub const DAEMONSET_SPEC_FIELDS: &[Field] = fields![
    "selector" => "object" : "Label selector matching pods managed by this DaemonSet.",
    "template" => "object" : "Pod template scheduled on matching nodes.",
    "updateStrategy" => "object" : "Rolling update or on-delete strategy.",
    "revisionHistoryLimit" => "integer" : "Controller revisions to retain.",
    "minReadySeconds" => "integer" : "Seconds a pod must be ready before it is available.",
];

pub const REPLICASET_SPEC_FIELDS: &[Field] = fields![
    "replicas" => "integer" : "Number of desired pod replicas.",
    "selector" => "object" : "Label selector matching pods managed by this ReplicaSet.",
    "template" => "object" : "Pod template used to create replicas.",
    "minReadySeconds" => "integer" : "Seconds a pod must be ready before it is available.",
];

pub const JOB_SPEC_FIELDS: &[Field] = fields![
    "template" => "object" : "Pod template run by each Job pod.",
    "completions" => "integer" : "Number of successfully completed pods required.",
    "parallelism" => "integer" : "Maximum number of pods running in parallel.",
    "backoffLimit" => "integer" : "Retries before marking the Job failed.",
    "backoffLimitPerIndex" => "integer" : "Retries allowed per indexed completion.",
    "maxFailedIndexes" => "integer" : "Failed indexes allowed before the Job fails.",
    "activeDeadlineSeconds" => "integer" : "Lifetime limit for the Job.",
    "ttlSecondsAfterFinished" => "integer" : "Delay before completed Job resources are deleted.",
    "completionMode" => "string" : "NonIndexed or Indexed completion tracking.",
    "suspend" => "boolean" : "Suspend execution until the Job is resumed.",
    "manualSelector" => "boolean" : "Use a manually supplied selector.",
    "podFailurePolicy" => "object" : "Rules for handling failed pods.",
    "podReplacementPolicy" => "string" : "When to replace terminating pods.",
    "successPolicy" => "object" : "Rules for declaring the Job successful early.",
    "managedBy" => "string" : "Controller managing this Job.",
];

pub const CRONJOB_SPEC_FIELDS: &[Field] = fields![
    "schedule" => "string" : "Cron schedule in UTC, such as 0 2 * * *.",
    "timeZone" => "string" : "IANA time zone for the schedule.",
    "jobTemplate" => "object" : "Job template created on each schedule tick.",
    "startingDeadlineSeconds" => "integer" : "Seconds to wait for a missed schedule.",
    "concurrencyPolicy" => "string" : "How to handle overlapping runs: Allow, Forbid or Replace.",
    "suspend" => "boolean" : "Pause future scheduled runs.",
    "successfulJobsHistoryLimit" => "integer" : "Completed Jobs to retain.",
    "failedJobsHistoryLimit" => "integer" : "Failed Jobs to retain.",
];

pub const CRONJOB_JOB_TEMPLATE_FIELDS: &[Field] = fields![
    "metadata" => "object" : "Labels and annotations for created Job objects.",
    "spec" => "object" : "Job specification for each scheduled run.",
];

pub const POD_SPEC_FIELDS: &[Field] = fields![
    "containers" => "list" : "Application containers that run in the pod.",
    "initContainers" => "list" : "Containers that run to completion before app containers.",
    "ephemeralContainers" => "list" : "Debug containers attached to a running pod.",
    "volumes" => "list" : "Storage volumes available to containers.",
    "restartPolicy" => "string" : "Whether containers restart: Always, OnFailure or Never.",
    "terminationGracePeriodSeconds" => "integer" : "Grace period before force-killing the pod.",
    "activeDeadlineSeconds" => "integer" : "Maximum lifetime of the pod.",
    "dnsPolicy" => "string" : "DNS resolution policy for the pod.",
    "nodeSelector" => "map" : "Node labels required to schedule this pod.",
    "serviceAccountName" => "string" : "ServiceAccount used to run the pod.",
    "automountServiceAccountToken" => "boolean" : "Mount an API token into containers.",
    "nodeName" => "string" : "Directly schedule the pod onto a specific node.",
    "hostNetwork" => "boolean" : "Use the host network namespace.",
    "hostPID" => "boolean" : "Use the host PID namespace.",
    "hostIPC" => "boolean" : "Use the host IPC namespace.",
    "shareProcessNamespace" => "boolean" : "Share a process namespace between containers.",
    "securityContext" => "object" : "Pod-level security settings.",
    "imagePullSecrets" => "list" : "Secrets used to pull private images.",
    "hostname" => "string" : "Pod hostname.",
    "subdomain" => "string" : "Subdomain for stable pod DNS names.",
    "affinity" => "object" : "Node and inter-pod scheduling affinity.",
    "schedulerName" => "string" : "Scheduler responsible for this pod.",
    "tolerations" => "list" : "Node taints the pod tolerates.",
    "priorityClassName" => "string" : "PriorityClass used to set pod priority.",
    "priority" => "integer" : "Priority value when PriorityClassName is not set.",
    "runtimeClassName" => "string" : "RuntimeClass configuring the container runtime.",
    "enableServiceLinks" => "boolean" : "Inject service environment variables into containers.",
    "preemptionPolicy" => "string" : "Whether the pod can preempt lower-priority pods.",
    "overhead" => "map" : "Runtime overhead resources added when scheduling.",
    "topologySpreadConstraints" => "list" : "Control how pods spread across topology domains.",
    "setHostnameAsFQDN" => "boolean" : "Set the hostname to the pod's fully qualified domain name.",
    "os" => "object" : "Operating system to schedule the pod for.",
    "schedulingGates" => "list" : "Gates that hold scheduling until removed.",
];

pub const CONTAINER_FIELDS: &[Field] = fields![
    "name" => "string" : "Container name, unique within the pod.",
    "image" => "string" : "Container image reference including tag or digest.",
    "imagePullPolicy" => "string" : "Always, IfNotPresent or Never.",
    "command" => "list" : "Entrypoint command overriding the image ENTRYPOINT.",
    "args" => "list" : "Arguments passed to the entrypoint.",
    "workingDir" => "string" : "Working directory for the container process.",
    "ports" => "list" : "Ports exposed by the container.",
    "envFrom" => "list" : "ConfigMaps or Secrets imported as environment variables.",
    "env" => "list" : "Environment variables for the container.",
    "volumeMounts" => "list" : "Volumes mounted into the container filesystem.",
    "volumeDevices" => "list" : "Block volumes mapped into the container.",
    "resources" => "object" : "CPU and memory requests and limits.",
    "resizePolicy" => "list" : "In-place resize behavior for compute resources.",
    "restartPolicy" => "string" : "Container restart policy for init containers: Always or Never.",
    "livenessProbe" => "object" : "Probe that restarts unhealthy containers.",
    "readinessProbe" => "object" : "Probe that controls service traffic.",
    "startupProbe" => "object" : "Probe that gates liveness and readiness until startup succeeds.",
    "lifecycle" => "object" : "Hooks that run after start and before termination.",
    "terminationMessagePath" => "string" : "File path containing a termination message.",
    "terminationMessagePolicy" => "string" : "How termination messages are collected.",
    "securityContext" => "object" : "Container-level security settings.",
    "stdin" => "boolean" : "Provide stdin to the container process.",
    "stdinOnce" => "boolean" : "Close stdin after the first attach.",
    "tty" => "boolean" : "Allocate a terminal for the container.",
];

pub const CONTAINER_PORT_FIELDS: &[Field] = fields![
    "name" => "string" : "Port name used by services and probes.",
    "containerPort" => "integer" : "Port number exposed by the container.",
    "hostPort" => "integer" : "Port number exposed on the host.",
    "protocol" => "string" : "Transport protocol (TCP, UDP or SCTP).",
    "hostIP" => "string" : "Host IP address to bind hostPort to.",
];

pub const ENV_VAR_FIELDS: &[Field] = fields![
    "name" => "string" : "Environment variable name.",
    "value" => "string" : "Literal environment variable value.",
    "valueFrom" => "object" : "Source the value from a Secret, ConfigMap or field.",
];

pub const ENV_FROM_FIELDS: &[Field] = fields![
    "prefix" => "string" : "Prefix prepended to imported variable names.",
    "configMapRef" => "object" : "ConfigMap whose keys become environment variables.",
    "secretRef" => "object" : "Secret whose keys become environment variables.",
];

pub const ENV_VALUE_FROM_FIELDS: &[Field] = fields![
    "configMapKeyRef" => "object" : "Select a single ConfigMap key.",
    "secretKeyRef" => "object" : "Select a single Secret key.",
    "fieldRef" => "object" : "Use a pod field as the value.",
    "resourceFieldRef" => "object" : "Use a container resource limit or request.",
];

pub const KEY_REF_FIELDS: &[Field] = fields![
    "name" => "string" : "Name of the ConfigMap or Secret.",
    "key" => "string" : "Key within the ConfigMap or Secret.",
    "optional" => "boolean" : "Allow the container to start when the reference is missing.",
];

pub const LOCAL_OBJECT_REFERENCE_FIELDS: &[Field] = fields![
    "name" => "string" : "Name of the referenced object in the same namespace.",
    "optional" => "boolean" : "Allow the reference to be absent.",
];

pub const FIELD_REF_FIELDS: &[Field] = fields![
    "apiVersion" => "string" : "API version of the pod schema (usually v1).",
    "fieldPath" => "string" : "Path to a pod field, such as metadata.name.",
];

pub const RESOURCE_FIELD_REF_FIELDS: &[Field] = fields![
    "containerName" => "string" : "Container whose resource is referenced.",
    "resource" => "string" : "Resource name, such as limits.cpu or requests.memory.",
    "divisor" => "string" : "Quantity divisor applied to the resource value.",
];

pub const RESOURCE_REQUIREMENTS_FIELDS: &[Field] = fields![
    "limits" => "map" : "Maximum resources the container may use.",
    "requests" => "map" : "Resources reserved for the container.",
    "claims" => "list" : "Resource claims referenced by the container.",
];

pub const RESOURCE_NAME_FIELDS: &[Field] = fields![
    "cpu" => "quantity" : "CPU amount, such as 250m or 1.",
    "memory" => "quantity" : "Memory amount, such as 128Mi or 1Gi.",
    "ephemeral-storage" => "quantity" : "Node ephemeral storage amount.",
    "hugepages-2Mi" => "quantity" : "Huge pages in 2Mi units.",
    "hugepages-1Gi" => "quantity" : "Huge pages in 1Gi units.",
];

pub const VOLUME_MOUNT_FIELDS: &[Field] = fields![
    "name" => "string" : "Name of the volume to mount.",
    "mountPath" => "string" : "Path in the container where the volume is mounted.",
    "subPath" => "string" : "Subdirectory inside the volume to mount.",
    "subPathExpr" => "string" : "Environment-expanded subdirectory inside the volume.",
    "readOnly" => "boolean" : "Mount the volume read-only.",
    "mountPropagation" => "string" : "How mounts propagate between host and container.",
    "recursiveReadOnly" => "string" : "Recursive read-only mount mode.",
];

pub const PROBE_FIELDS: &[Field] = fields![
    "exec" => "object" : "Run a command inside the container.",
    "httpGet" => "object" : "Perform an HTTP GET request.",
    "tcpSocket" => "object" : "Attempt a TCP connection.",
    "grpc" => "object" : "Perform a gRPC health check.",
    "initialDelaySeconds" => "integer" : "Delay before the first probe.",
    "timeoutSeconds" => "integer" : "Probe timeout in seconds.",
    "periodSeconds" => "integer" : "Interval between probes.",
    "successThreshold" => "integer" : "Successful probes required to become ready.",
    "failureThreshold" => "integer" : "Failed probes before taking action.",
    "terminationGracePeriodSeconds" => "integer" : "Grace period for probe termination.",
];

pub const EXEC_ACTION_FIELDS: &[Field] = fields![
    "command" => "list" : "Command and arguments to execute.",
];

pub const HTTP_GET_ACTION_FIELDS: &[Field] = fields![
    "path" => "string" : "Request path, such as /healthz.",
    "port" => "integer | string" : "Port number or named container port.",
    "host" => "string" : "Host header sent with the request.",
    "scheme" => "string" : "HTTP or HTTPS.",
    "httpHeaders" => "list" : "Extra headers sent with the request.",
];

pub const HTTP_HEADER_FIELDS: &[Field] = fields![
    "name" => "string" : "Header name.",
    "value" => "string" : "Header value.",
];

pub const TCP_SOCKET_ACTION_FIELDS: &[Field] = fields![
    "port" => "integer | string" : "Port number or named container port.",
    "host" => "string" : "Host to connect to (defaults to the pod IP).",
];

pub const GRPC_ACTION_FIELDS: &[Field] = fields![
    "port" => "integer" : "gRPC health-check port.",
    "service" => "string" : "gRPC service name, if not the overall server.",
];

pub const LIFECYCLE_FIELDS: &[Field] = fields![
    "postStart" => "object" : "Hook run immediately after the container starts.",
    "preStop" => "object" : "Hook run immediately before the container stops.",
    "stopSignal" => "string" : "Signal sent to stop the container.",
];

pub const LIFECYCLE_HANDLER_FIELDS: &[Field] = fields![
    "exec" => "object" : "Run a command inside the container.",
    "httpGet" => "object" : "Perform an HTTP GET request.",
    "tcpSocket" => "object" : "Attempt a TCP connection.",
    "sleep" => "object" : "Sleep for a number of seconds.",
];

pub const SLEEP_ACTION_FIELDS: &[Field] = fields![
    "seconds" => "integer" : "Duration to sleep, from 0 to 3600 seconds.",
];

pub const VOLUME_FIELDS: &[Field] = fields![
    "name" => "string" : "Volume name referenced by volumeMounts.",
    "hostPath" => "object" : "Mount a file or directory from the host node.",
    "emptyDir" => "object" : "Temporary directory that lives for the pod lifetime.",
    "secret" => "object" : "Mount a Secret as files.",
    "configMap" => "object" : "Mount a ConfigMap as files.",
    "persistentVolumeClaim" => "object" : "Mount a PersistentVolumeClaim.",
    "downwardAPI" => "object" : "Expose pod metadata as files.",
    "projected" => "object" : "Project multiple volume sources into one directory.",
    "nfs" => "object" : "Mount an NFS export.",
    "csi" => "object" : "Mount a CSI volume.",
    "ephemeral" => "object" : "Generic ephemeral volume with a claim template.",
    "image" => "object" : "Mount the contents of an OCI image.",
];

pub const HOST_PATH_VOLUME_SOURCE_FIELDS: &[Field] = fields![
    "path" => "string" : "Path on the host node.",
    "type" => "string" : "Host path type check, such as DirectoryOrCreate.",
];

pub const EMPTY_DIR_VOLUME_SOURCE_FIELDS: &[Field] = fields![
    "medium" => "string" : "Use Memory for a tmpfs-backed emptyDir.",
    "sizeLimit" => "quantity" : "Maximum size of the emptyDir.",
];

pub const PVC_VOLUME_SOURCE_FIELDS: &[Field] = fields![
    "claimName" => "string" : "Name of a PersistentVolumeClaim in the same namespace.",
    "readOnly" => "boolean" : "Mount the claim read-only.",
];

pub const CONFIGMAP_VOLUME_SOURCE_FIELDS: &[Field] = fields![
    "name" => "string" : "Name of the ConfigMap.",
    "items" => "list" : "Map specific ConfigMap keys to file paths.",
    "defaultMode" => "integer" : "Permission bits for created files.",
    "optional" => "boolean" : "Allow the volume to be empty when the ConfigMap is missing.",
];

pub const SECRET_VOLUME_SOURCE_FIELDS: &[Field] = fields![
    "secretName" => "string" : "Name of the Secret.",
    "items" => "list" : "Map specific Secret keys to file paths.",
    "defaultMode" => "integer" : "Permission bits for created files.",
    "optional" => "boolean" : "Allow the volume to be empty when the Secret is missing.",
];

pub const KEY_TO_PATH_FIELDS: &[Field] = fields![
    "key" => "string" : "Key within the ConfigMap or Secret.",
    "path" => "string" : "Relative file path inside the mounted volume.",
    "mode" => "integer" : "Permission bits for this file.",
];

pub const PROJECTED_VOLUME_SOURCE_FIELDS: &[Field] = fields![
    "defaultMode" => "integer" : "Permission bits for projected files.",
    "sources" => "list" : "Projection sources combined into this volume.",
    "optional" => "boolean" : "Allow the volume to be non-fatal when content is missing.",
];

pub const VOLUME_PROJECTION_FIELDS: &[Field] = fields![
    "secret" => "object" : "Project a Secret into the volume.",
    "configMap" => "object" : "Project a ConfigMap into the volume.",
    "downwardAPI" => "object" : "Project pod metadata into the volume.",
    "serviceAccountToken" => "object" : "Project a bound ServiceAccount token.",
    "clusterTrustBundle" => "object" : "Project cluster trust bundles.",
];

pub const DOWNWARD_API_VOLUME_SOURCE_FIELDS: &[Field] = fields![
    "items" => "list" : "Pod metadata items exposed as files.",
    "defaultMode" => "integer" : "Permission bits for created files.",
];

pub const DOWNWARD_API_VOLUME_FILE_FIELDS: &[Field] = fields![
    "path" => "string" : "Relative path of the file.",
    "fieldRef" => "object" : "Use a pod field as the file contents.",
    "resourceFieldRef" => "object" : "Use a container resource value as the file contents.",
    "mode" => "integer" : "Permission bits for this file.",
];

pub const SERVICE_ACCOUNT_TOKEN_PROJECTION_FIELDS: &[Field] = fields![
    "audience" => "string" : "Intended audience of the token.",
    "expirationSeconds" => "integer" : "Requested token lifetime in seconds.",
    "path" => "string" : "Relative path of the token file.",
];

pub const NFS_VOLUME_SOURCE_FIELDS: &[Field] = fields![
    "server" => "string" : "NFS server hostname or IP.",
    "path" => "string" : "Path exported by the NFS server.",
    "readOnly" => "boolean" : "Mount the export read-only.",
];

pub const CSI_VOLUME_SOURCE_FIELDS: &[Field] = fields![
    "driver" => "string" : "Name of the CSI driver.",
    "volumeHandle" => "string" : "Unique volume identifier understood by the driver.",
    "readOnly" => "boolean" : "Mount the volume read-only.",
    "fsType" => "string" : "Filesystem type to mount.",
    "volumeAttributes" => "map" : "Driver-specific volume attributes.",
    "nodePublishSecretRef" => "object" : "Secret reference used during publish.",
];

pub const EPHEMERAL_VOLUME_SOURCE_FIELDS: &[Field] = fields![
    "volumeClaimTemplate" => "object" : "Template for the generated PersistentVolumeClaim.",
];

pub const IMAGE_VOLUME_SOURCE_FIELDS: &[Field] = fields![
    "reference" => "string" : "Image reference to mount.",
    "pullPolicy" => "string" : "Image pull policy for the volume image.",
];

pub const POD_SECURITY_CONTEXT_FIELDS: &[Field] = fields![
    "runAsUser" => "integer" : "User ID for all containers and volumes.",
    "runAsGroup" => "integer" : "Primary group ID for all containers.",
    "runAsNonRoot" => "boolean" : "Require containers to run as non-root.",
    "fsGroup" => "integer" : "Supplementary group for mounted volumes.",
    "fsGroupChangePolicy" => "string" : "When volume ownership is changed.",
    "supplementalGroups" => "list" : "Supplementary group IDs applied to containers.",
    "seLinuxOptions" => "object" : "SELinux context for all containers.",
    "seccompProfile" => "object" : "Seccomp profile applied to all containers.",
    "appArmorProfile" => "object" : "AppArmor profile applied to all containers.",
    "sysctls" => "list" : "Safe sysctls applied to the pod.",
];

pub const CONTAINER_SECURITY_CONTEXT_FIELDS: &[Field] = fields![
    "privileged" => "boolean" : "Run the container in privileged mode.",
    "allowPrivilegeEscalation" => "boolean" : "Allow processes to gain additional privileges.",
    "capabilities" => "object" : "Linux capabilities to add or drop.",
    "readOnlyRootFilesystem" => "boolean" : "Mount the container root filesystem read-only.",
    "runAsNonRoot" => "boolean" : "Require the container to run as non-root.",
    "runAsUser" => "integer" : "User ID run the container process as.",
    "runAsGroup" => "integer" : "Group ID run the container process as.",
    "seLinuxOptions" => "object" : "SELinux context for the container.",
    "seccompProfile" => "object" : "Seccomp profile for the container.",
    "appArmorProfile" => "object" : "AppArmor profile for the container.",
    "procMount" => "string" : "Proc mount mode for the container.",
];

pub const CAPABILITIES_FIELDS: &[Field] = fields![
    "add" => "list" : "Linux capabilities to add.",
    "drop" => "list" : "Linux capabilities to drop.",
];

pub const SECCOMP_PROFILE_FIELDS: &[Field] = fields![
    "type" => "string" : "RuntimeDefault, Localhost or Unconfined.",
    "localhostProfile" => "string" : "Path to a profile on the node when type is Localhost.",
];

pub const SELINUX_OPTIONS_FIELDS: &[Field] = fields![
    "user" => "string" : "SELinux user label.",
    "role" => "string" : "SELinux role label.",
    "type" => "string" : "SELinux type label.",
    "level" => "string" : "SELinux level label.",
];

pub const SYSCTL_FIELDS: &[Field] = fields![
    "name" => "string" : "Sysctl name.",
    "value" => "string" : "Sysctl value.",
];

pub const AFFINITY_FIELDS: &[Field] = fields![
    "nodeAffinity" => "object" : "Constraints on node labels.",
    "podAffinity" => "object" : "Co-locate pods on matching nodes.",
    "podAntiAffinity" => "object" : "Separate pods from matching pods.",
];

pub const NODE_AFFINITY_FIELDS: &[Field] = fields![
    "requiredDuringSchedulingIgnoredDuringExecution" => "object" : "Hard node selection rules.",
    "preferredDuringSchedulingIgnoredDuringExecution" => "list" : "Preferred node selection rules.",
];

pub const NODE_SELECTOR_FIELDS: &[Field] = fields![
    "nodeSelectorTerms" => "list" : "Node selector terms matched against node labels.",
];

pub const NODE_SELECTOR_TERM_FIELDS: &[Field] = fields![
    "matchExpressions" => "list" : "Label expressions that must match.",
    "matchFields" => "list" : "Field expressions that must match.",
];

pub const LABEL_SELECTOR_FIELDS: &[Field] = fields![
    "matchLabels" => "map" : "Labels that must exactly match.",
    "matchExpressions" => "list" : "Label selector expressions.",
];

pub const LABEL_SELECTOR_REQUIREMENT_FIELDS: &[Field] = fields![
    "key" => "string" : "Label key to match.",
    "operator" => "string" : "In, NotIn, Exists or DoesNotExist.",
    "values" => "list" : "Values matched by the operator.",
];

pub const TOLERATION_FIELDS: &[Field] = fields![
    "key" => "string" : "Taint key to tolerate.",
    "operator" => "string" : "Exists or Equal.",
    "value" => "string" : "Taint value matched when operator is Equal.",
    "effect" => "string" : "NoSchedule, PreferNoSchedule or NoExecute.",
    "tolerationSeconds" => "integer" : "Duration to tolerate NoExecute before eviction.",
];

pub const POD_AFFINITY_TERM_FIELDS: &[Field] = fields![
    "labelSelector" => "object" : "Selector matching target pods.",
    "namespaces" => "list" : "Namespaces searched for target pods.",
    "namespaceSelector" => "object" : "Selector matching namespaces.",
    "topologyKey" => "string" : "Node topology key defining co-location.",
];

pub const WEIGHTED_POD_AFFINITY_TERM_FIELDS: &[Field] = fields![
    "weight" => "integer" : "Preference weight from 1 to 100.",
    "podAffinityTerm" => "object" : "Affinity term to prefer.",
];

pub const TOPOLOGY_SPREAD_CONSTRAINT_FIELDS: &[Field] = fields![
    "maxSkew" => "integer" : "Maximum difference in pod counts across domains.",
    "topologyKey" => "string" : "Node label key defining topology domains.",
    "whenUnsatisfiable" => "string" : "DoNotSchedule or ScheduleAnyway.",
    "labelSelector" => "object" : "Selector matching pods that should spread.",
    "minDomains" => "integer" : "Minimum number of eligible domains.",
    "nodeAffinityPolicy" => "string" : "Honor or Ignore node affinity when calculating spread.",
    "nodeTaintsPolicy" => "string" : "Honor or Ignore node taints when calculating spread.",
    "matchLabelKeys" => "list" : "Pod label keys whose values split the spread.",
];

pub const DNS_CONFIG_FIELDS: &[Field] = fields![
    "nameservers" => "list" : "Custom DNS name servers.",
    "searches" => "list" : "DNS search domains.",
    "options" => "list" : "DNS resolver options.",
];

pub const POD_OS_FIELDS: &[Field] = fields![
    "name" => "string" : "Operating system name: linux or windows.",
];

pub const SERVICE_SPEC_FIELDS: &[Field] = fields![
    "type" => "string" : "ClusterIP, NodePort, LoadBalancer or ExternalName.",
    "selector" => "map" : "Pod labels selected by this Service.",
    "ports" => "list" : "Ports exposed by the Service.",
    "clusterIP" => "string" : "Cluster IP address or None for a headless Service.",
    "clusterIPs" => "list" : "Cluster IP addresses for dual-stack Services.",
    "externalIPs" => "list" : "External IP addresses routed to this Service.",
    "externalName" => "string" : "DNS name returned for ExternalName Services.",
    "externalTrafficPolicy" => "string" : "Cluster or Local traffic routing.",
    "internalTrafficPolicy" => "string" : "Cluster or Local internal traffic routing.",
    "sessionAffinity" => "string" : "None or ClientIP session stickiness.",
    "sessionAffinityConfig" => "object" : "Timeout for ClientIP session affinity.",
    "loadBalancerIP" => "string" : "Requested load balancer IP address.",
    "loadBalancerSourceRanges" => "list" : "CIDR ranges allowed to reach the load balancer.",
    "loadBalancerClass" => "string" : "Load balancer implementation class.",
    "allocateLoadBalancerNodePorts" => "boolean" : "Allocate node ports for LoadBalancer Services.",
    "publishNotReadyAddresses" => "boolean" : "Publish addresses of pods that are not ready.",
    "ipFamilies" => "list" : "IPv4 or IPv6 address families.",
    "ipFamilyPolicy" => "string" : "SingleStack, PreferDualStack or DualStack.",
    "healthCheckNodePort" => "integer" : "Node port used by load balancer health checks.",
    "trafficDistribution" => "string" : "PreferClose or PreferSameZone traffic routing.",
];

pub const SERVICE_PORT_FIELDS: &[Field] = fields![
    "name" => "string" : "Port name, required when a Service has multiple ports.",
    "protocol" => "string" : "Transport protocol (TCP, UDP or SCTP).",
    "appProtocol" => "string" : "Application protocol hint, such as http or grpc.",
    "port" => "integer" : "Port exposed by the Service.",
    "targetPort" => "integer | string" : "Container port number or name receiving traffic.",
    "nodePort" => "integer" : "Node port for NodePort and LoadBalancer Services.",
];

pub const SESSION_AFFINITY_CONFIG_FIELDS: &[Field] = fields![
    "clientIP" => "object" : "Client IP session affinity settings.",
];

pub const CLIENT_IP_CONFIG_FIELDS: &[Field] = fields![
    "timeoutSeconds" => "integer" : "Session affinity timeout in seconds.",
];

pub const INGRESS_SPEC_FIELDS: &[Field] = fields![
    "ingressClassName" => "string" : "Name of the IngressClass handling this Ingress.",
    "defaultBackend" => "object" : "Backend for requests matching no rule.",
    "rules" => "list" : "Host and path routing rules.",
    "tls" => "list" : "TLS certificates and hostnames.",
];

pub const INGRESS_RULE_FIELDS: &[Field] = fields![
    "host" => "string" : "Hostname matched by this rule.",
    "http" => "object" : "HTTP path routing configuration.",
];

pub const INGRESS_HTTP_RULE_FIELDS: &[Field] = fields![
    "paths" => "list" : "Path rules for the host.",
];

pub const INGRESS_PATH_FIELDS: &[Field] = fields![
    "path" => "string" : "URL path, such as /api.",
    "pathType" => "string" : "Prefix, Exact or ImplementationSpecific.",
    "backend" => "object" : "Service or resource receiving matching traffic.",
];

pub const INGRESS_BACKEND_FIELDS: &[Field] = fields![
    "service" => "object" : "Service backend with name and port.",
    "resource" => "object" : "Resource backend reference.",
];

pub const INGRESS_SERVICE_BACKEND_FIELDS: &[Field] = fields![
    "name" => "string" : "Name of the backend Service.",
    "port" => "object" : "Service port name or number.",
];

pub const INGRESS_SERVICE_PORT_FIELDS: &[Field] = fields![
    "name" => "string" : "Named port on the Service.",
    "number" => "integer" : "Numeric port on the Service.",
];

pub const INGRESS_TLS_FIELDS: &[Field] = fields![
    "hosts" => "list" : "Hostnames covered by the certificate.",
    "secretName" => "string" : "Secret containing the TLS certificate and key.",
];

pub const RBAC_RULE_FIELDS: &[Field] = fields![
    "apiGroups" => "list" : "API groups containing the resources.",
    "resources" => "list" : "Resource types or subresources.",
    "resourceNames" => "list" : "Specific object names the rule applies to.",
    "verbs" => "list" : "Actions allowed, such as get, list, create or delete.",
    "nonResourceURLs" => "list" : "Non-resource URL paths.",
];

pub const SUBJECT_FIELDS: &[Field] = fields![
    "kind" => "string" : "User, Group or ServiceAccount.",
    "apiGroup" => "string" : "rbac.authorization.k8s.io for User and Group.",
    "name" => "string" : "Name of the subject.",
    "namespace" => "string" : "Namespace for a ServiceAccount subject.",
];

pub const ROLE_REF_FIELDS: &[Field] = fields![
    "apiGroup" => "string" : "rbac.authorization.k8s.io.",
    "kind" => "string" : "Role or ClusterRole.",
    "name" => "string" : "Name of the referenced role.",
];

pub const AGGREGATION_RULE_FIELDS: &[Field] = fields![
    "clusterRoleSelectors" => "list" : "Selectors matching ClusterRoles to aggregate.",
];

pub const CLUSTER_ROLE_SELECTOR_FIELDS: &[Field] = fields![
    "matchLabels" => "map" : "Labels that must exactly match.",
    "matchExpressions" => "list" : "Label selector expressions.",
];

pub const NETWORK_POLICY_SPEC_FIELDS: &[Field] = fields![
    "podSelector" => "object" : "Pods selected by this policy.",
    "policyTypes" => "list" : "Ingress, Egress or both.",
    "ingress" => "list" : "Allowed inbound traffic rules.",
    "egress" => "list" : "Allowed outbound traffic rules.",
];

pub const NETWORK_POLICY_RULE_FIELDS: &[Field] = fields![
    "ports" => "list" : "Allowed destination ports and protocols.",
    "from" => "list" : "Allowed ingress sources.",
    "to" => "list" : "Allowed egress destinations.",
];

pub const NETWORK_POLICY_PEER_FIELDS: &[Field] = fields![
    "podSelector" => "object" : "Select pods by label.",
    "namespaceSelector" => "object" : "Select namespaces by label.",
    "ipBlock" => "object" : "Select an IP CIDR block.",
];

pub const NETWORK_POLICY_PORT_FIELDS: &[Field] = fields![
    "protocol" => "string" : "Transport protocol (TCP, UDP or SCTP).",
    "port" => "integer | string" : "Port number or named port.",
    "endPort" => "integer" : "End of a port range.",
];

pub const IP_BLOCK_FIELDS: &[Field] = fields![
    "cidr" => "string" : "CIDR range to allow or deny.",
    "except" => "list" : "Sub-CIDRs excluded from the block.",
];

pub const HPA_SPEC_FIELDS: &[Field] = fields![
    "scaleTargetRef" => "object" : "Workload this autoscaler targets.",
    "minReplicas" => "integer" : "Minimum replica count.",
    "maxReplicas" => "integer" : "Maximum replica count.",
    "metrics" => "list" : "Metrics used to calculate desired replicas.",
    "behavior" => "object" : "Scale up and scale down behavior.",
];

pub const SCALE_TARGET_REF_FIELDS: &[Field] = fields![
    "apiVersion" => "string" : "API version of the target workload.",
    "kind" => "string" : "Kind of the target workload.",
    "name" => "string" : "Name of the target workload.",
];

pub const METRIC_SPEC_FIELDS: &[Field] = fields![
    "type" => "string" : "Resource, Pods, Object, External or ContainerResource.",
    "resource" => "object" : "Resource metric source.",
    "pods" => "object" : "Pods metric source.",
    "object" => "object" : "Object metric source.",
    "external" => "object" : "External metric source.",
    "containerResource" => "object" : "Container resource metric source.",
];

pub const METRIC_IDENTIFIER_FIELDS: &[Field] = fields![
    "name" => "string" : "Metric name.",
    "selector" => "object" : "Label selector narrowing the metric.",
];

pub const METRIC_TARGET_FIELDS: &[Field] = fields![
    "type" => "string" : "Utilization, Value or AverageValue.",
    "value" => "quantity" : "Target value for Value targets.",
    "averageValue" => "quantity" : "Target average value for AverageValue targets.",
    "averageUtilization" => "integer" : "Target average utilization percentage.",
];

pub const HPA_BEHAVIOR_FIELDS: &[Field] = fields![
    "scaleUp" => "object" : "Scale-up stabilization and policies.",
    "scaleDown" => "object" : "Scale-down stabilization and policies.",
];

pub const HPA_SCALING_RULES_FIELDS: &[Field] = fields![
    "stabilizationWindowSeconds" => "integer" : "Seconds to look back when stabilizing.",
    "selectPolicy" => "string" : "Max, Min or Disabled policy selection.",
    "policies" => "list" : "Scaling policies to apply.",
];

pub const HPA_SCALING_POLICY_FIELDS: &[Field] = fields![
    "type" => "string" : "Pods or Percent.",
    "value" => "integer" : "Allowed scaling amount or percentage per period.",
    "periodSeconds" => "integer" : "Window in which the policy applies.",
];

pub const PDB_SPEC_FIELDS: &[Field] = fields![
    "minAvailable" => "integer | string" : "Pods or percentage that must stay available.",
    "maxUnavailable" => "integer | string" : "Pods or percentage allowed to be unavailable.",
    "selector" => "object" : "Pods covered by this budget.",
    "unhealthyPodEvictionPolicy" => "string" : "IfHealthyBudget or AlwaysAllow.",
];

pub const PVC_SPEC_FIELDS: &[Field] = fields![
    "accessModes" => "list" : "Volume access modes requested by the claim.",
    "selector" => "object" : "Match pre-provisioned PersistentVolumes by label.",
    "resources" => "object" : "Storage request, such as requests.storage: 10Gi.",
    "volumeName" => "string" : "Bind directly to a specific PersistentVolume.",
    "storageClassName" => "string" : "StorageClass used to provision the volume.",
    "volumeMode" => "string" : "Filesystem or Block.",
    "dataSource" => "object" : "Existing object used to populate the volume.",
    "dataSourceRef" => "object" : "Object or image used to populate the volume.",
    "volumeAttributesClassName" => "string" : "VolumeAttributesClass applied to the claim.",
];

pub const PV_SPEC_FIELDS: &[Field] = fields![
    "capacity" => "map" : "Volume capacity, such as storage: 10Gi.",
    "accessModes" => "list" : "Supported volume access modes.",
    "persistentVolumeReclaimPolicy" => "string" : "Retain, Delete or Recycle.",
    "storageClassName" => "string" : "StorageClass matching this volume.",
    "volumeMode" => "string" : "Filesystem or Block.",
    "mountOptions" => "list" : "Mount options for volumes bound to this PV.",
    "nodeAffinity" => "object" : "Node constraints for the volume.",
    "claimRef" => "object" : "Reference to a specific PersistentVolumeClaim.",
    "hostPath" => "object" : "Host path backing the volume.",
    "local" => "object" : "Node-local storage path.",
    "nfs" => "object" : "NFS export backing the volume.",
    "csi" => "object" : "CSI volume source.",
];

pub const VOLUME_RESOURCE_FIELDS: &[Field] = fields![
    "requests" => "map" : "Minimum resources required by the claim or pod.",
    "limits" => "map" : "Maximum resources allowed.",
];

pub const NAMESPACE_SPEC_FIELDS: &[Field] = fields![
    "finalizers" => "list" : "Finalizers that must complete before namespace deletion.",
];

pub const DEVICE_FIELDS: &[Field] = fields![
    "name" => "string" : "Device name.",
    "devicePath" => "string" : "Path to the device inside the container.",
];

pub const POD_TEMPLATE_FIELDS: &[Field] = fields![
    "metadata" => "object" : "Labels and annotations applied to created pods.",
    "spec" => "object" : "Pod specification for created pods.",
];

pub const PVC_TEMPLATE_FIELDS: &[Field] = fields![
    "metadata" => "object" : "Name and labels for the claim template.",
    "spec" => "object" : "PersistentVolumeClaim specification.",
];

pub const OBJECT_REFERENCE_FIELDS: &[Field] = fields![
    "apiVersion" => "string" : "API version of the referenced object.",
    "kind" => "string" : "Kind of the referenced object.",
    "name" => "string" : "Name of the referenced object.",
];

pub const METRIC_RESOURCE_FIELDS: &[Field] = fields![
    "name" => "string" : "Resource name, such as cpu or memory.",
    "target" => "object" : "Target value for the resource metric.",
];

pub const METRIC_PODS_FIELDS: &[Field] = fields![
    "metric" => "object" : "Metric name and selector.",
    "target" => "object" : "Target value for the pods metric.",
];

pub const METRIC_OBJECT_FIELDS: &[Field] = fields![
    "describedObject" => "object" : "Object the metric is read from.",
    "metric" => "object" : "Metric name and selector.",
    "target" => "object" : "Target value for the object metric.",
];

pub const METRIC_EXTERNAL_FIELDS: &[Field] = fields![
    "metric" => "object" : "Metric name and selector.",
    "target" => "object" : "Target value for the external metric.",
];

pub const METRIC_CONTAINER_RESOURCE_FIELDS: &[Field] = fields![
    "name" => "string" : "Resource name, such as cpu or memory.",
    "container" => "string" : "Container whose resource usage is measured.",
    "target" => "object" : "Target value for the container resource metric.",
];

pub const POD_AFFINITY_FIELDS: &[Field] = fields![
    "requiredDuringSchedulingIgnoredDuringExecution" => "list" : "Hard pod co-location rules.",
    "preferredDuringSchedulingIgnoredDuringExecution" => "list" : "Preferred pod co-location rules.",
];

pub const PREFERRED_NODE_SELECTOR_TERM_FIELDS: &[Field] = fields![
    "weight" => "integer" : "Preference weight from 1 to 100.",
    "preference" => "object" : "Preferred node selector term.",
];

pub const PROJECTED_SECRET_FIELDS: &[Field] = fields![
    "name" => "string" : "Name of the Secret.",
    "items" => "list" : "Map specific Secret keys to file paths.",
    "optional" => "boolean" : "Allow the projection to be empty when the Secret is missing.",
];

pub const PROJECTED_CONFIGMAP_FIELDS: &[Field] = fields![
    "name" => "string" : "Name of the ConfigMap.",
    "items" => "list" : "Map specific ConfigMap keys to file paths.",
    "optional" => "boolean" : "Allow the projection to be empty when the ConfigMap is missing.",
];

pub const BOOLEAN_CHOICES: &[Choice] = choices![
    "true" => "boolean" : "Enable this option.",
    "false" => "boolean" : "Disable this option.",
];

pub const IMAGE_PULL_POLICIES: &[Choice] = choices![
    "IfNotPresent" => "default" : "Pull the image only when it is not already present on the node.",
    "Always" => "policy" : "Always pull the image before starting the container.",
    "Never" => "policy" : "Use only an image already present on the node.",
];

pub const RESTART_POLICIES: &[Choice] = choices![
    "Always" => "default" : "Restart containers whenever they stop.",
    "OnFailure" => "policy" : "Restart only containers that exit with an error.",
    "Never" => "policy" : "Never restart containers.",
];

pub const CONTAINER_RESTART_POLICIES: &[Choice] = choices![
    "Always" => "sidecar" : "Restart this init container after it exits.",
    "Never" => "default" : "Run this init container to completion.",
];

pub const PROTOCOLS: &[Choice] = choices![
    "TCP" => "default" : "Transmission Control Protocol.",
    "UDP" => "protocol" : "User Datagram Protocol.",
    "SCTP" => "protocol" : "Stream Control Transmission Protocol.",
];

pub const SERVICE_TYPES: &[Choice] = choices![
    "ClusterIP" => "default" : "Expose the Service on a cluster-internal virtual IP.",
    "NodePort" => "type" : "Expose the Service on a static port on every node.",
    "LoadBalancer" => "type" : "Expose the Service through a cloud load balancer.",
    "ExternalName" => "type" : "Map the Service to an external DNS name.",
];

pub const TRAFFIC_POLICIES: &[Choice] = choices![
    "Cluster" => "default" : "Route traffic to any ready endpoint in the cluster.",
    "Local" => "policy" : "Route only to endpoints on the receiving node.",
];

pub const SESSION_AFFINITIES: &[Choice] = choices![
    "None" => "default" : "Route each connection independently.",
    "ClientIP" => "policy" : "Stick a client IP to the same pod for a timeout window.",
];

pub const IP_FAMILY_POLICIES: &[Choice] = choices![
    "SingleStack" => "default" : "Allocate one address family.",
    "PreferDualStack" => "policy" : "Use dual-stack when supported, otherwise one family.",
    "DualStack" => "policy" : "Require both IPv4 and IPv6 addresses.",
];

pub const DNS_POLICIES: &[Choice] = choices![
    "ClusterFirst" => "default" : "Use cluster DNS, forwarding external lookups upstream.",
    "ClusterFirstWithHostNet" => "policy" : "Use cluster DNS even when hostNetwork is enabled.",
    "Default" => "policy" : "Inherit DNS settings from the node.",
    "None" => "policy" : "Use only custom DNS settings from dnsConfig.",
];

pub const PREEMPTION_POLICIES: &[Choice] = choices![
    "PreemptLowerPriority" => "default" : "Preempt lower-priority pods when scheduling.",
    "Never" => "policy" : "Wait in the queue instead of preempting pods.",
];

pub const TERMINATION_MESSAGE_POLICIES: &[Choice] = choices![
    "File" => "default" : "Read a termination message from the message file.",
    "FallbackToLogsOnError" => "policy" : "Fall back to container logs after an error.",
];

pub const MOUNT_PROPAGATIONS: &[Choice] = choices![
    "None" => "default" : "Do not propagate mounts.",
    "HostToContainer" => "policy" : "Receive host mounts in the container.",
    "Bidirectional" => "policy" : "Propagate mounts in both directions.",
];

pub const HTTP_SCHEMES: &[Choice] = choices![
    "HTTP" => "default" : "Send the probe over plain HTTP.",
    "HTTPS" => "scheme" : "Send the probe over HTTPS.",
];

pub const SECCOMP_PROFILE_TYPES: &[Choice] = choices![
    "RuntimeDefault" => "default" : "Use the container runtime's default seccomp profile.",
    "Localhost" => "profile" : "Use a profile file present on the node.",
    "Unconfined" => "profile" : "Run without a seccomp profile.",
];

pub const FS_GROUP_CHANGE_POLICIES: &[Choice] = choices![
    "OnRootMismatch" => "default" : "Change ownership only when root permissions do not match.",
    "Always" => "policy" : "Always change volume ownership and permissions.",
];

pub const POD_OS_NAMES: &[Choice] = choices![
    "linux" => "default" : "Schedule the pod on Linux nodes.",
    "windows" => "platform" : "Schedule the pod on Windows nodes.",
];

pub const SECRET_TYPES: &[Choice] = choices![
    "Opaque" => "default" : "Arbitrary user-defined key/value data.",
    "kubernetes.io/tls" => "TLS" : "TLS certificate and private key (tls.crt and tls.key).",
    "kubernetes.io/dockerconfigjson" => "registry" : "Docker registry credentials (.dockerconfigjson).",
    "kubernetes.io/basic-auth" => "auth" : "Basic auth credentials (username and password).",
    "kubernetes.io/ssh-auth" => "auth" : "SSH authentication credentials (ssh-privatekey).",
    "kubernetes.io/service-account-token" => "token" : "Legacy ServiceAccount token secret.",
    "bootstrap.kubernetes.io/token" => "cluster" : "Bootstrap token for joining clusters.",
];

pub const COMPLETION_MODES: &[Choice] = choices![
    "NonIndexed" => "default" : "Treat all successful pods as a single completion pool.",
    "Indexed" => "mode" : "Track completions by pod index.",
];

pub const POD_REPLACEMENT_POLICIES: &[Choice] = choices![
    "TerminatingOrFailed" => "default" : "Replace pods once they begin terminating or fail.",
    "Failed" => "policy" : "Replace pods only after they fail.",
];

pub const CONCURRENCY_POLICIES: &[Choice] = choices![
    "Allow" => "default" : "Allow new runs while previous runs are active.",
    "Forbid" => "policy" : "Skip the new run while a previous run is active.",
    "Replace" => "policy" : "Replace the active run with the new run.",
];

pub const PATH_TYPES: &[Choice] = choices![
    "Prefix" => "default" : "Match path prefixes split on slashes.",
    "Exact" => "policy" : "Match only the exact URL path.",
    "ImplementationSpecific" => "policy" : "Leave path matching to the Ingress controller.",
];

pub const VOLUME_MODES: &[Choice] = choices![
    "Filesystem" => "default" : "Format and mount the volume as a filesystem.",
    "Block" => "mode" : "Expose the volume as a raw block device.",
];

pub const PV_RECLAIM_POLICIES: &[Choice] = choices![
    "Retain" => "policy" : "Keep the volume and its data after the claim is deleted.",
    "Delete" => "policy" : "Delete the volume when its claim is deleted.",
    "Recycle" => "deprecated" : "Wipe the volume with a scrub and make it available again.",
];

pub const STORAGE_CLASS_RECLAIM_POLICIES: &[Choice] = choices![
    "Delete" => "default" : "Delete dynamically provisioned volumes when claims are deleted.",
    "Retain" => "policy" : "Keep dynamically provisioned volumes after claim deletion.",
];

pub const VOLUME_BINDING_MODES: &[Choice] = choices![
    "Immediate" => "default" : "Bind and provision volumes as soon as claims are created.",
    "WaitForFirstConsumer" => "policy" : "Wait until a pod using the claim is scheduled.",
];

pub const METRIC_TYPES: &[Choice] = choices![
    "Resource" => "resource" : "Scale from CPU or memory requests and limits.",
    "Pods" => "pods" : "Scale from a metric averaged across pods.",
    "Object" => "object" : "Scale from a metric on another Kubernetes object.",
    "External" => "external" : "Scale from a metric from outside the cluster.",
    "ContainerResource" => "container" : "Scale from a metric for a specific container.",
];

pub const METRIC_TARGET_TYPES: &[Choice] = choices![
    "Utilization" => "percent" : "Target usage as a percentage of the request.",
    "AverageValue" => "quantity" : "Target average absolute metric value.",
    "Value" => "quantity" : "Target absolute metric value.",
];

pub const HEALTH_POLICIES: &[Choice] = choices![
    "IfHealthyBudget" => "default" : "Only evict unhealthy pods when the budget allows.",
    "AlwaysAllow" => "policy" : "Evict unhealthy pods even when the budget is exhausted.",
];

pub const SUBJECT_KINDS: &[Choice] = choices![
    "User" => "subject" : "A named user.",
    "Group" => "subject" : "A named group.",
    "ServiceAccount" => "subject" : "A ServiceAccount in a namespace.",
];

pub const ROLE_REF_KINDS: &[Choice] = choices![
    "Role" => "namespaced" : "A namespaced Role.",
    "ClusterRole" => "cluster" : "A ClusterRole granting cluster or namespaced rules.",
];

pub const POLICY_TYPES: &[Choice] = choices![
    "Ingress" => "direction" : "Apply policy to inbound traffic.",
    "Egress" => "direction" : "Apply policy to outbound traffic.",
];

pub const IP_FAMILIES: &[Choice] = choices![
    "IPv4" => "family" : "IPv4 address family.",
    "IPv6" => "family" : "IPv6 address family.",
];

pub const ACCESS_MODES: &[Choice] = choices![
    "ReadWriteOnce" => "mode" : "Mounted read-write by a single node.",
    "ReadOnlyMany" => "mode" : "Mounted read-only by many nodes.",
    "ReadWriteMany" => "mode" : "Mounted read-write by many nodes.",
    "ReadWriteOncePod" => "mode" : "Mounted read-write by a single pod.",
];

pub const RBAC_VERBS: &[Choice] = choices![
    "get" => "verb" : "Read a single resource.",
    "list" => "verb" : "List resources in a collection.",
    "watch" => "verb" : "Watch resources for changes.",
    "create" => "verb" : "Create a new resource.",
    "update" => "verb" : "Modify an existing resource.",
    "patch" => "verb" : "Partially modify an existing resource.",
    "delete" => "verb" : "Delete a single resource.",
    "deletecollection" => "verb" : "Delete a collection of resources.",
    "use" => "verb" : "Use a pod security policy or similar special resource.",
    "bind" => "verb" : "Bind roles to subjects.",
    "escalate" => "verb" : "Grant permissions beyond your own.",
    "impersonate" => "verb" : "Act as another user or service account.",
];

pub const RBAC_API_GROUPS: &[Choice] = choices![
    "" => "core" : "The legacy core API group.",
    "apps" => "group" : "Deployments, StatefulSets, DaemonSets and ReplicaSets.",
    "batch" => "group" : "Jobs and CronJobs.",
    "networking.k8s.io" => "group" : "Ingress and NetworkPolicy resources.",
    "rbac.authorization.k8s.io" => "group" : "Roles and bindings.",
    "storage.k8s.io" => "group" : "Storage classes and volume resources.",
    "policy" => "group" : "Pod disruption budgets.",
    "autoscaling" => "group" : "HorizontalPodAutoscalers.",
    "apiextensions.k8s.io" => "group" : "CustomResourceDefinitions.",
];

pub const RBAC_RESOURCES: &[Choice] = choices![
    "pods" => "resource" : "Pod resources.",
    "services" => "resource" : "Service resources.",
    "configmaps" => "resource" : "ConfigMap resources.",
    "secrets" => "resource" : "Secret resources.",
    "deployments" => "resource" : "Deployment resources.",
    "statefulsets" => "resource" : "StatefulSet resources.",
    "daemonsets" => "resource" : "DaemonSet resources.",
    "jobs" => "resource" : "Job resources.",
    "cronjobs" => "resource" : "CronJob resources.",
    "ingresses" => "resource" : "Ingress resources.",
    "serviceaccounts" => "resource" : "ServiceAccount resources.",
    "nodes" => "resource" : "Node resources.",
    "persistentvolumeclaims" => "resource" : "PersistentVolumeClaim resources.",
    "namespaces" => "resource" : "Namespace resources.",
];

pub const LINUX_CAPABILITIES: &[Choice] = choices![
    "NET_BIND_SERVICE" => "capability" : "Bind to privileged ports below 1024.",
    "NET_ADMIN" => "capability" : "Configure network interfaces and routing.",
    "NET_RAW" => "capability" : "Use raw and packet sockets.",
    "SYS_TIME" => "capability" : "Set the system clock.",
    "SYS_PTRACE" => "capability" : "Trace arbitrary processes with ptrace.",
    "SYS_ADMIN" => "capability" : "Perform broad system administration operations.",
    "SYS_MODULE" => "capability" : "Load and unload kernel modules.",
    "SYS_RESOURCE" => "capability" : "Override resource limits.",
    "SYS_NICE" => "capability" : "Raise process priority and set CPU affinity.",
    "SYS_CHROOT" => "capability" : "Change the root directory with chroot.",
    "CHOWN" => "capability" : "Change file ownership.",
    "DAC_OVERRIDE" => "capability" : "Bypass file read, write and execute permission checks.",
    "KILL" => "capability" : "Send signals to arbitrary processes.",
    "IPC_LOCK" => "capability" : "Lock memory and shared memory segments.",
    "AUDIT_WRITE" => "capability" : "Write records to the kernel audit log.",
];

pub const DEPLOYMENT_STRATEGY_FIELDS: &[Field] = fields![
    "type" => "string" : "RollingUpdate or Recreate.",
    "rollingUpdate" => "object" : "Rolling update parameters.",
];

pub const ROLLING_UPDATE_DEPLOYMENT_FIELDS: &[Field] = fields![
    "maxUnavailable" => "integer | string" : "Maximum pods unavailable during an update.",
    "maxSurge" => "integer | string" : "Maximum pods created above desired replicas.",
];

pub const STATEFULSET_UPDATE_STRATEGY_FIELDS: &[Field] = fields![
    "type" => "string" : "RollingUpdate or OnDelete.",
    "rollingUpdate" => "object" : "Rolling update parameters.",
];

pub const ROLLING_UPDATE_STATEFULSET_FIELDS: &[Field] = fields![
    "partition" => "integer" : "Ordinally highest pods to update.",
    "maxUnavailable" => "integer | string" : "Maximum pods unavailable during an update.",
];

pub const DAEMONSET_UPDATE_STRATEGY_FIELDS: &[Field] = fields![
    "type" => "string" : "RollingUpdate or OnDelete.",
    "rollingUpdate" => "object" : "Rolling update parameters.",
];

pub const ROLLING_UPDATE_DAEMONSET_FIELDS: &[Field] = fields![
    "maxUnavailable" => "integer | string" : "Maximum pods unavailable during an update.",
    "maxSurge" => "integer | string" : "Maximum pods created above desired replicas.",
];

pub const PVC_STORAGE_REQUEST_FIELDS: &[Field] = fields![
    "storage" => "quantity" : "Requested storage capacity, such as 10Gi.",
];

pub const NODE_SELECTOR_KEY_FIELDS: &[Field] = fields![
    "kubernetes.io/os" => "label" : "Operating system of the node: linux or windows.",
    "kubernetes.io/arch" => "label" : "CPU architecture: amd64, arm64 and so on.",
    "kubernetes.io/hostname" => "label" : "Hostname of the node.",
    "node.kubernetes.io/instance-type" => "label" : "Cloud instance type of the node.",
    "topology.kubernetes.io/region" => "label" : "Region the node runs in.",
    "topology.kubernetes.io/zone" => "label" : "Availability zone of the node.",
    "node-role.kubernetes.io/control-plane" => "label" : "Marks a control-plane node.",
];

pub const OBJECT_CLAIM_REF_FIELDS: &[Field] = fields![
    "apiVersion" => "string" : "API version of the referenced object.",
    "kind" => "string" : "Kind of the referenced object.",
    "name" => "string" : "Name of the referenced object.",
    "namespace" => "string" : "Namespace of the referenced object.",
    "uid" => "string" : "UID of the referenced object.",
];

pub const LOCAL_VOLUME_SOURCE_FIELDS: &[Field] = fields![
    "path" => "string" : "Path to the local volume on the node.",
];

pub const PV_NODE_AFFINITY_FIELDS: &[Field] = fields![
    "required" => "object" : "Node selector terms required to access the volume.",
];

pub const HOST_PATH_TYPES: &[Choice] = choices![
    "DirectoryOrCreate" => "type" : "Directory created on the host if it does not exist.",
    "Directory" => "type" : "An existing directory on the host.",
    "FileOrCreate" => "type" : "File created on the host if it does not exist.",
    "File" => "type" : "An existing file on the host.",
    "Socket" => "type" : "A Unix socket on the host.",
    "CharDevice" => "type" : "A character device on the host.",
    "BlockDevice" => "type" : "A block device on the host.",
];

pub const TOLERATION_OPERATORS: &[Choice] = choices![
    "Equal" => "default" : "Match when the taint key and value both match.",
    "Exists" => "operator" : "Match when the taint key exists, regardless of value.",
];

pub const TAINT_EFFECTS: &[Choice] = choices![
    "NoSchedule" => "effect" : "Do not schedule new pods onto the node.",
    "PreferNoSchedule" => "effect" : "Prefer not to schedule pods onto the node.",
    "NoExecute" => "effect" : "Evict pods that do not tolerate the taint.",
];

pub const SPREAD_POLICIES: &[Choice] = choices![
    "DoNotSchedule" => "default" : "Hold scheduling until the spread requirement is met.",
    "ScheduleAnyway" => "policy" : "Schedule the pod even when the spread is skewed.",
];

pub const HONOR_IGNORE: &[Choice] = choices![
    "Honor" => "default" : "Account for node affinity or taints when spreading pods.",
    "Ignore" => "policy" : "Ignore node affinity or taints when spreading pods.",
];

pub const SELECTOR_OPERATORS: &[Choice] = choices![
    "In" => "operator" : "Label value is in the provided set.",
    "NotIn" => "operator" : "Label value is not in the provided set.",
    "Exists" => "operator" : "Label key exists.",
    "DoesNotExist" => "operator" : "Label key does not exist.",
    "Gt" => "operator" : "Label value is greater than the provided integer.",
    "Lt" => "operator" : "Label value is less than the provided integer.",
];

pub const KINDS: &[KindInfo] = &[
    KindInfo {
        name: "Deployment",
        api_version: "apps/v1",
        doc: "Declarative rollout and scaling for replicated pods.",
    },
    KindInfo {
        name: "StatefulSet",
        api_version: "apps/v1",
        doc: "Pods with stable identities and persistent storage.",
    },
    KindInfo {
        name: "DaemonSet",
        api_version: "apps/v1",
        doc: "One pod on every matching node.",
    },
    KindInfo {
        name: "ReplicaSet",
        api_version: "apps/v1",
        doc: "Maintains a stable set of replica pods.",
    },
    KindInfo {
        name: "Pod",
        api_version: "v1",
        doc: "Smallest deployable unit: one or more containers.",
    },
    KindInfo {
        name: "Service",
        api_version: "v1",
        doc: "Stable network endpoint for a set of pods.",
    },
    KindInfo {
        name: "ConfigMap",
        api_version: "v1",
        doc: "Non-confidential configuration data.",
    },
    KindInfo {
        name: "Secret",
        api_version: "v1",
        doc: "Confidential data such as credentials and certificates.",
    },
    KindInfo {
        name: "Job",
        api_version: "batch/v1",
        doc: "Run pods to completion.",
    },
    KindInfo {
        name: "CronJob",
        api_version: "batch/v1",
        doc: "Run Jobs on a repeating schedule.",
    },
    KindInfo {
        name: "Ingress",
        api_version: "networking.k8s.io/v1",
        doc: "HTTP and HTTPS routing to Services.",
    },
    KindInfo {
        name: "NetworkPolicy",
        api_version: "networking.k8s.io/v1",
        doc: "Pod-level network traffic rules.",
    },
    KindInfo {
        name: "ServiceAccount",
        api_version: "v1",
        doc: "Identity used by pods when calling the API.",
    },
    KindInfo {
        name: "Role",
        api_version: "rbac.authorization.k8s.io/v1",
        doc: "Namespaced RBAC permissions.",
    },
    KindInfo {
        name: "ClusterRole",
        api_version: "rbac.authorization.k8s.io/v1",
        doc: "Cluster-scoped RBAC permissions.",
    },
    KindInfo {
        name: "RoleBinding",
        api_version: "rbac.authorization.k8s.io/v1",
        doc: "Grant a Role to subjects in a namespace.",
    },
    KindInfo {
        name: "ClusterRoleBinding",
        api_version: "rbac.authorization.k8s.io/v1",
        doc: "Grant a ClusterRole cluster-wide.",
    },
    KindInfo {
        name: "Namespace",
        api_version: "v1",
        doc: "Virtual cluster and scope for names.",
    },
    KindInfo {
        name: "PersistentVolumeClaim",
        api_version: "v1",
        doc: "Request for persistent storage.",
    },
    KindInfo {
        name: "PersistentVolume",
        api_version: "v1",
        doc: "Cluster-level storage resource.",
    },
    KindInfo {
        name: "HorizontalPodAutoscaler",
        api_version: "autoscaling/v2",
        doc: "Scale workload replicas from metrics.",
    },
    KindInfo {
        name: "PodDisruptionBudget",
        api_version: "policy/v1",
        doc: "Limit voluntary disruptions of pods.",
    },
    KindInfo {
        name: "StorageClass",
        api_version: "storage.k8s.io/v1",
        doc: "Dynamic storage provisioning profile.",
    },
    KindInfo {
        name: "IngressClass",
        api_version: "networking.k8s.io/v1",
        doc: "Ingress controller implementation.",
    },
    KindInfo {
        name: "CustomResourceDefinition",
        api_version: "apiextensions.k8s.io/v1",
        doc: "Define a custom Kubernetes API.",
    },
    KindInfo {
        name: "ReplicationController",
        api_version: "v1",
        doc: "Legacy replicated pod controller.",
    },
    KindInfo {
        name: "LimitRange",
        api_version: "v1",
        doc: "Default and limit resource bounds for a namespace.",
    },
    KindInfo {
        name: "ResourceQuota",
        api_version: "v1",
        doc: "Namespace-wide aggregate resource quotas.",
    },
    KindInfo {
        name: "Endpoints",
        api_version: "v1",
        doc: "Backend addresses for a Service.",
    },
    KindInfo {
        name: "PodTemplate",
        api_version: "v1",
        doc: "Reusable pod template object.",
    },
    KindInfo {
        name: "Node",
        api_version: "v1",
        doc: "Worker or control-plane node.",
    },
    KindInfo {
        name: "CSIDriver",
        api_version: "storage.k8s.io/v1",
        doc: "CSI driver installation and capabilities.",
    },
    KindInfo {
        name: "CSINode",
        api_version: "storage.k8s.io/v1",
        doc: "CSI driver state registered on a node.",
    },
    KindInfo {
        name: "VolumeAttachment",
        api_version: "storage.k8s.io/v1",
        doc: "CSI volume attach request.",
    },
    KindInfo {
        name: "PriorityClass",
        api_version: "scheduling.k8s.io/v1",
        doc: "Pod scheduling priority class.",
    },
    KindInfo {
        name: "RuntimeClass",
        api_version: "node.k8s.io/v1",
        doc: "Container runtime configuration.",
    },
    KindInfo {
        name: "Lease",
        api_version: "coordination.k8s.io/v1",
        doc: "Lightweight coordination lease.",
    },
    KindInfo {
        name: "EndpointSlice",
        api_version: "discovery.k8s.io/v1",
        doc: "Scalable endpoint list for a Service.",
    },
    KindInfo {
        name: "MutatingWebhookConfiguration",
        api_version: "admissionregistration.k8s.io/v1",
        doc: "Mutating admission webhook registration.",
    },
    KindInfo {
        name: "ValidatingWebhookConfiguration",
        api_version: "admissionregistration.k8s.io/v1",
        doc: "Validating admission webhook registration.",
    },
    KindInfo {
        name: "FlowSchema",
        api_version: "flowcontrol.apiserver.k8s.io/v1",
        doc: "API server priority-level flow schema.",
    },
    KindInfo {
        name: "PriorityLevelConfiguration",
        api_version: "flowcontrol.apiserver.k8s.io/v1",
        doc: "API server priority-level concurrency limits.",
    },
    KindInfo {
        name: "CertificateSigningRequest",
        api_version: "certificates.k8s.io/v1",
        doc: "Request a signed client or server certificate.",
    },
];

pub const API_VERSIONS: &[(&str, &str)] = &[
    ("v1", "Core API group: pods, services, config and storage."),
    (
        "apps/v1",
        "Workload controllers: Deployments, StatefulSets, DaemonSets.",
    ),
    ("batch/v1", "Jobs and CronJobs."),
    (
        "networking.k8s.io/v1",
        "Ingress, IngressClass and NetworkPolicy.",
    ),
    (
        "rbac.authorization.k8s.io/v1",
        "Roles, ClusterRoles and bindings.",
    ),
    ("storage.k8s.io/v1", "StorageClasses and CSI resources."),
    ("policy/v1", "PodDisruptionBudgets."),
    (
        "autoscaling/v2",
        "HorizontalPodAutoscaler with flexible metrics.",
    ),
    ("autoscaling/v1", "Legacy HorizontalPodAutoscaler API."),
    ("apiextensions.k8s.io/v1", "CustomResourceDefinitions."),
    ("admissionregistration.k8s.io/v1", "Admission webhooks."),
    ("scheduling.k8s.io/v1", "PriorityClasses."),
    ("coordination.k8s.io/v1", "Leases."),
    ("discovery.k8s.io/v1", "EndpointSlices."),
    ("node.k8s.io/v1", "RuntimeClasses."),
    ("certificates.k8s.io/v1", "CertificateSigningRequests."),
    (
        "flowcontrol.apiserver.k8s.io/v1",
        "API server flow control.",
    ),
];

/// A dynamic value suggestion, with owned fields for kind and API version lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValueChoice {
    pub value: String,
    pub detail: Option<String>,
    pub doc: Option<String>,
}

pub fn kind_choices(api_version: &str) -> Vec<ValueChoice> {
    let api_version = api_version
        .trim()
        .trim_matches(|ch| ch == '"' || ch == '\'');
    if !api_version.is_empty()
        && !KINDS
            .iter()
            .any(|kind| kind.api_version.eq_ignore_ascii_case(api_version))
    {
        return Vec::new();
    }
    KINDS
        .iter()
        .filter(|kind| api_version.is_empty() || kind.api_version.eq_ignore_ascii_case(api_version))
        .map(|kind| ValueChoice {
            value: kind.name.to_string(),
            detail: Some(kind.api_version.to_string()),
            doc: Some(kind.doc.to_string()),
        })
        .collect()
}

pub fn api_version_choices(kind: &str) -> Vec<ValueChoice> {
    let kind = kind.trim().trim_matches(|ch| ch == '"' || ch == '\'');
    let recommended = KINDS
        .iter()
        .find(|info| info.name.eq_ignore_ascii_case(kind))
        .map(|info| info.api_version);
    let mut choices = Vec::with_capacity(API_VERSIONS.len());
    for (version, doc) in API_VERSIONS {
        let detail = if recommended == Some(*version) {
            format!("Recommended for {kind}")
        } else {
            "API version".to_string()
        };
        choices.push(ValueChoice {
            value: (*version).to_string(),
            detail: Some(detail),
            doc: Some((*doc).to_string()),
        });
    }
    if let Some(recommended) = recommended {
        if let Some(index) = choices
            .iter()
            .position(|choice| choice.value == recommended)
        {
            let choice = choices.remove(index);
            choices.insert(0, choice);
        }
    }
    choices
}

fn path_segs(path: &[String]) -> Vec<&str> {
    path.iter().map(String::as_str).collect()
}

fn starts_path(path: &[String], expected: &[&str]) -> bool {
    path.len() >= expected.len()
        && path
            .iter()
            .take(expected.len())
            .zip(expected.iter())
            .all(|(actual, wanted)| actual.as_str() == *wanted)
}

fn ends_with(segs: &[&str], expected: &[&str]) -> bool {
    segs.len() >= expected.len() && &segs[segs.len() - expected.len()..] == expected
}

fn root_fields(kind: &str) -> &'static [Field] {
    match kind {
        "" => ROOT_FIELDS,
        "ConfigMap" => CONFIGMAP_ROOT_FIELDS,
        "Secret" => SECRET_ROOT_FIELDS,
        "ServiceAccount" => SERVICE_ACCOUNT_ROOT_FIELDS,
        "Role" | "ClusterRole" => RBAC_ROLE_ROOT_FIELDS,
        "RoleBinding" | "ClusterRoleBinding" => RBAC_BINDING_ROOT_FIELDS,
        "StorageClass" => STORAGE_CLASS_ROOT_FIELDS,
        _ => WORKLOAD_ROOT_FIELDS,
    }
}

fn pod_relative<'a>(kind: &str, path: &'a [String]) -> Option<&'a [String]> {
    let take = |prefix: &[&str]| -> Option<&'a [String]> {
        if starts_path(path, prefix) {
            Some(&path[prefix.len()..])
        } else {
            None
        }
    };
    match kind {
        "Pod" => take(&["spec"]),
        "Deployment"
        | "StatefulSet"
        | "DaemonSet"
        | "ReplicaSet"
        | "ReplicationController"
        | "Job" => take(&["spec", "template", "spec"]),
        "CronJob" => take(&["spec", "jobTemplate", "spec", "template", "spec"]),
        _ => take(&["spec", "template", "spec"])
            .or_else(|| take(&["spec", "jobTemplate", "spec", "template", "spec"])),
    }
}

fn metadata_fields(segs: &[&str]) -> Option<&'static [Field]> {
    match segs {
        ["metadata"] => Some(METADATA_FIELDS),
        ["metadata", "labels"] => Some(LABEL_FIELDS),
        ["metadata", "ownerReferences"] => Some(OWNER_REFERENCE_FIELDS),
        _ => None,
    }
}

fn is_pod_affinity(name: &str) -> bool {
    matches!(name, "podAffinity" | "podAntiAffinity")
}

fn pod_fields(rel: &[String]) -> Option<&'static [Field]> {
    let r = path_segs(rel);
    if let Some((first, rest)) = r.split_first() {
        if matches!(
            *first,
            "containers" | "initContainers" | "ephemeralContainers"
        ) {
            return container_fields(rest);
        }
        if *first == "volumes" {
            return volume_fields(rest);
        }
    }
    match r.as_slice() {
        [] => Some(POD_SPEC_FIELDS),
        ["imagePullSecrets"] => Some(LOCAL_OBJECT_REFERENCE_FIELDS),
        ["securityContext"] => Some(POD_SECURITY_CONTEXT_FIELDS),
        ["securityContext", "seccompProfile"] => Some(SECCOMP_PROFILE_FIELDS),
        ["securityContext", "seLinuxOptions"] => Some(SELINUX_OPTIONS_FIELDS),
        ["securityContext", "sysctls"] => Some(SYSCTL_FIELDS),
        ["affinity"] => Some(AFFINITY_FIELDS),
        ["affinity", "nodeAffinity"] => Some(NODE_AFFINITY_FIELDS),
        ["affinity", "nodeAffinity", "requiredDuringSchedulingIgnoredDuringExecution"] => {
            Some(NODE_SELECTOR_FIELDS)
        }
        ["affinity", "nodeAffinity", "requiredDuringSchedulingIgnoredDuringExecution", "nodeSelectorTerms"] => {
            Some(NODE_SELECTOR_TERM_FIELDS)
        }
        ["affinity", "nodeAffinity", "preferredDuringSchedulingIgnoredDuringExecution"] => {
            Some(PREFERRED_NODE_SELECTOR_TERM_FIELDS)
        }
        ["affinity", "nodeAffinity", "preferredDuringSchedulingIgnoredDuringExecution", "preference"] => {
            Some(NODE_SELECTOR_TERM_FIELDS)
        }
        ["affinity", affinity, "requiredDuringSchedulingIgnoredDuringExecution"]
            if is_pod_affinity(affinity) =>
        {
            Some(POD_AFFINITY_TERM_FIELDS)
        }
        ["affinity", affinity, "preferredDuringSchedulingIgnoredDuringExecution"]
            if is_pod_affinity(affinity) =>
        {
            Some(WEIGHTED_POD_AFFINITY_TERM_FIELDS)
        }
        ["affinity", affinity, "preferredDuringSchedulingIgnoredDuringExecution", "podAffinityTerm"]
            if is_pod_affinity(affinity) =>
        {
            Some(POD_AFFINITY_TERM_FIELDS)
        }
        ["affinity", affinity] if is_pod_affinity(affinity) => Some(POD_AFFINITY_FIELDS),
        ["tolerations"] => Some(TOLERATION_FIELDS),
        ["topologySpreadConstraints"] => Some(TOPOLOGY_SPREAD_CONSTRAINT_FIELDS),
        ["dnsConfig"] => Some(DNS_CONFIG_FIELDS),
        ["os"] => Some(POD_OS_FIELDS),
        ["nodeSelector"] => Some(NODE_SELECTOR_KEY_FIELDS),
        _ => None,
    }
}

fn container_fields(sub: &[&str]) -> Option<&'static [Field]> {
    match sub {
        [] => Some(CONTAINER_FIELDS),
        ["ports"] => Some(CONTAINER_PORT_FIELDS),
        ["env"] => Some(ENV_VAR_FIELDS),
        ["env", "valueFrom"] => Some(ENV_VALUE_FROM_FIELDS),
        ["env", "valueFrom", "configMapKeyRef" | "secretKeyRef"] => Some(KEY_REF_FIELDS),
        ["env", "valueFrom", "fieldRef"] => Some(FIELD_REF_FIELDS),
        ["env", "valueFrom", "resourceFieldRef"] => Some(RESOURCE_FIELD_REF_FIELDS),
        ["envFrom"] => Some(ENV_FROM_FIELDS),
        ["envFrom", "configMapRef" | "secretRef"] => Some(LOCAL_OBJECT_REFERENCE_FIELDS),
        ["volumeMounts"] => Some(VOLUME_MOUNT_FIELDS),
        ["volumeDevices"] => Some(DEVICE_FIELDS),
        ["resources"] => Some(RESOURCE_REQUIREMENTS_FIELDS),
        ["resources", "limits" | "requests"] => Some(RESOURCE_NAME_FIELDS),
        ["lifecycle"] => Some(LIFECYCLE_FIELDS),
        ["lifecycle", "postStart" | "preStop"] => Some(LIFECYCLE_HANDLER_FIELDS),
        ["lifecycle", "postStart" | "preStop", "exec"] => Some(EXEC_ACTION_FIELDS),
        ["lifecycle", "postStart" | "preStop", "httpGet"] => Some(HTTP_GET_ACTION_FIELDS),
        ["lifecycle", "postStart" | "preStop", "httpGet", "httpHeaders"] => {
            Some(HTTP_HEADER_FIELDS)
        }
        ["lifecycle", "postStart" | "preStop", "tcpSocket"] => Some(TCP_SOCKET_ACTION_FIELDS),
        ["lifecycle", "postStart" | "preStop", "sleep"] => Some(SLEEP_ACTION_FIELDS),
        ["securityContext"] => Some(CONTAINER_SECURITY_CONTEXT_FIELDS),
        ["securityContext", "capabilities"] => Some(CAPABILITIES_FIELDS),
        ["securityContext", "seccompProfile"] => Some(SECCOMP_PROFILE_FIELDS),
        ["securityContext", "seLinuxOptions"] => Some(SELINUX_OPTIONS_FIELDS),
        [probe] if is_probe(probe) => Some(PROBE_FIELDS),
        [probe, "exec"] if is_probe(probe) => Some(EXEC_ACTION_FIELDS),
        [probe, "httpGet"] if is_probe(probe) => Some(HTTP_GET_ACTION_FIELDS),
        [probe, "httpGet", "httpHeaders"] if is_probe(probe) => Some(HTTP_HEADER_FIELDS),
        [probe, "tcpSocket"] if is_probe(probe) => Some(TCP_SOCKET_ACTION_FIELDS),
        [probe, "grpc"] if is_probe(probe) => Some(GRPC_ACTION_FIELDS),
        _ => None,
    }
}

fn is_probe(name: &&str) -> bool {
    matches!(*name, "livenessProbe" | "readinessProbe" | "startupProbe")
}

fn volume_fields(sub: &[&str]) -> Option<&'static [Field]> {
    match sub {
        [] => Some(VOLUME_FIELDS),
        ["hostPath"] => Some(HOST_PATH_VOLUME_SOURCE_FIELDS),
        ["emptyDir"] => Some(EMPTY_DIR_VOLUME_SOURCE_FIELDS),
        ["persistentVolumeClaim"] => Some(PVC_VOLUME_SOURCE_FIELDS),
        ["configMap"] => Some(CONFIGMAP_VOLUME_SOURCE_FIELDS),
        ["secret"] => Some(SECRET_VOLUME_SOURCE_FIELDS),
        ["downwardAPI"] => Some(DOWNWARD_API_VOLUME_SOURCE_FIELDS),
        ["downwardAPI", "items"] => Some(DOWNWARD_API_VOLUME_FILE_FIELDS),
        ["configMap", "items"] | ["secret", "items"] => Some(KEY_TO_PATH_FIELDS),
        ["projected"] => Some(PROJECTED_VOLUME_SOURCE_FIELDS),
        ["projected", "sources"] => Some(VOLUME_PROJECTION_FIELDS),
        ["projected", "sources", "secret"] => Some(PROJECTED_SECRET_FIELDS),
        ["projected", "sources", "configMap"] => Some(PROJECTED_CONFIGMAP_FIELDS),
        ["projected", "sources", "downwardAPI"] => Some(DOWNWARD_API_VOLUME_SOURCE_FIELDS),
        ["projected", "sources", "downwardAPI", "items"] => Some(DOWNWARD_API_VOLUME_FILE_FIELDS),
        ["projected", "sources", "secret", "items"]
        | ["projected", "sources", "configMap", "items"] => Some(KEY_TO_PATH_FIELDS),
        ["projected", "sources", "serviceAccountToken"] => {
            Some(SERVICE_ACCOUNT_TOKEN_PROJECTION_FIELDS)
        }
        ["nfs"] => Some(NFS_VOLUME_SOURCE_FIELDS),
        ["csi"] => Some(CSI_VOLUME_SOURCE_FIELDS),
        ["csi", "nodePublishSecretRef"] => Some(LOCAL_OBJECT_REFERENCE_FIELDS),
        ["ephemeral"] => Some(EPHEMERAL_VOLUME_SOURCE_FIELDS),
        ["ephemeral", "volumeClaimTemplate"] => Some(PVC_TEMPLATE_FIELDS),
        ["ephemeral", "volumeClaimTemplate", "metadata"] => Some(METADATA_FIELDS),
        ["ephemeral", "volumeClaimTemplate", "metadata", "labels"] => Some(LABEL_FIELDS),
        ["ephemeral", "volumeClaimTemplate", "spec"] => Some(PVC_SPEC_FIELDS),
        ["ephemeral", "volumeClaimTemplate", "spec", "resources"] => Some(VOLUME_RESOURCE_FIELDS),
        ["ephemeral", "volumeClaimTemplate", "spec", "resources", "requests"] => {
            Some(PVC_STORAGE_REQUEST_FIELDS)
        }
        ["ephemeral", "volumeClaimTemplate", "spec", "selector"] => Some(LABEL_SELECTOR_FIELDS),
        ["image"] => Some(IMAGE_VOLUME_SOURCE_FIELDS),
        _ => None,
    }
}

fn workload_fields(kind: &str, rest: &[&str]) -> Option<&'static [Field]> {
    let root = match kind {
        "Deployment" => DEPLOYMENT_SPEC_FIELDS,
        "StatefulSet" => STATEFULSET_SPEC_FIELDS,
        "DaemonSet" => DAEMONSET_SPEC_FIELDS,
        "ReplicaSet" | "ReplicationController" => REPLICASET_SPEC_FIELDS,
        _ => return None,
    };
    match rest {
        [] => Some(root),
        ["template"] => Some(POD_TEMPLATE_FIELDS),
        ["selector"] => Some(LABEL_SELECTOR_FIELDS),
        ["strategy"] if kind == "Deployment" => Some(DEPLOYMENT_STRATEGY_FIELDS),
        ["strategy", "rollingUpdate"] if kind == "Deployment" => {
            Some(ROLLING_UPDATE_DEPLOYMENT_FIELDS)
        }
        ["updateStrategy"] if kind == "StatefulSet" => Some(STATEFULSET_UPDATE_STRATEGY_FIELDS),
        ["updateStrategy", "rollingUpdate"] if kind == "StatefulSet" => {
            Some(ROLLING_UPDATE_STATEFULSET_FIELDS)
        }
        ["updateStrategy"] if kind == "DaemonSet" => Some(DAEMONSET_UPDATE_STRATEGY_FIELDS),
        ["updateStrategy", "rollingUpdate"] if kind == "DaemonSet" => {
            Some(ROLLING_UPDATE_DAEMONSET_FIELDS)
        }
        ["volumeClaimTemplates"] if kind == "StatefulSet" => Some(PVC_TEMPLATE_FIELDS),
        ["volumeClaimTemplates", "spec"] if kind == "StatefulSet" => Some(PVC_SPEC_FIELDS),
        ["volumeClaimTemplates", "spec", "resources"] if kind == "StatefulSet" => {
            Some(VOLUME_RESOURCE_FIELDS)
        }
        ["volumeClaimTemplates", "spec", "resources", "requests"] if kind == "StatefulSet" => {
            Some(PVC_STORAGE_REQUEST_FIELDS)
        }
        ["volumeClaimTemplates", "spec", "selector"] if kind == "StatefulSet" => {
            Some(LABEL_SELECTOR_FIELDS)
        }
        _ => None,
    }
}

/// Field suggestions for the mapping at the end of a structural YAML path.
pub fn fields_for(kind: &str, path: &[String]) -> Option<&'static [Field]> {
    if path.is_empty() {
        return Some(root_fields(kind));
    }
    let segs = path_segs(path);
    if let Some(rel) = pod_relative(kind, path) {
        if let Some(fields) = pod_fields(rel) {
            return Some(fields);
        }
    }
    match segs.as_slice() {
        ["metadata", ..] => {
            if let Some(fields) = metadata_fields(&segs) {
                return Some(fields);
            }
        }
        ["rules"] => return Some(RBAC_RULE_FIELDS),
        ["subjects"] => return Some(SUBJECT_FIELDS),
        ["roleRef"] => return Some(ROLE_REF_FIELDS),
        ["aggregationRule"] => return Some(AGGREGATION_RULE_FIELDS),
        ["aggregationRule", "clusterRoleSelectors"] => {
            return Some(CLUSTER_ROLE_SELECTOR_FIELDS);
        }
        ["secrets"] | ["imagePullSecrets"] => return Some(LOCAL_OBJECT_REFERENCE_FIELDS),
        _ => {}
    }
    if segs.first() == Some(&"spec") {
        let rest = &segs[1..];
        match kind {
            "Deployment" | "StatefulSet" | "DaemonSet" | "ReplicaSet" | "ReplicationController" => {
                if let Some(fields) = workload_fields(kind, rest) {
                    return Some(fields);
                }
            }
            "Job" => {
                let fields = match rest {
                    [] => Some(JOB_SPEC_FIELDS),
                    ["template"] => Some(POD_TEMPLATE_FIELDS),
                    _ => None,
                };
                if fields.is_some() {
                    return fields;
                }
            }
            "CronJob" => {
                let fields = match rest {
                    [] => Some(CRONJOB_SPEC_FIELDS),
                    ["jobTemplate"] => Some(CRONJOB_JOB_TEMPLATE_FIELDS),
                    ["jobTemplate", "spec"] => Some(JOB_SPEC_FIELDS),
                    ["jobTemplate", "spec", "template"] => Some(POD_TEMPLATE_FIELDS),
                    _ => None,
                };
                if fields.is_some() {
                    return fields;
                }
            }
            "Service" => {
                let fields = match rest {
                    [] => Some(SERVICE_SPEC_FIELDS),
                    ["ports"] => Some(SERVICE_PORT_FIELDS),
                    ["selector"] => Some(LABEL_FIELDS),
                    ["sessionAffinityConfig"] => Some(SESSION_AFFINITY_CONFIG_FIELDS),
                    ["sessionAffinityConfig", "clientIP"] => Some(CLIENT_IP_CONFIG_FIELDS),
                    _ => None,
                };
                if fields.is_some() {
                    return fields;
                }
            }
            "Ingress" => {
                if let Some(fields) = ingress_fields(rest) {
                    return Some(fields);
                }
            }
            "NetworkPolicy" => {
                let fields = match rest {
                    [] => Some(NETWORK_POLICY_SPEC_FIELDS),
                    ["podSelector"] => Some(LABEL_SELECTOR_FIELDS),
                    ["ingress" | "egress"] => Some(NETWORK_POLICY_RULE_FIELDS),
                    ["ingress" | "egress", "ports"] => Some(NETWORK_POLICY_PORT_FIELDS),
                    ["ingress", "from" | "egress", "to"] => Some(NETWORK_POLICY_PEER_FIELDS),
                    ["ingress", "from" | "egress", "to", "ipBlock"] => Some(IP_BLOCK_FIELDS),
                    _ => None,
                };
                if fields.is_some() {
                    return fields;
                }
            }
            "HorizontalPodAutoscaler" => {
                let fields = match rest {
                    [] => Some(HPA_SPEC_FIELDS),
                    ["scaleTargetRef"] => Some(SCALE_TARGET_REF_FIELDS),
                    ["metrics"] => Some(METRIC_SPEC_FIELDS),
                    ["metrics", "resource"] => Some(METRIC_RESOURCE_FIELDS),
                    ["metrics", "pods"] => Some(METRIC_PODS_FIELDS),
                    ["metrics", "object"] => Some(METRIC_OBJECT_FIELDS),
                    ["metrics", "external"] => Some(METRIC_EXTERNAL_FIELDS),
                    ["metrics", "containerResource"] => Some(METRIC_CONTAINER_RESOURCE_FIELDS),
                    ["metrics", metric, "metric"]
                        if matches!(*metric, "pods" | "object" | "external") =>
                    {
                        Some(METRIC_IDENTIFIER_FIELDS)
                    }
                    ["metrics", metric, "target"]
                        if matches!(
                            *metric,
                            "resource" | "pods" | "object" | "external" | "containerResource"
                        ) =>
                    {
                        Some(METRIC_TARGET_FIELDS)
                    }
                    ["metrics", "object", "describedObject"] => Some(SCALE_TARGET_REF_FIELDS),
                    ["behavior"] => Some(HPA_BEHAVIOR_FIELDS),
                    ["behavior", "scaleUp" | "scaleDown"] => Some(HPA_SCALING_RULES_FIELDS),
                    ["behavior", "scaleUp" | "scaleDown", "policies"] => {
                        Some(HPA_SCALING_POLICY_FIELDS)
                    }
                    _ => None,
                };
                if fields.is_some() {
                    return fields;
                }
            }
            "PodDisruptionBudget" => {
                let fields = match rest {
                    [] => Some(PDB_SPEC_FIELDS),
                    ["selector"] => Some(LABEL_SELECTOR_FIELDS),
                    _ => None,
                };
                if fields.is_some() {
                    return fields;
                }
            }
            "PersistentVolumeClaim" => {
                let fields = match rest {
                    [] => Some(PVC_SPEC_FIELDS),
                    ["resources"] => Some(VOLUME_RESOURCE_FIELDS),
                    ["resources", "requests" | "limits"] => Some(PVC_STORAGE_REQUEST_FIELDS),
                    ["selector"] => Some(LABEL_SELECTOR_FIELDS),
                    ["dataSource"] | ["dataSourceRef"] => Some(OBJECT_REFERENCE_FIELDS),
                    _ => None,
                };
                if fields.is_some() {
                    return fields;
                }
            }
            "PersistentVolume" => {
                let fields = match rest {
                    [] => Some(PV_SPEC_FIELDS),
                    ["claimRef"] => Some(OBJECT_CLAIM_REF_FIELDS),
                    ["hostPath"] => Some(HOST_PATH_VOLUME_SOURCE_FIELDS),
                    ["nfs"] => Some(NFS_VOLUME_SOURCE_FIELDS),
                    ["csi"] | ["csi", "nodePublishSecretRef"] => Some(CSI_VOLUME_SOURCE_FIELDS),
                    ["local"] => Some(LOCAL_VOLUME_SOURCE_FIELDS),
                    ["nodeAffinity"] => Some(PV_NODE_AFFINITY_FIELDS),
                    ["nodeAffinity", "required"] => Some(NODE_SELECTOR_FIELDS),
                    ["nodeAffinity", "required", "nodeSelectorTerms"] => {
                        Some(NODE_SELECTOR_TERM_FIELDS)
                    }
                    _ => None,
                };
                if fields.is_some() {
                    return fields;
                }
            }
            "Namespace" if rest.is_empty() => {
                return Some(NAMESPACE_SPEC_FIELDS);
            }
            _ => {}
        }
    }
    generic_fields(&segs)
}

fn ingress_fields(rest: &[&str]) -> Option<&'static [Field]> {
    if rest.is_empty() {
        return Some(INGRESS_SPEC_FIELDS);
    }
    if rest == ["rules"] {
        return Some(INGRESS_RULE_FIELDS);
    }
    if rest == ["tls"] {
        return Some(INGRESS_TLS_FIELDS);
    }
    if rest == ["defaultBackend"] {
        return Some(INGRESS_BACKEND_FIELDS);
    }
    if ends_with(rest, &["defaultBackend", "service"]) {
        return Some(INGRESS_SERVICE_BACKEND_FIELDS);
    }
    if ends_with(rest, &["backend", "service"]) {
        return Some(INGRESS_SERVICE_BACKEND_FIELDS);
    }
    if ends_with(rest, &["backend", "service", "port"]) {
        return Some(INGRESS_SERVICE_PORT_FIELDS);
    }
    if ends_with(rest, &["backend"]) {
        return Some(INGRESS_BACKEND_FIELDS);
    }
    if ends_with(rest, &["http"]) {
        return Some(INGRESS_HTTP_RULE_FIELDS);
    }
    if ends_with(rest, &["http", "paths"]) {
        return Some(INGRESS_PATH_FIELDS);
    }
    None
}

fn generic_fields(segs: &[&str]) -> Option<&'static [Field]> {
    let last = *segs.last()?;
    match last {
        "labelSelector" | "podSelector" | "namespaceSelector" => Some(LABEL_SELECTOR_FIELDS),
        "matchExpressions" | "matchFields" => Some(LABEL_SELECTOR_REQUIREMENT_FIELDS),
        "matchLabels" => Some(LABEL_FIELDS),
        "metadata" => Some(METADATA_FIELDS),
        _ => {
            if segs.len() >= 2 && last == "labels" && segs[segs.len() - 2] == "metadata" {
                Some(LABEL_FIELDS)
            } else {
                None
            }
        }
    }
}

/// Fixed scalar value suggestions for the key at the end of a path.
pub fn choices_for(kind: &str, path: &[String]) -> Option<&'static [Choice]> {
    let segs = path_segs(path);
    if segs.len() == 1 {
        match (kind, segs[0]) {
            ("Secret", "type") => return Some(SECRET_TYPES),
            ("StorageClass", "reclaimPolicy") => return Some(STORAGE_CLASS_RECLAIM_POLICIES),
            ("StorageClass", "volumeBindingMode") => return Some(VOLUME_BINDING_MODES),
            _ => {}
        }
    }
    if let Some(rel) = pod_relative(kind, path) {
        if let Some(choices) = pod_choices(rel) {
            return Some(choices);
        }
    }
    if segs.first() == Some(&"spec") {
        let rest = &segs[1..];
        match kind {
            "Service" => match rest {
                ["type"] => return Some(SERVICE_TYPES),
                ["externalTrafficPolicy" | "internalTrafficPolicy"] => {
                    return Some(TRAFFIC_POLICIES)
                }
                ["sessionAffinity"] => return Some(SESSION_AFFINITIES),
                ["ipFamilyPolicy"] => return Some(IP_FAMILY_POLICIES),
                _ => {}
            },
            "Job" => match rest {
                ["completionMode"] => return Some(COMPLETION_MODES),
                ["podReplacementPolicy"] => return Some(POD_REPLACEMENT_POLICIES),
                _ => {}
            },
            "CronJob" => {
                if rest == ["concurrencyPolicy"] {
                    return Some(CONCURRENCY_POLICIES);
                }
            }
            "PersistentVolumeClaim" | "PersistentVolume" => {
                if rest == ["volumeMode"] {
                    return Some(VOLUME_MODES);
                }
                if kind == "PersistentVolume" && rest == ["persistentVolumeReclaimPolicy"] {
                    return Some(PV_RECLAIM_POLICIES);
                }
            }
            "PodDisruptionBudget" => {
                if rest == ["unhealthyPodEvictionPolicy"] {
                    return Some(HEALTH_POLICIES);
                }
            }
            "HorizontalPodAutoscaler" => {
                if rest == ["metrics", "type"] || rest == ["metrics", "containerResource", "type"] {
                    return Some(METRIC_TYPES);
                }
                if ends_with(rest, &["metrics", "target", "type"]) {
                    return Some(METRIC_TARGET_TYPES);
                }
            }
            "Ingress" if rest.last() == Some(&"pathType") => {
                return Some(PATH_TYPES);
            }
            _ => {}
        }
    }
    if segs.as_slice() == ["subjects", "kind"] {
        return Some(SUBJECT_KINDS);
    }
    if segs.as_slice() == ["roleRef", "kind"] {
        return Some(ROLE_REF_KINDS);
    }
    if segs.as_slice() == ["subjects", "apiGroup"] || segs.as_slice() == ["roleRef", "apiGroup"] {
        return Some(RBAC_API_GROUPS);
    }
    if ends_with(&segs, &["hostPath", "type"]) {
        return Some(HOST_PATH_TYPES);
    }
    if segs.last() == Some(&"protocol") {
        return Some(PROTOCOLS);
    }
    if segs.last() == Some(&"pathType") {
        return Some(PATH_TYPES);
    }
    let last = *segs.last()?;
    if is_boolean_key(last) {
        return Some(BOOLEAN_CHOICES);
    }
    None
}

fn pod_choices(rel: &[String]) -> Option<&'static [Choice]> {
    let r = path_segs(rel);
    if let Some((first, rest)) = r.split_first() {
        if matches!(
            *first,
            "containers" | "initContainers" | "ephemeralContainers"
        ) {
            return container_choices(rest);
        }
        if *first == "volumes" {
            return volume_choices(rest);
        }
    }
    match r.as_slice() {
        ["restartPolicy"] => Some(RESTART_POLICIES),
        ["dnsPolicy"] => Some(DNS_POLICIES),
        ["preemptionPolicy"] => Some(PREEMPTION_POLICIES),
        ["securityContext", "fsGroupChangePolicy"] => Some(FS_GROUP_CHANGE_POLICIES),
        ["securityContext", "seccompProfile", "type"] => Some(SECCOMP_PROFILE_TYPES),
        ["os", "name"] => Some(POD_OS_NAMES),
        ["tolerations", "operator"] => Some(TOLERATION_OPERATORS),
        ["tolerations", "effect"] => Some(TAINT_EFFECTS),
        ["topologySpreadConstraints", "whenUnsatisfiable"] => Some(SPREAD_POLICIES),
        ["topologySpreadConstraints", "nodeAffinityPolicy" | "nodeTaintsPolicy"] => {
            Some(HONOR_IGNORE)
        }
        _ => None,
    }
}

fn container_choices(sub: &[&str]) -> Option<&'static [Choice]> {
    match sub {
        ["imagePullPolicy"] => Some(IMAGE_PULL_POLICIES),
        ["restartPolicy"] => Some(CONTAINER_RESTART_POLICIES),
        ["terminationMessagePolicy"] => Some(TERMINATION_MESSAGE_POLICIES),
        ["securityContext", "seccompProfile", "type"] => Some(SECCOMP_PROFILE_TYPES),
        ["volumeMounts", "mountPropagation"] => Some(MOUNT_PROPAGATIONS),
        ["ports", "protocol"] => Some(PROTOCOLS),
        [probe, "httpGet", "scheme"] if is_probe(probe) => Some(HTTP_SCHEMES),
        _ => None,
    }
}

fn volume_choices(sub: &[&str]) -> Option<&'static [Choice]> {
    match sub {
        ["hostPath", "type"] => Some(HOST_PATH_TYPES),
        ["image", "pullPolicy"] => Some(IMAGE_PULL_POLICIES),
        _ => None,
    }
}

fn is_boolean_key(key: &str) -> bool {
    matches!(
        key,
        "optional"
            | "readOnly"
            | "immutable"
            | "suspend"
            | "paused"
            | "allowVolumeExpansion"
            | "allocateLoadBalancerNodePorts"
            | "publishNotReadyAddresses"
            | "automountServiceAccountToken"
            | "hostNetwork"
            | "hostPID"
            | "hostIPC"
            | "shareProcessNamespace"
            | "enableServiceLinks"
            | "setHostnameAsFQDN"
            | "privileged"
            | "allowPrivilegeEscalation"
            | "readOnlyRootFilesystem"
            | "runAsNonRoot"
            | "stdin"
            | "stdinOnce"
            | "tty"
            | "controller"
            | "blockOwnerDeletion"
            | "manualSelector"
    )
}

/// Value suggestions for scalar list items under the path at the caret.
pub fn scalar_item_choices(kind: &str, path: &[String]) -> Option<&'static [Choice]> {
    let segs = path_segs(path);
    let last = *segs.last()?;
    match last {
        "accessModes" if matches!(kind, "PersistentVolumeClaim" | "PersistentVolume") => {
            Some(ACCESS_MODES)
        }
        "policyTypes" => Some(POLICY_TYPES),
        "ipFamilies" => Some(IP_FAMILIES),
        "apiGroups" if segs.contains(&"rules") => Some(RBAC_API_GROUPS),
        "resources" if segs.contains(&"rules") => Some(RBAC_RESOURCES),
        "verbs" if segs.contains(&"rules") => Some(RBAC_VERBS),
        "add" | "drop" if segs.contains(&"capabilities") => Some(LINUX_CAPABILITIES),
        _ => None,
    }
}

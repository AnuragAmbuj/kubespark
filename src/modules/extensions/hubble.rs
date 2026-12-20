use crate::core::port_forward::{EphemeralPortForwarder, PortForwardGuard};
use anyhow::{anyhow, Context as AnyhowContext, Result};
use k8s_openapi::api::core::v1::{Endpoints, Pod, Service};
use k8s_openapi::api::discovery::v1::EndpointSlice;
use kube::api::ListParams;
use kube::{Api, Client};
use std::collections::VecDeque;

pub const HUBBLE_RELAY_PORT: u16 = 4245;
pub const HUBBLE_FLOW_BUFFER_CAP: usize = 5_000;
pub const HUBBLE_DEFAULT_LAST: u64 = 100;

pub mod proto {
    pub mod flow {
        use prost::Message;

        #[derive(Clone, PartialEq, Message)]
        pub struct Timestamp {
            #[prost(int64, tag = "1")]
            pub seconds: i64,
            #[prost(int32, tag = "2")]
            pub nanos: i32,
        }

        #[derive(Clone, PartialEq, Message)]
        pub struct Flow {
            #[prost(message, optional, tag = "1")]
            pub time: Option<Timestamp>,
            #[prost(int32, tag = "2")]
            pub verdict: i32,
            #[prost(uint32, tag = "3")]
            pub drop_reason: u32,
            #[prost(message, optional, tag = "5")]
            pub ip: Option<Ip>,
            #[prost(message, optional, tag = "6")]
            pub l4: Option<Layer4>,
            #[prost(message, optional, tag = "8")]
            pub source: Option<Endpoint>,
            #[prost(message, optional, tag = "9")]
            pub destination: Option<Endpoint>,
            #[prost(string, tag = "11")]
            pub node_name: String,
            #[prost(message, optional, tag = "15")]
            pub l7: Option<Layer7>,
            #[prost(int32, tag = "22")]
            pub traffic_direction: i32,
            #[prost(int32, tag = "25")]
            pub drop_reason_desc: i32,
            #[prost(string, tag = "43")]
            pub ext_drop_reason_desc: String,
        }

        #[derive(Clone, PartialEq, Message)]
        pub struct Endpoint {
            #[prost(uint32, tag = "1")]
            pub id: u32,
            #[prost(uint32, tag = "2")]
            pub identity: u32,
            #[prost(string, tag = "3")]
            pub namespace: String,
            #[prost(string, repeated, tag = "4")]
            pub labels: Vec<String>,
            #[prost(string, tag = "5")]
            pub pod_name: String,
            #[prost(string, tag = "7")]
            pub cluster_name: String,
        }

        #[derive(Clone, PartialEq, Message)]
        pub struct Ip {
            #[prost(string, tag = "1")]
            pub source: String,
            #[prost(string, tag = "5")]
            pub source_xlated: String,
            #[prost(string, tag = "2")]
            pub destination: String,
            #[prost(int32, tag = "3")]
            pub ip_version: i32,
            #[prost(bool, tag = "4")]
            pub encrypted: bool,
        }

        #[derive(Clone, PartialEq, Message)]
        pub struct Tcp {
            #[prost(uint32, tag = "1")]
            pub source_port: u32,
            #[prost(uint32, tag = "2")]
            pub destination_port: u32,
        }

        #[derive(Clone, PartialEq, Message)]
        pub struct Udp {
            #[prost(uint32, tag = "1")]
            pub source_port: u32,
            #[prost(uint32, tag = "2")]
            pub destination_port: u32,
        }

        #[derive(Clone, PartialEq, Message)]
        pub struct Sctp {
            #[prost(uint32, tag = "1")]
            pub source_port: u32,
            #[prost(uint32, tag = "2")]
            pub destination_port: u32,
        }

        #[derive(Clone, PartialEq, prost::Oneof)]
        pub enum Layer4Protocol {
            #[prost(message, tag = "1")]
            Tcp(Tcp),
            #[prost(message, tag = "2")]
            Udp(Udp),
            #[prost(message, tag = "5")]
            Sctp(Sctp),
        }

        #[derive(Clone, PartialEq, Message)]
        pub struct Layer4 {
            #[prost(oneof = "Layer4Protocol", tags = "1, 2, 5")]
            pub protocol: Option<Layer4Protocol>,
        }

        #[derive(Clone, PartialEq, Message)]
        pub struct Dns {
            #[prost(string, tag = "1")]
            pub query: String,
            #[prost(string, repeated, tag = "2")]
            pub ips: Vec<String>,
        }

        #[derive(Clone, PartialEq, Message)]
        pub struct Http {
            #[prost(uint32, tag = "1")]
            pub code: u32,
            #[prost(string, tag = "2")]
            pub method: String,
            #[prost(string, tag = "3")]
            pub url: String,
            #[prost(string, tag = "4")]
            pub protocol: String,
        }

        #[derive(Clone, PartialEq, Message)]
        pub struct Kafka {
            #[prost(string, tag = "3")]
            pub api_key: String,
            #[prost(string, tag = "5")]
            pub topic: String,
        }

        #[derive(Clone, PartialEq, prost::Oneof)]
        pub enum Layer7Record {
            #[prost(message, tag = "100")]
            Dns(Dns),
            #[prost(message, tag = "101")]
            Http(Http),
            #[prost(message, tag = "102")]
            Kafka(Kafka),
        }

        #[derive(Clone, PartialEq, Message)]
        pub struct Layer7 {
            #[prost(int32, tag = "1")]
            pub r#type: i32,
            #[prost(uint64, tag = "2")]
            pub latency_ns: u64,
            #[prost(oneof = "Layer7Record", tags = "100, 101, 102")]
            pub record: Option<Layer7Record>,
        }

        #[derive(Clone, PartialEq, Message)]
        pub struct FlowFilter {
            #[prost(string, repeated, tag = "2")]
            pub source_pod: Vec<String>,
            #[prost(string, repeated, tag = "4")]
            pub destination_pod: Vec<String>,
            #[prost(int32, repeated, tag = "5")]
            pub verdict: Vec<i32>,
        }

        #[derive(Clone, PartialEq, Message)]
        pub struct LostEvent {
            #[prost(int32, tag = "1")]
            pub source: i32,
            #[prost(uint64, tag = "2")]
            pub num_events_lost: u64,
        }
    }

    pub mod observer {
        use super::flow;
        use prost::Message;

        #[derive(Clone, PartialEq, Message)]
        pub struct GetFlowsRequest {
            #[prost(uint64, tag = "1")]
            pub number: u64,
            #[prost(bool, tag = "9")]
            pub first: bool,
            #[prost(bool, tag = "3")]
            pub follow: bool,
            #[prost(message, repeated, tag = "5")]
            pub blacklist: Vec<flow::FlowFilter>,
            #[prost(message, repeated, tag = "6")]
            pub whitelist: Vec<flow::FlowFilter>,
        }

        #[derive(Clone, PartialEq, Message)]
        pub struct Empty {}

        #[derive(Clone, PartialEq, prost::Oneof)]
        #[allow(clippy::large_enum_variant)]
        pub enum ResponseTypes {
            #[prost(message, tag = "1")]
            Flow(flow::Flow),
            #[prost(message, tag = "2")]
            NodeStatus(Empty),
            #[prost(message, tag = "3")]
            LostEvents(flow::LostEvent),
        }

        #[derive(Clone, PartialEq, Message)]
        pub struct GetFlowsResponse {
            #[prost(oneof = "ResponseTypes", tags = "1, 2, 3")]
            pub response_types: Option<ResponseTypes>,
            #[prost(string, tag = "1000")]
            pub node_name: String,
            #[prost(message, optional, tag = "1001")]
            pub time: Option<flow::Timestamp>,
        }
    }
}

pub use proto::flow as flow_proto;
pub use proto::observer as observer_proto;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlowVerdict {
    Forwarded,
    Dropped,
    Error,
    Audit,
    Unknown,
}

impl FlowVerdict {
    pub fn from_i32(value: i32) -> Self {
        match value {
            1 => FlowVerdict::Forwarded,
            2 => FlowVerdict::Dropped,
            3 => FlowVerdict::Error,
            4 => FlowVerdict::Audit,
            _ => FlowVerdict::Unknown,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FlowVerdict::Forwarded => "FORWARDED",
            FlowVerdict::Dropped => "DROPPED",
            FlowVerdict::Error => "ERROR",
            FlowVerdict::Audit => "AUDIT",
            FlowVerdict::Unknown => "UNKNOWN",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlowDirection {
    Ingress,
    Egress,
    Unknown,
}

impl FlowDirection {
    pub fn from_i32(value: i32) -> Self {
        match value {
            1 => FlowDirection::Ingress,
            2 => FlowDirection::Egress,
            _ => FlowDirection::Unknown,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FlowDirection::Ingress => "INGRESS",
            FlowDirection::Egress => "EGRESS",
            FlowDirection::Unknown => "UNKNOWN",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlowRow {
    pub time_ms: Option<i64>,
    pub direction: FlowDirection,
    pub source: String,
    pub destination: String,
    pub protocol: String,
    pub port: Option<u32>,
    pub l7_summary: Option<String>,
    pub verdict: FlowVerdict,
    pub drop_reason: Option<String>,
}

impl FlowRow {
    pub fn is_dropped(&self) -> bool {
        self.verdict == FlowVerdict::Dropped
    }

    pub fn proto_port_label(&self) -> String {
        match self.port {
            Some(port) if !self.protocol.is_empty() => format!("{}/{port}", self.protocol),
            Some(port) => port.to_string(),
            None => self.protocol.clone(),
        }
    }
}

fn endpoint_label(endpoint: Option<&flow_proto::Endpoint>, ip: Option<&str>) -> String {
    if let Some(endpoint) = endpoint {
        if !endpoint.pod_name.is_empty() {
            if endpoint.namespace.is_empty() {
                return endpoint.pod_name.clone();
            }
            return format!("{}/{}", endpoint.namespace, endpoint.pod_name);
        }
        if !endpoint.namespace.is_empty() {
            return endpoint.namespace.clone();
        }
    }
    ip.unwrap_or("—").to_string()
}

pub fn drop_reason_name(flow: &flow_proto::Flow) -> Option<String> {
    if !flow.ext_drop_reason_desc.is_empty() {
        return Some(flow.ext_drop_reason_desc.clone());
    }
    match flow.drop_reason_desc {
        133 => Some("POLICY_DENIED".into()),
        181 => Some("POLICY_DENY".into()),
        158 => Some("SERVICE_BACKEND_NOT_FOUND".into()),
        139 => Some("UNSUPPORTED_L3_PROTOCOL".into()),
        142 => Some("UNKNOWN_L4_PROTOCOL".into()),
        151 => Some("STALE_OR_UNROUTABLE_IP".into()),
        196 => Some("TTL_EXCEEDED".into()),
        198 => Some("DROP_RATE_LIMITED".into()),
        value if value > 0 => Some(format!("DROP_REASON_{value}")),
        _ if flow.drop_reason > 0 => Some(format!("DROP_REASON_{}", flow.drop_reason)),
        _ => None,
    }
}

pub fn flow_to_row(flow: &flow_proto::Flow) -> FlowRow {
    let ip = flow.ip.as_ref();
    let source_ip = ip.map(|ip| ip.source.as_str());
    let destination_ip = ip.map(|ip| ip.destination.as_str());
    let (protocol, port) = match flow.l4.as_ref().and_then(|l4| l4.protocol.as_ref()) {
        Some(flow_proto::Layer4Protocol::Tcp(tcp)) => {
            ("TCP".to_string(), Some(tcp.destination_port))
        }
        Some(flow_proto::Layer4Protocol::Udp(udp)) => {
            ("UDP".to_string(), Some(udp.destination_port))
        }
        Some(flow_proto::Layer4Protocol::Sctp(sctp)) => {
            ("SCTP".to_string(), Some(sctp.destination_port))
        }
        None => (String::new(), None),
    };
    let l7_summary = flow
        .l7
        .as_ref()
        .and_then(|l7| l7.record.as_ref())
        .and_then(|record| match record {
            flow_proto::Layer7Record::Dns(dns) => {
                if dns.query.is_empty() {
                    None
                } else {
                    Some(format!("DNS {}", dns.query))
                }
            }
            flow_proto::Layer7Record::Http(http) => {
                if http.method.is_empty() && http.url.is_empty() && http.code == 0 {
                    None
                } else if http.code > 0 {
                    Some(format!("{} {} → {}", http.method, http.url, http.code))
                } else {
                    Some(format!("{} {}", http.method, http.url))
                }
            }
            flow_proto::Layer7Record::Kafka(kafka) => {
                if kafka.topic.is_empty() {
                    None
                } else {
                    Some(format!("Kafka {} {}", kafka.api_key, kafka.topic))
                }
            }
        });
    let time_ms = flow
        .time
        .as_ref()
        .map(|time| time.seconds * 1000 + i64::from(time.nanos) / 1_000_000);
    FlowRow {
        time_ms,
        direction: FlowDirection::from_i32(flow.traffic_direction),
        source: endpoint_label(flow.source.as_ref(), source_ip),
        destination: endpoint_label(flow.destination.as_ref(), destination_ip),
        protocol,
        port,
        l7_summary,
        verdict: FlowVerdict::from_i32(flow.verdict),
        drop_reason: drop_reason_name(flow),
    }
}

/// Build the Hubble GetFlows request for a pod: follow the last 100 flows and
/// whitelist flows where the pod is either source or destination.
pub fn build_pod_flows_request(namespace: &str, pod: &str) -> observer_proto::GetFlowsRequest {
    let qualified = format!("{namespace}/{pod}");
    let source_filter = flow_proto::FlowFilter {
        source_pod: vec![qualified.clone()],
        ..Default::default()
    };
    let destination_filter = flow_proto::FlowFilter {
        destination_pod: vec![qualified],
        ..Default::default()
    };
    observer_proto::GetFlowsRequest {
        number: HUBBLE_DEFAULT_LAST,
        first: false,
        follow: true,
        blacklist: Vec::new(),
        whitelist: vec![source_filter, destination_filter],
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HubbleFilter {
    All,
    DroppedOnly,
}

#[derive(Clone, Debug, Default)]
pub struct FlowBuffer {
    capacity: usize,
    rows: VecDeque<FlowRow>,
}

impl FlowBuffer {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            rows: VecDeque::new(),
        }
    }

    pub fn push(&mut self, row: FlowRow) {
        if self.rows.len() == self.capacity {
            self.rows.pop_front();
        }
        self.rows.push_back(row);
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn rows(&self) -> &VecDeque<FlowRow> {
        &self.rows
    }

    pub fn clear(&mut self) {
        self.rows.clear();
    }

    pub fn filtered(&self, filter: HubbleFilter) -> Vec<FlowRow> {
        self.rows
            .iter()
            .filter(|row| filter == HubbleFilter::All || row.is_dropped())
            .cloned()
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HubbleRelayTarget {
    pub namespace: String,
    pub pod: String,
    pub port: u16,
}

/// Pick the hubble-relay service and a Ready backing pod.
pub async fn resolve_hubble_relay(
    client: &Client,
    fallback_namespace: Option<&str>,
) -> Result<HubbleRelayTarget> {
    let params = ListParams::default().labels("k8s-app=hubble-relay");
    let services = match Api::<Service>::all(client.clone()).list(&params).await {
        Ok(list) => list.items,
        Err(error) => {
            let mut candidates = Vec::new();
            for namespace in ["kube-system"].into_iter().chain(fallback_namespace) {
                if let Ok(list) = Api::<Service>::namespaced(client.clone(), namespace)
                    .list(&params)
                    .await
                {
                    candidates.extend(list.items);
                }
                if !candidates.is_empty() {
                    break;
                }
            }
            if candidates.is_empty() {
                return Err(anyhow!("Unable to list hubble-relay services: {error}"));
            }
            candidates
        }
    };
    let service = services
        .into_iter()
        .find(|service| {
            service.metadata.name.as_deref() == Some("hubble-relay")
                || service
                    .metadata
                    .labels
                    .as_ref()
                    .and_then(|labels| labels.get("k8s-app"))
                    .map(String::as_str)
                    == Some("hubble-relay")
        })
        .ok_or_else(|| anyhow!("hubble-relay service not found"))?;
    let namespace = service
        .metadata
        .namespace
        .clone()
        .unwrap_or_else(|| "kube-system".to_string());
    let service_name = service
        .metadata
        .name
        .clone()
        .unwrap_or_else(|| "hubble-relay".to_string());
    let remote_port = service
        .spec
        .as_ref()
        .and_then(|spec| spec.ports.as_ref())
        .and_then(|ports| {
            ports.iter().find_map(|port| {
                if port.port == i32::from(HUBBLE_RELAY_PORT) {
                    Some(HUBBLE_RELAY_PORT)
                } else if port.port == 80 {
                    match &port.target_port {
                        Some(k8s_openapi::apimachinery::pkg::util::intstr::IntOrString::Int(
                            target,
                        )) if *target > 0 && *target <= i32::from(u16::MAX) => Some(*target as u16),
                        _ => Some(HUBBLE_RELAY_PORT),
                    }
                } else {
                    None
                }
            })
        })
        .unwrap_or(HUBBLE_RELAY_PORT);

    let pods: Api<Pod> = Api::namespaced(client.clone(), &namespace);
    let label_selector = service
        .spec
        .as_ref()
        .and_then(|spec| spec.selector.clone())
        .map(|selector| {
            selector
                .into_iter()
                .map(|(key, value)| format!("{key}={value}"))
                .collect::<Vec<_>>()
                .join(",")
        })
        .unwrap_or_else(|| "k8s-app=hubble-relay".to_string());

    let slices: Api<EndpointSlice> = Api::namespaced(client.clone(), &namespace);
    if let Ok(list) = slices
        .list(&ListParams::default().labels(&format!("kubernetes.io/service-name={service_name}")))
        .await
    {
        for slice in list.items {
            for endpoint in slice.endpoints {
                if endpoint.conditions.as_ref().and_then(|c| c.ready) == Some(false) {
                    continue;
                }
                if let Some(name) = endpoint
                    .target_ref
                    .as_ref()
                    .and_then(|target| target.name.clone())
                {
                    return Ok(HubbleRelayTarget {
                        namespace,
                        pod: name,
                        port: remote_port,
                    });
                }
            }
        }
    }
    let endpoints: Api<Endpoints> = Api::namespaced(client.clone(), &namespace);
    if let Ok(endpoints) = endpoints.get(&service_name).await {
        for subset in endpoints.subsets.unwrap_or_default() {
            for address in subset.addresses.unwrap_or_default() {
                if let Some(name) = address.target_ref.and_then(|target| target.name) {
                    return Ok(HubbleRelayTarget {
                        namespace,
                        pod: name,
                        port: remote_port,
                    });
                }
            }
        }
    }
    let pods = pods
        .list(&ListParams::default().labels(&label_selector))
        .await
        .context("Unable to list hubble-relay pods")?;
    let pod = pods
        .items
        .into_iter()
        .find(|pod| {
            pod.status
                .as_ref()
                .and_then(|status| status.phase.as_deref())
                == Some("Running")
        })
        .and_then(|pod| pod.metadata.name)
        .ok_or_else(|| anyhow!("No running hubble-relay pod"))?;
    Ok(HubbleRelayTarget {
        namespace,
        pod,
        port: remote_port,
    })
}

/// Minimal tonic client for observer.Observer/GetFlows.
#[derive(Clone)]
pub struct ObserverClient {
    inner: tonic::client::Grpc<tonic::transport::Channel>,
}

impl ObserverClient {
    pub async fn connect(addr: std::net::SocketAddr) -> Result<Self> {
        let channel = tonic::transport::Endpoint::from_shared(format!("http://{addr}"))
            .context("Invalid Hubble relay endpoint")?
            .connect_timeout(std::time::Duration::from_secs(5))
            .connect()
            .await
            .context("Unable to connect to Hubble relay over port-forward")?;
        Ok(Self {
            inner: tonic::client::Grpc::new(channel),
        })
    }

    pub async fn get_flows(
        &mut self,
        request: observer_proto::GetFlowsRequest,
    ) -> Result<tonic::Streaming<observer_proto::GetFlowsResponse>> {
        self.inner
            .ready()
            .await
            .map_err(|error| anyhow!("Hubble relay not ready: {error}"))?;
        let codec = tonic::codec::ProstCodec::<
            observer_proto::GetFlowsRequest,
            observer_proto::GetFlowsResponse,
        >::default();
        let path = http::uri::PathAndQuery::from_static("/observer.Observer/GetFlows");
        self.inner
            .server_streaming(tonic::Request::new(request), path, codec)
            .await
            .map(tonic::Response::into_inner)
            .map_err(|status| anyhow!("Hubble GetFlows failed: {status}"))
    }
}

/// Port-forwarded Hubble relay session. Dropping it closes the port-forward
/// and cancels any stream using the relay connection.
pub struct HubbleFlowSession {
    guard: PortForwardGuard,
    client: ObserverClient,
}

impl HubbleFlowSession {
    pub async fn open(kubernetes: Client, fallback_namespace: Option<&str>) -> Result<Self> {
        let target = resolve_hubble_relay(&kubernetes, fallback_namespace).await?;
        let guard =
            EphemeralPortForwarder::start(kubernetes, &target.namespace, &target.pod, target.port)
                .await?;
        let client = ObserverClient::connect(guard.local_addr).await?;
        Ok(Self { guard, client })
    }

    pub fn local_addr(&self) -> std::net::SocketAddr {
        self.guard.local_addr
    }

    pub async fn stream_pod_flows(
        &mut self,
        namespace: &str,
        pod: &str,
    ) -> Result<tonic::Streaming<observer_proto::GetFlowsResponse>> {
        self.client
            .get_flows(build_pod_flows_request(namespace, pod))
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prost::Message;

    fn sample_flow(verdict: i32, direction: i32) -> flow_proto::Flow {
        flow_proto::Flow {
            time: Some(flow_proto::Timestamp {
                seconds: 1_700_000_000,
                nanos: 500_000_000,
            }),
            verdict,
            ip: Some(flow_proto::Ip {
                source: "10.0.0.1".into(),
                destination: "10.0.0.2".into(),
                ..Default::default()
            }),
            l4: Some(flow_proto::Layer4 {
                protocol: Some(flow_proto::Layer4Protocol::Tcp(flow_proto::Tcp {
                    source_port: 51234,
                    destination_port: 8080,
                })),
            }),
            source: Some(flow_proto::Endpoint {
                namespace: "prod".into(),
                pod_name: "api-0".into(),
                ..Default::default()
            }),
            destination: Some(flow_proto::Endpoint {
                namespace: "prod".into(),
                pod_name: "db-0".into(),
                ..Default::default()
            }),
            l7: Some(flow_proto::Layer7 {
                record: Some(flow_proto::Layer7Record::Http(flow_proto::Http {
                    code: 500,
                    method: "GET".into(),
                    url: "/orders".into(),
                    ..Default::default()
                })),
                ..Default::default()
            }),
            traffic_direction: direction,
            drop_reason_desc: if verdict == 2 { 133 } else { 0 },
            ..Default::default()
        }
    }

    #[test]
    fn converts_flow_proto_to_table_row_and_drop_filter() {
        let forwarded = flow_to_row(&sample_flow(1, 1));
        assert_eq!(forwarded.direction, FlowDirection::Ingress);
        assert_eq!(forwarded.source, "prod/api-0");
        assert_eq!(forwarded.destination, "prod/db-0");
        assert_eq!(forwarded.proto_port_label(), "TCP/8080");
        assert_eq!(forwarded.l7_summary.as_deref(), Some("GET /orders → 500"));
        assert_eq!(forwarded.verdict, FlowVerdict::Forwarded);
        assert_eq!(forwarded.time_ms, Some(1_700_000_000_500));

        let dropped = flow_to_row(&sample_flow(2, 2));
        assert_eq!(dropped.direction, FlowDirection::Egress);
        assert_eq!(dropped.verdict, FlowVerdict::Dropped);
        assert_eq!(dropped.drop_reason.as_deref(), Some("POLICY_DENIED"));
        assert!(dropped.is_dropped());

        let mut buffer = FlowBuffer::new(2);
        buffer.push(forwarded);
        buffer.push(dropped);
        buffer.push(flow_to_row(&sample_flow(1, 1)));
        assert_eq!(buffer.len(), 2);
        assert_eq!(buffer.filtered(HubbleFilter::All).len(), 2);
        assert_eq!(buffer.filtered(HubbleFilter::DroppedOnly).len(), 1);
    }

    #[test]
    fn builds_pod_whitelist_for_source_and_destination() {
        let request = build_pod_flows_request("prod", "api-0");
        assert!(request.follow);
        assert_eq!(request.number, 100);
        assert_eq!(request.whitelist.len(), 2);
        assert_eq!(request.whitelist[0].source_pod, vec!["prod/api-0"]);
        assert_eq!(request.whitelist[1].destination_pod, vec!["prod/api-0"]);
    }

    #[test]
    fn prost_roundtrip_request_and_response() {
        let request = build_pod_flows_request("prod", "api-0");
        let encoded = request.encode_to_vec();
        let decoded = observer_proto::GetFlowsRequest::decode(encoded.as_slice()).unwrap();
        assert_eq!(decoded, request);

        let response = observer_proto::GetFlowsResponse {
            response_types: Some(observer_proto::ResponseTypes::Flow(sample_flow(1, 1))),
            node_name: "node-a".into(),
            time: None,
        };
        let encoded = response.encode_to_vec();
        let decoded = observer_proto::GetFlowsResponse::decode(encoded.as_slice()).unwrap();
        assert_eq!(decoded, response);
    }
}

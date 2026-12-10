use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ConnState { Off, Connecting, On, Reconnecting, Error }

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum ConnPhase { Contacting, Authenticating, TunnelSetup }

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum PathRole {
    #[serde(alias = "backup")]
    Use,
    Off,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum PathStatus { Pending, Active, Degraded, Standby, Closed }

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum IfKind { Wifi, Cellular, Ethernet, Other }

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Scheduler {
    #[serde(alias = "backup_fec")]
    Wlb,
    Minrtt,
    Failover,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ReorderProfile { CellularBond, FiberLte }

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum HybridTcpMode { Auto, Stream, Raw }

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NetInterface {
    pub ifname: String,
    pub kind: IfKind,
    pub display_name: String,
    pub network_name: Option<String>,
    pub up: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PathSnapshot {
    pub ifname: String,
    pub role: PathRole,
    pub backup: bool,
    pub status: Option<PathStatus>,
    pub was_active: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PerPath {
    pub ifname: String,
    pub dl_mbps: f64,
    pub ul_mbps: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StatsTick {
    pub epoch_ms: i64,
    pub dl_mbps: f64,
    pub ul_mbps: f64,
    pub per_path: Vec<PerPath>,
    pub total_rx_bytes: u64,
    pub total_tx_bytes: u64,
    pub latency_ms: Option<f64>,
    pub loss_pct: Option<f64>,
}

/// `stats.reorder` counters, cumulative for the service's current connection.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReorderStats {
    pub epoch_ms: i64,
    pub delivered: u64,
    pub gap: u64,
    pub gap_filled: u64,
    pub gap_timeout: u64,
    /// None from a service without the member.
    pub residence_buckets: Option<Vec<u64>>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub server_addr: String,
    pub tls_server_name: String, // empty: verify against serverAddr's host
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auth_key: Option<String>,
    pub insecure: bool,
    /// server-key pin from a connection link; empty: none
    pub server_pin: String,
    pub kill_switch: bool,
    pub auto_reconnect: bool,
    pub dns_on: bool,
    pub dns: String,
    pub scheduler: Scheduler,
    pub redundant: bool,
    pub redundant_ports: String,
    pub reorder_enabled: bool,
    pub reorder_profile: ReorderProfile,
    pub reorder_ports: String,
    pub hybrid_enabled: bool,
    pub hybrid_tcp_mode: HybridTcpMode,
    pub pmtud: bool,
    pub ipv6: bool,
    pub path_roles: BTreeMap<String, PathRole>,
    /// absent: a backup when cellular (`settings::is_backup`)
    pub path_backup: BTreeMap<String, bool>,
    pub tray_speed: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            server_addr: String::new(),
            tls_server_name: String::new(),
            auth_key: None,
            insecure: false,
            server_pin: String::new(),
            kill_switch: true,
            auto_reconnect: true,
            dns_on: true,
            dns: "1.1.1.1".into(),
            scheduler: Scheduler::Wlb,
            redundant: false,
            redundant_ports: String::new(),
            reorder_enabled: false,
            reorder_profile: ReorderProfile::CellularBond,
            reorder_ports: "443".into(),
            hybrid_enabled: false,
            hybrid_tcp_mode: HybridTcpMode::Auto,
            pmtud: false,
            ipv6: true,
            path_roles: BTreeMap::new(),
            path_backup: BTreeMap::new(),
            tray_speed: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BackendInfo {
    pub mqvpn_version: Option<String>,
    pub ipc: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum MsgLevel { Info, Warn, Error }

/// One engine message (or a redundant-mode notice), kept so nothing the engine says is dropped.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EngineMessage {
    pub epoch_ms: i64,
    pub level: MsgLevel,
    pub text: String,
    /// false for a record that must not raise a banner: one that already drives state, or old backlog.
    pub notify: bool,
}

/// What the server applied for this session; `server` is null when it did not report.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SchedulerStatus {
    pub requested: String,
    pub server: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Negotiation { On, Refused, Off }

/// A member is None when the service does not say (an engine before 0.23.0).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct Negotiated {
    pub reorder: Option<Negotiation>,
    pub hybrid: Option<Negotiation>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RedundantPayload {
    pub paused: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub conn: ConnState,
    pub phase: Option<ConnPhase>,
    pub connected_at_ms: Option<i64>,
    pub interfaces: Vec<NetInterface>,
    pub paths: Vec<PathSnapshot>,
    pub settings: AppSettings,
    pub backend: BackendInfo,
    /// Oldest first, capped at 200.
    pub messages: Vec<EngineMessage>,
    pub server_scheduler: Option<SchedulerStatus>,
    pub negotiated: Option<Negotiated>,
    pub session_seq: u64,
    pub redundant_paused: bool,
    /// Some only while conn == Error: a window that loads while the service is down has no event to learn it from.
    pub error: Option<ApiError>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ConnStatePayload {
    pub conn: ConnState,
    pub phase: Option<ConnPhase>,
    pub connected_at_ms: Option<i64>,
    pub session_seq: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ApiError>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PathUpdatePayload {
    pub paths: Vec<PathSnapshot>,
    pub interfaces: Vec<NetInterface>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReconnectPayload {
    pub delay_sec: u32,
    pub attempt: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorCode {
    InvalidSettings,
    NoPath,
    ServiceUnavailable,
    ServiceDenied,
    Unreachable,
    TlsFailed,
    AuthFailed,
    Protocol,
    Engine,
    IpcLost,
    ConfigIo,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ApiError {
    pub code: ErrorCode,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl ApiError {
    pub fn new(code: ErrorCode, detail: Option<String>) -> Self {
        use ErrorCode::*;
        let message = match code {
            InvalidSettings => "Server address and access key are required.",
            NoPath => "Turn on at least one connection type",
            ServiceUnavailable => "The mqvpn service isn't running.",
            ServiceDenied => denied_message(crate::service::MACOS),
            Unreachable => "Can't reach the server. Check the address and your connection.",
            TlsFailed => "The server's identity couldn't be verified.",
            AuthFailed => "The access key was rejected. Check it with your server admin.",
            Protocol => "The server doesn't support this version of mqvpn.",
            Engine => "The VPN engine hit an internal error.",
            IpcLost => "Lost contact with the VPN engine.",
            ConfigIo => "Couldn't save settings.",
        };
        Self { code, message: message.into(), detail }
    }
}

/// macOS: only administrator accounts reach the service socket; elsewhere it is group `mqvpn`.
fn denied_message(macos: bool) -> &'static str {
    if macos { "Only administrator accounts can use mqvpn on this Mac." }
    else { "You don't have permission to use the mqvpn service. If you were just added to the mqvpn group, sign out and back in." }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test] fn denied_message_per_system() {
        assert_eq!(denied_message(true), "Only administrator accounts can use mqvpn on this Mac.");
        assert!(denied_message(false).starts_with("You don't have permission to use the mqvpn service."));
    }
    #[test] fn wire_shapes() {
        let e = ApiError::new(ErrorCode::AuthFailed, None);
        assert_eq!(serde_json::to_value(&e).unwrap(), serde_json::json!({"code":"auth-failed","message":"The access key was rejected. Check it with your server admin."}));
        assert_eq!(serde_json::to_value(ConnPhase::TunnelSetup).unwrap(), "tunnelSetup");
        assert_eq!(serde_json::from_str::<PathRole>("\"backup\"").unwrap(), PathRole::Use);
        let s: AppSettings = serde_json::from_str(r#"{"pathRoles":{"wwan0":"backup"}}"#).unwrap();
        assert_eq!(s.path_roles["wwan0"], PathRole::Use);
        let s: AppSettings = serde_json::from_str(r#"{"scheduler":"backup_fec"}"#).unwrap();
        assert_eq!(s.scheduler, Scheduler::Wlb);
        assert!(!serde_json::from_str::<AppSettings>("{}").unwrap().redundant);
        assert!(!serde_json::from_str::<AppSettings>(r#"{"scheduler":"minrtt"}"#).unwrap().redundant);
        assert_eq!(serde_json::to_value(AppSettings::default()).unwrap()["redundant"], false);
        assert!(serde_json::to_value(AppSettings::default()).unwrap().get("authKey").is_none());
        let m = EngineMessage { epoch_ms: 5, level: MsgLevel::Warn, text: "t".into(), notify: true };
        assert_eq!(serde_json::to_value(m).unwrap(), json!({"epochMs":5,"level":"warn","text":"t","notify":true}));
        let st = SchedulerStatus { requested: "wlb".into(), server: None };
        assert_eq!(serde_json::to_value(st).unwrap(), json!({"requested":"wlb","server":null}));
        assert_eq!(serde_json::to_value(ApiError::new(ErrorCode::ServiceUnavailable, None)).unwrap(),
            json!({"code":"service-unavailable","message":"The mqvpn service isn't running."}));
        assert_eq!(serde_json::to_value(RedundantPayload { paused: true }).unwrap(), json!({"paused":true}));
        let s: AppSettings = serde_json::from_str(r#"{"pathRoles":{"wwan0":"backup"},"scheduler":"backup_fec","serverAddr":"h:1"}"#).unwrap();
        assert_eq!(s, AppSettings { server_addr: "h:1".into(), path_roles: [("wwan0".into(), PathRole::Use)].into(), ..Default::default() });
        assert_eq!(serde_json::to_value(Scheduler::Failover).unwrap(), "failover");
        assert_eq!(serde_json::from_str::<Scheduler>("\"failover\"").unwrap(), Scheduler::Failover);
    }
}

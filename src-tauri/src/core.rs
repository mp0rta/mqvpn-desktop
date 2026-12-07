use crate::logline::{close_reason_code, engine_state, LogEvent};
use crate::model::*;
use crate::settings::role_of;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq)]
pub enum Out {
    ConnState(ConnStatePayload),
    PathUpdate(PathUpdatePayload),
    Reconnect(ReconnectPayload),
    BackendError(ApiError),
    Stats(StatsTick),
    EngineMessage(EngineMessage),
    ServerScheduler(SchedulerStatus),
}

impl Out {
    pub fn event_name(&self) -> &'static str {
        match self {
            Out::ConnState(_) => "conn-state",
            Out::PathUpdate(_) => "path-update",
            Out::Reconnect(_) => "reconnect-pending",
            Out::BackendError(_) => "backend-error",
            Out::Stats(_) => "stats-tick",
            Out::EngineMessage(_) => "engine-message",
            Out::ServerScheduler(_) => "server-scheduler",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HelperExit { Code(i32), Signal(i32) }

pub struct Core {
    pub conn: ConnState,
    pub settings: AppSettings,
    /// What the OS lists now (/sys/class/net); see `shown_interfaces` for what the GUI gets.
    pub interfaces: Vec<NetInterface>,
    /// Last description of every interface seen this run, to describe one that has vanished.
    known: BTreeMap<String, NetInterface>,
    pub mqvpn_version: Option<String>,
    phase: Option<ConnPhase>,
    connected_at_ms: Option<i64>,
    statuses: BTreeMap<String, PathStatus>,
    was_active: BTreeSet<String>,
    ipc: Option<String>,
    close_reason: Option<String>,
    last_line: Option<String>,
    engine_seen: bool,
    stopping: bool,
    attempt: u32,
    /// When the pending reconnect fires; the tray counts down to it like the window's banner.
    pub retry_at_ms: Option<i64>,
    /// Latest stats tick; None unless on.
    pub stats: Option<StatsTick>,
    messages: Vec<EngineMessage>,
    /// The scheduler this session asked the server for (settings can change while it runs).
    requested: Scheduler,
    server_scheduler: Option<SchedulerStatus>,
}

const MAX_MESSAGES: usize = 200;

impl Core {
    pub fn new(settings: AppSettings, interfaces: Vec<NetInterface>, mqvpn_version: Option<String>) -> Self {
        let known = interfaces.iter().map(|i| (i.ifname.clone(), i.clone())).collect();
        Self {
            known,
            conn: ConnState::Off, requested: settings.scheduler.clone(), settings, interfaces, mqvpn_version,
            phase: None, connected_at_ms: None, statuses: BTreeMap::new(), was_active: BTreeSet::new(), ipc: None,
            close_reason: None, last_line: None, engine_seen: false, stopping: false, attempt: 0, retry_at_ms: None, stats: None,
            messages: Vec::new(), server_scheduler: None,
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            conn: self.conn.clone(),
            phase: self.phase.clone(),
            connected_at_ms: self.connected_at_ms,
            interfaces: self.shown_interfaces(),
            paths: self.paths(),
            settings: AppSettings { auth_key: None, ..self.settings.clone() },
            backend: BackendInfo { mqvpn_version: self.mqvpn_version.clone(), ipc: self.ipc.clone() },
            messages: self.messages.clone(),
            server_scheduler: self.server_scheduler.clone(),
        }
    }

    fn live(&self) -> bool {
        matches!(self.conn, ConnState::Connecting | ConnState::On | ConnState::Reconnecting)
    }

    /// The OS list plus, while mqvpn still reports a path on it, an interface that vanished
    /// (USB adapter pulled) as `up: false`: mqvpn closes that path, and dropping the row
    /// would hide the loss from the degraded rule, the failover banner and the tray.
    fn shown_interfaces(&self) -> Vec<NetInterface> {
        let mut v = self.interfaces.clone();
        if self.live() {
            for name in self.statuses.keys() {
                if v.iter().any(|i| &i.ifname == name) { continue; }
                if let Some(i) = self.known.get(name) { v.push(NetInterface { up: false, ..i.clone() }); }
            }
        }
        v
    }

    pub fn paths(&self) -> Vec<PathSnapshot> {
        let live = self.live();
        self.shown_interfaces().iter().map(|i| PathSnapshot {
            ifname: i.ifname.clone(),
            role: role_of(&self.settings, i),
            status: if live { self.statuses.get(&i.ifname).cloned() } else { None },
            was_active: live && self.was_active.contains(&i.ifname),
        }).collect()
    }

    /// Degraded rule: a Use path that carried traffic this session and no longer does.
    pub fn down_paths(&self) -> Vec<String> {
        if self.conn != ConnState::On { return vec![]; }
        self.paths().into_iter().zip(self.shown_interfaces())
            .filter(|(p, i)| p.role == PathRole::Use && p.was_active && !(i.up && p.status == Some(PathStatus::Active)))
            .map(|(p, _)| p.ifname).collect()
    }

    fn conn_out(&self, error: Option<ApiError>) -> Out {
        Out::ConnState(ConnStatePayload {
            conn: self.conn.clone(), phase: self.phase.clone(), connected_at_ms: self.connected_at_ms, error,
        })
    }

    fn path_out(&self) -> Out {
        Out::PathUpdate(PathUpdatePayload { paths: self.paths(), interfaces: self.shown_interfaces() })
    }

    pub fn begin_connect(&mut self) -> Result<Vec<Out>, ApiError> {
        let key_empty = self.settings.auth_key.as_deref().is_none_or(str::is_empty);
        if self.settings.server_addr.is_empty() || key_empty {
            return Err(ApiError::new(ErrorCode::InvalidSettings, None));
        }
        if self.live() {
            return Ok(vec![]);
        }
        self.conn = ConnState::Connecting;
        self.phase = None;
        self.connected_at_ms = None;
        self.statuses.clear();
        self.was_active.clear();
        self.close_reason = None;
        self.last_line = None;
        self.engine_seen = false;
        self.stopping = false;
        self.attempt = 0;
        self.retry_at_ms = None;
        self.messages.clear();
        self.server_scheduler = None;
        self.requested = self.settings.scheduler.clone();
        self.ipc = Some("sidecar-log".into());
        Ok(vec![self.conn_out(None)])
    }

    pub fn begin_stop(&mut self) { self.stopping = true; }

    pub fn note_line(&mut self, line: &str) {
        if !line.trim().is_empty() {
            self.last_line = Some(line.trim().to_string());
        }
    }

    pub fn on_engine_message(&mut self, m: EngineMessage) -> Vec<Out> {
        if self.messages.len() == MAX_MESSAGES {
            self.messages.remove(0);
        }
        self.messages.push(m.clone());
        vec![Out::EngineMessage(m)]
    }

    pub fn on_log(&mut self, ev: LogEvent, now_ms: i64) -> Vec<Out> {
        match ev {
            LogEvent::State { to, .. } => {
                self.engine_seen = true;
                let Some((conn, phase)) = engine_state(&to) else { return vec![] };
                if conn == ConnState::Off {
                    return vec![]; // the exit decides the final state
                }
                let error = match (&conn, &self.close_reason) {
                    (ConnState::Reconnecting, Some(r)) =>
                        close_reason_code(r).map(|c| ApiError::new(c, Some(r.clone()))),
                    _ => None,
                };
                if conn == ConnState::On {
                    if self.conn != ConnState::On {
                        self.connected_at_ms = Some(now_ms);
                    }
                    self.attempt = 0;
                    self.retry_at_ms = None;
                    self.close_reason = None; // stale once the session is back up
                }
                self.conn = conn;
                self.phase = phase;
                // Always emitted, even if (conn, phase) is unchanged.
                vec![self.conn_out(error)]
            }
            LogEvent::Path { iface, status } => {
                match status {
                    Some(s) => {
                        if s == PathStatus::Active { self.was_active.insert(iface.clone()); }
                        self.statuses.insert(iface, s);
                    }
                    None => {
                        self.was_active.remove(&iface);
                        self.statuses.remove(&iface);
                    }
                }
                vec![self.path_out()]
            }
            LogEvent::Reconnect { delay_sec } => {
                self.attempt += 1;
                self.retry_at_ms = Some(now_ms + i64::from(delay_sec) * 1000);
                vec![Out::Reconnect(ReconnectPayload { delay_sec, attempt: self.attempt })]
            }
            LogEvent::TunnelClosed { reason } => {
                // the generic close that follows a cert rejection must not hide it
                if self.close_reason.as_deref() != Some("TLS error") {
                    self.close_reason = Some(reason);
                }
                vec![]
            }
            LogEvent::ServerScheduler { server } => {
                let st = SchedulerStatus { requested: self.requested.clone(), server };
                self.server_scheduler = Some(st.clone());
                vec![Out::ServerScheduler(st)]
            }
        }
    }

    pub fn on_exit(&mut self, exit: HelperExit) -> Vec<Out> {
        let was_live = matches!(self.conn, ConnState::On | ConnState::Reconnecting);
        let last = self.last_line.clone();
        let reason_err = self.close_reason.as_deref().and_then(|r|
            close_reason_code(r).map(|c| ApiError::new(c, Some(r.to_string()))));
        let (conn, error) = if self.stopping {
            (ConnState::Off, None)
        } else {
            match exit {
                HelperExit::Code(126 | 127) if !self.engine_seen =>
                    (ConnState::Error, Some(ApiError::new(ErrorCode::ElevationDenied, None))),
                HelperExit::Code(n @ (70 | 71)) =>
                    (ConnState::Error, Some(ApiError::new(ErrorCode::SpawnFailed, Some(format!("helper exit {n}"))))),
                _ if reason_err.is_some() => (ConnState::Off, reason_err),
                _ if was_live => (ConnState::Error, Some(ApiError::new(ErrorCode::IpcLost, last))),
                HelperExit::Code(0) => (ConnState::Off, None),
                _ => (ConnState::Error, Some(ApiError::new(ErrorCode::Engine, last))),
            }
        };
        self.conn = conn;
        self.phase = None;
        self.connected_at_ms = None;
        self.statuses.clear();
        self.was_active.clear();
        self.server_scheduler = None;
        vec![self.conn_out(error), self.path_out()]
    }

    pub fn on_interfaces(&mut self, ifs: Vec<NetInterface>) -> Vec<Out> {
        if ifs == self.interfaces {
            return vec![];
        }
        self.known.extend(ifs.iter().map(|i| (i.ifname.clone(), i.clone())));
        self.interfaces = ifs;
        vec![self.path_out()]
    }

    pub fn set_role(&mut self, ifname: &str, role: PathRole) -> Vec<Out> {
        self.settings.path_roles.insert(ifname.to_string(), role);
        vec![self.path_out()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ni(n: &str, up: bool) -> NetInterface {
        NetInterface { ifname: n.into(), kind: IfKind::Ethernet, display_name: n.into(), network_name: None, up }
    }
    fn core() -> Core {
        let s = AppSettings { server_addr: "vpn.example:443".into(), auth_key: Some("k".into()), ..Default::default() };
        Core::new(s, vec![ni("enp4s0", true), ni("enp5s0", true)], Some("0.1".into()))
    }
    fn st(a: &str, b: &str) -> LogEvent { LogEvent::State { from: a.into(), to: b.into() } }
    fn on(c: &mut Core) {
        c.begin_connect().unwrap();
        c.on_log(st("IDLE", "CONNECTING"), 0);
        c.on_log(st("TUNNEL_READY", "ESTABLISHED"), 10);
    }
    fn conn_of(o: &[Out]) -> &ConnStatePayload {
        match &o[0] { Out::ConnState(p) => p, x => panic!("{x:?}") }
    }

    #[test] fn happy_path_sequence() {
        let mut c = core();
        assert!(matches!(&c.begin_connect().unwrap()[0], Out::ConnState(p) if p.conn == ConnState::Connecting && p.phase.is_none()));
        c.on_log(st("IDLE","CONNECTING"), 0);
        let o = c.on_log(st("TUNNEL_READY","ESTABLISHED"), 1234);
        assert!(matches!(&o[0], Out::ConnState(p) if p.conn == ConnState::On && p.connected_at_ms == Some(1234)));
        let o = c.on_log(LogEvent::Path{iface:"enp4s0".into(), status:Some(PathStatus::Active)}, 1300);
        assert!(matches!(&o[0], Out::PathUpdate(u) if u.paths[0].status == Some(PathStatus::Active) && u.paths[1].status.is_none()));
    }
    #[test] fn down_paths_follow_the_degraded_rule() {
        let mut c = core();
        on(&mut c);
        let path = |c: &mut Core, n: &str, s| { c.on_log(LogEvent::Path { iface: n.into(), status: s }, 20); };
        path(&mut c, "enp4s0", Some(PathStatus::Active));
        path(&mut c, "enp5s0", Some(PathStatus::Pending));
        assert!(c.down_paths().is_empty(), "a path that never carried traffic is not down");
        c.on_interfaces(vec![ni("enp4s0", false), ni("enp5s0", true)]);
        assert_eq!(c.down_paths(), ["enp4s0"]);
        path(&mut c, "enp4s0", None);
        assert!(c.down_paths().is_empty(), "a removed path forgets it was active");
    }
    #[test] fn unplugged_adapter_stays_as_unavailable_while_mqvpn_reports_it() {
        let mut c = core();
        on(&mut c);
        let path = |c: &mut Core, n: &str, s| { c.on_log(LogEvent::Path { iface: n.into(), status: s }, 20); };
        path(&mut c, "enp4s0", Some(PathStatus::Active));
        path(&mut c, "enp5s0", Some(PathStatus::Active));
        // USB adapter pulled: the interface vanishes from /sys/class/net, mqvpn closes its path
        let o = c.on_interfaces(vec![ni("enp5s0", true)]);
        path(&mut c, "enp4s0", Some(PathStatus::Closed));
        let Out::PathUpdate(u) = &o[0] else { panic!("{o:?}") };
        assert_eq!(u.interfaces.iter().map(|i| (i.ifname.as_str(), i.up)).collect::<Vec<_>>(), [("enp5s0", true), ("enp4s0", false)]);
        assert_eq!(c.down_paths(), ["enp4s0"]);
        let snap = c.snapshot();
        assert_eq!(snap.paths.len(), snap.interfaces.len(), "paths and interfaces stay joinable by index");
        assert!(snap.paths.iter().any(|p| p.ifname == "enp4s0" && p.was_active && p.status == Some(PathStatus::Closed)));
        // plugged back in: the real interface replaces the placeholder
        c.on_interfaces(vec![ni("enp4s0", true), ni("enp5s0", true)]);
        assert_eq!(c.snapshot().interfaces.len(), 2);
        // mqvpn forgets the path, or the session ends: the placeholder goes too
        c.on_interfaces(vec![ni("enp5s0", true)]);
        path(&mut c, "enp4s0", None);
        assert_eq!(c.snapshot().interfaces.len(), 1);
        path(&mut c, "enp4s0", Some(PathStatus::Closed));
        c.on_exit(HelperExit::Code(0));
        assert_eq!(c.snapshot().interfaces.len(), 1);
    }
    #[test] fn reconnect_sets_retry_deadline_until_back_on() {
        let mut c = core();
        on(&mut c);
        c.on_log(LogEvent::Reconnect { delay_sec: 5 }, 1_000);
        assert_eq!(c.retry_at_ms, Some(6_000));
        c.on_log(st("CONNECTING", "ESTABLISHED"), 7_000);
        assert_eq!(c.retry_at_ms, None);
    }
    #[test] fn connect_requires_server_and_key() {
        let mut c = core();
        c.settings.auth_key = None;
        assert_eq!(c.begin_connect().unwrap_err().code, ErrorCode::InvalidSettings);
        c.settings.auth_key = Some("k".into());
        assert_eq!(c.begin_connect().unwrap().len(), 1);
        assert!(c.begin_connect().unwrap().is_empty());
    }
    #[test] fn pkexec_dismissed_is_elevation_denied() {
        let mut c = core();
        c.begin_connect().unwrap();
        let o = c.on_exit(HelperExit::Code(126));
        let p = conn_of(&o);
        assert_eq!(p.conn, ConnState::Error);
        assert_eq!(p.error.as_ref().unwrap().code, ErrorCode::ElevationDenied);
    }
    #[test] fn user_stop_ends_off_without_error() {
        for ex in [HelperExit::Code(0), HelperExit::Signal(15)] {
            let mut c = core();
            on(&mut c);
            c.begin_stop();
            let o = c.on_exit(ex);
            let p = conn_of(&o);
            assert_eq!((p.conn.clone(), p.error.is_none()), (ConnState::Off, true));
            assert!(matches!(&o[1], Out::PathUpdate(u) if u.paths.iter().all(|p| p.status.is_none())));
        }
    }
    #[test] fn auth_failure_maps_from_close_reason() {
        let mut c = core();
        on(&mut c);
        c.on_log(LogEvent::TunnelClosed { reason: "authentication failure".into() }, 20);
        let o = c.on_exit(HelperExit::Code(1));
        let p = conn_of(&o);
        let e = p.error.as_ref().unwrap();
        assert_eq!((p.conn.clone(), e.code.clone()), (ConnState::Off, ErrorCode::AuthFailed));
        assert_eq!(e.detail.as_deref(), Some("authentication failure"));
    }
    #[test] fn early_exit_without_reason_is_engine_error() {
        let mut c = core();
        c.begin_connect().unwrap();
        c.note_line("12:00 [ERR] bad server address");
        let o = c.on_exit(HelperExit::Code(1));
        let p = conn_of(&o);
        let e = p.error.as_ref().unwrap();
        assert_eq!((p.conn.clone(), e.code.clone()), (ConnState::Error, ErrorCode::Engine));
        assert!(e.detail.as_ref().unwrap().contains("bad server address"));
    }
    #[test] fn crash_while_on_is_ipc_lost() {
        let mut c = core();
        on(&mut c);
        let o = c.on_exit(HelperExit::Signal(9));
        let p = conn_of(&o);
        assert_eq!((p.conn.clone(), p.error.as_ref().unwrap().code.clone()), (ConnState::Error, ErrorCode::IpcLost));
        assert_eq!(p.connected_at_ms, None);
    }
    #[test] fn reconnect_counts_attempts() {
        let mut c = core();
        on(&mut c);
        let o = c.on_log(st("ESTABLISHED", "RECONNECTING"), 30);
        assert_eq!(conn_of(&o).conn, ConnState::Reconnecting);
        let att = |c: &mut Core| match &c.on_log(LogEvent::Reconnect { delay_sec: 5 }, 0)[0] {
            Out::Reconnect(r) => r.attempt, x => panic!("{x:?}"),
        };
        assert_eq!((att(&mut c), att(&mut c)), (1, 2));
        c.on_log(st("RECONNECTING", "ESTABLISHED"), 40);
        assert_eq!(att(&mut c), 1);
    }
    #[test] fn tls_reason_survives_the_following_close() {
        let mut c = core();
        on(&mut c);
        c.on_log(LogEvent::TunnelClosed { reason: "TLS error".into() }, 20);
        c.on_log(LogEvent::TunnelClosed { reason: "connection closed".into() }, 21);
        let o = c.on_exit(HelperExit::Code(1));
        assert_eq!(conn_of(&o).error.as_ref().unwrap().code, ErrorCode::TlsFailed);
    }
    #[test] fn stale_reason_cleared_after_reconnect() {
        let mut c = core();
        on(&mut c);
        c.on_log(LogEvent::TunnelClosed { reason: "connection closed".into() }, 20);
        c.on_log(st("ESTABLISHED", "RECONNECTING"), 30);
        c.on_log(st("RECONNECTING", "ESTABLISHED"), 40);
        let o = c.on_exit(HelperExit::Signal(9));
        let p = conn_of(&o);
        assert_eq!((p.conn.clone(), p.error.as_ref().unwrap().code.clone()), (ConnState::Error, ErrorCode::IpcLost));
    }
    #[test] fn interfaces_change_emits_once() {
        let mut c = core();
        assert!(c.on_interfaces(vec![ni("enp4s0", true), ni("enp5s0", true)]).is_empty());
        let o = c.on_interfaces(vec![ni("enp4s0", true), ni("enp5s0", false)]);
        assert_eq!(o.len(), 1);
        assert!(matches!(&o[0], Out::PathUpdate(u) if !u.interfaces[1].up));
    }
    fn em(text: &str) -> EngineMessage {
        EngineMessage { epoch_ms: 1, level: MsgLevel::Warn, text: text.into(), code: None, notify: true }
    }
    #[test] fn messages_keep_the_last_200_and_clear_on_connect() {
        let mut c = core();
        c.begin_connect().unwrap();
        for i in 0..205 {
            assert!(matches!(&c.on_engine_message(em(&i.to_string()))[..], [Out::EngineMessage(m)] if m.text == i.to_string()));
        }
        let m = c.snapshot().messages;
        assert_eq!((m.len(), m[0].text.as_str(), m[199].text.as_str()), (200, "5", "204"));
        c.on_exit(HelperExit::Code(1));
        assert_eq!(c.snapshot().messages.len(), 200); // still readable after a failed session
        c.begin_connect().unwrap();
        assert!(c.snapshot().messages.is_empty());
    }
    #[test] fn server_scheduler_uses_settings_at_connect_and_clears_on_off() {
        let mut c = core();
        c.settings.scheduler = Scheduler::Minrtt;
        on(&mut c);
        c.settings.scheduler = Scheduler::Wlb; // edited mid-session: the session still asked for minrtt
        let o = c.on_log(LogEvent::ServerScheduler { server: Some("wlb".into()) }, 20);
        let want = SchedulerStatus { requested: Scheduler::Minrtt, server: Some("wlb".into()) };
        assert_eq!(o, vec![Out::ServerScheduler(want.clone())]);
        assert_eq!(c.snapshot().server_scheduler, Some(want));
        c.on_exit(HelperExit::Signal(9));
        assert_eq!(c.snapshot().server_scheduler, None);
        c.begin_connect().unwrap();
        c.on_log(LogEvent::ServerScheduler { server: None }, 21);
        assert_eq!(c.snapshot().server_scheduler.unwrap().server, None);
        c.begin_connect().unwrap(); // no-op while live
        c.begin_stop();
        c.on_exit(HelperExit::Code(0));
        c.begin_connect().unwrap();
        assert_eq!(c.snapshot().server_scheduler, None);
    }
    #[test] fn snapshot_hides_key() {
        let c = core();
        assert!(serde_json::to_value(c.snapshot()).unwrap()["settings"].get("authKey").is_none());
    }
}

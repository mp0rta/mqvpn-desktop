use crate::counters::{RateMeter, Sample};
use crate::model::*;
use crate::settings::{is_backup, role_of, with_role};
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
    Negotiated(Negotiated),
    Redundant(RedundantPayload),
    BackendInfo(BackendInfo),
    Reorder(ReorderStats),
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
            Out::Negotiated(_) => "negotiated",
            Out::Redundant(_) => "redundant",
            Out::BackendInfo(_) => "backend-info",
            Out::Reorder(_) => "reorder-stats",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EngineState { Closed, Connecting, Authenticating, TunnelReady, Connected, Reconnecting }

#[derive(Clone, Debug, PartialEq)]
pub struct SchedulerView { pub requested: String, pub applied: Option<String> }

/// What the engine reports about one session, whatever the transport.
#[derive(Clone, Debug, PartialEq)]
pub struct EngineView {
    pub generation: u64,
    pub state: EngineState,
    pub connected_at_ms: Option<i64>,
    pub next_retry_at_ms: Option<i64>,
    /// Content only, never a trigger: an error is delivered after a `Record` with `failure`.
    pub last_error: Option<ApiError>,
    /// By interface name.
    pub paths: Vec<(String, PathStatus)>,
    pub scheduler: SchedulerView,
    pub negotiated: Negotiated,
    pub redundant_paused: bool,
    pub sample: Sample,
    /// `closed` on the wire; `state` maps `starting` to Closed as well.
    pub idle: bool,
}

/// What the attach learned from the engine.
#[derive(Clone, Debug, PartialEq)]
pub struct Link { pub version: String, pub instance: String }

/// What one event record of a session means to the GUI. Either part may be absent.
#[derive(Clone, Debug, PartialEq)]
pub struct Record { pub message: Option<EngineMessage>, pub failure: bool }

pub struct Core {
    pub conn: ConnState,
    pub settings: AppSettings,
    /// What the OS lists now (`netif::list_interfaces`); see `shown_interfaces` for what the GUI gets.
    pub interfaces: Vec<NetInterface>,
    /// Last description of every interface seen this run, to describe one that has vanished.
    known: BTreeMap<String, NetInterface>,
    phase: Option<ConnPhase>,
    connected_at_ms: Option<i64>,
    statuses: BTreeMap<String, PathStatus>,
    was_active: BTreeSet<String>,
    attempt: u32,
    /// When the pending reconnect fires; the tray counts down to it like the window's banner.
    pub retry_at_ms: Option<i64>,
    /// Latest stats tick; None unless on.
    pub stats: Option<StatsTick>,
    meter: RateMeter,
    messages: Vec<EngineMessage>,
    server_scheduler: Option<SchedulerStatus>,
    negotiated: Option<Negotiated>,
    redundant_paused: bool,
    /// The session shown; None until a call names one (and again after another instance links).
    generation: Option<u64>,
    session_seq: u64,
    failure_due: bool,
    linked: bool,
    instance: Option<String>,
    /// The last hello's `endpoint_version`.
    pub mqvpn_version: Option<String>,
    link_error: Option<ApiError>,
}

const MAX_MESSAGES: usize = 200;

fn shown_state(s: EngineState) -> (ConnState, Option<ConnPhase>) {
    match s {
        EngineState::Closed => (ConnState::Off, None),
        EngineState::Connecting => (ConnState::Connecting, Some(ConnPhase::Contacting)),
        EngineState::Authenticating => (ConnState::Connecting, Some(ConnPhase::Authenticating)),
        EngineState::TunnelReady => (ConnState::Connecting, Some(ConnPhase::TunnelSetup)),
        EngineState::Connected => (ConnState::On, None),
        EngineState::Reconnecting => (ConnState::Reconnecting, None),
    }
}

impl Core {
    pub fn new(settings: AppSettings, interfaces: Vec<NetInterface>) -> Self {
        let known = interfaces.iter().map(|i| (i.ifname.clone(), i.clone())).collect();
        Self {
            known,
            conn: ConnState::Off, settings, interfaces,
            phase: None, connected_at_ms: None, statuses: BTreeMap::new(), was_active: BTreeSet::new(),
            attempt: 0, retry_at_ms: None, stats: None, meter: RateMeter::new(), messages: Vec::new(), server_scheduler: None, negotiated: None,
            redundant_paused: false, generation: None, session_seq: 0, failure_due: false,
            linked: false, instance: None, mqvpn_version: None, link_error: None,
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
            backend: self.backend(),
            messages: self.messages.clone(),
            server_scheduler: self.server_scheduler.clone(),
            negotiated: self.negotiated,
            session_seq: self.session_seq,
            redundant_paused: self.redundant_paused,
            error: if self.conn == ConnState::Error { self.link_error.clone() } else { None },
        }
    }

    #[cfg(test)]
    pub fn linked(&self) -> bool { self.linked }

    fn backend(&self) -> BackendInfo {
        BackendInfo { mqvpn_version: self.mqvpn_version.clone(), ipc: self.linked.then(|| "cmp".into()) }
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
            backup: is_backup(&self.settings, i),
            status: if live { self.statuses.get(&i.ifname).cloned() } else { None },
            was_active: live && self.was_active.contains(&i.ifname),
        }).collect()
    }

    /// Degraded rule: a Use path that carried traffic this session and no longer does.
    /// Standby is idle by design (Backup split, and again after a failback), not down.
    pub fn down_paths(&self) -> Vec<String> {
        if self.conn != ConnState::On { return vec![]; }
        self.paths().into_iter().zip(self.shown_interfaces())
            .filter(|(p, i)| p.role == PathRole::Use && p.was_active
                && !(i.up && matches!(p.status, Some(PathStatus::Active | PathStatus::Standby))))
            .map(|(p, _)| p.ifname).collect()
    }

    fn conn_out(&self, error: Option<ApiError>) -> Out {
        Out::ConnState(ConnStatePayload {
            conn: self.conn.clone(), phase: self.phase.clone(), connected_at_ms: self.connected_at_ms,
            session_seq: self.session_seq, error,
        })
    }

    fn path_out(&self) -> Out {
        Out::PathUpdate(PathUpdatePayload { paths: self.paths(), interfaces: self.shown_interfaces() })
    }

    pub fn check_connect(&self) -> Result<(), ApiError> {
        let key_empty = self.settings.auth_key.as_deref().is_none_or(str::is_empty);
        if self.settings.server_addr.is_empty() || key_empty {
            return Err(ApiError::new(ErrorCode::InvalidSettings, None));
        }
        // an empty `paths` means "the default route" to mqvpn (Windows refuses it): not what every row Off asks for
        if !self.interfaces.is_empty() && self.interfaces.iter().all(|i| role_of(&self.settings, i) == PathRole::Off) {
            return Err(ApiError::new(ErrorCode::NoPath, None));
        }
        Ok(())
    }

    fn clear_session(&mut self) {
        self.messages.clear();
        self.failure_due = false;
        self.was_active.clear();
        self.attempt = 0;
        self.server_scheduler = None;
        self.negotiated = None;
        self.meter.reset();
        self.stats = None;
    }

    /// The session rule: None = a past session, ignore the call; Some(true) = switched to a new one.
    fn enter(&mut self, generation: u64) -> Option<bool> {
        match self.generation {
            Some(held) if generation < held => None,
            Some(held) if generation == held => Some(false),
            _ => {
                self.clear_session();
                self.session_seq += 1;
                self.generation = Some(generation);
                Some(true)
            }
        }
    }

    pub fn apply(&mut self, view: &EngineView, now_ms: i64) -> Vec<Out> {
        if !self.linked { return vec![]; }
        let Some(switched) = self.enter(view.generation) else { return vec![] };
        let mut outs = vec![];

        let (conn, phase) = shown_state(view.state);
        let conn_changed = conn != self.conn;
        let shown_changed = conn_changed || phase != self.phase || view.connected_at_ms != self.connected_at_ms;
        let was_live = self.live();
        self.conn = conn;
        self.phase = phase;
        self.connected_at_ms = view.connected_at_ms;
        let error = if std::mem::take(&mut self.failure_due) { view.last_error.clone() } else { None };
        let (attached, backend_error) = match error {
            Some(e) if conn_changed && matches!(self.conn, ConnState::Off | ConnState::Reconnecting) => (Some(e), None),
            Some(e) if self.conn == ConnState::Off => (None, Some(e)),
            _ => (None, None),
        };
        if shown_changed || switched || attached.is_some() {
            outs.push(self.conn_out(attached));
        }

        let statuses: BTreeMap<String, PathStatus> = view.paths.iter().cloned().collect();
        let mut was_active = self.was_active.clone();
        was_active.retain(|n| statuses.contains_key(n));
        if view.state == EngineState::Connected {
            was_active.extend(statuses.iter().filter(|(_, s)| **s == PathStatus::Active).map(|(n, _)| n.clone()));
        }
        if switched || was_live != self.live() || statuses != self.statuses || was_active != self.was_active {
            self.statuses = statuses;
            self.was_active = was_active;
            outs.push(self.path_out());
        }

        if view.state == EngineState::Connected { self.attempt = 0; }
        if let Some(t) = view.next_retry_at_ms.filter(|t| Some(*t) != self.retry_at_ms) {
            self.attempt += 1;
            let delay_sec = ((t - now_ms + 999) / 1000).max(0) as u32;
            outs.push(Out::Reconnect(ReconnectPayload { delay_sec, attempt: self.attempt }));
        }
        self.retry_at_ms = view.next_retry_at_ms;

        if matches!(view.state, EngineState::TunnelReady | EngineState::Connected) {
            let st = SchedulerStatus { requested: view.scheduler.requested.clone(), server: view.scheduler.applied.clone() };
            if self.server_scheduler.as_ref() != Some(&st) {
                self.server_scheduler = Some(st.clone());
                outs.push(Out::ServerScheduler(st));
            }
            if self.negotiated != Some(view.negotiated) {
                self.negotiated = Some(view.negotiated);
                outs.push(Out::Negotiated(view.negotiated));
            }
        }
        if matches!(self.conn, ConnState::Off | ConnState::Error) { self.server_scheduler = None; self.negotiated = None; }

        let paused = view.redundant_paused && view.state == EngineState::Connected;
        if paused != self.redundant_paused {
            self.redundant_paused = paused;
            outs.push(Out::Redundant(RedundantPayload { paused }));
        }

        outs.extend(backend_error.map(Out::BackendError));
        // also here, not only at a sample: an outage shorter than the sample interval must not be averaged over
        if self.conn != ConnState::On {
            self.stats = None;
            self.meter.reset();
        }
        outs
    }

    /// Rates only for the held session and only while on; anything else drops the meter's history.
    pub fn stats_tick(&mut self, view: &EngineView, now_ms: i64) -> Vec<Out> {
        if self.generation != Some(view.generation) { return vec![]; }
        if self.conn != ConnState::On {
            self.meter.reset();
            self.stats = None;
            return vec![];
        }
        // None (first sample, or the clock did not advance) keeps what is shown
        let Some(t) = self.meter.sample(now_ms, &view.sample) else { return vec![] };
        self.stats = Some(t.clone());
        vec![Out::Stats(t)]
    }

    pub fn link(&mut self, l: Result<Link, ApiError>) -> Vec<Out> {
        match l {
            Ok(l) => {
                if self.instance.as_deref() != Some(l.instance.as_str()) {
                    // generations are only comparable within one instance
                    self.clear_session();
                    self.generation = None;
                    self.instance = Some(l.instance);
                }
                self.linked = true;
                self.mqvpn_version = Some(l.version);
                vec![Out::BackendInfo(self.backend())]
            }
            Err(e) => {
                let same = self.link_error.as_ref().is_some_and(|x| x.code == e.code);
                if !self.linked && self.conn == ConnState::Error && same { return vec![]; }
                self.linked = false;
                self.conn = ConnState::Error;
                self.phase = None;
                self.connected_at_ms = None;
                self.retry_at_ms = None;
                self.server_scheduler = None;
                self.negotiated = None;
                self.stats = None;
                self.statuses.clear();
                self.link_error = Some(e.clone());
                let mut outs = vec![Out::BackendInfo(self.backend()), self.conn_out(Some(e)), self.path_out()];
                if std::mem::take(&mut self.redundant_paused) {
                    outs.push(Out::Redundant(RedundantPayload { paused: false }));
                }
                outs
            }
        }
    }

    pub fn connect_accepted(&mut self, generation: u64) -> Vec<Out> {
        if self.enter(generation) != Some(true) { return vec![]; }
        self.conn = ConnState::Connecting;
        self.phase = None;
        self.connected_at_ms = None;
        self.statuses.clear();
        self.retry_at_ms = None;
        self.stats = None;
        vec![self.conn_out(None), self.path_out()]
    }

    pub fn on_record(&mut self, generation: u64, r: Record) -> Vec<Out> {
        let Some(switched) = self.enter(generation) else { return vec![] };
        let mut outs = if switched { vec![self.conn_out(None), self.path_out()] } else { vec![] };
        self.failure_due |= r.failure;
        if let Some(m) = r.message {
            if self.messages.len() == MAX_MESSAGES {
                self.messages.remove(0);
            }
            self.messages.push(m.clone());
            outs.push(Out::EngineMessage(m));
        }
        outs
    }

    pub fn on_interfaces(&mut self, ifs: Vec<NetInterface>) -> Vec<Out> {
        if ifs == self.interfaces {
            return vec![];
        }
        self.known.extend(ifs.iter().map(|i| (i.ifname.clone(), i.clone())));
        self.interfaces = ifs;
        vec![self.path_out()]
    }

    pub fn set_role(&mut self, ifname: &str, role: PathRole, backup: Option<bool>) -> Vec<Out> {
        self.settings = with_role(&self.settings, ifname, role, backup);
        vec![self.path_out()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use EngineState::*;

    fn ni(n: &str, up: bool) -> NetInterface {
        NetInterface { ifname: n.into(), kind: IfKind::Ethernet, display_name: n.into(), network_name: None, up }
    }
    fn link(instance: &str) -> Result<Link, ApiError> {
        Ok(Link { version: "0.22.0".into(), instance: instance.into() })
    }
    fn unlinked() -> Core {
        let s = AppSettings { server_addr: "vpn.example:443".into(), auth_key: Some("k".into()), ..Default::default() };
        Core::new(s, vec![ni("enp4s0", true), ni("enp5s0", true)])
    }
    fn core() -> Core {
        let mut c = unlinked();
        c.link(link("A"));
        c
    }
    fn v(generation: u64, state: EngineState) -> EngineView {
        EngineView {
            generation, state, connected_at_ms: None, next_retry_at_ms: None, last_error: None, paths: vec![],
            scheduler: SchedulerView { requested: "wlb".into(), applied: None }, negotiated: Default::default(), redundant_paused: false,
            sample: Default::default(), idle: state == Closed,
        }
    }
    fn with_paths(paths: &[(&str, PathStatus)], view: EngineView) -> EngineView {
        EngineView { paths: paths.iter().map(|(n, s)| (n.to_string(), s.clone())).collect(), ..view }
    }
    fn with_error(code: ErrorCode, view: EngineView) -> EngineView {
        EngineView { last_error: Some(err(code)), ..view }
    }
    fn err(code: ErrorCode) -> ApiError { ApiError::new(code, None) }
    fn rec_fail() -> Record { Record { message: None, failure: true } }
    fn msg(text: &str) -> Record {
        Record { message: Some(EngineMessage { epoch_ms: 1, level: MsgLevel::Warn, text: text.into(), notify: true }), failure: false }
    }
    fn conn_of(o: &[Out]) -> &ConnStatePayload {
        o.iter().find_map(|x| match x { Out::ConnState(p) => Some(p), _ => None }).unwrap_or_else(|| panic!("no conn-state in {o:?}"))
    }
    fn reconnect_of(o: &[Out]) -> Option<ReconnectPayload> {
        o.iter().find_map(|x| match x { Out::Reconnect(r) => Some(r.clone()), _ => None })
    }
    fn scheduler_of(o: &[Out]) -> Option<SchedulerStatus> {
        o.iter().find_map(|x| match x { Out::ServerScheduler(s) => Some(s.clone()), _ => None })
    }

    #[test] fn happy_path_sequence() {
        let mut c = core();
        let o = c.apply(&v(1, Connecting), 0);
        let p = conn_of(&o);
        assert_eq!((p.conn.clone(), p.phase.clone(), p.session_seq), (ConnState::Connecting, Some(ConnPhase::Contacting), 1));
        assert_eq!(conn_of(&c.apply(&v(1, TunnelReady), 0)).phase, Some(ConnPhase::TunnelSetup));
        let up = EngineView { connected_at_ms: Some(1234), ..v(1, Connected) };
        let o = c.apply(&up, 0);
        let p = conn_of(&o);
        assert_eq!((p.conn.clone(), p.connected_at_ms), (ConnState::On, Some(1234)));
        assert_eq!(c.apply(&up, 0), vec![]);
    }
    #[test] fn lower_generation_is_ignored_whole() {
        let mut c = core();
        c.connect_accepted(4);
        assert_eq!(c.apply(&v(3, Connected), 0), vec![]);
        assert_eq!(c.on_record(3, msg("late")), vec![]);
        assert_eq!(c.connect_accepted(3), vec![]);
        assert_eq!(c.conn, ConnState::Connecting);
        assert!(c.snapshot().messages.is_empty());
    }
    #[test] fn connect_accepted_shows_connecting_at_once() {
        let mut c = core();
        c.apply(&v(0, Closed), 0);
        assert_eq!(c.snapshot().session_seq, 1);
        let o = c.connect_accepted(1);
        assert!(matches!(&o[..], [Out::ConnState(p), Out::PathUpdate(_)]
            if p.conn == ConnState::Connecting && p.phase.is_none() && p.session_seq == 2), "{o:?}");
        assert_eq!(c.apply(&v(0, Closed), 0), vec![]);
        assert_eq!(c.conn, ConnState::Connecting);
        let o = c.apply(&v(1, Connecting), 0);
        assert!(matches!(&o[..], [Out::ConnState(p)] if p.phase == Some(ConnPhase::Contacting) && p.session_seq == 2), "{o:?}");
        assert_eq!(c.connect_accepted(1), vec![]);
    }
    #[test] fn path_update_when_only_liveness_changes() {
        let mut c = core();
        let p4 = [("enp4s0", PathStatus::Active)];
        c.apply(&with_paths(&p4, v(1, Connected)), 0);
        assert!(c.paths().iter().any(|p| p.status.is_some() && p.was_active));
        let o = c.apply(&with_paths(&p4, v(1, Closed)), 0);
        let Some(Out::PathUpdate(u)) = o.iter().find(|x| matches!(x, Out::PathUpdate(_))) else { panic!("{o:?}") };
        assert!(u.paths.iter().all(|p| p.status.is_none() && !p.was_active), "{u:?}");
        assert_eq!(u.paths, c.paths());
    }
    #[test] fn switch_clears_session_data() {
        let mut c = core();
        let p4 = [("enp4s0", PathStatus::Active)];
        c.apply(&with_paths(&p4, v(1, Connected)), 0);
        c.on_record(1, msg("m"));
        for t in [1_000, 2_000] {
            c.apply(&with_paths(&p4, EngineView { next_retry_at_ms: Some(t), ..v(1, Reconnecting) }), 0);
        }
        assert!(c.paths().iter().any(|p| p.was_active));
        assert!(c.snapshot().server_scheduler.is_some());
        let o = c.apply(&with_paths(&p4, v(2, Connecting)), 0);
        assert!(matches!(&o[..], [Out::ConnState(_), Out::PathUpdate(_), ..]), "{o:?}");
        assert!(c.snapshot().messages.is_empty());
        assert!(c.paths().iter().all(|p| !p.was_active));
        assert_eq!(c.snapshot().session_seq, 2);
        assert_eq!(c.snapshot().server_scheduler, None);
        let o = c.apply(&with_paths(&p4, EngineView { next_retry_at_ms: Some(5_000), ..v(2, Reconnecting) }), 0);
        assert_eq!(reconnect_of(&o).unwrap().attempt, 1);
    }
    #[test] fn closed_does_not_reset_the_list() {
        let mut c = core();
        c.apply(&v(1, Connected), 0);
        c.on_record(1, msg("m"));
        c.apply(&v(1, Closed), 0);
        assert_eq!(c.conn, ConnState::Off);
        assert_eq!(c.snapshot().messages.len(), 1);
    }
    #[test] fn another_instance_forgets_the_session() {
        let mut c = core();
        c.apply(&v(7, Connected), 0);
        c.on_record(7, msg("m"));
        c.link(Err(err(ErrorCode::IpcLost)));
        assert_eq!(c.snapshot().messages.len(), 1);
        c.link(link("B"));
        assert!(c.snapshot().messages.is_empty());
        c.apply(&v(1, Closed), 0);
        assert_eq!(c.conn, ConnState::Off);

        let mut c = core();
        c.apply(&v(7, Connected), 0);
        c.on_record(7, msg("m"));
        c.link(Err(err(ErrorCode::IpcLost)));
        c.link(link("A"));
        assert_eq!(c.snapshot().messages.len(), 1);
        assert_eq!(c.apply(&v(6, Connected), 0), vec![]);
        assert_eq!(c.conn, ConnState::Error);
    }
    #[test] fn record_switch_emits_paths_and_keeps_its_failure() {
        let mut c = core();
        c.apply(&with_paths(&[("enp4s0", PathStatus::Active)], v(1, Connected)), 0);
        assert!(c.paths().iter().any(|p| p.was_active));
        let o = c.on_record(2, rec_fail());
        assert!(matches!(&o[..], [Out::ConnState(p), Out::PathUpdate(u)]
            if p.session_seq == 2 && u.paths.iter().all(|p| !p.was_active)), "{o:?}");
        let o = c.apply(&with_error(ErrorCode::Unreachable, v(2, Closed)), 0);
        let p = conn_of(&o);
        assert_eq!((p.conn.clone(), p.error.as_ref().map(|e| e.code.clone())), (ConnState::Off, Some(ErrorCode::Unreachable)));
    }
    #[test] fn link_err_is_error_state_once() {
        let mut c = core();
        let o = c.link(Err(err(ErrorCode::ServiceUnavailable)));
        assert!(o.contains(&Out::BackendInfo(BackendInfo { mqvpn_version: Some("0.22.0".into()), ipc: None })), "{o:?}");
        let p = conn_of(&o);
        assert_eq!((p.conn.clone(), p.error.as_ref().map(|e| e.code.clone())), (ConnState::Error, Some(ErrorCode::ServiceUnavailable)));
        assert!(o.iter().any(|x| matches!(x, Out::PathUpdate(_))));
        assert_eq!(c.snapshot().error.map(|e| e.code), Some(ErrorCode::ServiceUnavailable));
        assert_eq!(c.link(Err(err(ErrorCode::ServiceUnavailable))), vec![]);
        assert!(!c.link(Err(err(ErrorCode::ServiceDenied))).is_empty());
        c.link(link("A"));
        c.apply(&v(0, Closed), 0);
        assert_eq!(c.snapshot().error, None);
    }
    #[test] fn link_ok_reports_backend() {
        let mut c = unlinked();
        let want = BackendInfo { mqvpn_version: Some("0.22.0".into()), ipc: Some("cmp".into()) };
        assert_eq!(c.link(link("A"))[0], Out::BackendInfo(want.clone()));
        assert_eq!(c.snapshot().backend, want);
    }
    #[test] fn apply_ignored_while_detached() {
        let mut c = core();
        c.link(Err(err(ErrorCode::ServiceUnavailable)));
        assert_eq!(c.apply(&v(1, Connected), 0), vec![]);
        assert_eq!(c.conn, ConnState::Error);
    }
    #[test] fn was_active_and_down_paths() {
        use PathStatus::{Active, Pending};
        // the degraded rule
        let mut c = core();
        c.apply(&with_paths(&[("enp4s0", Active), ("enp5s0", Pending)], v(1, Connected)), 0);
        assert!(c.down_paths().is_empty(), "a path that never carried traffic is not down");
        c.on_interfaces(vec![ni("enp4s0", false), ni("enp5s0", true)]);
        assert_eq!(c.down_paths(), ["enp4s0"]);
        c.apply(&with_paths(&[("enp5s0", Pending)], v(1, Connected)), 0);
        assert!(c.down_paths().is_empty(), "a removed path forgets it was active");

        // an unplugged adapter stays as unavailable while mqvpn reports it
        let mut c = core();
        c.apply(&with_paths(&[("enp4s0", Active), ("enp5s0", Active)], v(1, Connected)), 0);
        // USB adapter pulled: the interface vanishes from the OS list, mqvpn closes its path
        let o = c.on_interfaces(vec![ni("enp5s0", true)]);
        c.apply(&with_paths(&[("enp4s0", PathStatus::Closed), ("enp5s0", Active)], v(1, Connected)), 0);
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
        c.apply(&with_paths(&[("enp5s0", Active)], v(1, Connected)), 0);
        assert_eq!(c.snapshot().interfaces.len(), 1);
        c.apply(&with_paths(&[("enp4s0", PathStatus::Closed), ("enp5s0", Active)], v(1, Connected)), 0);
        c.apply(&v(1, Closed), 0);
        assert_eq!(c.snapshot().interfaces.len(), 1);

        // while reconnecting, paths describe the last connection
        let mut c = core();
        c.apply(&with_paths(&[("enp4s0", Active)], v(1, Reconnecting)), 0);
        assert!(c.paths().iter().all(|p| !p.was_active));
    }
    #[test] fn backup_flag_and_standby() {
        use PathStatus::{Active, Closed, Standby};
        let wwan = NetInterface { ifname: "wwan0".into(), kind: IfKind::Cellular, display_name: "wwan0".into(), network_name: None, up: true };
        for scheduler in [Scheduler::Wlb, Scheduler::Failover] {
            let s = AppSettings { scheduler, ..Default::default() };
            let c = Core::new(s, vec![ni("enp4s0", true), wwan.clone()]);
            let b: Vec<_> = c.paths().iter().map(|p| (p.ifname.clone(), p.backup)).collect();
            assert_eq!(b, [("enp4s0".to_string(), false), ("wwan0".to_string(), true)]);
        }
        let mut c = core();
        c.set_role("enp4s0", PathRole::Use, Some(true));
        assert!(c.paths()[0].backup);
        c.apply(&with_paths(&[("enp4s0", Active), ("enp5s0", Active)], v(1, Connected)), 0);
        c.apply(&with_paths(&[("enp4s0", Standby), ("enp5s0", Closed)], v(1, Connected)), 0);
        assert_eq!(c.down_paths(), ["enp5s0"], "a standby path is idle by design, not down");
    }
    #[test] fn retry_counts_attempts() {
        let mut c = core();
        let r = |t| EngineView { next_retry_at_ms: Some(t), ..v(1, Reconnecting) };
        assert_eq!(reconnect_of(&c.apply(&r(6_000), 1_000)), Some(ReconnectPayload { delay_sec: 5, attempt: 1 }));
        assert_eq!(c.retry_at_ms, Some(6_000));
        assert_eq!(reconnect_of(&c.apply(&r(6_000), 2_000)), None);
        assert_eq!(reconnect_of(&c.apply(&r(11_500), 6_000)), Some(ReconnectPayload { delay_sec: 6, attempt: 2 }));
        c.apply(&v(1, Connected), 7_000);
        assert_eq!(c.retry_at_ms, None);
        assert_eq!(reconnect_of(&c.apply(&r(20_000), 15_000)).map(|r| r.attempt), Some(1));
    }
    #[test] fn failure_then_view_attaches_error() {
        let mut c = core();
        c.apply(&v(1, Connected), 0);
        c.on_record(1, rec_fail());
        let o = c.apply(&with_error(ErrorCode::Unreachable, v(1, Reconnecting)), 0);
        assert_eq!(conn_of(&o).error.as_ref().map(|e| e.code.clone()), Some(ErrorCode::Unreachable));
    }
    #[test] fn failure_after_reconnecting_view_is_silent() {
        let mut c = core();
        c.apply(&v(1, Connected), 0);
        let rv = with_error(ErrorCode::Unreachable, v(1, Reconnecting));
        assert_eq!(conn_of(&c.apply(&rv, 0)).error, None);
        c.on_record(1, rec_fail());
        assert_eq!(c.apply(&rv, 0), vec![]);
    }
    #[test] fn failed_start_without_state_change() {
        let mut c = core();
        c.apply(&v(2, Closed), 0);
        assert_eq!(c.conn, ConnState::Off);
        c.on_record(2, rec_fail());
        let cv = with_error(ErrorCode::Unreachable, v(2, Closed));
        assert_eq!(c.apply(&cv, 0), vec![Out::BackendError(err(ErrorCode::Unreachable))]);
        assert_eq!(c.apply(&cv, 0), vec![]);
        c.on_record(2, rec_fail());
        assert_eq!(c.apply(&cv, 0), vec![Out::BackendError(err(ErrorCode::Unreachable))]);
    }
    #[test] fn withdrawn_error_reads_off_without_error() {
        let mut c = core();
        c.apply(&v(1, Connected), 0);
        c.on_record(1, rec_fail());
        let o = c.apply(&v(1, Closed), 0);
        let p = conn_of(&o);
        assert_eq!((p.conn.clone(), p.error.clone()), (ConnState::Off, None));
        assert!(!o.iter().any(|x| matches!(x, Out::BackendError(_))));
    }
    #[test] fn scheduler_emitted_when_it_differs() {
        let mut c = core();
        assert_eq!(scheduler_of(&c.apply(&v(1, Connecting), 0)), None);
        assert_eq!(scheduler_of(&c.apply(&v(1, TunnelReady), 0)), Some(SchedulerStatus { requested: "wlb".into(), server: None }));
        let up = EngineView { scheduler: SchedulerView { requested: "wlb".into(), applied: Some("minrtt".into()) }, ..v(1, Connected) };
        assert_eq!(scheduler_of(&c.apply(&up, 0)), Some(SchedulerStatus { requested: "wlb".into(), server: Some("minrtt".into()) }));
        assert_eq!(scheduler_of(&c.apply(&up, 0)), None);
        c.apply(&v(1, Closed), 0);
        assert_eq!(c.snapshot().server_scheduler, None);
    }
    #[test] fn negotiated_emitted_when_it_differs() {
        let neg = |o: &[Out]| o.iter().find_map(|x| match x { Out::Negotiated(n) => Some(*n), _ => None });
        let mut c = core();
        assert_eq!(neg(&c.apply(&v(1, Connecting), 0)), None);
        // an older service: both unknown, said once
        assert_eq!(neg(&c.apply(&v(1, Connected), 0)), Some(Negotiated::default()));
        let n = Negotiated { reorder: Some(Negotiation::Refused), hybrid: Some(Negotiation::On) };
        let up = EngineView { negotiated: n, ..v(1, Connected) };
        assert_eq!(neg(&c.apply(&up, 0)), Some(n));
        assert_eq!(neg(&c.apply(&up, 0)), None);
        assert_eq!(c.snapshot().negotiated, Some(n));
        c.apply(&v(1, Closed), 0);
        assert_eq!(c.snapshot().negotiated, None);
    }
    #[test] fn redundant_follows_the_level() {
        let paused = |s| EngineView { redundant_paused: true, ..v(1, s) };
        let mut c = core();
        assert!(c.apply(&paused(Connected), 0).contains(&Out::Redundant(RedundantPayload { paused: true })));
        assert!(c.snapshot().redundant_paused);
        assert!(c.apply(&paused(Reconnecting), 0).contains(&Out::Redundant(RedundantPayload { paused: false })));
        assert!(!c.snapshot().redundant_paused);
        // adopted session: the first view is already paused
        let mut c = core();
        assert!(c.apply(&paused(Connected), 0).contains(&Out::Redundant(RedundantPayload { paused: true })));
    }
    #[test] fn messages_keep_the_last_200() {
        let mut c = core();
        for i in 0..205 {
            let o = c.on_record(1, msg(&i.to_string()));
            assert!(matches!(&o[..], [.., Out::EngineMessage(m)] if m.text == i.to_string()), "{o:?}");
        }
        let m = c.snapshot().messages;
        assert_eq!((m.len(), m[0].text.as_str(), m[199].text.as_str()), (200, "5", "204"));
    }
    #[test] fn stats_only_while_on_and_for_the_held_generation() {
        let mut c = core();
        c.apply(&v(1, Connecting), 0);
        assert_eq!(c.stats_tick(&v(1, Connecting), 1_000), vec![]);
        c.apply(&v(1, Connected), 0);
        assert_eq!(c.stats_tick(&v(1, Connected), 2_000), vec![]);
        let o = c.stats_tick(&v(1, Connected), 3_000);
        assert!(matches!(&o[..], [Out::Stats(_)]), "{o:?}");
        assert!(c.stats.is_some());
        assert_eq!(c.stats_tick(&v(0, Connected), 4_000), vec![]);
        c.apply(&v(2, Connecting), 0);
        c.apply(&v(2, Connected), 0);
        assert_eq!(c.stats_tick(&v(2, Connected), 5_000), vec![]);
    }
    #[test] fn outage_between_two_samples_restarts_the_rates() {
        let mut c = core();
        c.apply(&v(1, Connected), 0);
        c.stats_tick(&v(1, Connected), 1_000);
        assert!(c.stats_tick(&v(1, Connected), 1_500).len() == 1);
        c.apply(&v(1, Reconnecting), 1_600);
        assert!(c.stats.is_none());
        c.apply(&v(1, Connected), 1_900);
        assert_eq!(c.stats_tick(&v(1, Connected), 2_000), vec![], "the first sample after the outage only restarts the meter");
    }
    #[test] fn a_sample_with_no_time_passed_keeps_the_shown_stats() {
        let mut c = core();
        c.apply(&v(1, Connected), 0);
        c.stats_tick(&v(1, Connected), 1_000);
        c.stats_tick(&v(1, Connected), 1_500);
        assert_eq!(c.stats_tick(&v(1, Connected), 1_500), vec![]);
        assert!(c.stats.is_some());
    }
    #[test] fn check_connect_requires_server_and_key() {
        let mut c = core();
        assert_eq!(c.check_connect(), Ok(()));
        for key in [None, Some(String::new())] {
            c.settings.auth_key = key;
            assert_eq!(c.check_connect().unwrap_err().code, ErrorCode::InvalidSettings);
        }
        c.settings.auth_key = Some("k".into());
        c.settings.server_addr = String::new();
        assert_eq!(c.check_connect().unwrap_err().code, ErrorCode::InvalidSettings);
    }
    #[test] fn check_connect_refuses_every_interface_off() {
        let mut c = core();
        c.settings.path_roles.insert("enp4s0".into(), PathRole::Off);
        assert_eq!(c.check_connect(), Ok(()));
        c.settings.path_roles.insert("enp5s0".into(), PathRole::Off);
        assert_eq!(c.check_connect().unwrap_err().code, ErrorCode::NoPath);
        c.on_interfaces(vec![]);
        assert_eq!(c.check_connect(), Ok(()), "nothing listed: mqvpn takes the default route");
    }
    #[test] fn interfaces_change_emits_once() {
        let mut c = core();
        assert!(c.on_interfaces(vec![ni("enp4s0", true), ni("enp5s0", true)]).is_empty());
        let o = c.on_interfaces(vec![ni("enp4s0", true), ni("enp5s0", false)]);
        assert_eq!(o.len(), 1);
        assert!(matches!(&o[0], Out::PathUpdate(u) if !u.interfaces[1].up));
    }
    #[test] fn snapshot_hides_key() {
        let c = core();
        assert!(serde_json::to_value(c.snapshot()).unwrap()["settings"].get("authKey").is_none());
    }
}

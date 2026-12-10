use crate::cmp::{self, Line};
use crate::core::{Core, EngineState, Out};
use crate::engine::{self, Event};
use crate::model::*;
use crate::service::{self, Transport};
use crate::{link, netif, settings};
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};

pub struct Backend {
    core: Mutex<Core>,
    settings_file: PathBuf,
    tx: Sender<Msg>,
    rx: Mutex<Option<Receiver<Msg>>>,
    tray_tx: SyncSender<()>,
    tray_rx: Mutex<Option<Receiver<()>>>,
    /// A tray Connect awaits its outcome: the tray cannot show a failure, so one raises the window.
    pub tray_connect: AtomicBool,
    lifecycle: service::Lifecycle,
}

impl Backend {
    pub fn start() -> Self {
        let settings_file = settings::settings_path();
        let core = Core::new(settings::load(&settings_file), netif::list_interfaces());
        let (tx, rx) = mpsc::channel();
        let (tray_tx, tray_rx) = mpsc::sync_channel(1);
        Self {
            core: Mutex::new(core), settings_file, tx, rx: Mutex::new(Some(rx)),
            tray_tx, tray_rx: Mutex::new(Some(tray_rx)), tray_connect: AtomicBool::new(false),
            lifecycle: service::Lifecycle::default(),
        }
    }

    pub(crate) fn core(&self) -> MutexGuard<'_, Core> { self.core.lock().unwrap_or_else(PoisonError::into_inner) }

    pub fn spawn_worker(&self, app: AppHandle) {
        let Some(rx) = self.rx.lock().unwrap_or_else(PoisonError::into_inner).take() else { return };
        let tx = self.tx.clone();
        thread::spawn(move || {
            let b = app.state::<Backend>();
            if let Ok(d) = app.path().resource_dir() { let _ = b.lifecycle.resource_dir.set(d); }
            // once per run: a refused prompt must not come back at every attach attempt
            let asked = AtomicBool::new(false);
            let open = || service::open().inspect_err(|e| {
                if e.kind() == io::ErrorKind::PermissionDenied && !asked.swap(true, Ordering::Relaxed) {
                    thread::spawn(service::join_group);
                }
                b.lifecycle.on_open_error(e.kind());
            });
            run(rx, tx, &b.core, open, |outs| emit_all(&app, outs), |idle, v| b.lifecycle.on_first_status(idle, v),
                || b.lifecycle.connect_refusal());
        });
    }

    pub fn send(&self, m: Msg) { let _ = self.tx.send(m); }

    pub fn tray_signal(&self) -> Option<Receiver<()>> { self.tray_rx.lock().unwrap_or_else(PoisonError::into_inner).take() }

    pub fn shutdown(&self) {
        let (tx, rx) = mpsc::channel();
        self.send(Msg::Quit(tx));
        let _ = rx.recv_timeout(Duration::from_secs(4));
    }
}

/// Must be called while holding the core lock: that is what makes delivery order = emission order (§1.2).
pub fn emit_all(app: &AppHandle, outs: Vec<Out>) {
    let b = app.state::<Backend>();
    // full means a wake is already pending; the tray reads Core afresh anyway
    if !outs.is_empty() { let _ = b.tray_tx.try_send(()); }
    if let Some(failed) = connect_outcome(&outs) {
        if b.tray_connect.swap(false, Ordering::Relaxed) && failed { crate::tray::show_window(app); }
    }
    for o in outs {
        let name = o.event_name();
        // Emit errors (e.g. window already gone at quit) leave nothing useful to do.
        let _ = match o {
            Out::ConnState(p) => app.emit(name, p),
            Out::PathUpdate(p) => app.emit(name, p),
            Out::Reconnect(p) => app.emit(name, p),
            Out::BackendError(p) => app.emit(name, p),
            Out::Stats(p) => app.emit(name, p),
            Out::EngineMessage(p) => app.emit(name, p),
            Out::ServerScheduler(p) => app.emit(name, p),
            Out::Negotiated(p) => app.emit(name, p),
            Out::Redundant(p) => app.emit(name, p),
            Out::BackendInfo(p) => app.emit(name, p),
            Out::Reorder(p) => app.emit(name, p),
        };
    }
}

/// Some(failed) when these events end a connect attempt: an error, or `on`.
fn connect_outcome(outs: &[Out]) -> Option<bool> {
    let failed = outs.iter().any(|o| matches!(o, Out::BackendError(_)) || matches!(o, Out::ConnState(p) if p.error.is_some()));
    let on = outs.iter().any(|o| matches!(o, Out::ConnState(p) if p.conn == ConnState::On));
    (failed || on).then_some(failed)
}

pub(crate) fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// The worker thread: owns the transport and feeds `Worker::step`; also scans interfaces (§9.1).
/// The core lock is held only for a `Core` call and its emit, never across I/O or the scan.
/// `first_status(idle, running_version)`: `Step::first_idle` with the hello's `endpoint_version`.
/// `refusal`: Some drops a `Connect` and emits that error instead.
fn run(rx: Receiver<Msg>, tx: Sender<Msg>, core: &Mutex<Core>, open: impl Fn() -> io::Result<Transport>, emit: impl Fn(Vec<Out>),
       first_status: impl Fn(bool, &str), refusal: impl Fn() -> Option<ApiError>) {
    let t0 = Instant::now();
    let mono = || t0.elapsed().as_millis() as u64;
    let lock = || core.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = Worker::new();
    let mut writer: Option<Box<dyn Write + Send>> = None;
    let mut abort: Option<Box<dyn Fn() + Send>> = None;
    let mut next_scan = 0;
    loop {
        if mono() >= next_scan {
            let ifs = netif::list_interfaces();
            let mut c = lock();
            emit(c.on_interfaces(ifs));
            next_scan = mono() + w.idle_ms(&c);
        }
        let wait = w.deadline().min(next_scan).saturating_sub(mono());
        let ev = match rx.recv_timeout(Duration::from_millis(wait)) {
            Ok(m) => Ev::Msg(m),
            Err(RecvTimeoutError::Timeout) if mono() >= w.deadline() => Ev::Tick,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let (mut ev, mut fresh) = (Some(ev), None);
        while let Some(e) = ev.take() {
            let s = {
                let mut c = lock();
                // here, not in `connect`: this thread opens the prompts, so one an earlier status opened is seen
                let refused = if let Ev::Msg(Msg::Connect(_)) = &e { refusal() } else { None };
                let mut s = match refused {
                    Some(err) => Step { outs: vec![Out::BackendError(err)], ..Step::default() },
                    None => w.step(&mut c, e, mono(), now_ms()),
                };
                emit(std::mem::take(&mut s.outs));
                if let Some(idle) = s.first_idle { first_status(idle, c.mqvpn_version.as_deref().unwrap_or("")); }
                s
            };
            if let Some(r) = fresh.take() {
                let (n, tx) = (w.attach_no(), tx.clone());
                thread::spawn(move || read(r, n, tx));
            }
            if s.abort {
                if let Some(a) = abort.take() { a(); }
                writer = None;
            }
            if let Some(wr) = writer.as_mut() {
                for line in &s.write {
                    if let Err(e) = wr.write_all(line.as_bytes()) {
                        let _ = tx.send(Msg::Gone(w.attach_no(), e.to_string()));
                        break;
                    }
                }
            }
            if s.open {
                // opened before any other event: a due Tick would ask again while one is under way
                ev = Some(match open() {
                    Ok(t) => {
                        writer = Some(t.writer);
                        abort = Some(t.abort);
                        fresh = Some(t.reader);
                        Ev::Opened
                    }
                    Err(e) => Ev::OpenFailed(service::open_error(&e)),
                });
            }
        }
        if w.done() {
            if let Some(a) = abort.take() { a(); }
            return;
        }
    }
}

/// Reader thread of attach `n`: one `Msg` per line, then `Gone` once.
fn read(reader: Box<dyn Read + Send>, n: u32, tx: Sender<Msg>) {
    let mut r = BufReader::new(reader);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        let gone = match r.read_until(b'\n', &mut buf) {
            Ok(0) => "connection closed".to_string(),
            Ok(_) => {
                if tx.send(Msg::Line(n, String::from_utf8_lossy(&buf).into_owned())).is_err() { return; }
                continue;
            }
            Err(e) => e.to_string(),
        };
        let _ = tx.send(Msg::Gone(n, gone));
        return;
    }
}

fn persist(app: &AppHandle, b: &Backend, s: &AppSettings) -> Result<(), ApiError> {
    settings::save(&b.settings_file, s).inspect_err(|e| emit_all(app, vec![Out::BackendError(e.clone())]))
}

// `async` runs these sync bodies on the thread pool, so their emits queue through the event-loop
// proxy FIFO with the worker's emits; on the main thread they would eval inline and jump the queue (§1.2).
#[tauri::command(async)]
pub fn get_snapshot(b: State<'_, Backend>) -> Snapshot {
    b.core().snapshot()
}

#[tauri::command(async)]
pub fn connect(app: AppHandle, b: State<'_, Backend>) -> Result<(), ApiError> {
    // fresh scan, outside the lock: the list can be 5 s old while hidden, and an unplugged adapter
    // in the config makes mqvpn refuse the session
    let ifs = netif::list_interfaces();
    let cfg = {
        let mut core = b.core();
        let outs = core.on_interfaces(ifs);
        emit_all(&app, outs);
        core.check_connect()?;
        settings::mqvpn_config(&core.settings, &core.interfaces)
    };
    b.send(Msg::Connect(cfg));
    Ok(())
}

#[tauri::command(async)]
pub fn disconnect(b: State<'_, Backend>) -> Result<(), ApiError> {
    b.send(Msg::Disconnect);
    Ok(())
}

#[tauri::command(async)]
pub fn set_path_role(app: AppHandle, b: State<'_, Backend>, ifname: String, role: PathRole, backup: Option<bool>) -> Result<(), ApiError> {
    let mut core = b.core();
    persist(&app, &b, &settings::with_role(&core.settings, &ifname, role.clone(), backup))?;
    let outs = core.set_role(&ifname, role, backup);
    emit_all(&app, outs);
    Ok(())
}

#[tauri::command(async)]
pub fn get_settings(b: State<'_, Backend>) -> AppSettings {
    b.core().settings.clone()
}

#[tauri::command(async)]
pub fn save_settings(app: AppHandle, b: State<'_, Backend>, patch: serde_json::Value) -> Result<AppSettings, ApiError> {
    let mut core = b.core();
    let next = settings::merge_patch(&core.settings, patch)?;
    persist(&app, &b, &next)?;
    core.settings = next;
    Ok(AppSettings { auth_key: None, ..core.settings.clone() })
}

/// Reads no state and logs nothing: the key goes only to the settings form, which already holds it.
#[tauri::command]
pub fn parse_link(text: String) -> Result<link::ParsedLink, link::LinkError> {
    let l = link::parse(&text)?;
    Ok(link::ParsedLink { server_addr: link::server_addr(&l), auth_key: l.auth_key, server_pin: l.pin })
}

/// Above glibc's longest name resolution (5 s x 2 tries x 3 servers), which can block a session start
/// on Linux; a request older than this means the service hangs.
const WATCHDOG_MS: u64 = 60_000;

pub enum Msg {
    /// From the reader thread of attach N; `Gone` carries the error text.
    Line(u32, String),
    Gone(u32, String),
    Connect(Value),
    Disconnect,
    /// Window shown / hidden; `true` also refreshes now.
    Visible(bool),
    Quit(Sender<()>),
}

pub enum Ev { Msg(Msg), Tick, Opened, OpenFailed(ApiError) }

#[derive(Default)]
pub struct Step {
    pub write: Vec<String>,
    pub outs: Vec<Out>,
    pub open: bool,
    pub abort: bool,
    /// Some for the first readable status of an attach: true when it shows no session (`EngineView::idle`).
    pub first_idle: Option<bool>,
}

enum Kind { Hello, EventsList, Subscribe, Status { sample: bool, quit: bool }, Connect, Disconnect, QuitDisconnect, Reorder }

#[derive(Clone, Copy)]
enum Attach { Detached { at: u64 }, HelloSent, Ready }

/// Everything a detach clears.
#[derive(Default)]
struct PerAttach {
    /// With the time each was written; ids rise, so the first is the oldest.
    pending: BTreeMap<u64, (Kind, u64)>,
    dirty: bool,
    listing: bool,
    subscribed: bool,
    /// Notifications not yet handed to `Core`, by sequence; all above the cursor.
    buffer: BTreeMap<u64, Event>,
    /// The listing started at cursor 0: its backlog before the subscription is old, not missed.
    old_backlog: bool,
    /// The last status showed `on` with `reorder_enabled`: `stats.reorder` rides along with the polls.
    reorder: bool,
    /// The service answered `stats.reorder` with method not found: it is older than the method.
    no_reorder: bool,
    /// A readable status arrived (`Step::first_idle`).
    status_seen: bool,
}

pub struct Worker {
    attach: Attach,
    attach_no: u32,
    a: PerAttach,
    /// The highest sequence handed to `Core`, and the instance it belongs to.
    cursor: u64,
    cursor_instance: Option<String>,
    backoff: u64,
    visible: bool,
    quitting: bool,
    quit_tx: Option<Sender<()>>,
    next_id: u64,
    next_poll: u64,
    next_sample: u64,
    next_reorder: u64,
}

impl Worker {
    pub fn new() -> Self {
        Self {
            attach: Attach::Detached { at: 0 }, attach_no: 0, a: PerAttach::default(), cursor: 0, cursor_instance: None,
            backoff: 500, visible: true, quitting: false, quit_tx: None, next_id: 0, next_poll: 0, next_sample: 0, next_reorder: 0,
        }
    }

    pub fn attach_no(&self) -> u32 { self.attach_no }

    pub fn done(&self) -> bool { self.quitting && self.quit_tx.is_none() }

    pub fn idle_ms(&self, core: &Core) -> u64 { if core.conn != ConnState::Off || self.visible { 500 } else { 5_000 } }

    pub fn deadline(&self) -> u64 {
        if let Attach::Detached { at } = self.attach { return at; }
        let poll = if self.quit_status_due() || self.can_poll() { self.next_poll } else { u64::MAX };
        let watchdog = self.oldest().map_or(u64::MAX, |at| at + WATCHDOG_MS);
        poll.min(watchdog)
    }

    pub fn step(&mut self, core: &mut Core, ev: Ev, mono_ms: u64, now_ms: i64) -> Step {
        let mut s = Step::default();
        let detached = matches!(self.attach, Attach::Detached { .. });
        match ev {
            Ev::Tick => self.tick(core, mono_ms, &mut s),
            Ev::Opened if detached => {
                self.attach_no += 1;
                self.attach = Attach::HelloSent;
                self.write(Kind::Hello, "system.hello", Some(engine::hello_params()), mono_ms, &mut s);
            }
            Ev::OpenFailed(e) if detached => self.detach(core, e, mono_ms, &mut s),
            Ev::Opened | Ev::OpenFailed(_) => {}
            Ev::Msg(Msg::Line(n, line)) if !detached && n == self.attach_no => {
                self.line(core, &line, mono_ms, now_ms, &mut s);
            }
            Ev::Msg(Msg::Gone(n, text)) if !detached && n == self.attach_no => {
                self.detach(core, ApiError::new(ErrorCode::IpcLost, Some(text)), mono_ms, &mut s);
            }
            Ev::Msg(Msg::Line(..) | Msg::Gone(..)) => {}
            Ev::Msg(Msg::Connect(config)) => match self.attach {
                _ if self.quitting => {}
                Attach::Ready => {
                    self.write(Kind::Connect, "session.connect", Some(engine::connect_params(config)), mono_ms, &mut s);
                }
                _ => {
                    let e = core.snapshot().error.unwrap_or_else(|| ApiError::new(ErrorCode::ServiceUnavailable, None));
                    s.outs.push(Out::BackendError(e));
                    if detached { self.attach = Attach::Detached { at: mono_ms }; }
                }
            },
            Ev::Msg(Msg::Disconnect) => {
                if let Attach::Ready = self.attach { self.write(Kind::Disconnect, "session.disconnect", None, mono_ms, &mut s); }
            }
            Ev::Msg(Msg::Visible(v)) => {
                self.visible = v;
                if v {
                    self.backoff = 500;
                    if detached {
                        self.attach = Attach::Detached { at: mono_ms };
                        s.open = true;
                    } else {
                        self.poll(mono_ms, &mut s);
                    }
                }
            }
            Ev::Msg(Msg::Quit(tx)) => {
                self.quitting = true;
                self.quit_tx = Some(tx);
                match self.attach {
                    // a session may be up, or a Connect written just before the link broke: attach to end it
                    Attach::Detached { .. } => {
                        self.attach = Attach::Detached { at: mono_ms };
                        s.open = true;
                    }
                    Attach::HelloSent => {} // continues as ready once the hello is accepted
                    Attach::Ready => self.write(Kind::QuitDisconnect, "session.disconnect", None, mono_ms, &mut s),
                }
            }
        }
        s
    }

    fn tick(&mut self, core: &mut Core, mono: u64, s: &mut Step) {
        match self.attach {
            Attach::Detached { at } => s.open = mono >= at,
            _ if self.oldest().is_some_and(|at| mono.saturating_sub(at) >= WATCHDOG_MS) => {
                let e = ApiError::new(ErrorCode::IpcLost, Some("the service left a request unanswered for 60 s".into()));
                self.detach(core, e, mono, s);
            }
            _ if mono < self.next_poll => {}
            _ if self.quit_status_due() => self.status(true, mono, s),
            _ if self.can_poll() => self.poll(mono, s),
            _ => {}
        }
    }

    fn line(&mut self, core: &mut Core, line: &str, mono: u64, now: i64, s: &mut Step) {
        match cmp::classify(line) {
            Line::Reply { id, result } => {
                if let Some((kind, _)) = self.a.pending.remove(&id) { self.reply(core, kind, result, mono, now, s); }
            }
            // the subscribe reply precedes every notification of its stream (CMP §8.5)
            Line::Notify { method, params } if self.a.subscribed => match method.as_str() {
                "events.notify" => self.notified(core, &params, mono, s),
                "stream.overflow" if !self.a.listing => self.list(mono, s),
                _ => {}
            },
            Line::Notify { .. } | Line::Garbage => {}
        }
    }

    fn reply(&mut self, core: &mut Core, kind: Kind, result: Result<Value, cmp::RpcError>, mono: u64, now: i64, s: &mut Step) {
        match (kind, result) {
            (Kind::Hello, Ok(r)) => match engine::link(&r) {
                Ok(l) => self.linked(core, l, mono, s),
                Err(e) => self.detach(core, e, mono, s),
            },
            (Kind::Hello | Kind::EventsList | Kind::Subscribe, Err(e)) => {
                self.detach(core, ApiError::new(ErrorCode::ServiceUnavailable, Some(e.message)), mono, s);
            }
            (Kind::EventsList, Ok(r)) => self.page(core, &r, mono, s),
            (Kind::Subscribe, Ok(_)) => {
                self.a.subscribed = true;
                self.backoff = 500;
                self.poll(mono, s);
            }
            (Kind::Status { sample, quit }, r) => {
                let view = r.ok().and_then(|r| engine::view(&r));
                if let Some(v) = &view {
                    // known limit: a session started within an attach's first status round trip, and a Quit
                    // against an older service, may still meet the upgrade prompt
                    if !std::mem::replace(&mut self.a.status_seen, true) { s.first_idle = Some(v.idle); }
                    s.outs.extend(core.apply(v, now));
                    if sample { s.outs.extend(core.stats_tick(v, now)); }
                }
                self.next_poll = mono + self.idle_ms(core);
                self.a.reorder = core.conn == ConnState::On && core.settings.reorder_enabled;
                if quit && view.is_some_and(|v| v.state == EngineState::Closed) { self.answer_quit(); }
                if self.a.dirty { self.poll(mono, s); }
            }
            (Kind::Connect, r) => {
                match r {
                    Ok(r) => if let Some(g) = engine::generation_of(&r) {
                        // this session's records are news even in a first backlog; `Core` drops older ones
                        self.a.old_backlog = false;
                        s.outs.extend(core.connect_accepted(g));
                    },
                    Err(e) => s.outs.extend(engine::rpc_error(&e).map(Out::BackendError)),
                }
                self.poll(mono, s);
            }
            (Kind::Disconnect, _) => self.poll(mono, s),
            // known limit: an error reply is not retried; `shutdown` gives up after 4 s
            (Kind::QuitDisconnect, _) => self.status(true, mono, s),
            // a reply that lands after the session left `on` is dropped (§5: `reorder-stats` only in `on`)
            (Kind::Reorder, Ok(r)) => if core.conn == ConnState::On { s.outs.push(Out::Reorder(engine::reorder_stats(&r, now))) },
            // no error shown; any code but -32601 (1000 `unavailable` between sessions) leaves the next one due
            (Kind::Reorder, Err(e)) => self.a.no_reorder |= e.code == -32601,
        }
    }

    fn linked(&mut self, core: &mut Core, l: crate::core::Link, mono: u64, s: &mut Step) {
        if self.cursor_instance.as_deref() != Some(l.instance.as_str()) {
            // sequences restart with the service process
            self.cursor = 0;
            self.cursor_instance = Some(l.instance.clone());
        }
        self.a.old_backlog = self.cursor == 0;
        s.outs.extend(core.link(Ok(l)));
        self.attach = Attach::Ready;
        self.list(mono, s);
        if self.quit_tx.is_some() { self.write(Kind::QuitDisconnect, "session.disconnect", None, mono, s); }
    }

    fn list(&mut self, mono: u64, s: &mut Step) {
        self.a.listing = true;
        self.write(Kind::EventsList, "events.list", Some(engine::list_params(self.cursor)), mono, s);
    }

    fn page(&mut self, core: &mut Core, r: &Value, mono: u64, s: &mut Step) {
        self.a.listing = false;
        let events = engine::listed(r, self.a.subscribed || !self.a.old_backlog);
        let last = events.last().map_or(0, |e| e.sequence);
        if last > self.cursor {
            for e in events.into_iter().filter(|e| e.sequence > self.cursor) {
                // an entry already buffered came as a notification and wins
                self.a.buffer.entry(e.sequence).or_insert(e);
            }
            let rest = self.a.buffer.split_off(&(last + 1));
            for e in std::mem::replace(&mut self.a.buffer, rest).into_values() { self.hand(core, e, s); }
            return self.list(mono, s);
        }
        while let Some(e) = self.a.buffer.remove(&(self.cursor + 1)) { self.hand(core, e, s); }
        // known limit: the listing ends at the first page that adds nothing, so it would never end
        // if events arrived faster than one list round trip
        if !self.a.buffer.is_empty() {
            self.list(mono, s); // a gap: events were dropped while this listing was outstanding
        } else if !self.a.subscribed {
            self.write(Kind::Subscribe, "events.subscribe", Some(engine::subscribe_params(self.cursor)), mono, s);
        } else {
            self.poll(mono, s);
        }
    }

    fn notified(&mut self, core: &mut Core, params: &Value, mono: u64, s: &mut Step) {
        let Some(e) = engine::notified(params, true) else { return };
        if e.sequence <= self.cursor { return; }
        if e.sequence == self.cursor + 1 && !self.a.listing {
            self.hand(core, e, s);
            return self.poll(mono, s);
        }
        // known limit: after an overflow, a queued notification that arrives after a page already
        // passed it is dropped above; it matters only if the event also left the service's log
        self.a.buffer.entry(e.sequence).or_insert(e);
        if !self.a.listing { self.list(mono, s); }
    }

    /// The one place a record reaches `Core` and the cursor moves.
    fn hand(&mut self, core: &mut Core, e: Event, s: &mut Step) {
        if let Some((g, r)) = e.record { s.outs.extend(core.on_record(g, r)); }
        self.cursor = e.sequence;
    }

    fn oldest(&self) -> Option<u64> { self.a.pending.values().next().map(|p| p.1) }

    fn status_in_flight(&self) -> bool { self.a.pending.values().any(|(k, _)| matches!(k, Kind::Status { .. })) }

    fn can_poll(&self) -> bool {
        self.a.subscribed && !self.status_in_flight() && !self.a.pending.values().any(|(k, _)| matches!(k, Kind::Connect))
    }

    /// Ready, quitting, the disconnect answered and no `quit` status in flight.
    fn quit_status_due(&self) -> bool {
        matches!(self.attach, Attach::Ready) && self.quit_tx.is_some()
            && !self.a.pending.values().any(|(k, _)| matches!(k, Kind::QuitDisconnect | Kind::Status { quit: true, .. }))
    }

    fn poll(&mut self, mono: u64, s: &mut Step) {
        if !self.a.subscribed { return; }
        if !self.can_poll() {
            self.a.dirty = true;
            return;
        }
        self.a.dirty = false;
        self.status(false, mono, s);
    }

    fn status(&mut self, quit: bool, mono: u64, s: &mut Step) {
        let sample = mono >= self.next_sample;
        if sample { self.next_sample = mono + 500; }
        self.write(Kind::Status { sample, quit }, "status.get", None, mono, s);
        // 1 Hz like mobile (`MqvpnViewModel.kt` TICK_MS): the charts draw one bar per second
        if !quit && self.a.reorder && !self.a.no_reorder && mono >= self.next_reorder
            && !self.a.pending.values().any(|(k, _)| matches!(k, Kind::Reorder)) {
            self.next_reorder = mono + 1_000;
            self.write(Kind::Reorder, "stats.reorder", None, mono, s);
        }
    }

    fn write(&mut self, kind: Kind, method: &str, params: Option<Value>, mono: u64, s: &mut Step) {
        self.next_id += 1;
        self.a.pending.insert(self.next_id, (kind, mono));
        s.write.push(cmp::request(self.next_id, method, params));
    }

    fn detach(&mut self, core: &mut Core, e: ApiError, mono: u64, s: &mut Step) {
        s.abort = !matches!(self.attach, Attach::Detached { .. });
        // known limit: buffered notifications are dropped; they matter only if they also left the log
        self.a = PerAttach::default();
        self.attach = Attach::Detached { at: mono + self.backoff };
        self.backoff = (self.backoff * 2).min(5_000);
        s.outs.extend(core.link(Err(e)));
        self.answer_quit();
    }

    fn answer_quit(&mut self) {
        if let Some(tx) = self.quit_tx.take() { let _ = tx.send(()); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::sync::mpsc;

    struct Rig { w: Worker, core: Core, mono: u64 }

    impl Rig {
        fn new() -> Self { Rig { w: Worker::new(), core: Core::new(AppSettings::default(), vec![]), mono: 0 } }
        fn ev(&mut self, ev: Ev) -> Step { self.w.step(&mut self.core, ev, self.mono, 1_800_000_000_000 + self.mono as i64) }
        fn msg(&mut self, m: Msg) -> Step { self.ev(Ev::Msg(m)) }
        fn line(&mut self, json: Value) -> Step { let n = self.w.attach_no(); self.msg(Msg::Line(n, json.to_string())) }
        fn reply(&mut self, id: u64, result: Value) -> Step { self.line(json!({"jsonrpc": "2.0", "id": id, "result": result})) }
        fn fail(&mut self, id: u64, code: i64, message: &str) -> Step {
            self.line(json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}))
        }
        fn gone(&mut self, text: &str) -> Step { let n = self.w.attach_no(); self.msg(Msg::Gone(n, text.into())) }
        fn follow(&mut self) -> Step {
            let d = self.w.deadline();
            assert_ne!(d, u64::MAX, "no deadline");
            self.mono = self.mono.max(d);
            let s = self.ev(Ev::Tick);
            assert!(!empty(&s), "a Tick at the deadline did nothing");
            s
        }
        /// `Opened` and an accepted hello; returns the hello reply's step.
        fn hello(&mut self, instance: &str) -> Step {
            let id = only(&self.ev(Ev::Opened), "system.hello").0;
            self.reply(id, json!({"endpoint_version": "0.22.0", "capabilities": ["status", "events", "session"], "instance_id": instance}))
        }
        /// Attached to instance "A" and subscribed, the first view closed; the backlog ends at `cursor`.
        fn live_at(&mut self, cursor: u64) {
            assert!(self.follow().open);
            let mut id = only(&self.hello("A"), "events.list").0;
            if cursor > 0 { id = only(&self.reply(id, page(vec![json!({"sequence": cursor})])), "events.list").0; }
            let id = only(&self.reply(id, page(vec![])), "events.subscribe").0;
            let id = only(&self.reply(id, json!({"stream_id": 1})), "status.get").0;
            self.reply(id, status(0, "closed"));
        }
        fn live(&mut self) { self.live_at(0) }
        fn connected(&mut self) {
            let id = only(&self.follow(), "status.get").0;
            self.reply(id, status(1, "connected"));
            assert_eq!(self.core.conn, ConnState::On);
        }
        fn texts(&self) -> Vec<String> { self.core.snapshot().messages.into_iter().map(|m| m.text).collect() }
    }

    fn empty(s: &Step) -> bool { s.write.is_empty() && s.outs.is_empty() && !s.open && !s.abort && s.first_idle.is_none() }

    fn sent(s: &Step) -> Vec<(u64, String, Value)> {
        s.write.iter().map(|l| {
            assert!(l.ends_with('\n'));
            let v: Value = serde_json::from_str(l).unwrap();
            (v["id"].as_u64().unwrap(), v["method"].as_str().unwrap().to_string(), v["params"].clone())
        }).collect()
    }

    /// The step wrote exactly one request, of this method: its id and params.
    fn only(s: &Step, method: &str) -> (u64, Value) {
        let v = sent(s);
        assert_eq!(v.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(), vec![method]);
        (v[0].0, v[0].2.clone())
    }

    fn methods(s: &Step) -> Vec<String> { sent(s).into_iter().map(|x| x.1).collect() }

    fn conn_error(s: &Step) -> Option<ApiError> {
        s.outs.iter().find_map(|o| match o { Out::ConnState(p) => Some(p.error.clone()), _ => None }).flatten()
    }

    fn status(generation: u64, state: &str) -> Value { json!({"session": {"state": state, "generation": generation}}) }

    fn closed_with_error(generation: u64) -> Value {
        let mut v = status(generation, "closed");
        v["session"]["last_error"] = json!({"code": 1005, "message": "could not resolve the server address"});
        v
    }

    /// A record of generation 1 whose message text is its sequence.
    fn rec(seq: u64, ty: &str, severity: &str, data: Value) -> Value {
        json!({"sequence": seq, "timestamp": "2026-12-07T10:00:00.000Z", "severity": severity, "type": ty,
               "message": seq.to_string(), "session_generation": 1, "data": data})
    }
    fn w(seq: u64) -> Value { rec(seq, "path.degraded", "warning", json!({})) }
    fn closed_rec(seq: u64) -> Value {
        rec(seq, "session.closed", "info", json!({"last_error": {"code": 1005, "message": "could not resolve the server address"}}))
    }
    fn warn(seq: u64) -> Value { json!({"jsonrpc": "2.0", "method": "events.notify", "params": {"stream_id": 1, "event": w(seq)}}) }
    fn overflow() -> Value { json!({"jsonrpc": "2.0", "method": "stream.overflow", "params": {"stream_id": 1, "dropped_events": 42}}) }
    fn page(events: Vec<Value>) -> Value { json!({"events": events}) }
    fn texts(seqs: impl IntoIterator<Item = u64>) -> Vec<String> { seqs.into_iter().map(|s| s.to_string()).collect() }

    fn unavailable() -> ApiError { ApiError::new(ErrorCode::ServiceUnavailable, Some("no socket".into())) }

    #[test]
    fn attach_sequence() {
        let mut r = Rig::new();
        assert!(r.ev(Ev::Tick).open);
        let s = r.ev(Ev::Opened);
        let (id, _) = only(&s, "system.hello");
        assert_eq!(r.w.deadline(), r.mono + WATCHDOG_MS);
        let s = r.reply(id, json!({"endpoint_version": "0.22.0", "capabilities": ["session"], "instance_id": "A"}));
        let (id, p) = only(&s, "events.list");
        assert_eq!(p, json!({"since": 0, "limit": 100}));
        assert!(s.outs.iter().any(|o| matches!(o, Out::BackendInfo(_))));
        let (id, p) = only(&r.reply(id, page(vec![])), "events.subscribe");
        assert_eq!(p, json!({"since": 0}));
        let (id, _) = only(&r.reply(id, json!({"stream_id": 1})), "status.get");
        r.reply(id, status(0, "closed"));
        assert_eq!(r.core.conn, ConnState::Off);
        assert_eq!(r.w.deadline(), r.mono + 500);
    }

    #[test]
    fn backlog_replays_before_subscribing() {
        let mut r = Rig::new();
        let id = only(&r.hello("A"), "events.list").0;
        let s = r.reply(id, page(vec![rec(1, "session.connecting", "info", json!({})), w(2)]));
        assert_eq!(r.core.snapshot().messages.len(), 1);
        let (id, p) = only(&s, "events.list");
        assert_eq!(p["since"], 2);
        let (_, p) = only(&r.reply(id, page(vec![])), "events.subscribe");
        assert_eq!(p, json!({"since": 2}));
    }

    #[test]
    fn new_instance_resets_the_cursor() {
        for (instance, since) in [("B", 0), ("A", 40)] {
            let mut r = Rig::new();
            r.live_at(40);
            r.gone("eof");
            r.mono = r.w.deadline();
            let (id, p) = only(&r.hello(instance), "events.list");
            assert_eq!(p["since"], since, "{instance}");
            let (id, p) = only(&r.reply(id, page(vec![])), "events.subscribe");
            assert_eq!(p["since"], since, "{instance}");
            only(&r.reply(id, json!({"stream_id": 1})), "status.get");
        }
    }

    #[test]
    fn stale_attach_lines_are_dropped() {
        let mut r = Rig::new();
        r.live();
        let n = r.w.attach_no();
        r.gone("eof");
        let at = r.w.deadline();
        assert!(empty(&r.msg(Msg::Gone(n, "again".into()))));
        assert!(empty(&r.msg(Msg::Line(n, json!({"jsonrpc": "2.0", "method": "stream.overflow", "params": {}}).to_string()))));
        assert_eq!(r.w.deadline(), at);
        let (id, _) = only(&r.ev(Ev::Opened), "system.hello");
        assert_eq!(r.w.attach_no(), n + 1);
        let hello = json!({"jsonrpc": "2.0", "id": id, "result": {"capabilities": ["session"], "instance_id": "A"}});
        assert!(empty(&r.msg(Msg::Line(n, hello.to_string()))));
    }

    #[test]
    fn hello_failure_reports_once() {
        let mut r = Rig::new();
        let id = only(&r.ev(Ev::Opened), "system.hello").0;
        let s = r.reply(id, json!({"capabilities": ["session"]}));
        assert!(s.abort);
        assert_eq!(conn_error(&s).unwrap().code, ErrorCode::ServiceUnavailable);
        assert!(empty(&r.gone("eof")));
        assert!(r.follow().open);
        let id = only(&r.ev(Ev::Opened), "system.hello").0;
        let s = r.reply(id, json!({"capabilities": ["session"]}));
        assert!(s.abort);
        assert!(!s.outs.iter().any(|o| matches!(o, Out::ConnState(_))));
    }

    #[test]
    fn one_poll_in_flight() {
        let mut r = Rig::new();
        r.live();
        let polls: Vec<u64> = [warn(1), warn(2), warn(3)].into_iter()
            .flat_map(|l| sent(&r.line(l))).filter(|x| x.1 == "status.get").map(|x| x.0).collect();
        assert_eq!(polls.len(), 1);
        let (id, _) = only(&r.reply(polls[0], status(1, "closed")), "status.get");
        assert!(r.reply(id, status(1, "closed")).write.is_empty());
    }

    #[test]
    fn connect_holds_the_poll() {
        let mut r = Rig::new();
        r.live();
        let cfg = json!({"server": "vpn.example.org:443"});
        let (id, p) = only(&r.msg(Msg::Connect(cfg.clone())), "session.connect");
        assert_eq!(p["config"], cfg);
        assert_eq!(r.w.deadline(), r.mono + WATCHDOG_MS);
        r.mono += 500;
        assert!(r.ev(Ev::Tick).write.is_empty());
        assert!(r.line(warn(1)).write.is_empty());
        let s = r.reply(id, json!({"session_generation": 2}));
        assert_eq!(r.core.conn, ConnState::Connecting);
        only(&s, "status.get");
    }

    #[test]
    fn late_connect_rejection_is_reported() {
        let mut r = Rig::new();
        r.live();
        let cfg = json!({"server": ""});
        let id = only(&r.msg(Msg::Connect(cfg.clone())), "session.connect").0;
        r.mono += 3_000;
        let s = r.fail(id, 1002, "--server is required for client mode");
        assert!(s.outs.contains(&Out::BackendError(ApiError::new(
            ErrorCode::InvalidSettings, Some("--server is required for client mode".into())))));
        let sid = only(&s, "status.get").0;
        r.reply(sid, status(0, "closed"));
        let id = only(&r.msg(Msg::Connect(cfg)), "session.connect").0;
        let s = r.fail(id, 1015, "a session is already active");
        assert!(!s.outs.iter().any(|o| matches!(o, Out::BackendError(_))));
        only(&s, "status.get");
    }

    #[test]
    fn connect_while_detached_reports_the_service() {
        let mut r = Rig::new();
        assert!(r.ev(Ev::Tick).open);
        r.ev(Ev::OpenFailed(unavailable()));
        assert!(r.w.deadline() > r.mono);
        let s = r.msg(Msg::Connect(json!({})));
        assert_eq!(s.outs, vec![Out::BackendError(unavailable())]);
        assert!(s.write.is_empty());
        assert!(r.w.deadline() <= r.mono);
    }

    #[test]
    fn commands_work_while_relisting() {
        let mut r = Rig::new();
        r.live();
        only(&r.line(overflow()), "events.list");
        let s = r.msg(Msg::Connect(json!({})));
        only(&s, "session.connect");
        assert!(!s.outs.iter().any(|o| matches!(o, Out::BackendError(_))));
        only(&r.msg(Msg::Disconnect), "session.disconnect");
    }

    #[test]
    fn sample_deadline_is_skipped_not_queued() {
        let mut r = Rig::new();
        r.live();
        r.connected();
        let id = only(&r.follow(), "status.get").0;
        for _ in 0..12 {
            r.mono += 500;
            assert!(r.ev(Ev::Tick).write.is_empty());
        }
        let s = r.reply(id, status(1, "connected"));
        assert!(s.write.is_empty());
        assert_eq!(r.w.deadline(), r.mono + 500);
        let id = only(&r.follow(), "status.get").0;
        let s = r.reply(id, status(1, "connected"));
        assert_eq!(s.outs.iter().filter(|o| matches!(o, Out::Stats(_))).count(), 1);
    }

    #[test]
    fn idle_cadence() {
        let mut r = Rig::new();
        r.live();
        assert!(empty(&r.msg(Msg::Visible(false))));
        let id = only(&r.follow(), "status.get").0;
        r.reply(id, status(0, "closed"));
        assert_eq!(r.w.deadline(), r.mono + 5_000);
        let (id, _) = only(&r.msg(Msg::Visible(true)), "status.get");
        r.reply(id, status(0, "closed"));
        assert_eq!(r.w.deadline(), r.mono + 500);
    }

    #[test]
    fn watchdog_aborts_an_old_request() {
        let mut r = Rig::new();
        r.live();
        only(&r.follow(), "status.get");
        let t0 = r.mono;
        r.mono = t0 + WATCHDOG_MS - 1;
        assert!(empty(&r.ev(Ev::Tick)));
        r.mono = t0 + WATCHDOG_MS;
        let s = r.ev(Ev::Tick);
        assert!(s.abort);
        assert_eq!(r.core.conn, ConnState::Error);
        assert_eq!(conn_error(&s).unwrap().code, ErrorCode::IpcLost);
        assert_eq!(r.w.deadline(), r.mono + 500);
        let id = only(&r.hello("A"), "events.list").0;
        let id = only(&r.reply(id, page(vec![])), "events.subscribe").0;
        only(&r.reply(id, json!({"stream_id": 1})), "status.get");

        let mut r = Rig::new();
        r.live();
        only(&r.follow(), "status.get");
        let t0 = r.mono;
        r.mono = t0 + 10_000;
        // other lines do not make the unanswered request younger
        r.line(warn(1));
        assert_eq!(r.w.deadline(), t0 + WATCHDOG_MS);
        r.mono = t0 + WATCHDOG_MS;
        assert!(r.ev(Ev::Tick).abort);
    }

    #[test]
    fn backoff_grows_and_resets() {
        let mut r = Rig::new();
        assert!(r.ev(Ev::Tick).open);
        for gap in [500, 1_000, 2_000, 4_000, 5_000, 5_000] {
            r.ev(Ev::OpenFailed(unavailable()));
            assert_eq!(r.w.deadline(), r.mono + gap);
            r.mono = r.w.deadline();
            assert!(r.ev(Ev::Tick).open);
        }
        r.ev(Ev::OpenFailed(unavailable()));
        assert!(r.msg(Msg::Visible(true)).open);
        r.ev(Ev::OpenFailed(unavailable()));
        assert_eq!(r.w.deadline(), r.mono + 500);
    }

    #[test]
    fn overflow_keeps_queued_and_listed_events_in_order() {
        let mut r = Rig::new();
        r.live_at(10);
        let (id, p) = only(&r.line(overflow()), "events.list");
        assert_eq!(p["since"], 10);
        assert!(empty(&r.line(warn(11))));
        assert!(empty(&r.line(warn(12))));
        assert!(r.texts().is_empty());
        let s = r.reply(id, page(vec![w(40), w(41)]));
        assert_eq!(r.texts(), texts([11, 12, 40, 41]));
        let (id, p) = only(&s, "events.list");
        assert_eq!(p["since"], 41);
        r.line(warn(42));
        let s = r.reply(id, page(vec![]));
        assert_eq!(r.texts(), texts([11, 12, 40, 41, 42]));
        assert!(!methods(&s).contains(&"events.list".to_string()));
        assert!(empty(&r.line(warn(42))));
        r.line(warn(43));
        assert_eq!(r.texts(), texts([11, 12, 40, 41, 42, 43]));
    }

    #[test]
    fn empty_page_with_a_gap_lists_again() {
        let mut r = Rig::new();
        r.live_at(20);
        let (id, p) = only(&r.line(overflow()), "events.list");
        assert_eq!(p["since"], 20);
        r.line(warn(21));
        r.line(warn(25));
        let s = r.reply(id, page(vec![]));
        assert_eq!(r.texts(), texts([21]));
        let (id, p) = only(&s, "events.list");
        assert_eq!(p["since"], 21);
        let s = r.reply(id, page((22..=25).map(w).collect()));
        assert_eq!(r.texts(), texts(21..=25));
        let (id, _) = only(&s, "events.list");
        let s = r.reply(id, page(vec![]));
        assert!(!methods(&s).contains(&"events.list".to_string()));
        assert_eq!(r.texts(), texts(21..=25));
    }

    #[test]
    fn reattach_backlog_is_live() {
        let mut r = Rig::new();
        r.live_at(10);
        r.connected();
        r.gone("eof");
        r.mono = r.w.deadline();
        let (id, p) = only(&r.hello("A"), "events.list");
        assert_eq!(p["since"], 10);
        let (id, p) = only(&r.reply(id, page(vec![closed_rec(11)])), "events.list");
        assert_eq!(p["since"], 11);
        let id = only(&r.reply(id, page(vec![])), "events.subscribe").0;
        let id = only(&r.reply(id, json!({"stream_id": 1})), "status.get").0;
        let s = r.reply(id, closed_with_error(1));
        assert!(s.outs.iter().any(|o| matches!(o, Out::ConnState(p)
            if p.conn == ConnState::Off && p.error.as_ref().is_some_and(|e| e.code == ErrorCode::Unreachable))));
    }

    #[test]
    fn gap_starts_a_listing() {
        let mut r = Rig::new();
        r.live_at(5);
        let s = r.line(warn(8));
        assert!(r.texts().is_empty());
        let (id, p) = only(&s, "events.list");
        assert_eq!(p["since"], 5);
        let s = r.reply(id, page(vec![w(6), w(7), w(8)]));
        assert_eq!(r.texts(), texts([6, 7, 8]));
        let (id, _) = only(&s, "events.list");
        assert!(!methods(&r.reply(id, page(vec![]))).contains(&"events.list".to_string()));
    }

    #[test]
    fn missed_failure_is_live() {
        let mut r = Rig::new();
        r.live_at(10);
        r.connected();
        let id = only(&r.line(overflow()), "events.list").0;
        let id = only(&r.reply(id, page(vec![closed_rec(11)])), "events.list").0;
        let id = only(&r.reply(id, page(vec![])), "status.get").0;
        let s = r.reply(id, closed_with_error(1));
        assert!(s.outs.iter().any(|o| matches!(o, Out::ConnState(p)
            if p.conn == ConnState::Off && p.error.as_ref().is_some_and(|e| e.code == ErrorCode::Unreachable))));
    }

    #[test]
    fn record_without_generation_advances_the_cursor() {
        let mut r = Rig::new();
        let id = only(&r.hello("A"), "events.list").0;
        let (_, p) = only(&r.reply(id, page(vec![json!({"sequence": 7, "type": "path.active"})])), "events.list");
        assert_eq!(p["since"], 7);
        assert!(r.texts().is_empty());
    }

    #[test]
    fn list_or_subscribe_error_detaches() {
        let mut r = Rig::new();
        let id = only(&r.hello("A"), "events.list").0;
        let s = r.fail(id, 1000, "out of memory");
        assert!(s.abort);
        assert_eq!(conn_error(&s).unwrap().code, ErrorCode::ServiceUnavailable);

        let mut r = Rig::new();
        let id = only(&r.hello("A"), "events.list").0;
        let id = only(&r.reply(id, page(vec![])), "events.subscribe").0;
        let s = r.fail(id, 1000, "out of memory");
        assert!(s.abort);
        assert_eq!(conn_error(&s).unwrap().code, ErrorCode::ServiceUnavailable);
    }

    #[test]
    fn status_error_keeps_polling() {
        let mut r = Rig::new();
        r.live();
        let id = only(&r.follow(), "status.get").0;
        let s = r.fail(id, -32603, "internal error");
        assert!(s.outs.is_empty());
        assert_eq!(r.w.deadline(), r.mono + 500);
        only(&r.follow(), "status.get");
    }

    #[test]
    fn quit_waits_for_closed() {
        let mut r = Rig::new();
        r.live();
        r.connected();
        let (tx, rx) = mpsc::channel();
        let (id, _) = only(&r.msg(Msg::Quit(tx)), "session.disconnect");
        let (id, _) = only(&r.reply(id, json!({})), "status.get");
        r.reply(id, status(1, "connected"));
        assert!(rx.try_recv().is_err());
        assert!(!r.w.done());
        let (id, _) = only(&r.follow(), "status.get");
        r.reply(id, status(1, "closed"));
        assert!(rx.try_recv().is_ok());
        assert!(r.w.done());
        assert!(r.msg(Msg::Connect(json!({}))).write.is_empty());
    }

    #[test]
    fn quit_during_adoption_still_disconnects() {
        let mut r = Rig::new();
        only(&r.hello("A"), "events.list");
        let (tx, rx) = mpsc::channel();
        only(&r.msg(Msg::Quit(tx)), "session.disconnect");
        assert!(rx.try_recv().is_err());

        let mut r = Rig::new();
        let id = only(&r.ev(Ev::Opened), "system.hello").0;
        let (tx, rx) = mpsc::channel();
        assert!(empty(&r.msg(Msg::Quit(tx))));
        let s = r.reply(id, json!({"capabilities": ["session"], "instance_id": "A"}));
        assert!(methods(&s).contains(&"session.disconnect".to_string()));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn quit_while_detached_attaches_to_disconnect() {
        let mut r = Rig::new();
        assert!(r.ev(Ev::Tick).open);
        r.ev(Ev::OpenFailed(unavailable()));
        let (tx, rx) = mpsc::channel();
        assert!(r.msg(Msg::Quit(tx)).open, "does not wait for the back-off");
        assert!(methods(&r.hello("A")).contains(&"session.disconnect".to_string()));
        assert!(rx.try_recv().is_err());

        // no service: nothing to end
        let mut r = Rig::new();
        let (tx, rx) = mpsc::channel();
        assert!(r.msg(Msg::Quit(tx)).open);
        r.ev(Ev::OpenFailed(unavailable()));
        assert!(rx.try_recv().is_ok());
        assert!(r.w.done());
    }

    #[test]
    fn connect_during_the_first_backlog_reports_its_failure() {
        let mut r = Rig::new();
        assert!(r.follow().open);
        let lid = only(&r.hello("A"), "events.list").0;
        let cid = only(&r.msg(Msg::Connect(json!({}))), "session.connect").0;
        let lid2 = only(&r.reply(lid, page(vec![closed_rec(1)])), "events.list").0;
        r.reply(cid, json!({"session_generation": 2}));
        let mut failed = closed_rec(2);
        failed["session_generation"] = json!(2);
        let lid3 = only(&r.reply(lid2, page(vec![failed])), "events.list").0;
        let id = only(&r.reply(lid3, page(vec![])), "events.subscribe").0;
        let id = only(&r.reply(id, json!({"stream_id": 1})), "status.get").0;
        let s = r.reply(id, closed_with_error(2));
        assert_eq!(conn_error(&s).unwrap().code, ErrorCode::Unreachable);
    }

    #[test]
    fn connect_outcome_is_an_error_or_on() {
        let conn = |conn, error| Out::ConnState(ConnStatePayload { conn, phase: None, connected_at_ms: None, session_seq: 1, error });
        assert_eq!(connect_outcome(&[conn(ConnState::Connecting, None)]), None);
        assert_eq!(connect_outcome(&[conn(ConnState::On, None)]), Some(false));
        assert_eq!(connect_outcome(&[conn(ConnState::Off, Some(unavailable()))]), Some(true));
        assert_eq!(connect_outcome(&[Out::BackendError(unavailable())]), Some(true));
    }

    #[test]
    fn gone_detaches_with_ipc_lost() {
        let mut r = Rig::new();
        r.live();
        let s = r.gone("eof");
        assert!(s.abort);
        let e = conn_error(&s).unwrap();
        assert_eq!(e.code, ErrorCode::IpcLost);
        assert_eq!(e.detail.as_deref(), Some("eof"));
    }

    #[test]
    fn unreadable_status_is_skipped() {
        let mut r = Rig::new();
        r.live();
        let id = only(&r.follow(), "status.get").0;
        assert!(r.reply(id, status(1, "hibernating")).outs.is_empty());
        assert_eq!(r.w.deadline(), r.mono + 500);
        let id = only(&r.follow(), "status.get").0;
        r.reply(id, status(1, "connected"));
        assert_eq!(r.core.conn, ConnState::On);
    }

    #[test]
    fn first_status_of_each_attach_reports_idle() {
        let mut r = Rig::new();
        let subscribed = |r: &mut Rig| {
            let id = only(&r.hello("A"), "events.list").0;
            let id = only(&r.reply(id, page(vec![])), "events.subscribe").0;
            only(&r.reply(id, json!({"stream_id": 1})), "status.get").0
        };
        assert!(r.follow().open);
        let id = subscribed(&mut r);
        assert_eq!(r.reply(id, status(0, "hibernating")).first_idle, None); // unreadable: not a status
        let id = only(&r.follow(), "status.get").0;
        assert_eq!(r.reply(id, status(0, "starting")).first_idle, Some(false)); // a session is starting
        let id = only(&r.follow(), "status.get").0;
        assert_eq!(r.reply(id, status(0, "closed")).first_idle, None); // once per attach
        r.gone("eof");
        r.mono = r.w.deadline();
        let id = subscribed(&mut r);
        assert_eq!(r.reply(id, status(0, "closed")).first_idle, Some(true));
    }

    #[test]
    fn deadline_is_never_stale() {
        let mut r = Rig::new();
        // attach
        assert!(r.follow().open);
        let id = only(&r.ev(Ev::Opened), "system.hello").0;
        let id = only(&r.reply(id, json!({"capabilities": ["session"], "instance_id": "A"})), "events.list").0;
        let id = only(&r.reply(id, page(vec![])), "events.subscribe").0;
        let id = only(&r.reply(id, json!({"stream_id": 1})), "status.get").0;
        r.reply(id, status(0, "closed"));
        // connect hold: the poll's reply arrives while the Connect waits, so only the watchdog is due
        let id = only(&r.follow(), "status.get").0;
        only(&r.msg(Msg::Connect(json!({}))), "session.connect");
        r.reply(id, status(0, "closed"));
        assert!(r.follow().abort);
        assert!(r.follow().open);
        let id = only(&r.ev(Ev::Opened), "system.hello").0;
        let id = only(&r.reply(id, json!({"capabilities": ["session"], "instance_id": "A"})), "events.list").0;
        let id = only(&r.reply(id, page(vec![])), "events.subscribe").0;
        let id = only(&r.reply(id, json!({"stream_id": 1})), "status.get").0;
        r.reply(id, status(1, "connected"));
        // listing: polls go on while it is outstanding
        let lid = only(&r.line(overflow()), "events.list").0;
        let id = only(&r.follow(), "status.get").0;
        r.reply(id, status(1, "connected"));
        let id = only(&r.reply(lid, page(vec![])), "status.get").0;
        r.reply(id, status(1, "connected"));
        // quit
        let (tx, rx) = mpsc::channel();
        let id = only(&r.msg(Msg::Quit(tx)), "session.disconnect").0;
        let id = only(&r.reply(id, json!({})), "status.get").0;
        r.reply(id, status(1, "connected"));
        let id = only(&r.follow(), "status.get").0;
        r.reply(id, status(1, "closed"));
        assert!(r.w.done());
        assert!(rx.try_recv().is_ok());
    }

    #[test]
    fn worker_thread_attaches_to_a_fake_service() {
        use std::io::{BufRead, BufReader, Write};
        #[cfg(unix)]
        use std::os::unix::net::UnixListener;
        #[cfg(windows)]
        use uds_windows::UnixListener;
        use std::time::{Duration, Instant};

        let path = std::env::temp_dir().join(format!("mqvpn-session-test-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        let (peer_tx, peer_rx) = mpsc::channel();
        let fake = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            drop(listener); // the reattach after the close must fail
            peer_tx.send(stream.try_clone().unwrap()).unwrap();
            let mut w = stream.try_clone().unwrap();
            let mut methods = vec![];
            for line in BufReader::new(stream).lines() {
                let Ok(line) = line else { break };
                let req: Value = serde_json::from_str(&line).unwrap();
                let m = req["method"].as_str().unwrap().to_string();
                let result = match m.as_str() {
                    "system.hello" => json!({"endpoint_version": "0.22.0", "capabilities": ["status", "events", "session"], "instance_id": "A"}),
                    "events.list" => page(vec![]),
                    "events.subscribe" => json!({"stream_id": 1}),
                    "status.get" => status(0, "closed"),
                    "session.connect" => json!({"session_generation": 1}),
                    m => panic!("unexpected {m}"),
                };
                methods.push(m);
                let reply = json!({"jsonrpc": "2.0", "id": req["id"], "result": result});
                if w.write_all(format!("{reply}\n").as_bytes()).is_err() { break; }
            }
            methods
        });

        // not scoped, and joined only on success: a failed assertion must end the test, not wait on a
        // worker that is never told to quit (the fake is likewise left behind)
        let core = std::sync::Arc::new(Mutex::new(Core::new(AppSettings::default(), vec![])));
        let (tx, rx) = mpsc::channel();
        let (out_tx, out_rx) = mpsc::channel::<Vec<Out>>();
        let (first_tx, first_rx) = mpsc::channel();
        let refuse = std::sync::Arc::new(AtomicBool::new(false));
        let worker = {
            let (tx, path, core, refuse) = (tx.clone(), path.clone(), core.clone(), refuse.clone());
            thread::spawn(move || run(rx, tx, &core, || service::open_at(&path), |outs| out_tx.send(outs).unwrap(),
                |idle, v| first_tx.send((idle, v.to_string())).unwrap(),
                move || refuse.load(Ordering::Relaxed).then(unavailable)))
        };
        let mut outs = vec![];
        // waits on emits, at most `limit`, until `done` holds
        let mut wait = |limit: Duration, done: &dyn Fn(&[Out], &Core) -> bool| {
            let end = Instant::now() + limit;
            loop {
                if done(&outs, &core.lock().unwrap()) { return; }
                let left = end.saturating_duration_since(Instant::now());
                outs.extend(out_rx.recv_timeout(left).expect("condition not met in time"));
            }
        };
        wait(Duration::from_secs(2), &|outs, c| {
            outs.iter().any(|o| matches!(o, Out::BackendInfo(b) if b.ipc.as_deref() == Some("cmp")))
                && c.conn == ConnState::Off && c.linked() && c.snapshot().session_seq == 1 // the first status is applied
        });
        // refused (a prompt is open): the error, and nothing written; the fake counts the connects
        refuse.store(true, Ordering::Relaxed);
        tx.send(Msg::Connect(json!({}))).unwrap();
        wait(Duration::from_secs(2), &|outs, _| outs.contains(&Out::BackendError(unavailable())));
        refuse.store(false, Ordering::Relaxed);
        tx.send(Msg::Connect(json!({}))).unwrap();
        wait(Duration::from_secs(2), &|_, c| c.conn == ConnState::Connecting);
        let peer = peer_rx.recv_timeout(Duration::from_secs(1)).unwrap();
        peer.shutdown(std::net::Shutdown::Both).unwrap();
        wait(Duration::from_secs(2), &|_, c| c.conn == ConnState::Error);
        let (qtx, qrx) = mpsc::channel();
        tx.send(Msg::Quit(qtx)).unwrap();
        qrx.recv_timeout(Duration::from_secs(1)).expect("quit not answered");
        worker.join().unwrap();
        // the fake's first status is "closed": reported once, idle, with the hello's version
        assert_eq!(first_rx.try_iter().collect::<Vec<_>>(), [(true, "0.22.0".to_string())]);
        assert_eq!(fake.join().unwrap().iter().filter(|m| *m == "session.connect").count(), 1, "only the unrefused connect is sent");
        let _ = std::fs::remove_file(&path);
    }

    /// Live, `reorder_enabled`, and session 1 connected at mono 500.
    fn reorder_rig() -> Rig {
        let mut r = Rig::new();
        r.core.settings.reorder_enabled = true;
        r.live();
        r.connected();
        r
    }

    /// One poll at the next deadline, its `status.get` answered with `st`; the id of a `stats.reorder` written with it.
    fn poll_once(r: &mut Rig, st: Value) -> Option<u64> {
        let mut reorder = None;
        for (id, m, _) in sent(&r.follow()) {
            match m.as_str() {
                "status.get" => { r.reply(id, st.clone()); }
                "stats.reorder" => reorder = Some(id),
                _ => panic!("{m}"),
            }
        }
        reorder
    }

    #[test]
    fn reorder_is_polled_once_a_second() {
        let mut r = reorder_rig();
        let mut at = vec![];
        while r.mono < 3_000 {
            if let Some(id) = poll_once(&mut r, status(1, "connected")) {
                at.push(r.mono);
                r.reply(id, json!({}));
            }
        }
        assert_eq!(at, [1_000, 2_000, 3_000]);
    }

    #[test]
    fn reorder_reply_is_emitted() {
        let mut r = reorder_rig();
        let id = poll_once(&mut r, status(1, "connected")).unwrap();
        let s = r.reply(id, json!({"delivered": 5, "gap": 3, "gap_filled": 2, "gap_timeout": 1}));
        assert!(s.write.is_empty());
        assert_eq!(s.outs, vec![Out::Reorder(ReorderStats {
            epoch_ms: 1_800_000_000_000 + r.mono as i64, delivered: 5, gap: 3, gap_filled: 2, gap_timeout: 1, residence_buckets: None,
        })]);
    }

    #[test]
    fn reorder_reply_after_the_session_ended_is_dropped() {
        let mut r = reorder_rig();
        let id = poll_once(&mut r, status(1, "connected")).unwrap();
        assert_eq!(poll_once(&mut r, status(1, "closed")), None);
        assert_ne!(r.core.conn, ConnState::On);
        let s = r.reply(id, json!({"delivered": 5}));
        assert!(!s.outs.iter().any(|o| matches!(o, Out::Reorder(_))), "{:?}", s.outs);
    }

    #[test]
    fn one_reorder_request_in_flight() {
        let mut r = reorder_rig();
        let id = poll_once(&mut r, status(1, "connected")).unwrap();
        assert_eq!(poll_once(&mut r, status(1, "connected")), None);
        assert_eq!(poll_once(&mut r, status(1, "connected")), None); // due at 2000, but one is unanswered
        assert_eq!(r.reply(id, json!({})).outs.len(), 1);
        assert!(poll_once(&mut r, status(1, "connected")).is_some());
    }

    #[test]
    fn reorder_unknown_to_the_service_stops_until_the_next_attach() {
        let mut r = reorder_rig();
        let id = poll_once(&mut r, status(1, "connected")).unwrap();
        assert!(empty(&r.fail(id, -32601, "Method not found")));
        while r.mono < 5_000 { assert_eq!(poll_once(&mut r, status(1, "connected")), None); }
        r.gone("eof");
        r.live();
        r.connected();
        assert!(poll_once(&mut r, status(1, "connected")).is_some());
    }

    #[test]
    fn reorder_unavailable_is_asked_again_next_session() {
        let mut r = reorder_rig();
        let id = poll_once(&mut r, status(1, "connected")).unwrap();
        assert!(empty(&r.fail(id, 1000, "no session")));
        while r.mono < 4_000 { assert_eq!(poll_once(&mut r, status(1, "closed")), None); }
        assert_eq!(poll_once(&mut r, status(2, "connected")), None);
        assert_eq!(r.core.conn, ConnState::On);
        assert!(poll_once(&mut r, status(2, "connected")).is_some());
    }

    #[test]
    fn reorder_off_is_never_polled() {
        let mut r = Rig::new();
        r.live();
        r.connected();
        while r.mono < 5_000 { assert_eq!(poll_once(&mut r, status(1, "connected")), None); }
    }
}

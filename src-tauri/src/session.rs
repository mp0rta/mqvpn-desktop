use crate::core::{Core, HelperExit, Out};
use crate::counters::{parse_proc_net_dev, RateMeter};
use crate::logline::{engine_message, parse_line};
use crate::model::*;
use crate::{netif, settings};
use std::io::{self, BufRead, BufReader};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{fs, thread};
use tauri::{AppHandle, Emitter, Manager, State};

const SYS_NET: &str = "/sys/class/net";

pub struct Backend {
    core: Mutex<Core>,
    stdin: Mutex<Option<ChildStdin>>,
    settings_file: PathBuf,
}

impl Backend {
    pub fn start() -> Self {
        let settings_file = settings::settings_path();
        let core = Core::new(settings::load(&settings_file), netif::list_interfaces(Path::new(SYS_NET)), mqvpn_version());
        Self { core: Mutex::new(core), stdin: Mutex::new(None), settings_file }
    }

    pub(crate) fn core(&self) -> MutexGuard<'_, Core> { self.core.lock().unwrap_or_else(PoisonError::into_inner) }
    fn stdin(&self) -> MutexGuard<'_, Option<ChildStdin>> { self.stdin.lock().unwrap_or_else(PoisonError::into_inner) }

    /// App quit: ask the helper to stop (stdin EOF) and give the reader thread up to 4 s to see it exit.
    pub fn shutdown(&self) {
        self.core().begin_stop();
        self.stdin().take();
        for _ in 0..40 {
            if matches!(self.core().conn, ConnState::Off | ConnState::Error) { return; }
            thread::sleep(Duration::from_millis(100));
        }
    }
}

/// Must be called while holding the core lock: that is what makes delivery order = emission order (§1.2).
pub fn emit_all(app: &AppHandle, outs: Vec<Out>) {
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
        };
    }
}

pub(crate) fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

fn sidecar(name: &str) -> io::Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name(name))
}

fn version_from(stdout: &str) -> Option<String> {
    stdout.split_whitespace().last().map(str::to_string)
}

fn mqvpn_version() -> Option<String> {
    let out = Command::new(sidecar("mqvpn").ok()?).arg("--version")
        .stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    out.status.success().then(|| version_from(&String::from_utf8_lossy(&out.stdout)))?
}

fn helper_exit(status: ExitStatus) -> HelperExit {
    match (status.code(), status.signal()) {
        (Some(c), _) => HelperExit::Code(c),
        (None, Some(s)) => HelperExit::Signal(s),
        (None, None) => HelperExit::Code(-1),
    }
}

/// Writes the session config and launches `pkexec <helper> <config>`. On failure nothing is left on disk.
fn spawn_helper(core: &Core) -> Result<(Child, PathBuf), ApiError> {
    let cfg = settings::write_session_config(&settings::mqvpn_config(&core.settings, &core.interfaces))?;
    let started = sidecar("mqvpn-desktop-helper").and_then(|helper| {
        if !helper.exists() {
            return Err(io::Error::new(io::ErrorKind::NotFound, format!("{} not found", helper.display())));
        }
        Command::new("pkexec").arg(helper).arg(&cfg)
            .stdin(Stdio::piped()).stderr(Stdio::piped()).stdout(Stdio::null()).spawn()
    });
    started.map(|c| (c, cfg.clone())).map_err(|e| {
        let _ = fs::remove_file(&cfg);
        ApiError::new(ErrorCode::SpawnFailed, Some(e.to_string()))
    })
}

/// Bridges the helper's stderr into Core until EOF, then reports the exit.
fn pump(app: AppHandle, mut child: Child, cfg: PathBuf) {
    let b = app.state::<Backend>();
    if let Some(stderr) = child.stderr.take() {
        let mut r = BufReader::new(stderr);
        let mut buf = Vec::new();
        // Bytes, not lines(): one invalid UTF-8 byte must not kill the bridge.
        while matches!(r.read_until(b'\n', &mut buf), Ok(n) if n > 0) {
            let text = String::from_utf8_lossy(&buf);
            let line = text.trim_end_matches(['\r', '\n']);
            let mut core = b.core();
            core.note_line(line);
            if let Some(m) = engine_message(line, now_ms()) {
                let outs = core.on_engine_message(m);
                emit_all(&app, outs);
            }
            if let Some(ev) = parse_line(line) {
                let outs = core.on_log(ev, now_ms());
                emit_all(&app, outs);
            }
            drop(core);
            buf.clear();
        }
    }
    let exit = child.wait().map_or(HelperExit::Code(-1), helper_exit);
    let mut core = b.core();
    let outs = core.on_exit(exit);
    emit_all(&app, outs);
    let _ = fs::remove_file(&cfg);
    b.stdin().take();
}

/// 500 ms loop: interface changes always, stats only while on (§5).
pub fn tick(app: AppHandle) {
    let b = app.state::<Backend>();
    let mut meter = RateMeter::new(settings::TUN_NAME);
    loop {
        thread::sleep(Duration::from_millis(500));
        let ifs = netif::list_interfaces(Path::new(SYS_NET));
        let mut core = b.core();
        let mut outs = core.on_interfaces(ifs);
        if core.conn == ConnState::On {
            let members: Vec<String> = core.paths().into_iter()
                .filter(|p| p.role != PathRole::Off).map(|p| p.ifname).collect();
            let tick = fs::read_to_string("/proc/net/dev").ok()
                .and_then(|s| meter.sample(now_ms(), &parse_proc_net_dev(&s), &members));
            if tick.is_some() { core.stats.clone_from(&tick); }
            outs.extend(tick.map(Out::Stats));
        } else {
            meter.reset();
            core.stats = None;
        }
        emit_all(&app, outs);
    }
}

fn persist(app: &AppHandle, b: &Backend, s: &AppSettings) -> Result<(), ApiError> {
    settings::save(&b.settings_file, s).inspect_err(|e| emit_all(app, vec![Out::BackendError(e.clone())]))
}

// `async` runs these sync bodies on the thread pool, so their emits queue through the event-loop
// proxy FIFO with pump/ticker emits; on the main thread they would eval inline and jump the queue (§1.2).
#[tauri::command(async)]
pub fn get_snapshot(b: State<'_, Backend>) -> Snapshot {
    b.core().snapshot()
}

#[tauri::command(async)]
pub fn connect(app: AppHandle, b: State<'_, Backend>) -> Result<(), ApiError> {
    let mut core = b.core();
    let outs = core.begin_connect()?;
    if outs.is_empty() { return Ok(()); }
    emit_all(&app, outs);
    match spawn_helper(&core) {
        Ok((mut child, cfg)) => {
            *b.stdin() = child.stdin.take();
            let h = app.clone();
            thread::spawn(move || pump(h, child, cfg));
            Ok(())
        }
        Err(e) => {
            let outs = core.on_exit(HelperExit::Code(71));
            emit_all(&app, outs);
            Err(e)
        }
    }
}

#[tauri::command(async)]
pub fn disconnect(b: State<'_, Backend>) -> Result<(), ApiError> {
    let mut core = b.core();
    if matches!(core.conn, ConnState::Off | ConnState::Error) { return Ok(()); }
    core.begin_stop();
    b.stdin().take(); // EOF -> helper stops mqvpn
    Ok(())
}

#[tauri::command(async)]
pub fn set_path_role(app: AppHandle, b: State<'_, Backend>, ifname: String, role: PathRole) -> Result<(), ApiError> {
    let mut core = b.core();
    let mut next = core.settings.clone();
    next.path_roles.insert(ifname.clone(), role.clone());
    persist(&app, &b, &next)?;
    let outs = core.set_role(&ifname, role);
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn maps_exit_status() {
        assert_eq!(helper_exit(ExitStatus::from_raw(126 << 8)), HelperExit::Code(126));
        assert_eq!(helper_exit(ExitStatus::from_raw(0)), HelperExit::Code(0));
        assert_eq!(helper_exit(ExitStatus::from_raw(9)), HelperExit::Signal(9));
    }
    #[test] fn version_is_last_token() {
        assert_eq!(version_from("mqvpn 0.5.1\n").as_deref(), Some("0.5.1"));
        assert_eq!(version_from("  \n"), None);
    }
}

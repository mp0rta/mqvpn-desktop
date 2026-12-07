use crate::core::{Core, Out};
use crate::model::*;
use crate::{netif, settings};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};

const SYS_NET: &str = "/sys/class/net";

pub struct Backend {
    core: Mutex<Core>,
    settings_file: PathBuf,
}

impl Backend {
    pub fn start() -> Self {
        let settings_file = settings::settings_path();
        let core = Core::new(settings::load(&settings_file), netif::list_interfaces(Path::new(SYS_NET)));
        Self { core: Mutex::new(core), settings_file }
    }

    pub(crate) fn core(&self) -> MutexGuard<'_, Core> { self.core.lock().unwrap_or_else(PoisonError::into_inner) }

    pub fn shutdown(&self) {}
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
            Out::Redundant(p) => app.emit(name, p),
            Out::BackendInfo(p) => app.emit(name, p),
        };
    }
}

pub(crate) fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// 500 ms loop: interface changes (§5).
pub fn tick(app: AppHandle) {
    let b = app.state::<Backend>();
    loop {
        thread::sleep(Duration::from_millis(500));
        let ifs = netif::list_interfaces(Path::new(SYS_NET));
        let mut core = b.core();
        let outs = core.on_interfaces(ifs);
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
pub fn connect(_app: AppHandle, b: State<'_, Backend>) -> Result<(), ApiError> {
    b.core().check_connect()
}

#[tauri::command(async)]
pub fn disconnect(_b: State<'_, Backend>) -> Result<(), ApiError> {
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

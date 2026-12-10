// Tray icon: state colour, ↓↑ title, hover text and menu (handoff README "Tray").
use crate::model::*;
use crate::session::{self, Backend};
use std::sync::atomic::Ordering;
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;
use tauri::image::Image;
use tauri::menu::{IconMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tone { Connected, PathLost, Connecting, Reconnecting, Off }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action { Connect, Cancel, Disconnect }

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub tone: Tone,
    pub title: String,     // beside the icon (macOS, Linux); "" shows none
    pub tooltip: String,   // hover text (Windows)
    pub header: String,    // first menu row, after the state dot
    pub rate: Option<String>,
    pub paths: Vec<String>,
    pub action: Action,
}

const TOOLTIP_MAX: usize = 127; // Win32 NOTIFYICONDATA szTip, minus the terminator

fn el(sec: i64) -> String {
    let (h, m, s) = (sec / 3600, sec % 3600 / 60, sec % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m:02}:{s:02}") }
}

fn plural(n: usize) -> &'static str { if n == 1 { "" } else { "s" } }

/// Pure: what the tray shows for this backend state.
pub fn view(s: &Snapshot, down: usize, stats: Option<&StatsTick>, retry_at_ms: Option<i64>, now_ms: i64) -> View {
    let tone = match s.conn {
        ConnState::On if down > 0 => Tone::PathLost,
        ConnState::On => Tone::Connected,
        ConnState::Connecting => Tone::Connecting,
        ConnState::Reconnecting => Tone::Reconnecting,
        ConnState::Off | ConnState::Error => Tone::Off,
    };
    let (dl, ul) = stats.map_or((0.0, 0.0), |t| (t.dl_mbps, t.ul_mbps));
    let on = matches!(tone, Tone::Connected | Tone::PathLost);
    let header = match tone {
        Tone::Connected => format!("Connected · {}", el((now_ms - s.connected_at_ms.unwrap_or(now_ms)).max(0) / 1000)),
        Tone::PathLost => format!("Connected · {down} connection{} down", plural(down)),
        Tone::Connecting => format!("Connecting… {}", match s.phase {
            Some(ConnPhase::Authenticating) => "Authenticating…",
            Some(ConnPhase::TunnelSetup) => "Bringing up secure tunnel…",
            _ => "Contacting server…",
        }),
        Tone::Reconnecting => {
            // like the window's banner the countdown stops at 1s
            let sec = retry_at_ms.map_or(crate::settings::RECONNECT_INTERVAL_SEC, |t| ((t - now_ms + 999) / 1000).max(1));
            format!("Server unreachable — retrying in {sec}s")
        }
        Tone::Off => "Not Connected".into(),
    };
    let title = match tone {
        _ if !s.settings.tray_speed => String::new(),
        Tone::Connected | Tone::PathLost => format!("↓{dl:.0} ↑{ul:.0}"),
        Tone::Reconnecting => "…".into(),
        _ => String::new(),
    };
    // (name, carrying speed or §11 status word) for each Use path; a shared display name falls back to the ifname
    let rows: Vec<(String, String)> = if !on { vec![] } else {
        s.interfaces.iter().zip(&s.paths).filter(|(_, p)| p.role == PathRole::Use).map(|(i, p)| {
            let clash = s.interfaces.iter().any(|o| o.ifname != i.ifname && o.display_name == i.display_name);
            let name = if clash { i.ifname.clone() } else { i.display_name.clone() };
            let state = match (&p.status, i.up) {
                (_, false) => "Not connected".into(),
                (Some(PathStatus::Active), _) => {
                    let pp = stats.and_then(|t| t.per_path.iter().find(|x| x.ifname == i.ifname));
                    let (d, u) = pp.map_or((0.0, 0.0), |x| (x.dl_mbps, x.ul_mbps));
                    format!("↓{d:.1} ↑{u:.1}")
                }
                (Some(PathStatus::Closed | PathStatus::Degraded), _) => "Lost".into(),
                (Some(PathStatus::Standby), _) => "Standby".into(),
                _ => "Ready".into(),
            };
            (name, state)
        }).collect()
    };
    let mut tooltip = format!("mqvpn · {}", match tone {
        Tone::Connected => header.replacen(" · ", " ", 1),
        _ => header.clone(),
    });
    if on {
        tooltip += &format!("\n↓{dl:.1} ↑{ul:.1} Mbps");
        for (k, (name, state)) in rows.iter().enumerate() {
            let line = format!("\n{name} {state}");
            let more = format!("\n+{} more", rows.len() - k);
            let room = if k + 1 == rows.len() { line.chars().count() } else { line.chars().count() + more.chars().count() };
            if tooltip.chars().count() + room > TOOLTIP_MAX {
                tooltip += &more;
                break;
            }
            tooltip += &line;
        }
    }
    View {
        tone, title, tooltip, header,
        rate: on.then(|| format!("↓ {dl:.1} Mbps   ↑ {ul:.1} Mbps")),
        paths: rows.into_iter().map(|(n, st)| format!("{n} — {st}")).collect(),
        action: match tone {
            Tone::Off => Action::Connect,
            Tone::Connecting => Action::Cancel,
            _ => Action::Disconnect,
        },
    }
}

fn icon(t: Tone) -> Image<'static> {
    let bytes: &[u8] = match t {
        Tone::Connected => include_bytes!("../icons/tray/connected.png"),
        Tone::PathLost => include_bytes!("../icons/tray/path-lost.png"),
        Tone::Connecting => include_bytes!("../icons/tray/connecting.png"),
        Tone::Reconnecting => include_bytes!("../icons/tray/reconnecting.png"),
        Tone::Off => include_bytes!("../icons/tray/off.png"),
    };
    Image::from_bytes(bytes).expect("bundled tray icon")
}

fn dot(t: Tone) -> Image<'static> {
    let bytes: &[u8] = match t {
        Tone::Connected => include_bytes!("../icons/tray/dot-connected.png"),
        Tone::PathLost => include_bytes!("../icons/tray/dot-path-lost.png"),
        Tone::Connecting => include_bytes!("../icons/tray/dot-connecting.png"),
        Tone::Reconnecting => include_bytes!("../icons/tray/dot-reconnecting.png"),
        Tone::Off => include_bytes!("../icons/tray/dot-off.png"),
    };
    Image::from_bytes(bytes).expect("bundled tray dot")
}

/// Whether the desktop actually shows tray icons. On Linux the icon registers fine even when
/// nothing displays it (GNOME without the AppIndicator extension); hosts own this D-Bus name.
/// Asked at each close, since the extension can be switched on or off at any time.
#[cfg(target_os = "linux")]
pub fn host_present() -> bool {
    use gio::glib::{ToVariant, VariantTy};
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else { return false };
    bus.call_sync(
        Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", "org.freedesktop.DBus", "NameHasOwner",
        Some(&("org.kde.StatusNotifierWatcher",).to_variant()), Some(VariantTy::new("(b)").expect("static")),
        gio::DBusCallFlags::NONE, 500, gio::Cancellable::NONE,
    ).ok().and_then(|v| v.get::<(bool,)>()).is_some_and(|(b,)| b)
}

#[cfg(not(target_os = "linux"))]
pub fn host_present() -> bool { true }

pub fn show_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
    app.state::<Backend>().send(session::Msg::Visible(true));
}

fn on_menu(app: &AppHandle, e: MenuEvent) {
    // off the main thread, like the window's commands (session.rs, §1.2 ordering)
    let h = app.clone();
    match e.id().as_ref() {
        "connect" => { std::thread::spawn(move || {
            let b = h.state::<Backend>();
            b.tray_connect.store(true, Ordering::Relaxed);
            if session::connect(h.clone(), h.state()).is_err() { // e.g. setup not done
                b.tray_connect.store(false, Ordering::Relaxed);
                show_window(&h);
            }
        }); }
        "stop" => { std::thread::spawn(move || {
            h.state::<Backend>().tray_connect.store(false, Ordering::Relaxed);
            let _ = session::disconnect(h.state());
        }); }
        "open" => show_window(app),
        "quit" => app.exit(0),
        _ => {}
    }
}

/// Which native calls turn the shown view into `v`. Rebuilding the menu can close it under
/// the pointer on some panels, so it happens only when rows appear, vanish or change action.
#[derive(Debug, Default, PartialEq)]
struct Plan { icon: bool, title: bool, tooltip: bool, rebuild: bool, dot: bool }

fn plan(old: Option<&View>, v: &View) -> Plan {
    let Some(o) = old else { return Plan { icon: true, title: true, tooltip: true, rebuild: true, dot: false } };
    let rebuild = o.action != v.action || o.rate.is_some() != v.rate.is_some() || o.paths.len() != v.paths.len();
    Plan {
        icon: o.tone != v.tone, title: o.title != v.title, tooltip: o.tooltip != v.tooltip,
        rebuild, dot: !rebuild && o.tone != v.tone,
    }
}

/// Live rows are kept so a once-a-second change only retitles them (see `plan`).
pub struct Tray {
    icon: TrayIcon,
    shown: Option<View>,
    menu: Option<Menu<tauri::Wry>>,
    header: Option<IconMenuItem<tauri::Wry>>,
    rate: Option<MenuItem<tauri::Wry>>,
    paths: Vec<MenuItem<tauri::Wry>>,
}

impl Tray {
    pub fn new(app: &AppHandle) -> tauri::Result<Self> {
        let mut b = TrayIconBuilder::with_id("main").icon(icon(Tone::Off)).tooltip("mqvpn").on_menu_event(on_menu);
        if cfg!(windows) {
            b = b.show_menu_on_left_click(false).on_tray_icon_event(|t, e| {
                if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                    show_window(t.app_handle());
                }
            });
        }
        let icon = b.build(app)?;
        Ok(Self { icon, shown: None, menu: None, header: None, rate: None, paths: vec![] })
    }

    /// Shows what changed whenever the worker signals, and each second while a clock, countdown
    /// or rate is on screen.
    pub fn run(mut self, app: AppHandle) {
        let b = app.state::<Backend>();
        let Some(signal) = b.tray_signal() else { return };
        loop {
            let (v, live) = {
                let core = b.core();
                let v = view(&core.snapshot(), core.down_paths().len(), core.stats.as_ref(), core.retry_at_ms, session::now_ms());
                (v, matches!(core.conn, ConnState::On | ConnState::Connecting | ConnState::Reconnecting))
            }; // lock dropped here: tray calls wait on the main thread, and the worker and every command need the lock meanwhile
            self.show(&app, v);
            let t = Duration::from_secs(if live { 1 } else { 3600 });
            if let Err(RecvTimeoutError::Disconnected) = signal.recv_timeout(t) { return; }
        }
    }

    fn show(&mut self, app: &AppHandle, v: View) {
        if self.shown.as_ref() == Some(&v) { return; }
        let p = plan(self.shown.as_ref(), &v);
        match self.apply(app, &v, &p) {
            Ok(()) => self.shown = Some(v),
            Err(e) => {
                // half-applied: forget what is shown so the next tick redoes everything
                eprintln!("tray: {e}");
                self.shown = None;
            }
        }
    }

    fn apply(&mut self, app: &AppHandle, v: &View, p: &Plan) -> tauri::Result<()> {
        if p.icon { self.icon.set_icon(Some(icon(v.tone)))?; }
        if p.title { self.icon.set_title((!v.title.is_empty()).then_some(v.title.as_str()))?; }
        if p.tooltip { self.icon.set_tooltip(Some(&v.tooltip))?; }
        if !p.rebuild {
            if let (Some(h), Some(m)) = (&self.header, &self.menu) {
                // muda's GTK IconMenuItem keeps its label in a box and set_text misses it: swap the row
                if cfg!(target_os = "linux") {
                    if p.dot || h.text()? != v.header {
                        let new = IconMenuItem::new(app, &v.header, false, Some(dot(v.tone)), None::<&str>)?;
                        m.remove(h)?;
                        m.insert(&new, 0)?;
                        self.header = Some(new);
                    }
                } else {
                    if p.dot { h.set_icon(Some(dot(v.tone)))?; }
                    h.set_text(&v.header)?;
                }
            }
            if let (Some(r), Some(t)) = (&self.rate, &v.rate) { r.set_text(t)?; }
            for (item, t) in self.paths.iter().zip(&v.paths) { item.set_text(t)?; }
            return Ok(());
        }
        let info = |t: &str| MenuItem::new(app, t, false, None::<&str>);
        let sep = || PredefinedMenuItem::separator(app);
        let header = IconMenuItem::new(app, &v.header, false, Some(dot(v.tone)), None::<&str>)?;
        let rate = v.rate.as_deref().map(info).transpose()?;
        let paths = v.paths.iter().map(|t| info(t)).collect::<tauri::Result<Vec<_>>>()?;
        let (id, label) = match v.action {
            Action::Connect => ("connect", "Connect"),
            Action::Cancel => ("stop", "Cancel"),
            Action::Disconnect => ("stop", "Disconnect"),
        };
        let (s1, s2, s3, s4) = (sep()?, sep()?, sep()?, sep()?);
        let action = MenuItem::with_id(app, id, label, true, None::<&str>)?;
        let open = MenuItem::with_id(app, "open", "Open mqvpn", true, None::<&str>)?;
        let quit = MenuItem::with_id(app, "quit", "Quit mqvpn", true, None::<&str>)?;
        let mut items: Vec<&dyn IsMenuItem<tauri::Wry>> = vec![&header];
        if let Some(r) = &rate { items.push(r); }
        if !paths.is_empty() {
            items.push(&s1);
            items.extend(paths.iter().map(|p| p as &dyn IsMenuItem<tauri::Wry>));
        }
        items.extend([&s2 as &dyn IsMenuItem<tauri::Wry>, &action, &s3, &open, &s4, &quit]);
        let menu = Menu::with_items(app, &items)?;
        self.icon.set_menu(Some(menu.clone()))?;
        (self.menu, self.header, self.rate, self.paths) = (Some(menu), Some(header), rate, paths);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ni(n: &str, d: &str, up: bool) -> NetInterface {
        NetInterface { ifname: n.into(), kind: IfKind::Ethernet, display_name: d.into(), network_name: None, up }
    }
    fn ps(n: &str, status: Option<PathStatus>) -> PathSnapshot {
        PathSnapshot { ifname: n.into(), role: PathRole::Use, backup: false, status, was_active: false }
    }
    fn snap(conn: ConnState, ifs: Vec<NetInterface>, paths: Vec<PathSnapshot>) -> Snapshot {
        Snapshot {
            conn, phase: None, connected_at_ms: Some(0), interfaces: ifs, paths,
            settings: AppSettings::default(), backend: BackendInfo { mqvpn_version: None, ipc: None },
            messages: vec![], server_scheduler: None, negotiated: None, session_seq: 0, redundant_paused: false, error: None,
        }
    }
    fn stats(dl: f64, ul: f64, per: &[(&str, f64, f64)]) -> StatsTick {
        StatsTick {
            epoch_ms: 0, dl_mbps: dl, ul_mbps: ul, total_rx_bytes: 0, total_tx_bytes: 0, latency_ms: None, loss_pct: None,
            per_path: per.iter().map(|&(n, d, u)| PerPath { ifname: n.into(), dl_mbps: d, ul_mbps: u }).collect(),
        }
    }

    #[test] fn connected_shows_speed_title_and_paths() {
        let s = snap(ConnState::On, vec![ni("wlp2s0", "Wi-Fi", true), ni("enp4s0", "Ethernet", true)],
            vec![ps("wlp2s0", Some(PathStatus::Active)), ps("enp4s0", Some(PathStatus::Active))]);
        let t = stats(45.2, 3.1, &[("wlp2s0", 32.0, 2.1), ("enp4s0", 13.2, 1.0)]);
        let v = view(&s, 0, Some(&t), None, 724_000);
        assert_eq!(v.tone, Tone::Connected);
        assert_eq!(v.title, "↓45 ↑3");
        assert_eq!(v.header, "Connected · 12:04");
        assert_eq!(v.rate.as_deref(), Some("↓ 45.2 Mbps   ↑ 3.1 Mbps"));
        assert_eq!(v.paths, ["Wi-Fi — ↓32.0 ↑2.1", "Ethernet — ↓13.2 ↑1.0"]);
        assert_eq!(v.tooltip, "mqvpn · Connected 12:04\n↓45.2 ↑3.1 Mbps\nWi-Fi ↓32.0 ↑2.1\nEthernet ↓13.2 ↑1.0");
        assert_eq!(v.action, Action::Disconnect);
    }

    #[test] fn path_lost_names_the_count_and_status_word() {
        let s = snap(ConnState::On, vec![ni("wlp2s0", "Wi-Fi", false), ni("enp4s0", "Ethernet", true)],
            vec![ps("wlp2s0", Some(PathStatus::Active)), ps("enp4s0", Some(PathStatus::Active))]);
        let v = view(&s, 1, None, None, 0);
        assert_eq!(v.tone, Tone::PathLost);
        assert_eq!(v.header, "Connected · 1 connection down");
        assert_eq!(v.paths[0], "Wi-Fi — Not connected");
        assert!(v.tooltip.starts_with("mqvpn · Connected · 1 connection down\n"));
    }

    #[test] fn other_states() {
        let mut s = snap(ConnState::Connecting, vec![], vec![]);
        s.phase = Some(ConnPhase::TunnelSetup);
        let v = view(&s, 0, None, None, 0);
        assert_eq!((v.tone, v.header.as_str(), v.title.as_str(), v.action),
            (Tone::Connecting, "Connecting… Bringing up secure tunnel…", "", Action::Cancel));
        s.conn = ConnState::Reconnecting;
        let v = view(&s, 0, None, Some(3_200), 0);
        assert_eq!((v.tone, v.header.as_str(), v.title.as_str()), (Tone::Reconnecting, "Server unreachable — retrying in 4s", "…"));
        assert_eq!(view(&s, 0, None, Some(0), 9_000).header, "Server unreachable — retrying in 1s");
        s.conn = ConnState::Error;
        let v = view(&s, 0, None, None, 0);
        assert_eq!((v.tone, v.header.as_str(), v.tooltip.as_str(), v.action), (Tone::Off, "Not Connected", "mqvpn · Not Connected", Action::Connect));
        assert!(v.rate.is_none() && v.paths.is_empty());
    }

    #[test] fn speed_toggle_hides_title_only() {
        let mut s = snap(ConnState::On, vec![], vec![]);
        s.settings.tray_speed = false;
        let v = view(&s, 0, Some(&stats(45.2, 3.1, &[])), None, 0);
        assert_eq!(v.title, "");
        assert!(v.rate.is_some());
        s.conn = ConnState::Reconnecting;
        assert_eq!(view(&s, 0, None, None, 0).title, "");
    }

    #[test] fn clashing_names_use_ifname_and_off_paths_are_skipped() {
        let mut s = snap(ConnState::On, vec![ni("enp4s0", "Ethernet", true), ni("enp5s0", "Ethernet", true), ni("wlp2s0", "Wi-Fi", true)],
            vec![ps("enp4s0", Some(PathStatus::Active)), ps("enp5s0", Some(PathStatus::Closed)), ps("wlp2s0", None)]);
        s.paths[2].role = PathRole::Off;
        let v = view(&s, 0, None, None, 0);
        assert_eq!(v.paths, ["enp4s0 — ↓0.0 ↑0.0", "enp5s0 — Lost"]);
    }

    #[test] fn plan_rebuilds_the_menu_only_when_rows_change() {
        let on = view(&snap(ConnState::On, vec![ni("wlp2s0", "Wi-Fi", true)], vec![ps("wlp2s0", Some(PathStatus::Active))]), 0, None, None, 0);
        assert_eq!(plan(None, &on), Plan { icon: true, title: true, tooltip: true, rebuild: true, dot: false },
            "nothing shown yet (first tick, or the last apply failed): do everything");
        let mut later = on.clone();
        later.header = "Connected · 00:01".into();
        assert_eq!(plan(Some(&on), &later), Plan::default(), "a ticking clock only retitles rows");
        let lost = View { tone: Tone::PathLost, ..on.clone() };
        assert_eq!(plan(Some(&on), &lost), Plan { icon: true, dot: true, ..Plan::default() }, "colour change keeps the menu");
        let off = view(&snap(ConnState::Off, vec![], vec![]), 0, None, None, 0);
        assert!(plan(Some(&on), &off).rebuild, "Disconnect → Connect and rows gone");
        let mut two = on.clone();
        two.paths.push("Ethernet — Ready".into());
        assert!(plan(Some(&on), &two).rebuild, "a path row appeared");
    }

    /// Needs a desktop session: `cargo test -- --ignored host_present` must print what
    /// `gdbus call --session --dest org.freedesktop.DBus --object-path /org/freedesktop/DBus
    /// --method org.freedesktop.DBus.NameHasOwner org.kde.StatusNotifierWatcher` prints.
    #[test] #[ignore] fn host_present_matches_the_session() {
        eprintln!("host_present = {}", host_present());
    }

    #[test] fn tooltip_fits_win32_limit() {
        let n = 12;
        let ifs: Vec<_> = (0..n).map(|k| ni(&format!("enx{k:02}"), &format!("USB Ethernet {k}"), true)).collect();
        let paths: Vec<_> = ifs.iter().map(|i| ps(&i.ifname, Some(PathStatus::Active))).collect();
        let v = view(&snap(ConnState::On, ifs, paths), 0, None, None, 0);
        assert!(v.tooltip.chars().count() <= TOOLTIP_MAX, "{}", v.tooltip.chars().count());
        assert!(v.tooltip.ends_with(" more"), "{}", v.tooltip);
        assert_eq!(v.paths.len(), n);
    }
}

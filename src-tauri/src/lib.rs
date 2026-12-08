// Backend: owns connection state, drives the resident mqvpn service over its management socket
// and bridges it to the frontend via the commands (§4) and events (§5) in `session`.
mod cmp;
mod engine;
mod core;
mod counters;
mod link;
mod model;
mod netif;
mod service;
mod session;
mod settings;
mod tray;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // WebKitGTK's DMABUF renderer aborts at start-up with the NVIDIA driver ("Could not create GBM
    // EGL display"). Set before any thread exists; a value the user set wins.
    #[cfg(target_os = "linux")]
    if std::path::Path::new("/sys/module/nvidia").exists() && std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
    tauri::Builder::default()
        // first, as the plugin asks: a second start only shows the running app's window and exits
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| tray::show_window(app)))
        // the paste button: WebKitGTK refuses navigator.clipboard.readText() (NotAllowedError)
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(session::Backend::start())
        .setup(|app| {
            let h = app.handle().clone();
            app.state::<session::Backend>().spawn_worker(h.clone());
            // No tray (e.g. no AppIndicator library, whose loader panics) must not cost the VPN window.
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| tray::Tray::new(&h))) {
                Ok(Ok(tray)) => { let h2 = h.clone(); std::thread::spawn(move || tray.run(h2)); }
                Ok(Err(e)) => eprintln!("tray unavailable: {e}"),
                Err(_) => eprintln!("tray unavailable: panicked"),
            }
            Ok(())
        })
        // With a visible tray, closing the window keeps mqvpn (and the tunnel) running; Quit is in
        // its menu. Without one, close quits as usual so the app is never left running unreachable.
        .on_window_event(|w, e| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                if w.app_handle().tray_by_id("main").is_none() || !tray::host_present() { return; }
                api.prevent_close();
                let _ = w.hide();
                w.state::<session::Backend>().send(session::Msg::Visible(false));
            }
        })
        .invoke_handler(tauri::generate_handler![
            session::get_snapshot,
            session::connect,
            session::disconnect,
            session::set_path_role,
            session::get_settings,
            session::save_settings,
            session::parse_link,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, ev| match ev {
            tauri::RunEvent::Exit => app.state::<session::Backend>().shutdown(),
            // Dock click after the window was closed to the menu bar
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { has_visible_windows: false, .. } => tray::show_window(app),
            _ => {}
        });
}

// Backend: owns connection state, runs the elevated mqvpn session (docs/ipc/gui-backend-api.md §9.1)
// and bridges it to the frontend via the commands (§4) and events (§5) in `session`.
mod core;
mod counters;
mod logline;
mod model;
mod netif;
mod session;
mod settings;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(session::Backend::start())
        .setup(|app| {
            let h = app.handle().clone();
            std::thread::spawn(move || session::tick(h));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            session::get_snapshot,
            session::connect,
            session::disconnect,
            session::set_path_role,
            session::get_settings,
            session::save_settings,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, ev| {
            if let tauri::RunEvent::Exit = ev {
                app.state::<session::Backend>().shutdown();
            }
        });
}

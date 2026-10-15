// M1: UI mock only. M2 adds the mqvpn CLI sidecar (config generation, elevated
// spawn, stdout parsing -> `conn-state` / `path-update` / `stats-tick` events).
mod core;
mod counters;
mod logline;
mod model;
mod netif;
mod settings;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

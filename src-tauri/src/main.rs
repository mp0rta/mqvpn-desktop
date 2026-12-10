// Release builds on Windows: no console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    mqvpn_desktop_lib::run()
}

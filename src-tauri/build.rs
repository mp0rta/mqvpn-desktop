fn main() {
    let pin = std::fs::read_to_string("../scripts/engine-pin").expect("read ../scripts/engine-pin");
    let version = pin.lines().find_map(|l| l.strip_prefix("VERSION=")).map(str::trim).filter(|v| !v.is_empty())
        .expect("scripts/engine-pin has no VERSION= line");
    println!("cargo:rustc-env=MQVPN_ENGINE_VERSION={version}");
    println!("cargo:rerun-if-changed=../scripts/engine-pin");
    tauri_build::build()
}

use crate::model::*;
use serde_json::{json, Value};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// Not mqvpn's default `mqvpn0`, which `mqvpn-client@` units use.
pub const TUN_NAME: &str = "mqvpn-desktop";

pub fn settings_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
    base.join("mqvpn-desktop").join("settings.json")
}

pub fn load(path: &Path) -> AppSettings {
    fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut f = OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path)?;
    f.write_all(bytes)
}

pub fn save(path: &Path, s: &AppSettings) -> Result<(), ApiError> {
    let io = |e: std::io::Error| ApiError::new(ErrorCode::ConfigIo, Some(e.to_string()));
    let dir = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir).map_err(io)?;
    let tmp = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec_pretty(s).map_err(|e| ApiError::new(ErrorCode::ConfigIo, Some(e.to_string())))?;
    write_private(&tmp, &bytes).map_err(io)?;
    // the tmp file may pre-exist with looser perms; mode() only applies on create
    fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600)).map_err(io)?;
    fs::rename(&tmp, path).map_err(io)
}

pub fn merge_patch(cur: &AppSettings, patch: Value) -> Result<AppSettings, ApiError> {
    let bad = |d: String| ApiError::new(ErrorCode::InvalidSettings, Some(d));
    let Value::Object(patch) = patch else { return Err(bad("patch must be an object".into())) };
    let base = serde_json::to_value(cur).map_err(|e| bad(e.to_string()))?;
    let overlay = |keys: &[(&String, &Value)]| {
        let mut m = base.clone();
        for (k, v) in keys { m[k.as_str()] = (*v).clone(); }
        serde_json::from_value::<AppSettings>(m)
    };
    let all: Vec<_> = patch.iter().collect();
    let s = overlay(&all).map_err(|e| {
        // serde's type errors don't name the field, so find it by trying each key alone
        let key = all.iter().find(|kv| overlay(&[**kv]).is_err()).map(|kv| kv.0.as_str()).unwrap_or("?");
        bad(format!("{key}: {e}"))
    })?;
    // mqvpn refuses host names and zoned addresses (fe80::1%eth0) with 1002; IpAddr rejects both too
    if patch.contains_key("dns") && s.dns.parse::<std::net::IpAddr>().is_err() {
        return Err(bad(format!("dns: not an IPv4 or IPv6 address: {}", s.dns)));
    }
    Ok(s)
}

pub fn role_of(s: &AppSettings, i: &NetInterface) -> PathRole {
    s.path_roles.get(&i.ifname).cloned().unwrap_or(PathRole::Use)
}

pub fn mqvpn_config(s: &AppSettings, ifs: &[NetInterface]) -> Value {
    let paths: Vec<&str> = ifs.iter().filter(|i| role_of(s, i) != PathRole::Off).map(|i| i.ifname.as_str()).collect();
    let mut v = json!({
        "mode": "client",
        "server_addr": s.server_addr,
        "auth_key": s.auth_key.as_deref().unwrap_or(""),
        "insecure": s.insecure,
        "kill_switch": s.kill_switch,
        "reconnect": s.auto_reconnect,
        "reconnect_interval": 5,
        "scheduler": s.scheduler,
        "redundant": s.redundant,
        // as mqvpn's Android app: bbr2 slows a path after random losses, which can leave it too slow for its full copy
        "cc": if s.redundant { "bbr" } else { "bbr2" },
        "request_server_scheduler": true,
        "tun_name": TUN_NAME,
        "log_level": "info",
        "paths": paths,
    });
    if s.dns_on { v["dns"] = json!([s.dns]); }
    let name = s.tls_server_name.trim();
    if !name.is_empty() { v["tls_server_name"] = json!(name); }
    v
}

pub fn write_session_config(v: &Value) -> Result<PathBuf, ApiError> {
    write_session_config_in(std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()).map(PathBuf::from), v)
}

fn write_session_config_in(rt: Option<PathBuf>, v: &Value) -> Result<PathBuf, ApiError> {
    let io = |e: std::io::Error| ApiError::new(ErrorCode::SpawnFailed, Some(e.to_string()));
    let dir = match rt {
        Some(r) => r.join("mqvpn-desktop"),
        None => {
            let uid = fs::metadata("/proc/self").map_err(io)?.uid();
            std::env::temp_dir().join(format!("mqvpn-desktop-{uid}"))
        }
    };
    fs::create_dir_all(&dir).map_err(io)?;
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).map_err(io)?;
    let p = dir.join("session.json");
    match fs::remove_file(&p) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(io(e)),
        _ => {}
    }
    let bytes = serde_json::to_vec(v).map_err(|e| ApiError::new(ErrorCode::SpawnFailed, Some(e.to_string())))?;
    write_private(&p, &bytes).map_err(io)?;
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eth(n: &str, up: bool) -> NetInterface { NetInterface{ ifname:n.into(), kind:IfKind::Ethernet, display_name:"Ethernet".into(), network_name:None, up } }
    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mqvpn-settings-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }
    fn mode(p: &Path) -> u32 { fs::metadata(p).unwrap().permissions().mode() & 0o777 }

    #[test] fn config_maps_every_field() {
        let mut s = AppSettings{ server_addr:"198.51.100.7:443".into(), auth_key:Some("k".into()), dns_on:true, ..Default::default() };
        s.scheduler = Scheduler::Minrtt;
        s.path_roles.insert("enp5s0".into(), PathRole::Off);
        let v = mqvpn_config(&s, &[eth("enp4s0",true), eth("enp5s0",true), eth("enp6s0",false)]);
        assert_eq!(v, json!({"mode":"client","server_addr":"198.51.100.7:443","auth_key":"k",
            "insecure":false,"kill_switch":true,"reconnect":true,"reconnect_interval":5,"dns":["1.1.1.1"],
            "scheduler":"minrtt","redundant":false,"cc":"bbr2","request_server_scheduler":true,"tun_name":"mqvpn-desktop","log_level":"info",
            "paths":["enp4s0","enp6s0"]}));
    }
    #[test] fn config_redundant() {
        let s = AppSettings{ redundant:true, scheduler:Scheduler::Minrtt, ..Default::default() };
        let v = mqvpn_config(&s, &[]);
        assert_eq!((&v["redundant"], &v["scheduler"], &v["cc"]), (&json!(true), &json!("minrtt"), &json!("bbr")));
    }
    #[test] fn tls_server_name_only_when_set() {
        let s = AppSettings{ tls_server_name:" vpn.example.com ".into(), ..Default::default() };
        assert_eq!(mqvpn_config(&s, &[])["tls_server_name"], json!("vpn.example.com"));
        let s = AppSettings{ tls_server_name:"  ".into(), ..Default::default() };
        assert!(mqvpn_config(&s, &[]).get("tls_server_name").is_none());
    }
    #[test] fn dns_omitted_when_off() {
        let s = AppSettings{ dns_on:false, ..Default::default() };
        assert!(mqvpn_config(&s, &[]).get("dns").is_none());
    }
    #[test] fn config_includes_down_interfaces() {
        let v = mqvpn_config(&AppSettings::default(), &[eth("enp6s0", false)]);
        assert_eq!(v["paths"], json!(["enp6s0"]));
    }
    #[test] fn default_role_is_use_for_every_kind() {
        let s = AppSettings::default();
        for k in [IfKind::Wifi, IfKind::Cellular, IfKind::Ethernet, IfKind::Other] {
            let i = NetInterface{ ifname:"x0".into(), kind:k, display_name:"x".into(), network_name:None, up:true };
            assert_eq!(role_of(&s, &i), PathRole::Use);
        }
    }
    #[test] fn corrupt_file_loads_defaults() {
        let d = tmp("corrupt"); let p = d.join("settings.json");
        assert_eq!(load(&p), AppSettings::default()); // missing
        fs::write(&p, "{not json").unwrap();
        assert_eq!(load(&p), AppSettings::default());
        fs::write(&p, r#"{"dns":"9.9.9.9","bogus":1}"#).unwrap();
        assert_eq!(load(&p), AppSettings{ dns:"9.9.9.9".into(), ..Default::default() });
        fs::remove_dir_all(d).unwrap();
    }
    #[test] fn save_is_0600_and_roundtrips() {
        let d = tmp("save"); let p = d.join("sub").join("settings.json");
        let s = AppSettings{ server_addr:"a:1".into(), auth_key:Some("sekret".into()), ..Default::default() };
        save(&p, &s).unwrap();
        assert_eq!(load(&p), s);
        assert_eq!(mode(&p), 0o600);
        fs::remove_dir_all(d).unwrap();
    }
    #[test] fn merge_patch_rejects_wrong_type() {
        let cur = AppSettings{ auth_key:Some("sekret".into()), ..Default::default() };
        let e = merge_patch(&cur, json!({"killSwitch":"yes"})).unwrap_err();
        assert_eq!(e.code, ErrorCode::InvalidSettings);
        let d = e.detail.unwrap();
        assert!(d.contains("killSwitch") && !d.contains("sekret"), "{d}");
        assert_eq!(merge_patch(&cur, json!([1])).unwrap_err().code, ErrorCode::InvalidSettings);
        let ok = merge_patch(&cur, json!({"dnsOn":false})).unwrap();
        assert_eq!(ok, AppSettings{ dns_on:false, ..cur });
    }
    #[test] fn merge_patch_dns_must_be_ip_literal() {
        let cur = AppSettings::default();
        for ok in ["9.9.9.9", "2606:4700:4700::1111"] {
            assert_eq!(merge_patch(&cur, json!({"dns":ok})).unwrap().dns, ok);
        }
        for bad in ["dns.google", "fe80::1%eth0", "", " 1.1.1.1"] {
            assert_eq!(merge_patch(&cur, json!({"dns":bad})).unwrap_err().code, ErrorCode::InvalidSettings, "{bad}");
        }
    }
    #[test] fn session_config_is_private() {
        let d = tmp("session");
        let p = write_session_config_in(Some(d.clone()), &json!({"a":1})).unwrap();
        assert_eq!(p, d.join("mqvpn-desktop").join("session.json"));
        assert_eq!(mode(&p), 0o600);
        assert_eq!(mode(p.parent().unwrap()), 0o700);
        write_session_config_in(Some(d.clone()), &json!({"a":2})).unwrap(); // replaces existing
        assert_eq!(fs::read_to_string(&p).unwrap(), r#"{"a":2}"#);
        fs::remove_dir_all(d).unwrap();
    }
}

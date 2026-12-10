use crate::model::*;
use serde_json::{json, Value};
use std::fs::{self, OpenOptions};
use std::io::Write;
#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// Not mqvpn's default `mqvpn0`, which `mqvpn-client@` units use.
pub const TUN_NAME: &str = "mqvpn-desktop";
/// The engine's limit on path names (`MQVPN_MAX_PATHS`).
const MAX_PATHS: usize = 8;
/// Fixed: no setting changes it.
pub const RECONNECT_INTERVAL_SEC: i64 = 5;

pub fn settings_path() -> PathBuf {
    dirs::config_dir().unwrap_or_default().join("mqvpn-desktop").join("settings.json")
}

pub fn load(path: &Path) -> AppSettings {
    let Ok(bytes) = fs::read(path) else { return AppSettings::default() };
    serde_json::from_slice(&bytes).unwrap_or_else(|_| {
        // kept as `.bad`: the next save would otherwise overwrite the server address and key
        let _ = fs::rename(path, path.with_extension("json.bad"));
        AppSettings::default()
    })
}

fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut o = OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    o.mode(0o600);
    o.open(path)?.write_all(bytes)
}

pub fn save(path: &Path, s: &AppSettings) -> Result<(), ApiError> {
    let io = |e: std::io::Error| ApiError::new(ErrorCode::ConfigIo, Some(e.to_string()));
    let dir = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir).map_err(io)?;
    let tmp = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec_pretty(s).map_err(|e| ApiError::new(ErrorCode::ConfigIo, Some(e.to_string())))?;
    write_private(&tmp, &bytes).map_err(io)?;
    // the tmp file may pre-exist with looser perms; mode() only applies on create
    #[cfg(unix)]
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
    // checked only when the patch touches the group, so a hand-edited file cannot block unrelated saves
    let touches = |keys: &[&str]| keys.iter().any(|k| patch.contains_key(*k));
    if touches(&["scheduler", "redundant", "redundantPorts"]) && s.redundant && parse_redundant_ports(&s.redundant_ports).is_none() {
        return Err(bad("redundantPorts: Enter ports as a comma-separated list (1-65535)".into()));
    }
    if touches(&["reorderEnabled", "reorderPorts"]) && s.reorder_enabled && scan_reorder_ports(&s.reorder_ports).is_empty() {
        return Err(bad("reorderPorts: Enter at least one valid port".into()));
    }
    Ok(s)
}

/// Kotlin's `trim` on mobile (and JS `trim` in derive.ts minus U+FEFF): Unicode White_Space without U+0085.
fn trim(t: &str) -> &str { t.trim_matches(|c: char| c.is_whitespace() && c != '\u{85}') }

fn port(t: &str) -> Option<u16> { trim(t).parse().ok().filter(|p| *p != 0) }

/// All-or-nothing, as mobile's `DemoSettings.redundantPortsValid`; None = invalid, blank = all UDP.
pub fn parse_redundant_ports(text: &str) -> Option<Vec<u16>> {
    let t = trim(text);
    if t.is_empty() { return Some(vec![]); }
    let tokens: Vec<&str> = t.split(',').collect();
    if t.encode_utf16().count() >= 255 || tokens.len() > 16 { return None; }
    let mut out = vec![];
    for tok in tokens {
        let p = port(tok)?;
        if !out.contains(&p) { out.push(p); }
    }
    Some(out)
}

/// Lenient, as mobile's `ReorderPlan.kt`: bad tokens ignored, first 16 distinct ports kept.
pub fn scan_reorder_ports(text: &str) -> Vec<u16> {
    let mut out = vec![];
    for p in text.split(',').filter_map(port) {
        if out.len() < 16 && !out.contains(&p) { out.push(p); }
    }
    out
}

pub fn backup_mode(s: &AppSettings) -> bool { !s.redundant && s.scheduler == Scheduler::Failover }

pub fn is_backup(s: &AppSettings, i: &NetInterface) -> bool {
    s.path_backup.get(&i.ifname).copied().unwrap_or(i.kind == IfKind::Cellular)
}

pub fn role_of(s: &AppSettings, i: &NetInterface) -> PathRole {
    s.path_roles.get(&i.ifname).cloned().unwrap_or(PathRole::Use)
}

/// As mobile's `DemoSettings.withRole`: Off leaves the backup flag alone, so switching back on keeps it.
pub fn with_role(s: &AppSettings, ifname: &str, role: PathRole, backup: Option<bool>) -> AppSettings {
    let mut next = s.clone();
    next.path_roles.insert(ifname.to_string(), role);
    if let Some(b) = backup { next.path_backup.insert(ifname.to_string(), b); }
    next
}

pub fn mqvpn_config(s: &AppSettings, ifs: &[NetInterface]) -> Value {
    // connected ones first: the engine starts the handshake on the first name and waits 5 s on a dead one
    let mut on: Vec<_> = ifs.iter().filter(|i| role_of(s, i) != PathRole::Off).collect();
    on.sort_by_key(|i| !i.up);
    let on = on.into_iter();
    let (mut paths, mut backups): (Vec<&str>, Vec<&str>) = if backup_mode(s) {
        let (b, p): (Vec<_>, Vec<_>) = on.partition(|i| is_backup(s, i));
        (p.iter().map(|i| i.ifname.as_str()).collect(), b.iter().map(|i| i.ifname.as_str()).collect())
    } else {
        (on.map(|i| i.ifname.as_str()).collect(), vec![])
    };
    // the engine reads `paths` then `backup_paths` and stops at MAX_PATHS names, under every split;
    // with backups, keep one primary and the backups
    let keep = if paths.is_empty() { 0 } else { paths.len().min(1.max(MAX_PATHS - backups.len().min(MAX_PATHS))) };
    paths.truncate(keep);
    backups.truncate(MAX_PATHS - keep);
    let mut v = json!({
        "mode": "client",
        "server_addr": s.server_addr,
        "auth_key": s.auth_key.as_deref().unwrap_or(""),
        "insecure": s.insecure,
        "kill_switch": s.kill_switch,
        "reconnect": s.auto_reconnect,
        "reconnect_interval": RECONNECT_INTERVAL_SEC,
        "scheduler": s.scheduler,
        "redundant": s.redundant,
        // as mqvpn's Android app: bbr2 slows a path after random losses, which can leave it too slow for its full copy
        "cc": if s.redundant { "bbr" } else { "bbr2" },
        "request_server_scheduler": true,
        "tun_name": TUN_NAME,
        "log_level": "info",
        "paths": paths,
    });
    if !backups.is_empty() { v["backup_paths"] = json!(backups); }
    if s.dns_on { v["dns"] = json!([s.dns]); }
    let raw = trim(&s.redundant_ports);
    if s.redundant && !raw.is_empty() {
        // an invalid stored list goes as typed: the engine refuses it instead of duplicating all UDP
        v["redundant_ports"] = json!(parse_redundant_ports(raw)
            .map_or(raw.to_string(), |p| p.iter().map(u16::to_string).collect::<Vec<_>>().join(",")));
    }
    if s.reorder_enabled {
        v["reorder"] = json!({"enabled": true});
        v["reorder_rules"] = scan_reorder_ports(&s.reorder_ports).iter()
            .map(|p| json!({"proto": "udp", "port": p, "profile": s.reorder_profile})).collect();
    }
    if s.hybrid_enabled { v["hybrid"] = json!({"enabled": true, "tcp": s.hybrid_tcp_mode}); }
    if s.pmtud { v["pmtud"] = json!(true); }
    if !s.server_pin.is_empty() { v["pin"] = json!(s.server_pin); }
    let name = s.tls_server_name.trim();
    if !name.is_empty() { v["tls_server_name"] = json!(name); }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eth(n: &str, up: bool) -> NetInterface { NetInterface{ ifname:n.into(), kind:IfKind::Ethernet, display_name:"Ethernet".into(), network_name:None, up } }
    fn cell(n: &str) -> NetInterface { NetInterface{ ifname:n.into(), kind:IfKind::Cellular, display_name:"Cellular".into(), network_name:None, up:true } }
    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mqvpn-settings-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }
    #[cfg(unix)]
    fn mode(p: &Path) -> u32 { fs::metadata(p).unwrap().permissions().mode() & 0o777 }

    #[test] fn settings_file_is_under_the_config_dir() {
        let p = settings_path();
        assert!(p.ends_with("mqvpn-desktop/settings.json"));
        assert_eq!(p.parent().unwrap().parent(), dirs::config_dir().as_deref());
    }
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
    #[test] fn pin_only_when_set() {
        let s = AppSettings{ server_pin:"P".into(), ..Default::default() };
        assert_eq!(mqvpn_config(&s, &[])["pin"], json!("P"));
        assert!(mqvpn_config(&AppSettings::default(), &[]).get("pin").is_none());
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
        let d = tmp("corrupt"); let p = d.join("settings.json"); let bad = d.join("settings.json.bad");
        assert_eq!(load(&p), AppSettings::default()); // missing
        assert!(!bad.exists());
        fs::write(&p, "{not json").unwrap();
        assert_eq!(load(&p), AppSettings::default());
        assert!(!p.exists());
        assert_eq!(fs::read_to_string(&bad).unwrap(), "{not json");
        fs::write(&p, r#"{"serverAddr":5}"#).unwrap(); // a known key of the wrong type
        assert_eq!(load(&p), AppSettings::default());
        assert_eq!(fs::read_to_string(&bad).unwrap(), r#"{"serverAddr":5}"#, "replaces the older copy");
        fs::write(&p, r#"{"dns":"9.9.9.9","bogus":1}"#).unwrap();
        assert_eq!(load(&p), AppSettings{ dns:"9.9.9.9".into(), ..Default::default() });
        assert!(p.exists());
        fs::remove_dir_all(d).unwrap();
    }
    #[test] fn save_is_0600_and_roundtrips() {
        let d = tmp("save"); let p = d.join("sub").join("settings.json");
        let s = AppSettings{ server_addr:"a:1".into(), auth_key:Some("sekret".into()), ..Default::default() };
        save(&p, &s).unwrap();
        assert_eq!(load(&p), s);
        #[cfg(unix)]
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

    #[test] fn redundant_ports_rule() {
        assert_eq!(parse_redundant_ports(""), Some(vec![]));
        assert_eq!(parse_redundant_ports(" 4200, 9000,4200 "), Some(vec![4200, 9000]));
        for bad in ["4200,", "0", "65536", "abc", "4200;9000"] { assert_eq!(parse_redundant_ports(bad), None, "{bad}"); }
        assert_eq!(parse_redundant_ports(&(1..=17).map(|p| p.to_string()).collect::<Vec<_>>().join(",")), None);
    }
    // the same table as `redundantPortsOk` in src/derive.test.ts: keep both in step
    #[test] fn redundant_ports_shared_vectors() {
        let list = |ps: Vec<String>| ps.join(",");
        let n = |k: u16| list((1..=k).map(|p| p.to_string()).collect());
        let pad = |len: usize| list((0..15).map(|_| "1".to_string()).chain([format!("{:0>w$}", 1, w = len - 30)]).collect());
        // UTF-16 length under 255, UTF-8 length over it
        let ideo = format!("1{}{}", "\u{3000}".repeat(200), &n(16)[1..]);
        assert!(ideo.encode_utf16().count() < 255 && ideo.len() > 255);
        let cases = [
            ("".to_string(), true), (" 4200, 9000,4200 ".into(), true), ("+443".into(), true), ("0443".into(), true),
            ("4200,".into(), false), ("0".into(), false), ("65536".into(), false), ("abc".into(), false), ("4200;9000".into(), false),
            (n(16), true), (n(17), false), (list(vec!["443".to_string(); 16]), true), (pad(254), true), (pad(255), false),
            ("4200\u{feff}".into(), false), ("\u{feff}".into(), false), ("\u{85}4200".into(), false),
            ("\u{a0}4200\u{a0}".into(), true), ("\u{1c}4200\u{1f}".into(), false), (ideo.clone(), true),
        ];
        assert_eq!((pad(254).len(), pad(255).len()), (254, 255));
        for (text, ok) in cases { assert_eq!(parse_redundant_ports(&text).is_some(), ok, "{text:?}"); }
    }
    #[test] fn reorder_ports_scan() {
        assert_eq!(scan_reorder_ports("443, 4500,443,abc,70000"), vec![443, 4500]);
        assert_eq!(scan_reorder_ports(&(1..=20).map(|p| p.to_string()).collect::<Vec<_>>().join(",")).len(), 16);
        assert!(scan_reorder_ports("").is_empty());
        assert_eq!(scan_reorder_ports("4500\u{feff},443"), vec![443]);
    }
    #[test] fn connected_interfaces_lead_the_paths() {
        let c = mqvpn_config(&AppSettings::default(), &[eth("en0", false), eth("en1", true), eth("en2", false), eth("en3", true)]);
        assert_eq!(c["paths"], json!(["en1", "en3", "en0", "en2"]));
    }

    #[test] fn config_backup() {
        let s = AppSettings { scheduler: Scheduler::Failover, ..Default::default() };
        let v = mqvpn_config(&s, &[eth("eth0", true), cell("wwan0")]);
        assert_eq!((&v["scheduler"], &v["paths"], &v["backup_paths"]), (&json!("failover"), &json!(["eth0"]), &json!(["wwan0"])));
        let t = AppSettings { scheduler: Scheduler::Wlb, ..s };
        let v = mqvpn_config(&t, &[eth("eth0", true), cell("wwan0")]);
        assert_eq!(v["paths"], json!(["eth0", "wwan0"]));
        assert!(v.get("backup_paths").is_none());
        // the engine keeps 8 names in total: the backup must survive
        let many: Vec<NetInterface> = (0..9).map(|i| eth(&format!("e{i}"), true)).chain([cell("wwan0")]).collect();
        let v = mqvpn_config(&AppSettings { scheduler: Scheduler::Failover, ..Default::default() }, &many);
        assert_eq!((v["paths"].as_array().unwrap().len(), &v["backup_paths"]), (7, &json!(["wwan0"])));
        // (primaries, backups) offered -> kept
        for (p, b, kp, kb) in [(1, 8, 1, 7), (0, 9, 0, 8), (9, 0, 8, 0), (2, 3, 2, 3)] {
            let ifs: Vec<NetInterface> = (0..p).map(|i| eth(&format!("e{i}"), true)).chain((0..b).map(|i| cell(&format!("wwan{i}")))).collect();
            let v = mqvpn_config(&AppSettings { scheduler: Scheduler::Failover, ..Default::default() }, &ifs);
            let len = |k: &str| v.get(k).and_then(|a| a.as_array()).map_or(0, |a| a.len());
            assert_eq!((len("paths"), len("backup_paths")), (kp, kb), "{p}+{b}");
        }
    }
    #[test] fn role_keeps_backup() {
        let w = cell("wwan0");
        let s = with_role(&AppSettings::default(), "eth0", PathRole::Use, Some(true));
        let s = with_role(&s, "eth0", PathRole::Off, None);
        let s = with_role(&s, "eth0", PathRole::Use, None);
        assert!(is_backup(&s, &eth("eth0", true)), "Off leaves it among the backups");
        assert_eq!(role_of(&s, &eth("eth0", true)), PathRole::Use);
        assert!(is_backup(&s, &w));
        assert!(!is_backup(&with_role(&s, "wwan0", PathRole::Use, Some(false)), &w));
        // every interface a backup: the engine uses them together
        let all = with_role(&AppSettings { scheduler: Scheduler::Failover, ..s }, "eth1", PathRole::Use, Some(true));
        let v = mqvpn_config(&all, &[eth("eth1", true), w]);
        assert_eq!((&v["paths"], &v["backup_paths"]), (&json!([]), &json!(["eth1", "wwan0"])));
    }
    #[test] fn config_features() {
        let s = AppSettings { reorder_enabled: true, reorder_profile: ReorderProfile::FiberLte, reorder_ports: "443, 4500,443,abc".into(),
            hybrid_enabled: true, pmtud: true, redundant: true, scheduler: Scheduler::Minrtt, redundant_ports: " 4200, 9000 ".into(), ..Default::default() };
        let v = mqvpn_config(&s, &[]);
        assert_eq!(v["reorder"], json!({"enabled": true}));
        assert_eq!(v["reorder_rules"], json!([{"proto":"udp","port":443,"profile":"fiber_lte"},{"proto":"udp","port":4500,"profile":"fiber_lte"}]));
        assert_eq!(v["hybrid"], json!({"enabled": true, "tcp": "auto"}));
        assert_eq!((&v["pmtud"], &v["redundant_ports"]), (&json!(true), &json!("4200,9000")));
        let bad = AppSettings { redundant_ports: " 4200, x ".into(), ..s };
        assert_eq!(mqvpn_config(&bad, &[])["redundant_ports"], json!("4200, x"));
        let off = mqvpn_config(&AppSettings::default(), &[]);
        for k in ["reorder", "reorder_rules", "hybrid", "pmtud", "redundant_ports", "backup_paths"] { assert!(off.get(k).is_none(), "{k}"); }
    }
    #[test] fn patch_validation() {
        let cur = AppSettings::default();
        let e = merge_patch(&cur, json!({"redundant": true, "redundantPorts": "x"})).unwrap_err();
        assert_eq!(e.detail.as_deref(), Some("redundantPorts: Enter ports as a comma-separated list (1-65535)"));
        let e = merge_patch(&cur, json!({"reorderEnabled": true, "reorderPorts": "abc"})).unwrap_err();
        assert_eq!(e.detail.as_deref(), Some("reorderPorts: Enter at least one valid port"));
        assert!(merge_patch(&cur, json!({"redundantPorts": "x"})).is_ok()); // only checked while Redundant is on
    }
}

#![allow(dead_code)]
use crate::model::{IfKind, NetInterface};
use std::{fs, path::Path};

/// Physical NICs only: virtual devices (tun, tailscale, lo) have no `device` entry.
pub fn list_interfaces(sys_class_net: &Path) -> Vec<NetInterface> {
    let Ok(rd) = fs::read_dir(sys_class_net) else { return vec![] };
    let mut v: Vec<NetInterface> = rd
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if !p.join("device").exists() { return None; }
            let (kind, name) = if p.join("wireless").exists() || p.join("phy80211").exists() {
                (IfKind::Wifi, "Wi-Fi")
            } else if fs::read_to_string(p.join("uevent")).is_ok_and(|u| u.lines().any(|l| l.trim() == "DEVTYPE=wwan")) {
                (IfKind::Cellular, "Cellular")
            } else {
                (IfKind::Ethernet, "Ethernet")
            };
            let up = fs::read_to_string(p.join("operstate")).is_ok_and(|s| s.trim() == "up");
            Some(NetInterface { ifname: e.file_name().to_string_lossy().into_owned(), kind, display_name: name.into(), network_name: None, up })
        })
        .collect();
    v.sort_by(|a, b| a.ifname.cmp(&b.ifname));
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test] fn classifies_fake_sysfs() {
        let root = std::env::temp_dir().join(format!("netif-{}-classifies", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let mk = |n: &str, dirs: &[&str], files: &[(&str, &str)]| {
            let d = root.join(n);
            fs::create_dir_all(&d).unwrap();
            for x in dirs { fs::create_dir_all(d.join(x)).unwrap(); }
            for (f, c) in files { fs::write(d.join(f), c).unwrap(); }
        };
        mk("enp4s0", &["device"], &[("operstate", "up\n")]);
        mk("wlp2s0", &["device", "wireless"], &[("operstate", "down")]);
        mk("wwan0", &["device"], &[("uevent", "DEVTYPE=wwan\n"), ("operstate", "up")]);
        mk("tailscale0", &[], &[("operstate", "unknown")]);
        let v = list_interfaces(&root);
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(v.iter().map(|i| i.ifname.as_str()).collect::<Vec<_>>(), ["enp4s0", "wlp2s0", "wwan0"]);
        assert_eq!(v.iter().map(|i| i.kind.clone()).collect::<Vec<_>>(), [IfKind::Ethernet, IfKind::Wifi, IfKind::Cellular]);
        assert_eq!(v.iter().map(|i| i.up).collect::<Vec<_>>(), [true, false, true]);
        assert_eq!(v[1].display_name, "Wi-Fi");
    }
}

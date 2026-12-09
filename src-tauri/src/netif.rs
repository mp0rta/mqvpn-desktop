use crate::model::{IfKind, NetInterface};
#[cfg(any(target_os = "linux", test))]
use std::{fs, path::Path};

#[cfg(target_os = "linux")]
pub fn list_interfaces() -> Vec<NetInterface> { list_sysfs(Path::new("/sys/class/net")) }

#[cfg(not(target_os = "linux"))]
pub fn list_interfaces() -> Vec<NetInterface> {
    use netdev::prelude::{InterfaceType as T, OperState};
    let mut v: Vec<NetInterface> = netdev::get_interfaces()
        .iter()
        .filter_map(|i| {
            let kind = match i.if_type {
                T::Wireless80211 => Some(IfKind::Wifi),
                T::Ethernet | T::FastEthernetT | T::FastEthernetFx | T::GigabitEthernet | T::Ethernet3Megabit => Some(IfKind::Ethernet),
                T::Wwanpp | T::Wwanpp2 => Some(IfKind::Cellular),
                _ => None,
            };
            #[cfg(windows)]
            let physical = connector_present(i.index);
            // Only hardware ports macOS itself lists get a friendly name (SystemConfiguration); anpi*, ap1
            // and llw0 are Ethernet-typed at the BSD level but are not ports a user can pick.
            // netdev's is_physical() also requires up+running here, which would drop an unplugged adapter.
            #[cfg(not(windows))]
            let physical = !i.is_tun() && !i.is_loopback() && i.friendly_name.is_some();
            let o = OsIf { name: i.name.clone(), friendly_name: i.friendly_name.clone(), kind, physical, up: i.oper_state == OperState::Up };
            from_os(&o, cfg!(windows))
        })
        .collect();
    v.sort_by(|a, b| a.ifname.cmp(&b.ifname));
    v
}

/// netdev's is_physical() lets a running Hyper-V/WSL vEthernet through; the connector bit does not.
#[cfg(windows)]
fn connector_present(index: u32) -> bool {
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetIfEntry2, MIB_IF_ROW2};
    let mut row: MIB_IF_ROW2 = unsafe { std::mem::zeroed() };
    row.InterfaceIndex = index;
    // ConnectorPresent is bit 2 of the bitfield, as in netdev src/os/windows/flags.rs
    let ok = unsafe { GetIfEntry2(&mut row) } == 0;
    ok && row.InterfaceAndOperStatusFlags._bitfield & 0b100 != 0
}

/// The row label of a kind the list shows; None for `Other`, which it does not show.
fn label(kind: &IfKind) -> Option<&'static str> {
    match kind {
        IfKind::Wifi => Some("Wi-Fi"),
        IfKind::Cellular => Some("Cellular"),
        IfKind::Ethernet => Some("Ethernet"),
        IfKind::Other => None,
    }
}

#[cfg(any(not(target_os = "linux"), test))]
struct OsIf { name: String, friendly_name: Option<String>, kind: Option<IfKind>, physical: bool, up: bool }

/// Windows paths bind by the adapter's friendly name, macOS by the BSD name.
#[cfg(any(not(target_os = "linux"), test))]
fn from_os(i: &OsIf, by_friendly_name: bool) -> Option<NetInterface> {
    if !i.physical { return None; }
    let kind = i.kind.clone()?;
    let name = label(&kind)?;
    let ifname = if by_friendly_name { i.friendly_name.clone()? } else { i.name.clone() };
    if ifname.is_empty() { return None; }
    // macOS: the port's own name ("Pixel 9a") tells two Ethernet rows apart; Windows already shows it as ifname.
    let network_name = if by_friendly_name { None } else { i.friendly_name.clone().filter(|f| !f.is_empty() && f != name) };
    Some(NetInterface { ifname, kind, display_name: name.into(), network_name, up: i.up })
}

/// Physical NICs only: virtual devices (tun, tailscale, lo) have no `device` entry.
#[cfg(any(target_os = "linux", test))]
fn list_sysfs(sys_class_net: &Path) -> Vec<NetInterface> {
    let Ok(rd) = fs::read_dir(sys_class_net) else { return vec![] };
    let mut v: Vec<NetInterface> = rd
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if !p.join("device").exists() { return None; }
            let kind = if p.join("wireless").exists() || p.join("phy80211").exists() {
                IfKind::Wifi
            } else if fs::read_to_string(p.join("uevent")).is_ok_and(|u| u.lines().any(|l| l.trim() == "DEVTYPE=wwan")) {
                IfKind::Cellular
            } else {
                IfKind::Ethernet
            };
            let name = label(&kind)?;
            let read = |f: &str| fs::read_to_string(p.join(f)).map(|s| s.trim().to_owned()).unwrap_or_default();
            // some drivers (USB tethering) never leave "unknown"; carrier then tells link state
            let up = match read("operstate").as_str() {
                "up" => true,
                "unknown" => read("carrier") == "1",
                _ => false,
            };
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
        // USB tethering (rndis) reports operstate "unknown" while it works
        mk("enxf2fea8623502", &["device"], &[("operstate", "unknown\n"), ("carrier", "1\n")]);
        mk("enxdead", &["device"], &[("operstate", "unknown"), ("carrier", "0")]);
        let v = list_sysfs(&root);
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(v.iter().map(|i| i.ifname.as_str()).collect::<Vec<_>>(), ["enp4s0", "enxdead", "enxf2fea8623502", "wlp2s0", "wwan0"]);
        assert_eq!(v.iter().map(|i| i.kind.clone()).collect::<Vec<_>>(), [IfKind::Ethernet, IfKind::Ethernet, IfKind::Ethernet, IfKind::Wifi, IfKind::Cellular]);
        assert_eq!(v.iter().map(|i| i.up).collect::<Vec<_>>(), [true, false, true, false, true]);
        assert_eq!(v[3].display_name, "Wi-Fi");
    }
    fn os(name: &str, friendly: Option<&str>, kind: Option<IfKind>, physical: bool, up: bool) -> OsIf {
        OsIf { name: name.into(), friendly_name: friendly.map(Into::into), kind, physical, up }
    }
    #[test] fn from_os_macos_uses_the_bsd_name() {
        let i = from_os(&os("en0", Some("Wi-Fi"), Some(IfKind::Wifi), true, true), false).unwrap();
        assert_eq!((i.ifname.as_str(), i.display_name.as_str(), i.up, i.network_name), ("en0", "Wi-Fi", true, None));
        let e = from_os(&os("en7", Some("USB 10/100/1000 LAN"), Some(IfKind::Ethernet), true, false), false).unwrap();
        assert_eq!((e.ifname.as_str(), e.display_name.as_str(), e.up), ("en7", "Ethernet", false));
        assert_eq!(e.network_name.as_deref(), Some("USB 10/100/1000 LAN"));
    }
    #[test] fn from_os_windows_uses_the_friendly_name() {
        let i = from_os(&os("{GUID}", Some("イーサネット 3"), Some(IfKind::Ethernet), true, true), true).unwrap();
        assert_eq!((i.ifname.as_str(), i.network_name), ("イーサネット 3", None));
        assert!(from_os(&os("{GUID}", None, Some(IfKind::Ethernet), true, true), true).is_none());
        assert!(from_os(&os("{GUID}", Some(""), Some(IfKind::Ethernet), true, true), true).is_none());
    }
    #[test] fn from_os_drops_virtual_and_untyped() {
        assert!(from_os(&os("utun4", None, None, false, true), false).is_none());            // tunnel
        assert!(from_os(&os("bridge0", Some("Thunderbolt Bridge"), None, true, true), false).is_none()); // no kind
        assert!(from_os(&os("{G}", Some("mqvpn-desktop"), Some(IfKind::Ethernet), false, true), true).is_none()); // Wintun
    }
    /// Machine check: `cargo test -- --ignored prints_the_os_list --nocapture` must list exactly the physical set.
    #[test] #[ignore] fn prints_the_os_list() {
        let t = std::time::Instant::now();
        let v = list_interfaces();
        let took = t.elapsed();
        for i in &v { eprintln!("{i:?}"); }
        eprintln!("list_interfaces took {took:?}");
    }
}

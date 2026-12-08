// The only module that knows the OS: where the management endpoint is and how to open it.
use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use crate::model::{ApiError, ErrorCode};

pub struct Transport {
    pub reader: Box<dyn Read + Send>,
    pub writer: Box<dyn Write + Send>,
    /// Unblocks a read in progress for good.
    pub abort: Box<dyn Fn() + Send>,
}

/// `os`: `std::env::consts::OS`. Joined with `\`, not `Path::join`, so each system's answer tests anywhere.
fn endpoints_for(os: &str, env: Option<OsString>, program_data: Option<OsString>) -> Vec<PathBuf> {
    if let Some(p) = env.filter(|v| !v.is_empty()) { return vec![p.into()]; }
    match os {
        "windows" => {
            let mut p = program_data.filter(|v| !v.is_empty()).unwrap_or_else(|| r"C:\ProgramData".into());
            p.push(r"\mqvpn\client.sock");
            vec![p.into()]
        }
        "macos" => vec!["/var/run/mqvpn/client.sock".into()],
        _ => vec!["/run/mqvpn/client.sock".into(), "/var/run/mqvpn/client.sock".into()],
    }
}

/// Tries each endpoint in order; returns the first that opens, else the last error.
pub fn open() -> io::Result<Transport> {
    use std::env::var_os;
    let mut last = None;
    for p in endpoints_for(std::env::consts::OS, var_os("MQVPN_CLIENT_ENDPOINT"), var_os("ProgramData")) {
        match open_at(&p) {
            Ok(t) => return Ok(t),
            Err(e) => last = Some(e),
        }
    }
    Err(last.expect("endpoints is never empty"))
}

#[cfg(unix)]
pub(crate) fn open_at(path: &Path) -> io::Result<Transport> {
    use std::net::Shutdown;
    use std::os::unix::net::UnixStream;
    let s = UnixStream::connect(path)?;
    let (writer, killer) = (s.try_clone()?, s.try_clone()?);
    Ok(Transport {
        reader: Box::new(s),
        writer: Box::new(writer),
        abort: Box::new(move || { let _ = killer.shutdown(Shutdown::Both); }),
    })
}

#[cfg(windows)]
pub(crate) fn open_at(path: &Path) -> io::Result<Transport> {
    use std::net::Shutdown;
    use uds_windows::UnixStream;
    let s = UnixStream::connect(path)?;
    let (writer, killer) = (s.try_clone()?, s.try_clone()?);
    Ok(Transport {
        reader: Box::new(s),
        writer: Box::new(writer),
        abort: Box::new(move || { let _ = killer.shutdown(Shutdown::Both); }),
    })
}

/// First run: the socket is open to group `mqvpn` only. Asks polkit to add the user unless the
/// account already is a member (then only this login session is stale, and signing in again fixes it).
#[cfg(target_os = "linux")]
pub fn join_group() {
    use std::process::Command;
    let out = |cmd: &mut Command| cmd.output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    let Some(user) = out(Command::new("id").arg("-un")).filter(|u| !u.is_empty()) else { return };
    let Some(groups) = out(Command::new("id").args(["-nG", &user])) else { return };
    if is_member(&groups) { return; }
    // absolute: sbin is not on every user's PATH, and pkexec does not search it
    let _ = Command::new("pkexec").args(["/usr/sbin/usermod", "-aG", GROUP, &user]).status();
}

/// Windows: the app is not elevated, so the add goes through one UAC prompt; administrators need it too.
#[cfg(windows)]
pub fn join_group() {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let cmd = |prog: &str, args: &[&str]| { let mut c = Command::new(prog); c.args(args).creation_flags(CREATE_NO_WINDOW); c };
    let root = std::env::var("SystemRoot").ok();
    let Some(out) = cmd(&system32_exe(root.as_deref(), "whoami.exe"), &["/user", "/fo", "csv", "/nh"]).output().ok().filter(|o| o.status.success()) else { return };
    let Some(sid) = sid_from_whoami(&String::from_utf8_lossy(&out.stdout)).filter(|s| valid_sid(s)) else { return };
    let ps = system32_exe(root.as_deref(), r"WindowsPowerShell\v1.0\powershell.exe");
    if cmd(&ps, &["-NoProfile", "-Command", &member_check_ps(&sid)]).status().is_ok_and(|s| s.success()) { return; }
    // status ignored: a refused prompt must not be asked again this run
    let _ = cmd(&ps, &["-NoProfile", "-Command", &add_member_ps(&sid)]).status();
}

#[cfg(target_os = "macos")]
pub fn join_group() {}

#[cfg(any(not(target_os = "macos"), test))]
const GROUP: &str = "mqvpn";

/// The SID is spliced into PowerShell source, so only `S-1-` followed by digits and dashes passes.
#[cfg(any(windows, test))]
fn valid_sid(s: &str) -> bool {
    s.len() <= 184 && s.strip_prefix("S-1-").is_some_and(|r| r.bytes().all(|b| b.is_ascii_digit() || b == b'-'))
}

/// `csv`: the output of `whoami /user /fo csv /nh`.
#[cfg(any(windows, test))]
fn sid_from_whoami(csv: &str) -> Option<String> {
    Some(csv.trim().rsplit_once(',')?.1.trim_matches('"').to_string())
}

/// Absolute, not the bare name: a bare name is looked up through the search path.
#[cfg(any(windows, test))]
fn system32_exe(system_root: Option<&str>, rel: &str) -> String {
    format!(r"{}\System32\{rel}", system_root.filter(|r| !r.is_empty()).unwrap_or(r"C:\Windows"))
}

#[cfg(any(windows, test))]
fn member_check_ps(sid: &str) -> String {
    format!("if (Get-LocalGroupMember -Group {GROUP} -Member '{sid}' -ErrorAction SilentlyContinue) {{ exit 0 }} else {{ exit 1 }}")
}

#[cfg(any(windows, test))]
fn add_member_ps(sid: &str) -> String {
    format!(r#"Start-Process -FilePath "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe" -Verb RunAs -WindowStyle Hidden -Wait -ArgumentList '-NoProfile','-Command','Add-LocalGroupMember -Group {GROUP} -Member {sid}'"#)
}

/// `groups`: the output of `id -nG`.
#[cfg(any(target_os = "linux", test))]
fn is_member(groups: &str) -> bool { groups.split_whitespace().any(|g| g == GROUP) }

pub const MACOS: bool = cfg!(target_os = "macos");
/// The engine bundled with the app (`scripts/engine-pin`).
pub const ENGINE_VERSION: &str = env!("MQVPN_ENGINE_VERSION");
pub const LAUNCHD_PLIST: &str = "/Library/LaunchDaemons/dev.mp0rta.mqvpn.client.plist";

/// Only plain `x.y.z` on both sides compares; anything else is never lower.
pub fn version_lt(a: &str, b: &str) -> bool {
    let parse = |s: &str| -> Option<(u64, u64, u64)> {
        let mut it = s.split('.').map(|p| p.parse::<u64>().ok());
        let v = (it.next()??, it.next()??, it.next()??);
        it.next().is_none().then_some(v)
    };
    matches!((parse(a), parse(b)), (Some(a), Some(b)) if a < b)
}

/// PermissionDenied means a service is there and this account may not use it.
pub fn fresh_install_due(kind: io::ErrorKind, plist_exists: bool) -> bool {
    !plist_exists && kind != io::ErrorKind::PermissionDenied
}

pub fn upgrade_due(running: &str, bundled: &str, idle: bool) -> bool { idle && version_lt(running, bundled) }

/// `idle`: `Core::idle_after_attach`. Some only for the first status of each attach.
pub fn first_status(judged: &mut bool, idle: Option<bool>) -> Option<bool> {
    match idle {
        None => { *judged = false; None }
        Some(i) => (!std::mem::replace(judged, true)).then_some(i),
    }
}

#[cfg(any(target_os = "macos", test))]
fn osascript_source(script: &Path, dir: &Path) -> String {
    let lit = |p: &Path| format!("\"{}\"", p.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\""));
    format!("do shell script (quoted form of {}) & \" \" & (quoted form of {}) with prompt \"mqvpn needs to install its background service.\" with administrator privileges", lit(script), lit(dir))
}

/// Installs or replaces the LaunchDaemon from the bundled engine through the administrator prompt.
#[cfg(target_os = "macos")]
pub fn install_service(resource_dir: &Path) {
    let dir = resource_dir.join("engine");
    let script = dir.join("install-service.sh");
    if !script.exists() { return; } // a dev build without the bundle
    // status ignored: a refused prompt must not be asked again this run
    let _ = std::process::Command::new("osascript").args(["-e", &osascript_source(&script, &dir)]).status();
}

#[cfg(not(target_os = "macos"))]
pub fn install_service(_resource_dir: &Path) {}

/// PermissionDenied is the socket's group check; anything else means no service is listening.
pub fn open_error(e: &io::Error) -> ApiError {
    let code = if e.kind() == io::ErrorKind::PermissionDenied { ErrorCode::ServiceDenied } else { ErrorCode::ServiceUnavailable };
    ApiError::new(code, Some(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    #[cfg(unix)]
    use std::os::unix::net::UnixListener;
    #[cfg(windows)]
    use uds_windows::UnixListener;
    use std::path::PathBuf;
    use std::sync::mpsc;
    use std::time::Duration;

    use crate::model::ErrorCode;

    #[test] fn sid_is_validated() {
        assert!(valid_sid("S-1-5-21-1004336348-1177238915-682003330-1001"));
        for bad in ["", "S-1-5-21-1'; rm", "s-1-5", "S-1-5-21 1", "Administrators", "S-1-5-21-\"x\""] { assert!(!valid_sid(bad), "{bad}"); }
    }
    #[test] fn sid_from_whoami_reads_the_last_csv_field() {
        assert_eq!(sid_from_whoami("\"pc\\nori\",\"S-1-5-21-1-2-3-1001\"\r\n").as_deref(), Some("S-1-5-21-1-2-3-1001"));
        assert_eq!(sid_from_whoami("garbage"), None);
    }
    #[test] fn powershell_lines_carry_only_the_sid() {
        let sid = "S-1-5-21-1-2-3-1001";
        assert_eq!(member_check_ps(sid), "if (Get-LocalGroupMember -Group mqvpn -Member 'S-1-5-21-1-2-3-1001' -ErrorAction SilentlyContinue) { exit 0 } else { exit 1 }");
        assert_eq!(add_member_ps(sid), r#"Start-Process -FilePath "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe" -Verb RunAs -WindowStyle Hidden -Wait -ArgumentList '-NoProfile','-Command','Add-LocalGroupMember -Group mqvpn -Member S-1-5-21-1-2-3-1001'"#);
    }
    #[test] fn system32_exe_is_absolute_under_system_root() {
        assert_eq!(system32_exe(Some(r"D:\WINDOWS"), r"WindowsPowerShell\v1.0\powershell.exe"), r"D:\WINDOWS\System32\WindowsPowerShell\v1.0\powershell.exe");
        for missing in [None, Some("")] { assert_eq!(system32_exe(missing, "whoami.exe"), r"C:\Windows\System32\whoami.exe"); }
    }

    #[test] fn version_lt_compares_dotted_integers() {
        assert!(version_lt("0.21.0", "0.22.0"));
        assert!(version_lt("0.22.0", "0.22.1"));
        assert!(version_lt("0.9.0", "0.10.0"));
        assert!(!version_lt("0.22.0", "0.22.0"));
        assert!(!version_lt("0.23.0", "0.22.0"));
        for odd in ["", "abc", "0.22.0-beta1", "0.22"] { assert!(!version_lt(odd, "0.22.0"), "{odd}"); assert!(!version_lt("0.21.0", odd), "{odd}"); }
    }
    #[test] fn fresh_install_due_only_without_a_plist_and_not_when_denied() {
        use io::ErrorKind::*;
        assert!(fresh_install_due(NotFound, false));
        assert!(fresh_install_due(ConnectionRefused, false));
        assert!(!fresh_install_due(NotFound, true));          // installed but not running: show the error
        assert!(!fresh_install_due(PermissionDenied, false)); // a service is there; this account may not use it
    }
    #[test] fn first_status_judges_each_attach_once() {
        let mut j = false;
        assert_eq!(first_status(&mut j, None), None);
        assert_eq!(first_status(&mut j, Some(false)), Some(false)); // first status of this attach: a session is live
        assert_eq!(first_status(&mut j, Some(true)), None);         // it ended later: not judged again
        assert_eq!(first_status(&mut j, None), None);               // detached
        assert_eq!(first_status(&mut j, Some(true)), Some(true));   // next attach
    }
    #[test] fn upgrade_due_needs_a_lower_version_and_no_session() {
        assert!(upgrade_due("0.21.0", "0.22.0", true));
        assert!(!upgrade_due("0.21.0", "0.22.0", false));
        assert!(!upgrade_due("0.22.0", "0.22.0", true));
        assert!(!upgrade_due("", "0.22.0", true));
    }
    #[test] fn osascript_source_quotes_paths() {
        let s = osascript_source(Path::new("/Applications/my \"app\".app/Contents/Resources/engine/install-service.sh"), Path::new("/Applications/my \"app\".app/Contents/Resources/engine"));
        assert_eq!(s, "do shell script (quoted form of \"/Applications/my \\\"app\\\".app/Contents/Resources/engine/install-service.sh\") & \" \" & (quoted form of \"/Applications/my \\\"app\\\".app/Contents/Resources/engine\") with prompt \"mqvpn needs to install its background service.\" with administrator privileges");
    }

    fn sock(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("mqvpn-service-test-{}-{name}.sock", std::process::id()));
        let _ = std::fs::remove_file(&p);
        p
    }

    #[test]
    fn group_membership_is_a_whole_word() {
        assert!(is_member("nori adm mqvpn docker"));
        assert!(!is_member("nori adm mqvpn-dev xmqvpn"));
        assert!(!is_member(""));
    }

    #[test]
    fn endpoints_per_system() {
        let p = |v: &[&str]| v.iter().map(PathBuf::from).collect::<Vec<_>>();
        assert_eq!(endpoints_for("linux", None, None), p(&["/run/mqvpn/client.sock", "/var/run/mqvpn/client.sock"]));
        assert_eq!(endpoints_for("macos", None, None), p(&["/var/run/mqvpn/client.sock"]));
        assert_eq!(endpoints_for("windows", None, Some(r"D:\PD".into())), p(&[r"D:\PD\mqvpn\client.sock"]));
        assert_eq!(endpoints_for("windows", None, None), p(&[r"C:\ProgramData\mqvpn\client.sock"]));
        assert_eq!(endpoints_for("windows", None, Some("".into())), p(&[r"C:\ProgramData\mqvpn\client.sock"]));
        for os in ["linux", "macos", "windows"] {
            assert_eq!(endpoints_for(os, Some("/x/y".into()), None), p(&["/x/y"]));
            assert_eq!(endpoints_for(os, Some("".into()), None), endpoints_for(os, None, None));
        }
    }

    #[test]
    fn round_trip() {
        let path = sock("round-trip");
        let listener = UnixListener::bind(&path).unwrap();
        let mut t = open_at(&path).unwrap();
        let (peer, _) = listener.accept().unwrap();
        let mut peer_r = BufReader::new(peer.try_clone().unwrap());
        let mut peer_w = peer;

        t.writer.write_all(b"hello\n").unwrap();
        let mut line = String::new();
        peer_r.read_line(&mut line).unwrap();
        assert_eq!(line, "hello\n");

        peer_w.write_all(b"world\n").unwrap();
        let mut got = String::new();
        BufReader::new(&mut t.reader).read_line(&mut got).unwrap();
        assert_eq!(got, "world\n");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn abort_unblocks_a_blocked_read() {
        let path = sock("abort");
        let listener = UnixListener::bind(&path).unwrap();
        let t = open_at(&path).unwrap();
        let (_peer, _) = listener.accept().unwrap();

        let (tx, rx) = mpsc::channel();
        let mut reader = t.reader;
        std::thread::spawn(move || {
            let mut buf = [0u8; 8];
            let _ = tx.send(reader.read(&mut buf).map_err(|e| e.kind()));
        });
        (t.abort)();
        let r = rx.recv_timeout(Duration::from_secs(1)).expect("read did not unblock");
        assert!(matches!(r, Ok(0) | Err(_)));
        (t.abort)();
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn open_errors_map_to_codes() {
        let path = sock("missing");
        assert!(open_at(&path).is_err());
        let code = |k| open_error(&io::Error::from(k)).code;
        assert_eq!(code(io::ErrorKind::NotFound), ErrorCode::ServiceUnavailable);
        assert_eq!(code(io::ErrorKind::ConnectionRefused), ErrorCode::ServiceUnavailable);
        assert_eq!(code(io::ErrorKind::PermissionDenied), ErrorCode::ServiceDenied);
    }
}

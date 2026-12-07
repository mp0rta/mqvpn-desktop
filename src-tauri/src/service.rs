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

fn endpoints(env: Option<OsString>) -> Vec<PathBuf> {
    match env.filter(|v| !v.is_empty()) {
        Some(p) => vec![p.into()],
        None => vec!["/run/mqvpn/client.sock".into(), "/var/run/mqvpn/client.sock".into()],
    }
}

/// Tries each endpoint in order; returns the first that opens, else the last error.
#[cfg(unix)]
pub fn open() -> io::Result<Transport> {
    let mut last = None;
    for p in endpoints(std::env::var_os("MQVPN_CLIENT_ENDPOINT")) {
        match open_at(&p) {
            Ok(t) => return Ok(t),
            Err(e) => last = Some(e),
        }
    }
    Err(last.expect("endpoints is never empty"))
}

#[cfg(not(unix))]
pub fn open() -> io::Result<Transport> {
    let _ = endpoints(std::env::var_os("MQVPN_CLIENT_ENDPOINT"));
    Err(io::ErrorKind::Unsupported.into())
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

#[cfg(not(target_os = "linux"))]
pub fn join_group() {}

const GROUP: &str = "mqvpn";

/// `groups`: the output of `id -nG`.
fn is_member(groups: &str) -> bool { groups.split_whitespace().any(|g| g == GROUP) }

/// PermissionDenied is the socket's group check; anything else means no service is listening.
pub fn open_error(e: &io::Error) -> ApiError {
    let code = if e.kind() == io::ErrorKind::PermissionDenied { ErrorCode::ServiceDenied } else { ErrorCode::ServiceUnavailable };
    ApiError::new(code, Some(e.to_string()))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::os::unix::net::UnixListener;
    use std::path::PathBuf;
    use std::sync::mpsc;
    use std::time::Duration;

    use crate::model::ErrorCode;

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
    fn endpoint_order() {
        assert_eq!(endpoints(Some("/x/y".into())), vec![PathBuf::from("/x/y")]);
        let defaults = vec![PathBuf::from("/run/mqvpn/client.sock"), PathBuf::from("/var/run/mqvpn/client.sock")];
        assert_eq!(endpoints(None), defaults);
        assert_eq!(endpoints(Some("".into())), defaults);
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

use std::io::Read;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::process::{Child, Command, ExitStatus};
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub const EXIT_REFUSED: i32 = 70;
pub const EXIT_EXEC_FAILED: i32 = 71;

/// `meta` must come from `symlink_metadata` so a symlink is rejected, not followed.
pub fn check_config(meta: &std::fs::Metadata, pkexec_uid: u32) -> Result<(), &'static str> {
    if !meta.file_type().is_file() {
        return Err("config is not a regular file");
    }
    if meta.uid() != pkexec_uid {
        return Err("config is not owned by the invoking user");
    }
    if meta.permissions().mode() & 0o077 != 0 {
        return Err("config is accessible by group/others");
    }
    Ok(())
}

/// Opens and validates the same inode (fstat on the fd), so a path swap after the check can't matter.
/// O_NONBLOCK keeps a FIFO open from hanging; it then fails the regular-file check.
pub fn open_config(path: &std::path::Path, pkexec_uid: u32) -> Result<std::fs::File, String> {
    use std::os::unix::fs::OpenOptionsExt;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK)
        .open(path)
        .map_err(|e| format!("cannot open config: {e}"))?;
    let meta = file.metadata().map_err(|e| format!("cannot stat config: {e}"))?;
    check_config(&meta, pkexec_uid)?;
    Ok(file)
}

pub fn stale_rule_deletes(iptables_s: &str, alive: impl Fn(i32) -> bool) -> Vec<Vec<String>> {
    iptables_s
        .lines()
        .filter(|l| l.starts_with("-A OUTPUT"))
        .filter_map(|l| {
            // -S quotes our comment ("mqvpn-ks:N"); the args go to iptables without a shell, so unquoted
            let toks: Vec<&str> = l.split_whitespace().map(|t| t.trim_matches('"')).collect();
            let i = toks.iter().position(|t| *t == "--comment")?;
            let pid: i32 = toks.get(i + 1)?.strip_prefix("mqvpn-ks:")?.parse().ok()?;
            if alive(pid) {
                return None;
            }
            let mut v: Vec<String> = toks.iter().map(|t| t.to_string()).collect();
            v[0] = "-D".into();
            Some(v)
        })
        .collect()
}

/// Runs until the child exits; stdin EOF (GUI gone) triggers SIGTERM, then SIGKILL after `grace`.
pub fn supervise(child: &mut Child, mut stdin: impl Read + Send + 'static, grace: Duration) -> ExitStatus {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = [0u8; 64];
        while matches!(stdin.read(&mut buf), Ok(n) if n > 0) {}
        let _ = tx.send(());
    });
    let pid = child.id() as i32;
    let mut termed: Option<Instant> = None;
    let mut killed = false;
    loop {
        if let Ok(Some(st)) = child.try_wait() {
            return st;
        }
        if termed.is_none() && rx.try_recv().is_ok() {
            unsafe { libc::kill(pid, libc::SIGTERM) };
            termed = Some(Instant::now());
        }
        if !killed && termed.is_some_and(|t| t.elapsed() >= grace) {
            let _ = child.kill();
            killed = true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn log(msg: impl std::fmt::Display) {
    use std::io::Write;
    // not eprintln!: it panics once the GUI (our stderr reader) is gone, which is when the sweep matters most
    let _ = writeln!(std::io::stderr(), "helper: {msg}");
}

/// Best-effort cleanup of kill-switch rules and resolv.conf left by a dead mqvpn.
pub fn sweep(alive: impl Fn(i32) -> bool) {
    for ipt in ["iptables", "ip6tables"] {
        let out = match Command::new(ipt).args(["-S", "OUTPUT"]).output() {
            Ok(o) => String::from_utf8_lossy(&o.stdout).into_owned(),
            Err(e) => {
                log(format_args!("{ipt} -S failed: {e}"));
                continue;
            }
        };
        for args in stale_rule_deletes(&out, &alive) {
            if let Err(e) = Command::new(ipt).args(&args).status() {
                log(format_args!("{ipt} delete failed: {e}"));
            }
        }
    }
    let bak = "/etc/resolv.conf.mqvpn.bak";
    if std::path::Path::new(bak).exists() && !mqvpn_running() {
        if let Err(e) = std::fs::rename(bak, "/etc/resolv.conf") {
            log(format_args!("resolv.conf restore failed: {e}"));
        }
    }
}

fn mqvpn_running() -> bool {
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| std::fs::read_to_string(e.path().join("comm")).is_ok_and(|c| c.trim() == "mqvpn"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};
    use std::time::{Duration, Instant};

    fn uid() -> u32 {
        unsafe { libc::getuid() }
    }

    #[test]
    fn stale_rules_only_dead_pids() {
        // verbatim `iptables -S OUTPUT` (v1.8.10 nf_tables): a comment with ':' comes back quoted
        let s = "-P OUTPUT ACCEPT\n\
-A OUTPUT -d 50.7.159.84/32 -p udp -m udp --dport 443 -m comment --comment \"mqvpn-ks:222\" -j ACCEPT\n\
-A OUTPUT -o mqvpn0 -m comment --comment \"mqvpn-ks:111\" -j ACCEPT\n\
-A OUTPUT -o lo -m comment --comment \"keep me\" -j ACCEPT\n\
-A OUTPUT -m comment --comment \"mqvpn-ks:111\" -j DROP\n\
-A OUTPUT -m comment --comment \"mqvpn-ks:222\" -j DROP\n";
        let d = stale_rule_deletes(s, |pid| pid == 222);
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            d,
            vec![
                v(&["-D", "OUTPUT", "-o", "mqvpn0", "-m", "comment", "--comment", "mqvpn-ks:111", "-j", "ACCEPT"]),
                v(&["-D", "OUTPUT", "-m", "comment", "--comment", "mqvpn-ks:111", "-j", "DROP"]),
            ]
        );
    }

    #[test]
    fn check_config_rules() {
        let dir = std::env::temp_dir().join(format!("mqvpn-helper-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("c.conf");
        std::fs::write(&f, "x").unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600)).unwrap();
        let meta = |p: &std::path::Path| std::fs::symlink_metadata(p).unwrap();
        assert!(check_config(&meta(&f), uid()).is_ok());
        assert!(check_config(&meta(&f), uid() + 1).is_err());
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(check_config(&meta(&f), uid()).is_err());
        let l = dir.join("link");
        symlink(&f, &l).unwrap();
        assert!(check_config(&meta(&l), uid()).is_err());
        assert!(check_config(&meta(&dir), uid()).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn tmpdir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("mqvpn-helper-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn private_file(d: &std::path::Path) -> std::path::PathBuf {
        let f = d.join("c.conf");
        std::fs::write(&f, "x").unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600)).unwrap();
        f
    }

    #[test]
    fn open_config_refuses_symlink() {
        let d = tmpdir("sym");
        let f = private_file(&d);
        let l = d.join("link");
        symlink(&f, &l).unwrap();
        assert!(open_config(&l, uid()).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn open_config_accepts_private_file() {
        let d = tmpdir("ok");
        let f = private_file(&d);
        assert!(open_config(&f, uid()).is_ok());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn open_config_refuses_fifo() {
        let d = tmpdir("fifo");
        let p = d.join("fifo");
        let c = std::ffi::CString::new(p.to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        assert!(open_config(&p, uid()).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn eof_before_start_terminates_child() {
        let mut c = std::process::Command::new("sleep").arg("30").spawn().unwrap();
        let t = Instant::now();
        let st = supervise(&mut c, std::io::empty(), Duration::from_secs(3));
        assert!(t.elapsed() < Duration::from_secs(2));
        assert!(!st.success());
    }

    #[test]
    fn sigterm_ignored_escalates_to_kill() {
        let mut c = std::process::Command::new("sh").args(["-c", "trap '' TERM; sleep 30"]).spawn().unwrap();
        let t = Instant::now();
        supervise(&mut c, std::io::empty(), Duration::from_millis(500));
        let e = t.elapsed();
        assert!(e >= Duration::from_millis(500) && e < Duration::from_secs(3));
    }

    #[test]
    fn child_exit_returns_its_status() {
        let mut c = std::process::Command::new("sh").args(["-c", "exit 3"]).spawn().unwrap();
        let (r, w) = std::io::pipe().unwrap(); // stdin stays open
        let st = supervise(&mut c, r, Duration::from_secs(3));
        drop(w);
        assert_eq!(st.code(), Some(3));
    }
}

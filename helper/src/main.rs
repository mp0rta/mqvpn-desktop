use mqvpn_desktop_helper::*;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

fn refuse(why: &str) -> ! {
    eprintln!("helper: refused: {why}");
    std::process::exit(EXIT_REFUSED)
}

fn pid_alive(p: i32) -> bool {
    Path::new(&format!("/proc/{p}")).exists()
}

fn main() {
    if unsafe { libc::geteuid() } != 0 {
        refuse("not root");
    }
    let uid: u32 = std::env::var("PKEXEC_UID")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| refuse("missing or invalid PKEXEC_UID"));
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [cfg] = args.as_slice() else { refuse("expected exactly one argument") };
    if !Path::new(cfg).is_absolute() {
        refuse("config path must be absolute");
    }
    match std::fs::symlink_metadata(cfg) {
        Ok(m) => check_config(&m, uid).unwrap_or_else(|e| refuse(e)),
        Err(_) => refuse("cannot stat config"),
    }

    sweep(pid_alive);

    let mqvpn = std::env::current_exe().unwrap_or_else(|_| std::process::exit(EXIT_EXEC_FAILED)).with_file_name("mqvpn");
    let mut cmd = Command::new(mqvpn);
    cmd.args(["--config", cfg]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::inherit());
    // Safety: prctl is async-signal-safe; mqvpn dies if the helper is SIGKILLed.
    unsafe {
        cmd.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            Ok(())
        });
    }
    let mut child = cmd.spawn().unwrap_or_else(|e| {
        eprintln!("helper: cannot exec mqvpn: {e}");
        std::process::exit(EXIT_EXEC_FAILED)
    });
    let st = supervise(&mut child, std::io::stdin(), Duration::from_secs(3));
    sweep(pid_alive);
    // exit() rather than return: the stdin reader thread may still be blocked.
    std::process::exit(st.code().unwrap_or_else(|| 128 + st.signal().unwrap_or(0)))
}

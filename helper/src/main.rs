use mqvpn_desktop_helper::*;
use std::os::fd::AsRawFd;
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
    let file = open_config(Path::new(cfg), uid).unwrap_or_else(|e| refuse(&e));
    let fd = file.as_raw_fd();

    sweep(pid_alive);

    let mqvpn = std::env::current_exe().unwrap_or_else(|_| std::process::exit(EXIT_EXEC_FAILED)).with_file_name("mqvpn");
    let mut cmd = Command::new(mqvpn);
    cmd.args(["--config", "/dev/fd/3"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::inherit());
    // Safety: prctl/dup2/fcntl are async-signal-safe; mqvpn dies if the helper is SIGKILLed.
    // mqvpn reads the already-validated fd, never re-opening the user-controlled path.
    unsafe {
        cmd.pre_exec(move || {
            if fd == 3 {
                libc::fcntl(3, libc::F_SETFD, 0); // dup2(3,3) would keep CLOEXEC
            } else if libc::dup2(fd, 3) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            // Linux mqvpn leaves SIGPIPE fatal: once the GUI is gone its shutdown log line would kill it before it removes the kill switch
            libc::signal(libc::SIGPIPE, libc::SIG_IGN);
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

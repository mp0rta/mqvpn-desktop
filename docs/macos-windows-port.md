# mqvpn-desktop on macOS and Windows — research and design

Status: **draft for review** · 2026-12-08 · no code changed

What the GUI has to do to run on macOS and Windows, given what the mqvpn
engine already ships for those systems.

Sources, and how each statement is labelled:

- **[engine]** — mqvpn `origin/main` at `a544dd02` (2026-12-07), read from
  the commit, not the working tree. Paths are relative to that repo.
- **[gui]** — this repo at `b692060`.
- **[tauri]** / **[crate]** — current Tauri 2 docs and docs.rs, fetched
  through Context7 on 2026-12-08.
- **[new]** — not settled by any of the above. Each one is a proposal and
  is listed again in §9 for a decision.

Nothing here was run on macOS or Windows; this session had only Linux. §10
lists what must be checked on real machines.

---

## 1. Summary

The engine side is ready: a resident service, its configuration, and the
same management protocol (CMP) on all three systems. The protocol carries
every state and counter the GUI shows, so `core.rs`, `engine.rs`, `cmp.rs`,
`counters.rs`, `session.rs` and the whole frontend need no platform code.

| Area | Linux today [gui] | macOS | Windows |
|---|---|---|---|
| Connection | Unix socket, `service.rs` | Works as is: the default path is already the second one tried | **New**: AF_UNIX socket at `%ProgramData%\mqvpn\client.sock` through the `uds_windows` crate |
| Service registration | deb `postinst`/`prerm` enable and disable `mqvpn-desktop.service`; the engine comes from the `mqvpn` deb | **New**: the app carries the engine and installs a LaunchDaemon (§4.2) | **New**: the NSIS installer carries the engine and registers the service `mqvpn` (§4.3) |
| Installer | `.deb` | **New**: `.dmg` | **New**: NSIS, per machine |
| Permission | group `mqvpn`, added through polkit on first refusal | Group `admin`: nothing to grant; a standard account cannot use the app (§5.1) | Local group `mqvpn`, added through UAC on first refusal (§5.2) |
| Interface list | `/sys/class/net` | **New**: OS interface list (§6) | **New**: OS adapter list; the join key is the adapter's FriendlyName (§6) |
| Traffic and rates | CMP `status.get` | No work | No work |
| Tray | Tauri tray, title beside the icon | Small additions (§7) | Small additions (§7) |
| Build | local `tauri build` | **New**: arm64 only, needs a Mac | **New**: x64 and arm64, needs Windows |

Blocking dependency: the engine files this design bundles (`desktop.conf`,
the LaunchDaemon plist, `--service`) are on mqvpn `main` only. The newest
tag is `v0.21.0`; the first release that has them is the planned `v0.22.0`,
the same version the deb already requires (`tauri.conf.json`).

### 1.1 Engine changes needed: none

Nothing in this design needs a change in mqvpn, so it does not hold up
`v0.22.0`. Checked against `a544dd02`:

| The GUI relies on | macOS | Windows |
|---|---|---|
| `system.hello` with `instance_id` and the capability `session` (the attach refuses a service without them) | shared code: `src/platform/common/mgmt_runtime.c:41`, `src/mgmt/mgmt_methods.c:91-108` | same shared code |
| `session.connect` / `disconnect` in persistent mode | `src/platform/darwin/platform_darwin.c:866-894` | `src/platform/windows/platform_windows.c:1041,1100-1122` |
| `status.get` state, paths, counters, scheduler, redundant flag | `src/platform/posix/mgmt_provider_posix.c` (shared with Linux) | `src/platform/windows/mgmt_provider_win.c` |
| Interface name in paths and `path.*` events | shared with Linux | UTF-8, `platform_windows.c:454-462` |
| Service files in the release archive | plist and `desktop.conf`, `release.yml:328-330` | `desktop.conf` and `mqvpnctl.exe`, `release.yml:538-589` |
| Management IPC tested in the engine's CI | `ci.yml:1079-1084` | `ci.yml:1383` |

Every point where this document mentions the engine is handled on the GUI
side or accepted as a limit:

| Point | Handled by |
|---|---|
| macOS warns about `tun_name` on every connect | accepted: the engine's own default name raises the same warning when the key is left out (`src/config.c:1395`, `src/platform/darwin/tun_utun.c:116`), and it only reaches the administrators' log (§8) |
| macOS socket group is `admin`, so standard accounts are refused | by design, not a gap (§5.1): the socket is for people trusted like the machine's owner, and on macOS the existing `admin` group is exactly that. A macOS message tells a standard account |
| Windows group must exist before the service starts, or the socket allows administrators only | installer order: group first, then the service (§4.3) |
| Windows refuses an adapter name outside the system code page | accepted (§6) |
| Windows must not have `C:\ProgramData\mqvpn` created for it | the installer does not touch it (§4.3) |
| Windows transport may become a named pipe later | `service.rs` already isolates the transport (§3) |

Not covered by reading: whether the service behaves on real machines as
its code says (§10). A defect found there would be an engine bug fix, not
a change this design asks for.

### 1.2 Engine changes that would help, and why none must precede v0.22.0

On macOS and Windows the GUI bundles the engine at a pinned version (§4.1),
so the two always match: there is no "new GUI, old engine" case to stay
compatible with, as there is with the Linux deb. An engine improvement for
these systems can therefore land in any later release, and the GUI moves
its pin. Each candidate below is also an addition, not a change of
something `v0.22.0` fixes.

| Candidate [new] | What it would remove from the GUI | Cost in the engine | Verdict |
|---|---|---|---|
| Service self-registration: `mqvpn.exe --install-service` / `--uninstall-service`, and an install script in the macOS archive | The NSIS hook's copy of the README's `New-Service` and `sc failure` lines, the stop-and-poll rule (§2.3), the plist substitution. Today these exist only as README text (`packaging/windows/README.txt` step 3), so the GUI would hold a second copy that can drift | Medium: SCM calls in `platform_windows.c`; a shell script for macOS | Best value. Do it when the Windows installer is written, not before |
| A CMP method that lists the interfaces the engine accepts in `paths` | The per-system code of §6 and the risk that the GUI's names or "up" test differ from the engine's | High: enumeration on three systems, plus the kind (Wi-Fi, cellular) and "physical" rules, which are display concerns | Not now. The capability list lets it be added later |
| Windows: keep interface names in UTF-8 internally instead of the system code page | The refusal of names outside the code page (§6) | Small to medium; touches every use of the name | Later. It only relaxes a refusal, so no caller breaks |
| Windows: accept interface names of 32 bytes and more (`config.h` `paths[..][32]`) | Nothing in the GUI; today such a name makes every Connect fail with "interface name is too long", which the GUI can only show as invalid settings | Small: a larger buffer | Later. Friendly names that long are rare (16 or more Japanese characters) |
| Do not log an error per packet for a path whose interface has no link | Nothing in the GUI. Measured on Linux with v0.22.0: about 3 `error send mmsg` lines per tunnelled packet while one configured path is down; none once that path is removed. macOS always passes unplugged ports (§6) | Small: rate-limit or skip the send | Worth doing: the 1 MiB macOS log rotates away within minutes under traffic |
| Windows: keep Wi-Fi up next to a wired path | Windows 10 can soft-disconnect Wi-Fi while a wired adapter has internet access. Seen once on hardware with Wi-Fi + USB tethering: Wcmsvc event 1018 (Wi-Fi traffic below its threshold: 583 B/s in against 5000) and one second later WLAN-AutoConfig 8003; it did not recur in the next 12 minutes with traffic on both paths. The session survived on the wired path and Wi-Fi was re-added in 30 ms when it returned. The policy behind it is `fMinimizeConnections`; whether setting it to 0 prevents the drop is not tested | A decision first: the installer or the service could set the policy, which changes Windows' behaviour for all traffic | Open |
| Report over CMP whether reorder was negotiated | Today only the engine log says "server did not accept mqvpn-reorder" (seen on hardware: client 0.22.0 sends `mqvpn-reorder: v2`, a 0.21.0 server knows `v1` only), so the GUI shows the setting on and all-zero counters with no reason. The split has `server-scheduler` for this; reorder and TCP boost have nothing | Small: one member in `status.get` or an event | Worth doing with the next engine release |
| Count the TCP lane in the session's received bytes | With TCP boost on, `status.get` `traffic.rx_bytes` leaves out what arrives on the TCP lane (`c->bytes_rx` is counted where a datagram is delivered, `c->bytes_tx` at the wire), so the GUI's Download rate, chart and "Data received" stay near zero during a TCP download; upload is right. Seen on hardware: paths received +84.6 MB while `traffic.rx_bytes` moved +187 KB. Every system and the Linux app are affected | Small: count rx at the wire, as tx is | Needed before TCP boost is recommended to anyone; a GUI-side substitute (summing the paths) would be a second definition of the total |
| Mobile apps: count active paths in "Using N of M" | The desktop now counts paths the engine has active; Android and iOS still count paths moving more than 1 Mbps, so an idle two-path session reads "Using 0 of 2" there | Small, in `HomeScreen.kt` and `Derive.swift` | Later (owner's call) |
| macOS: a dedicated socket group instead of `admin` | The "administrators only" limit (§5.1) | One line in `desktop-macos.conf`, but the installer must then create the group and add users | No engine release needed: the GUI's installer installs `desktop.conf` and can write its own |

What `v0.22.0` does fix is what its READMEs tell people who set the
service up by hand: the macOS socket group `admin` and the Windows AF_UNIX
transport. If either were to change, before the release is cheaper.
Neither change is proposed here.

## 2. What the engine provides

### 2.1 Both systems

- Only the client is supported; the server is Linux only
  (`packaging/macos/README.txt`, `packaging/windows/README.txt`). [engine]
- The resident service is the plain client started with a `desktop.conf`
  that holds only `[ClientManagement] Enabled = true`, `Persistent = true`
  and `SocketGroup` (`packaging/desktop/desktop-{macos,windows}.conf`). The
  session settings arrive later in `session.connect`. [engine]
- "The mqvpn desktop app's installer sets the service up" — both READMEs.
  The engine ships no installer of its own for these systems. [engine]
- One mqvpn client per machine: a second one fails while the service runs
  (both READMEs). [engine]
- State, paths, per-path and session counters, srtt, scheduler and the
  redundant flag come from shared code (`src/mgmt/`,
  `src/platform/common/mgmt_provider_common.c`) with a thin provider per
  system (`src/platform/posix/mgmt_provider_posix.c`,
  `src/platform/windows/mgmt_provider_win.c`). [engine]

### 2.2 macOS

| Fact | Source [engine] |
|---|---|
| Apple silicon (arm64) only; release builds on `macos-15` | `packaging/macos/README.txt`, `.github/workflows/release.yml:52` |
| Release artifact `mqvpn_<ver>_darwin_arm64.tar.gz`: `mqvpn`, `mqvpnctl`, `desktop.conf`, the plist, licences | `release.yml:316-343` |
| The binary is not code-signed or notarized | README "Step 1" |
| LaunchDaemon label `dev.mp0rta.mqvpn.client` (fixed: "the desktop app looks the service up by it"); template with `@MQVPN_BIN@` and `@MQVPN_CONF_DIR@`; `RunAtLoad`, `KeepAlive` on unsuccessful exit, umask 027 | `packaging/macos/dev.mp0rta.mqvpn.client.plist` |
| The folder holding `mqvpn` and `desktop.conf` must be owned by root and not writable by others; the README's example is `/usr/local/libexec/mqvpn/` | README "Running as a background service" |
| Start: `launchctl bootstrap system <plist>`; stop: `launchctl bootout system/dev.mp0rta.mqvpn.client` | same |
| Socket `/var/run/mqvpn/client.sock`, group `admin`, mode 0660. The engine creates the directory | `docs/client-mgmt-api.md` §2, `src/platform/posix/mgmt_listen.c:37-47,160` |
| Paths are BSD interface names (`en0`, `en7`) | README "Step 2" |
| The tunnel is always `utunN`, chosen by the kernel. A `tun_name` that is not `utunN` is ignored with a warning in the log on every connect | `src/platform/darwin/tun_utun.c:34-42,116-118` |
| Log `/var/log/mqvpn-client.log` (rotated at 1 MiB), early errors and `pfctl` output in `/var/log/mqvpn-client.stderr` | README, plist |
| Kill switch: pf anchor `com.apple/250.mqvpn`; DNS: `networksetup` per network service, with a backup under `/var/db` restored at the next start after a crash | `src/platform/darwin/killswitch.c`, `dns.c` head comments |
| Server certificates are checked against `/etc/ssl`; a private CA needs `pin` | README |

### 2.3 Windows

| Fact | Source [engine] |
|---|---|
| Windows 10 or 11, amd64 and arm64 (arm64 has software-only crypto) | `packaging/windows/README.txt` |
| Release artifact `mqvpn_<ver>_windows_<arch>.zip`: `mqvpn.exe`, `mqvpnctl.exe`, `xquic.dll`, `wintun.dll`, `desktop.conf`, licences. The four files must stay in one folder | README, `release.yml:538-589` |
| Service name must be `mqvpn`; command line `mqvpn.exe --service --config <desktop.conf>`; `--service` needs `--config` | README step 3, `src/platform/windows/platform_windows.c:1259`, `src/main.c:126,443` |
| The service reports `RUNNING` only once the management socket is open | `platform_windows.c:1227`; agreed 2026-12-06 |
| Recommended registration: automatic start, restart 5 s after a failure, at most twice a day | README step 3 |
| The install folder must be writable by administrators only (e.g. under `C:\Program Files`) | README step 1 |
| **Do not create `C:\ProgramData\mqvpn`.** The engine creates it with its own ACL; if it exists with another, the service fails to start with error 1053 and leaves no log | README step 1, `src/platform/windows/mgmt_listen.c:31-34,243-281` |
| Socket: AF_UNIX at `%ProgramData%\mqvpn\client.sock`. The directory allows SYSTEM and Administrators; the socket also allows the members of `SocketGroup` | `docs/client-mgmt-api.md` §2, `src/common/ipc/cmp_endpoint.c:21` |
| `SocketGroup` must be a local group of this computer; `desktop.conf` names `mqvpn`. A member must sign out and in again after being added | `src/platform/windows/mgmt_group.c`, README step 2 |
| A refused connect is `WSAEACCES` (10013); a missing socket file reports as connection refused | `client-mgmt-api.md` §2, `src/cli/ctl_sock_win.c:47-70` |
| The transport may become a named pipe in a later release; the messages will not change | `client-mgmt-api.md` §2 |
| Paths are adapter **FriendlyNames** ("Ethernet", "Wi-Fi", "イーサネット 3"), resolved with `ConvertInterfaceAliasToLuid`. `paths` is required: there is no default | `platform_windows.c:73-120,743` |
| In `session.connect`, `paths` and `tun_name` are UTF-8 and converted to the system code page; a name the code page cannot represent is refused (1002). CMP reports interface names in UTF-8 | `client-mgmt-api.md` §6.14 |
| The tunnel is a Wintun adapter named by `tun_name` | `src/platform/windows/tun_wintun.c:84-94` |
| A path counts as up when `OperStatus` is Up and the media is not disconnected | `src/platform/windows/net_mon.c:199-222` |
| Log `C:\ProgramData\mqvpn\logs\client.log`, readable by administrators only | README |
| The service runs as SYSTEM and checks certificates against the Local Computer stores | README |
| Kill switch: WFP filters in a dynamic session, removed by Windows if the process dies | `src/platform/windows/firewall.c` head comment |
| Stop behaviour measured on 2026-12-07: a stop request can be followed by up to ~34 ms of `RUNNING`; `STOP_PENDING` → `STOPPED` takes 0.3–2.5 s; a second stop during `STOP_PENDING` returns 1061 | agreed with mqvpn, not in the repo |

## 3. Connection

`service.rs` stays the only module that knows where the endpoint is.

**macOS — no change.** `endpoints()` already tries
`/var/run/mqvpn/client.sock` second, and `MQVPN_CLIENT_ENDPOINT` works. [gui]

**Windows.**

- Default endpoint: `%ProgramData%\mqvpn\client.sock`, with
  `C:\ProgramData` when the variable is unset — the engine's own rule.
- Open it with the `uds_windows` crate (`UnixStream` with `try_clone` and
  `shutdown`, so `open_at` keeps its shape). It is already in `Cargo.lock`
  at 1.2.1 as a dependency of `zbus`; it becomes a direct
  `cfg(windows)` dependency. [crate]
- Not the standard library: `std::os::windows::net::UnixStream` is still
  unstable (feature `windows_unix_domain_sockets`, tracking issue 150487).
  When it is stable, the crate can go.
- `open_error` stays: 10013 should arrive as `PermissionDenied`
  (`service-denied`) and a refused or missing socket as
  `service-unavailable`. This mapping is from reading, not from a run (§10).
- The named-pipe note in the protocol doc costs nothing now: `Transport`
  already separates opening from speaking.

`endpoints()` becomes per system; the `#[cfg(not(unix))]` stub and the
`#[cfg(all(test, unix))]` gate go away once Windows has a real `open_at`.

## 4. Service registration and installers

### 4.1 Where the engine files come from [new]

On Linux the deb depends on the `mqvpn` package. macOS and Windows have no
package manager to depend on, so the GUI build downloads the engine's
release archive and bundles it.

- A pin file in this repo names the engine version and the SHA-256 of each
  archive (`darwin_arm64`, `windows_amd64`, `windows_arm64`). The build
  script downloads, checks the hash, and unpacks into a folder that
  `tauri.conf.json` lists under `bundle.resources`. The engine's release
  also publishes `SHA256SUMS` and a provenance attestation
  for the archives (`release.yml`, job steps "Generate SHA256SUMS" and
  "Attest build provenance"), which the script can check with
  `gh attestation verify <file> --owner mp0rta`.
- Consequence: on these systems the GUI's installer owns the engine. An
  upgrade of the app replaces the engine and must restart the service, so
  **an upgrade drops a live tunnel**. The Linux rule "no restart on
  upgrade" cannot hold where the files are in use by the service.

### 4.2 macOS [new]

Tauri bundles `.app` and `.dmg`; it has no `.pkg` target [tauri]. Three
ways to get a root LaunchDaemon installed:

| Option | How | For | Against |
|---|---|---|---|
| **A. The app installs it on first run** (recommended) | The engine files sit in the bundle's resources. When the socket is missing, the app runs one script as root (`osascript … with administrator privileges`, the system password dialog) that copies them to a root-owned folder, writes the plist and bootstraps it | Works unsigned. Same shape as Linux's first-run polkit step. Meets the README's "root-owned folder" rule. The same script upgrades the engine | The app must also offer removal (below). One password prompt at first run and at each engine upgrade |
| B. `SMAppService.daemon` | The plist and the binary stay inside the `.app`; the app registers them; the user approves in System Settings | The system removes the daemon when the app is deleted; no script | Needs a Developer ID signature and notarization in practice, and macOS 13+. The daemon would run as root from a bundle the installing user can write, which the README forbids. Needs Objective-C glue |
| C. A `.pkg` built outside Tauri | `pkgbuild` with a postinstall script | Familiar installer | A second packaging pipeline beside Tauri's; removal is still manual |

Design for option A:

- Target folder: `/usr/local/libexec/mqvpn/` (the README's example), owner
  `root:wheel`, mode 755; holds `mqvpn` and `desktop.conf`.
- Plist: the engine's template with `@MQVPN_BIN@` and `@MQVPN_CONF_DIR@`
  replaced, at `/Library/LaunchDaemons/dev.mp0rta.mqvpn.client.plist`
  (`root:wheel`, 644), then `launchctl bootstrap system …`.
- If a daemon with that label is already loaded (installed by hand from the
  README), the script boots it out first and replaces it.
- Trigger: the first time in an app run that opening the socket fails with
  "not found" or "refused" **and** the plist is absent **and** the account
  is in group `admin`. If the plist is
  present, nothing is installed and `service-unavailable` shows as on Linux.
- Upgrade: after attach, the backend compares the hello's
  `endpoint_version` with the bundled engine's version; if the bundled one
  is newer, it runs the same script (boot out, copy, bootstrap). This must
  not happen while a session is live without the user agreeing, so Connect
  is refused while the prompt is open.
- Neither runs while `MQVPN_CLIENT_ENDPOINT` is set: the script replaces the
  system LaunchDaemon, not the service the app talks to then.
- Removal: dragging the app to the Trash leaves the daemon running. The
  bundle carries an uninstall script (boot out, delete the plist, the
  folder and the logs). How the user reaches it is a UI question (§9).
- First start without a signature: a downloaded unsigned app is blocked by
  Gatekeeper until the user allows it in System Settings. Signing is a
  project decision (§9), not a code change.

### 4.3 Windows [new]

Tauri's NSIS bundle with `installMode: "perMachine"` (administrator rights,
`C:\Program Files`) and an `installerHooks` file that defines
`NSIS_HOOK_PREINSTALL`, `NSIS_HOOK_POSTINSTALL`, `NSIS_HOOK_PREUNINSTALL`
and `NSIS_HOOK_POSTUNINSTALL`. [tauri]

- Engine files: `mqvpn.exe`, `xquic.dll`, `wintun.dll`, `desktop.conf`
  bundled as resources into one subfolder of the install folder. Under
  `C:\Program Files` that folder is writable by administrators only, as the
  README requires. `mqvpnctl.exe` goes with them; it is useful for support.
- `PREINSTALL` (an upgrade): if the service exists, stop it and **poll
  until `STOPPED`** before files are copied. Never trust the stop request's
  return value or the state read right after it (§2.3).
- `POSTINSTALL`:
  1. Create the local group `mqvpn` if it does not exist.
  2. Create the service, or update its binary path if it exists:
     name `mqvpn`, the README's command line, automatic start, the README's
     failure actions.
  3. Start it and poll until `RUNNING`.
  The hook never creates or touches `C:\ProgramData\mqvpn`.
- `PREUNINSTALL`: stop (poll until `STOPPED`) and delete the service.
  `C:\ProgramData\mqvpn` (the log) stays: an upgrade can run the old
  uninstaller without `/UPDATE`, so the hook cannot tell an upgrade from a
  removal. The group stays: other accounts may be members.
- A service `mqvpn` registered by hand from the README is adopted: step 2
  stops it first, then points it at the installed files.
- Found in review (Tauri 2.13 NSIS template): the pre-install and
  pre-uninstall hooks run before Tauri's "the app is running" prompt, so
  they repeat that check before stopping anything; the installer is a
  32-bit process, so hooks start the 64-bit PowerShell through `Sysnative`
  and the script avoids the local-accounts cmdlets; the folder page lets an
  administrator install outside Program Files, which the script refuses
  because the service runs as SYSTEM from that folder.
- WebView2: Tauri's installer downloads the runtime when it is missing
  (the default). [tauri]
- Without a code signature Windows SmartScreen warns on the installer
  (§9).

The app never starts or stops the service, as on Linux: an account without
administrator rights could not, and the service restarts itself after a
failure.

## 5. Permission

### 5.1 macOS

`SocketGroup = admin`: every administrator account can use the app at
once, with no step and no sign-out. `join_group()` stays a no-op.

A standard account gets `service-denied`, and nothing the app can do fixes
it short of making the account an administrator. The current message for
`service-denied` speaks of the `mqvpn` group and signing out, which is
wrong here. Proposal [new]: on macOS the message reads "Only administrator
accounts can use mqvpn on this Mac."

Why macOS uses `admin` and the others a dedicated group (mqvpn's decision,
2026-12-06): the management socket is for people trusted like the
machine's owner. On a personal Mac the everyday account is a member of
`admin`, so the existing group already means that and nothing has to be
created. Linux has no common group that means "owner", so it uses a group
of its own, like docker or wireshark. On Windows a member of
Administrators does not connect as one from an app that is not elevated,
and opening the socket to interactive users would let standard and remote
users change where traffic goes; hence the local group `mqvpn`. A
dedicated group on macOS is therefore not planned.

### 5.2 Windows

Same flow as Linux, in `service.rs` behind the same `join_group()`:

1. Opening the socket is refused (`service-denied`).
2. If the account is already a member of the local group `mqvpn`, only the
   sign-in session is stale: do nothing; the existing message asks the user
   to sign out and in.
3. Otherwise run one elevated command (UAC prompt) that adds the account to
   the group. The account is identified by its SID, read **before**
   elevation, because the prompt may be answered with another
   administrator's credentials.
4. `service-denied` stays up until the user signs in again. The existing
   message fits Windows unchanged.

Proposal [new]: only the app adds users, not the installer. One code path
serves the installing user and every other account on the machine, and it
is the Linux pattern. This departs from the 2026-12-06 note "the installer
records the pre-elevation user's SID"; doing both is possible and saves the
installing user one prompt (§9).

Limit [engine]: where a policy removed "Bypass traverse checking", group
members are refused too and only administrators can connect. The GUI
cannot tell this from a stale session; it is a line for the README.

### 5.3 The management socket's own rules, checked against this design

The engine enforces these when it opens the socket. Each was read in the
code at `a544dd02` and compared with §4 and §5. All hold; none changes the
design.

| Rule [engine] | Source | This design |
|---|---|---|
| macOS: the socket's folder must be owned by root (or the engine's user) and not writable by group or others, or the socket is not created and a persistent client exits | `src/platform/posix/mgmt_listen.c:91-117` | The engine creates `/var/run/mqvpn` itself as root with mode 755 (`:37-47`), also after a reboot empties `/var/run`. The install script never creates it |
| macOS: the socket gets group `SocketGroup` and mode 0660; an unknown group only logs a warning and leaves the engine's own group | `mgmt_listen.c:257-273` | `admin` exists on every Mac. An administrator account's processes carry it without a new sign-in |
| Windows: `%ProgramData%\mqvpn` must be absent, or owned by SYSTEM or Administrators with only full-control entries for those two; a junction is refused | `src/platform/windows/mgmt_listen.c:203-283` | The installer and the app never create or change it. The uninstaller may delete it; the engine makes it anew |
| Windows: `SocketGroup` must resolve, **when the service starts**, to a local group whose domain is this computer's name. Otherwise the socket stays administrators-only with one warning in a log only administrators can read | `mgmt_listen.c:70-106,466-478`, `mgmt_group.c` | The installer creates the local group before it starts the service, and restarts a service it adopts (§4.3). Adding members later needs no restart: the socket names the group, not its members |
| Windows: a member needs write access on the socket (granted to the group) and passes the folder by "Bypass traverse checking" | `mgmt_listen.c:34`, `docs/client-mgmt-api.md` §2 | `uds_windows` only calls `connect`, as `mqvpnctl` does (`src/cli/ctl_sock_win.c`) |
| Every connection has the role `user`, and every method is open to it. There is no check of who the peer is beyond the socket's permission | `src/platform/common/mgmt_runtime.c:66`, `client-mgmt-api.md` §2 | Nothing to do. Who may connect is decided only by group membership, which an administrator grants (§5.2) or already holds (§5.1) |

Two consequences worth stating:

- **Windows administrators need the group too.** The app runs without
  elevation, and such a token does not carry the Administrators group for
  access checks, so the socket's Administrators entry does not apply. The
  installing administrator therefore also goes through §5.2 once (a consent
  prompt, then signing out and in). An installer-side add would not save
  the sign-out.
- The engine's guide says to give control "only to people you would let
  change this computer's network settings"
  (`website/guide/desktop-service.md`). This design keeps that: no account
  gains access without an administrator approving it.

Not covered: a Windows domain controller has no local groups, and a local
user already named `mqvpn` blocks creating the group. Both leave the socket
administrators-only. Out of scope.

## 6. Interface list

`netif::list_interfaces` gets one implementation per system behind the same
return type (`Vec<NetInterface>`); `session.rs` stops passing
`/sys/class/net` on the other two. The Linux code does not change.

The rules the two new implementations must keep, taken from the Linux one
[gui] and the contract (§3, §3.1):

| Field | macOS | Windows |
|---|---|---|
| `ifname` (join key, sent in `paths`, matched against CMP `interface`) | BSD name, `en0` | **FriendlyName**, `Wi-Fi`, `イーサネット 3` |
| which interfaces | physical only: Wi-Fi, Ethernet (USB and Thunderbolt adapters, iPhone USB tethering), cellular. Not `utun*`, bridges, `awdl`, loopback | physical only: not Wintun, Hyper-V, loopback, other VPN adapters |
| `kind` | from the interface type | from `IfType`: 71 → wifi, 243/244 → cellular, 6 → ethernet |
| `displayName` | "Wi-Fi" / "Ethernet" / "Cellular" by kind, as on Linux | same |
| `networkName` | `null`, as on Linux (reading the SSID needs the Location permission on macOS) | `null` |
| `up` | link up and running | `OperStatus` Up and media not disconnected — the engine's own test (§2.3) |

How to read the OS list [new]. Two candidates:

- **`netdev` crate** (recommended, pending the check in §10). One API for
  both systems: `name` (BSD name on macOS, a GUID on Windows),
  `friendly_name` (the adapter's configured name on Windows, the display
  name on macOS), `if_type`, `oper_state`, `is_physical()`. [crate, 0.39]
  One dependency replaces two hand-written FFI modules.
- Direct OS calls: `GetAdaptersAddresses` + `GetIfEntry2` through the
  `windows` crate (already in the tree through Tauri), and
  SystemConfiguration + `getifaddrs` on macOS. More code, but no reliance
  on how a third-party crate classifies "physical".

Windows details:

- The FriendlyName is user-editable. Renaming an adapter orphans its
  stored `pathRoles` entry (it reads as a new interface with the default
  role `use`), and during a session the engine drops the path because the
  alias no longer resolves. Accepted: the engine has the same key.
- A FriendlyName the system code page cannot represent makes
  `session.connect` fail with 1002, which the GUI shows as
  `invalid-settings` with the engine's message as detail. Rare (a name in a
  script foreign to the system locale). No GUI handling proposed.
- The clash rule (two interfaces with one display name show their `ifname`)
  already gives sensible rows: "Ethernet" and "Ethernet 3".

Both systems: the scan runs every 500 ms while a session is live or the
window shows (§9.1 of the contract). The chosen API must be cheap enough
for that; `netdev` reads the full adapter table each call, so measure it
(§10) and, if needed, cache the type and name per interface and refresh
only the up state.

## 7. Traffic and rates

No work. Rates, totals, per-path share, latency and loss all come from
`status.get` (contract §9.6); `counters.rs` reads no OS counter. Both
platform providers fill the same per-path and session counters (§2.1).

## 8. Tray, window and the rest of the app

**Tray.** The view logic already covers all three systems: the title for
macOS and Linux, the 127-character hover text for Windows (`tray.rs`,
`TOOLTIP_MAX`), `host_present()` true off Linux, and the GTK menu
workaround behind `cfg!(target_os = "linux")`. [gui] Tauri confirms:
`set_title` is unsupported on Windows, `set_tooltip` is unsupported on
Linux. [tauri] The icons carry a dark halo, so they read on light and dark
menu bars and taskbars. Remaining work:

- **Windows, left click** [new]: Tauri shows the menu on left click by
  default (`show_menu_on_left_click`, supported on Windows and macOS).
  Windows users expect a left click to open the window. Proposal: on
  Windows set it to `false` and show the window on a left click; the menu
  stays on the right click. macOS keeps the menu on click.
- **macOS, Dock icon**: with the window hidden to the menu bar, a click on
  the Dock icon must show it again. This needs a handler for the app's
  reopen event (§10: confirm the event's name in Tauri 2.13 before coding).
- **"Show speed in menu bar" on Windows** [new]: Windows has no text
  beside the icon, so the toggle does nothing there. Hiding the row needs
  the frontend to know the system, which the contract does not provide
  today (§9).

**Settings file.** `settings.rs` builds the path from `XDG_CONFIG_HOME`
and uses `std::os::unix` for the 0600 mode, so it does not compile on
Windows. Proposal: take the folder from the `dirs` crate (7.0 is already in
the tree through Tauri): `~/.config` on Linux (unchanged),
`%APPDATA%` on Windows (what contract §8 already says),
`~/Library/Application Support` on macOS [new]. The mode call stays for
Unix; on Windows the profile folder's ACL already keeps other users out.

**Generated config.** `tun_name: "mqvpn-desktop"` exists to stay clear of
the `mqvpn-client@` units on Linux. On Windows it names the Wintun adapter
and is harmless. On macOS the kernel ignores it and the engine logs a
warning on every connect. Leaving the key out does not help: the engine
then uses its default `mqvpn0`, which warns the same way. Send the same
config everywhere.

**Other Linux-only code** needs nothing: the NVIDIA/WebKitGTK guard in
`lib.rs` and the `gio` dependency are already behind `target_os = "linux"`.
The single-instance plugin supports all three systems.

**Build.** Tauri cannot cross-build these bundles from Linux; each needs
its own system. The repo has no CI today. Targets:
`aarch64-apple-darwin` (the engine has no Intel build),
`x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc`. `tauri.conf.json`
gains `dmg` and `nsis` beside `deb`; the icon set (`icon.icns`,
`icon.ico`) is already there.

**Contract changes** (`docs/ipc/gui-backend-api.md`), to make in the same
change as the code:

- §8: the settings path on macOS.
- §9.1: the endpoint per system.
- §9.2 step 0: the Windows group step; macOS has none and installs the
  service instead.
- §3: `ifname` is the FriendlyName on Windows; `up` per system.
- §7: the `service-denied` message on macOS, if §5.1 is accepted.

## 9. Decisions needed

Each has a recommendation; none is settled.

1. **macOS service install**: A (first-run script, recommended), B
   (`SMAppService`) or C (`.pkg`) — §4.2.
2. **Code signing**: ship unsigned at first (Gatekeeper and SmartScreen
   warnings, documented in the README), or get an Apple Developer ID and a
   Windows certificate first. Option B above depends on this.
3. **macOS standard accounts**: administrators only with a macOS-specific
   message (recommended), or ask mqvpn for a dedicated socket group — §5.1.
4. **Windows group membership**: the app adds users (recommended), the
   installer does, or both — §5.2.
5. **Upgrade drops the tunnel** on macOS and Windows — §4.1. Accept, or
   make the upgrade wait for a disconnect.
6. **macOS removal**: where the user finds "remove the service": a row in
   Settings (new UI and copy, which the design handoff does not have) or a
   documented script only.
7. **Windows tray left click** opens the window — §8.
8. **"Show speed in menu bar" on Windows**: leave the dead toggle, or add
   the system to `Snapshot.backend` and hide the row — §8.
9. **Interface enumeration**: `netdev` (recommended if §10 passes) or
   direct OS calls — §6.
10. **CI**: GitHub Actions runners for the three targets, or builds on
    your own machines.

## 10. Not verified

Read from code and docs only; each needs a real machine before the code
that relies on it is called done.

- `uds_windows` against the engine's socket: connect, the ACL refusal
  arriving as `PermissionDenied`, and `shutdown` unblocking a blocked read
  (the `abort` contract in `service.rs`).
- `netdev` on both systems: that `is_physical()` and `if_type` classify
  USB Ethernet, iPhone tethering, Thunderbolt, Wintun and Hyper-V adapters
  as §6 requires, that `friendly_name` equals what
  `ConvertInterfaceAliasToLuid` accepts, and the cost of one call.
- The name of Tauri's macOS reopen event and the NSIS variable that tells
  an upgrade from a fresh install inside the hooks: neither was in the docs
  fetched.
- `osascript … with administrator privileges` from an unsigned Tauri app
  on current macOS, and the Gatekeeper path for an unsigned `.dmg`.
- The engine's minimum macOS version: not stated in its docs (the kill
  switch was verified on macOS 26.5).
- Whether the engine's `v0.22.0` archives match what `main` builds today.

## 11. Suggested order

1. **Windows compiles and connects**: `service.rs` endpoint and
   `uds_windows`, `settings.rs` path, against a service installed by hand
   from the engine's README. Proves §3 and the first item of §10.
2. **Interface list** on both systems (§6). After this the app is usable
   on a machine where the service was set up by hand.
3. **macOS**: Dock reopen, the first-run install script.
4. **Windows**: NSIS hooks, the group step, tray left click.
5. Engine pin and download script, bundle targets, CI.
6. Contract and README updates with each step.

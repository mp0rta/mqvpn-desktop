# mqvpn-desktop

Desktop app for [mqvpn](https://github.com/mp0rta/mqvpn), a VPN that combines
several internet connections (Wi-Fi, cellular, Ethernet) into one for more
bandwidth and seamless failover.

- Set up by pasting the `mqvpn://` link your server prints
- Choose per connection: **Use**, **Backup** or **Off**
- Live throughput and per-path status, in the window and in the tray
- Kill switch, DNS, scheduler and the other client settings

Runs on Debian/Ubuntu. For macOS and Windows see [macOS and Windows](#macos-and-windows).

## Install

There are no prebuilt packages yet. [Build the deb](#build), download the
`mqvpn` deb (0.22.0 or later) from the
[mqvpn releases](https://github.com/mp0rta/mqvpn/releases/latest), and install
both:

```sh
sudo apt install ./mqvpn_<version>_amd64.deb ./mqvpn-desktop_<version>_amd64.deb
```

At first start the app asks to add you to the `mqvpn` group. Sign out and back
in afterwards.

You also need an mqvpn server; see the
[mqvpn README](https://github.com/mp0rta/mqvpn#server).

## How it works

The app runs as an ordinary user. The VPN itself runs in
`mqvpn-desktop.service`, which ships in the `mqvpn` package, and the app
controls it through the service's management socket. That socket is open to the
`mqvpn` group only. Installing the app enables and starts the service; removing
the app stops it. See mqvpn's
[desktop service guide](https://github.com/mp0rta/mqvpn/blob/main/website/guide/desktop-service.md).

## Build

Needs Node.js, Rust and the
[Tauri prerequisites](https://tauri.app/start/prerequisites/).

```sh
npm install
npm run tauri build   # src-tauri/target/release/bundle/deb/mqvpn-desktop_<version>_<arch>.deb
```

## Develop

```sh
npm run tauri dev     # the app, against the real service
npm run dev           # UI only, in a browser at :5173, with simulated data
npm run build         # type check + production frontend build
npm test              # frontend tests
cargo test --manifest-path src-tauri/Cargo.toml   # backend tests
```

`npm run tauri dev` needs a running `mqvpn-desktop.service` and your user in the
`mqvpn` group. `MQVPN_CLIENT_ENDPOINT` overrides the socket path.

In dev builds, URL query parameters preset the UI state, for example
`http://localhost:5173/?setup=done&conn=on&screen=paths&theme=dark`. The full
list is in `applyDevPreset` in `src/store.svelte.ts`.

## Layout

| Path | Contents |
|---|---|
| `src/` | Svelte 5 frontend |
| `src-tauri/` | Rust backend: talks to the service, feeds the UI and the tray |
| `docs/ipc/` | The frontend–backend contract and the service's control API |
| `design-mock/` | Design handoff: spec, UI copy, tokens, reference mock |

## macOS and Windows

Checked on hardware, on a few machines only:

- **Windows** (10 and 11, x64): install and service, group access after
  signing in again, connect with a pasted link, two paths (Wi-Fi and USB
  tether, adapter names in Japanese), routes, DNS, IPv6, failover on unplug,
  path re-add, automatic reconnect, reorder, TCP boost, disconnect cleanup.
  With engine 0.23.0: the kill switch blocks traffic while the engine
  reconnects. Not checked: arm64, the tray menu, leftovers after Quit, a
  session with one path that drops and returns, a move to another network
  while reconnecting, IPv6-only networks.
- **macOS** (26, Apple silicon): service, connect, routes, DNS, kill switch
  rules (kept across a reconnect after sleep), two paths (Wi-Fi and USB
  tether), failover and re-add, disconnect cleanup, Quit. Not checked: a
  first install of the service, IPv6 (the network had none), whether packets
  are dropped while reconnecting.

Reorder needs the server on the same engine release as the client.

Unlike the deb, these bundles carry the mqvpn engine themselves (the version
pinned in `scripts/engine-pin`). The `bundle` job of `.github/workflows/build.yml`
runs on tags `v*`, on a manual run, or on a push whose head commit message
contains `[bundle]`, and uploads them: a `.dmg` for macOS on Apple silicon, NSIS
installers (`.exe`) for Windows x64 and arm64, and the Linux deb. The macOS app
is ad-hoc signed (no Developer ID, not notarized); the Windows installers are
not code-signed.

### macOS

Apple silicon only, macOS 15 or later.

1. Open the `.dmg` and drag the app to `/Applications`.
2. Not notarized: the first open is blocked. Go to System Settings →
   Privacy & Security and click Open Anyway.
3. At the first start the app shows "mqvpn needs to install its background
   service." and asks for an administrator password. This installs the engine
   to `/usr/local/libexec/mqvpn` and a LaunchDaemon
   (`/Library/LaunchDaemons/dev.mp0rta.mqvpn.client.plist`).

Only administrator accounts can use the app: the service's socket is open to
group `admin`. A standard account is not asked to install the service, and
once it is installed sees "Only administrator accounts can use mqvpn on this
Mac."

Upgrade: when the new app carries a newer engine than the one installed, it
asks for the password again to replace the service. It checks each time the
app attaches to the service (normally once, at app start): if a connection is
up at that moment, nothing is asked then, and a refused prompt is not repeated
in that run. While the prompt is open, Connect is refused.

Engine log: `/var/log/mqvpn-client.log`, early errors in
`/var/log/mqvpn-client.stderr`; reading them needs administrator rights.

Remove: deleting the app leaves the service running. First run

```sh
sudo "/Applications/mqvpn-desktop.app/Contents/Resources/engine/uninstall-service.sh"
```

which stops the service and removes its files and logs, then delete the app.

### Windows

Windows 10 or 11, x64 or arm64.

1. Run the installer. Unsigned build: SmartScreen warns; click More info →
   Run anyway. It installs for all users and must go under Program Files;
   it creates the local group `mqvpn` and registers and starts the service
   `mqvpn`.
2. At the first start the app asks, through a UAC prompt, to add your account
   to group `mqvpn` (the service's socket is open to that group). Administrator
   accounts need this too: the app runs without elevation. Sign out and back
   in after it. If you decline, it asks again at the next start.

Upgrade: the installer stops the service before it replaces the engine, so a
live connection drops.

Wi-Fi next to a wired connection: while a wired adapter (Ethernet, USB
tethering) has internet access, Windows may disconnect Wi-Fi when little
traffic flows over it. mqvpn keeps the session on the remaining path and
takes Wi-Fi back when it returns. This is Windows' policy "Minimize the
number of simultaneous connections to the Internet or a Windows Domain"
(`fMinimizeConnections`); the installer does not change it.

Engine log: `C:\ProgramData\mqvpn\logs\client.log`; reading it needs
administrator rights.

Remove: run the uninstaller. It stops and deletes the
service. It leaves the engine's log folder `C:\ProgramData\mqvpn`, which an
administrator can delete, and the group `mqvpn`.

### Build the bundles

On the target system (Windows needs a POSIX shell such as Git Bash, plus
`curl`):

```sh
sh scripts/fetch-engine.sh darwin_arm64    # or windows_amd64, windows_arm64
npm run tauri build -- --config src-tauri/bundle.macos.conf.json    # or bundle.windows.conf.json
```

`fetch-engine.sh` downloads the pinned engine release, checks its SHA-256 and
unpacks it into `src-tauri/engine/`.

## License

[Apache-2.0](LICENSE), the same as mqvpn.

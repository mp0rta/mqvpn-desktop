# mqvpn-desktop

Cross-platform desktop GUI client for [mqvpn](https://github.com/mp0rta/mqvpn) (MASQUE over Multipath QUIC), built with **Tauri v2 + Svelte 5 + TypeScript (Vite)**.

Current status: all five screens (Setup assistant, Home, Paths, Stats, Settings) with light/dark themes drive mqvpn's resident service over its management socket, with a system tray. Linux ships as a deb; the macOS and Windows builds are not yet verified on hardware. `npm run dev` runs the UI alone on a simulated connection.

Design source: `design-mock/design_handoff_mqvpn_gui/` (hi-fi HTML mock, spec README, reference screenshots). The UI is a pixel-faithful port of that mock.

## Develop

```sh
npm install
npm run tauri dev    # run the desktop app (384×700 fixed window)
npm run dev          # frontend only, in a browser at :5173
npm run build        # svelte-check + production frontend build
npm run tauri build  # package the app
```

Note: if `npm run dev` dies with `ENOSPC` (inotify watcher limit), either raise
`fs.inotify.max_user_watches` or use a watch-free static serve:
`NODE_ENV=development npx vite build --mode development --outDir dist-dev && npx vite preview --outDir dist-dev`.

The real backend needs a running `mqvpn-desktop.service` (from an mqvpn build whose `system.hello`
carries `instance_id`) and the user in group `mqvpn`, set up as in mqvpn's
`website/guide/desktop-service.md`. `MQVPN_CLIENT_ENDPOINT` overrides the management socket path.
`npm run dev` is the browser mock; `npm run tauri dev` runs the real backend.

### Dev-only state presets

In dev builds, URL query params preset app state (handy for screenshots/manual testing):
`?setup=done&conn=on&screen=paths|stats|settings&adv=1&drop=1&theme=dark|light&ob=1|2`
e.g. `http://localhost:5173/?setup=done&conn=on&screen=paths&drop=1`

The "Demo: simulate a Wi‑Fi drop" button on the Paths screen is also dev-build only.

## Package (Debian/Ubuntu)

`npx tauri build` → `src-tauri/target/release/bundle/deb/mqvpn-desktop_<version>_amd64.deb`.
The package is `mqvpn-desktop` (the menu entry stays "mqvpn"); it depends on the
`mqvpn` package, which ships the engine and `mqvpn-desktop.service`. Installing
enables and starts that service; removing disables and stops it (an upgrade
leaves it running). Install both in one go:
`sudo apt install ./mqvpn_<v>_amd64.deb ./mqvpn-desktop_<v>_amd64.deb`.

At the first start the app asks, through polkit, to add you to group `mqvpn`
(the service's socket is open to that group only); sign out and back in after it.

## macOS and Windows

Not yet verified on hardware: the macOS and Windows builds are only built and
unit-tested on CI.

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

Wi-Fi next to a wired connection: by default Windows disconnects Wi-Fi a few
seconds after a wired adapter (Ethernet, USB tethering) has internet access,
so only the wired path stays. mqvpn keeps the session on the remaining path.
To use both, an administrator has to turn off the Windows policy "Minimize
the number of simultaneous connections to the Internet or a Windows Domain"
(`fMinimizeConnections` = 0); the installer does not change it.

Engine log: `C:\ProgramData\mqvpn\logs\client.log`; reading it needs
administrator rights.

Remove: run the uninstaller. It stops and deletes the
service. It leaves the engine's log folder `C:\ProgramData\mqvpn`, which an
administrator can delete, and the group `mqvpn`.

### Build the bundles

On the target system (Windows needs a POSIX shell such as Git Bash, plus
`curl` and `unzip`):

```sh
sh scripts/fetch-engine.sh darwin_arm64    # or windows_amd64, windows_arm64
npm run tauri build -- --config src-tauri/bundle.macos.conf.json    # or bundle.windows.conf.json
```

`fetch-engine.sh` downloads the pinned engine release, checks its SHA-256 and
unpacks it into `src-tauri/engine/`.

## Structure

- `src/` — Svelte 5 frontend (runes)
  - `store.svelte.ts` — app state machine (mirror of the mock; M2 replaces the simulation with Tauri events `conn-state` / `path-update` / `stats-tick`)
  - `derive.ts` — presentation logic (path status, chart geometry, formatting)
  - `App.svelte`, `screens/` — app shell; Setup, Home, Paths, Stats, Settings
  - `components/`, `icons.ts`, `theme.css` — shared UI + design tokens
- `src-tauri/` — Rust backend: the service link, settings and tray (fixed 384×700 window, not resizable)

## Roadmap

- **M2**: drive mqvpn's resident `mqvpn-desktop.service` over its management socket — config generation, service state → Tauri events
- **M3**: per-path rates from OS interface counters, system tray, auto-reconnect
- **M4**: privileged daemon (Speedify-style), packaging: deb, dmg, NSIS installer (`.exe`)

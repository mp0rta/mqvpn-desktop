# mqvpn-desktop

Cross-platform desktop GUI client for [mqvpn](https://github.com/mp0rta/mqvpn) (MASQUE over Multipath QUIC), built with **Tauri v2 + Svelte 5 + TypeScript (Vite)**.

Current status: **M1 — UI mock**. All five screens (Setup assistant, Home, Paths, Stats, Settings) with light/dark themes, driven by a dummy state machine that demos the connect sequence and Wi‑Fi failover. No real VPN traffic yet.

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

## Structure

- `src/` — Svelte 5 frontend (runes)
  - `store.svelte.ts` — app state machine (mirror of the mock; M2 replaces the simulation with Tauri events `conn-state` / `path-update` / `stats-tick`)
  - `derive.ts` — presentation logic (path status, chart geometry, formatting)
  - `App.svelte`, `screens/` — app shell; Setup, Home, Paths, Stats, Settings
  - `components/`, `icons.ts`, `theme.css` — shared UI + design tokens
- `src-tauri/` — Rust backend (M1: window shell only; fixed 384×700, not resizable)

## Roadmap

- **M2**: drive mqvpn's resident `mqvpn-desktop.service` over its management socket — config generation, service state → Tauri events
- **M3**: per-path rates from OS interface counters, system tray, auto-reconnect
- **M4**: privileged daemon (Speedify-style), deb/msi/dmg packaging

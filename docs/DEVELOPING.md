# Developing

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

### macOS and Windows bundles

Unlike the deb, these bundles carry the mqvpn engine themselves (the version
pinned in `scripts/engine-pin`). The `bundle` job of `.github/workflows/build.yml`
runs on tags `v*`, on a manual run, or on a push whose head commit message
contains `[bundle]`, and uploads them: a `.dmg` for macOS on Apple silicon, NSIS
installers (`.exe`) for Windows x64 and arm64, and the Linux deb. The macOS app
is ad-hoc signed (no Developer ID, not notarized); the Windows installers are
not code-signed.

On the target system (Windows needs a POSIX shell such as Git Bash, plus
`curl`):

```sh
sh scripts/fetch-engine.sh darwin_arm64    # or windows_amd64, windows_arm64
npm run tauri build -- --config src-tauri/bundle.macos.conf.json    # or bundle.windows.conf.json
```

`fetch-engine.sh` downloads the pinned engine release, checks its SHA-256 and
unpacks it into `src-tauri/engine/`.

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

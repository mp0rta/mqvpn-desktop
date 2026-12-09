# mqvpn-desktop

Desktop app for [mqvpn](https://github.com/mp0rta/mqvpn), a VPN that combines
several internet connections (Wi-Fi, cellular, Ethernet) into one for more
bandwidth and seamless failover.

- Set up by pasting the `mqvpn://` link your server prints
- Choose per connection: **Use**, **Backup** or **Off**
- Live throughput and per-path status, in the window and in the tray
- Kill switch, DNS, scheduler and the other client settings

Runs on Debian/Ubuntu. Windows and macOS are not supported yet.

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

## License

[Apache-2.0](LICENSE), the same as mqvpn.

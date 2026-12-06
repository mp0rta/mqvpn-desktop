# mqvpn-desktop — GUI ⇄ Backend API Specification (v1, rev10)

Status: **draft for review** · Target: M2 (sidecar integration)
Companion document: [`mqvpn-client-control-api.md`](./mqvpn-client-control-api.md)
(the upstream mqvpn client-mode control IPC this backend consumes from Phase B).

<details><summary>Revision changelog — remove at merge</summary>

rev9 → rev10 (mqvpn #584, resident service, 2026-12-07):
- §5, §9.2: with the resident service (mqvpn #584) the GUI cannot read the
  client's stderr or its log (both readable by administrators only), so
  `engine-message` comes from the CMP event log: `warning`/`error` events and
  the two `multipath.redundant_*` events (§9.2.1). Fewer messages than the
  Phase A log bridge: library and xquic diagnostics are not in the event log.
- §8, §9.1.4: the TUN device is `mqvpn-desktop`, not mqvpn's default
  `mqvpn0`, which `mqvpn-client@` units use; the two cannot both run with the
  same name.
- §8: `save_settings` refuses a `dns` that is not an IPv4 or IPv6 address
  literal (mqvpn refuses host names and zoned addresses with 1002).

rev8 → rev9 (tray, 2026-12-04):
- `AppSettings.traySpeed: boolean` (default `true`): the tray shows ↓↑ Mbps
  beside its icon. Read by the backend's tray only; not in the mqvpn config
  (§8). Unlike the connection settings, the GUI lets it change while
  connected.
- `PathSnapshot.wasActive`: the backend owns the "carried traffic this
  session" fact (the degraded rule, window dot and tray alike); the GUI no
  longer derives it from the event history it happened to see.
- §3.1: an interface that vanishes mid-session while mqvpn still reports
  its path stays in `interfaces` with `up: false` (USB adapter unplug).

rev7 → rev8 (mqvpn v0.18.0, 2026-10-20):
- **Grounding**: the pin is mqvpn `main` after v0.18.0 with the interface
  name in the path line merged (#411); no branch merge any more.
- §8: generated config sets `cc` — `bbr` with redundant mode, else `bbr2`
  (mqvpn's recommendation with redundant mode; its Android app does the
  same).
- §8: the server key is `AllowClientScheduler = true` (rev6/rev7 said `on`,
  which mqvpn reads as false).
- §9.1.3: the client library's own lines carry `[conn:<N>] ` after `[lib] `
  (rev7 missed it, so the scheduler, redundant and TLS lines never matched).
- §9.1.2: the helper starts mqvpn with SIGPIPE ignored, and its sweep reads
  the comment as `iptables -S` prints it, in quotes. Before this, a backend
  crash left the kill switch's DROP rules behind: the internet stayed cut
  until the next connect.

rev6 → rev7 (settings lock, server scheduler, engine messages; 2026-10-19):
- **Settings are read-only while a session is live** (Android parity). This is
  a UI rule: `connecting`/`on`/`reconnecting` disables every Settings control
  and the Use/Off control. The backend does not reject `save_settings` /
  `set_path_role` while live (they still only take effect at the next
  connect, §4), so the lock is not a security boundary.
- **Server scheduler status**: new event `server-scheduler` and
  `Snapshot.serverScheduler` (`SchedulerStatus { requested, server }`), fed by
  the two `[lib] server scheduler…` log lines (§9.1.3). The UI warns when the
  server did not apply the requested scheduler and shows "✓ applied by the
  server" when it did (§10).
- **Engine messages**: new event `engine-message` and `Snapshot.messages`
  (`EngineMessage[]`, oldest first, last 200): every mqvpn `[WRN]`/`[ERR]`
  line (and bare `error: …` line) plus the two redundant-mode INF notices, so
  nothing mqvpn says is dropped. `notify` says whether the UI may raise a
  banner for it (false for xquic's own diagnostics and for lines that already
  drive state); `code` marks the two redundant notices.
- §8: scheduler row no longer says "no GUI surface for it yet".
- Fix round 1 (same day):
  - Banner slot: the generic engine banners and the two scheduler banners
    **auto-dismiss after 8 s**, so one warning (e.g. the `--insecure` notice
    printed on every connect) cannot hold the slot for the whole session. A
    generic **error** may replace a generic warning or a scheduler banner;
    nothing generic replaces any other banner (failover, reconnect, TLS,
    redundant, a generic error). The persistent record is the Settings
    "applied / not applied by the server" note and the Engine messages list.
  - `notify` is also `false` for a line that already drives state (the TLS
    rejection), so it no longer raises a generic banner next to its own
    `tls-failed` one. The line stays in the list.
  - Bare `error: …` lines (mqvpn's argument/startup errors, printed without
    timestamp or level tag) are engine messages: level `error`, `notify`
    `true`, `text` = the whole line.
  - The mismatch banner names the chosen mode as "Redundant" when
    `settings.redundant` is true (it requests `minrtt`; settings are locked
    during a session, so the current value is the one used at connect).

rev5 → rev6 (M2 sidecar decisions, 2026-10-18; spec `docs/superpowers/specs/2026-10-15-m2-sidecar-design.md`):
- **Grounding corrected**: the bundled mqvpn is the commit in
  `scripts/mqvpn-pin` — mqvpn branch `feat/path-line-iface` merged with
  `main` (post-v0.17.0; includes redundant mode #388 and scheduler
  negotiation). rev5's claim that v0.17.0 negotiates the scheduler was wrong:
  `request_server_scheduler` / `AllowClientScheduler` landed after the tag.
- **Backup role removed** (D8): `PathRole = 'use' | 'off'`; a stored/incoming
  `backup` loads as `use`. `pathRoles` defaults to `use` for every kind (no
  cellular→backup default). §11 row 5 (backup ∧ active → "Standby") removed
  and rows renumbered; an engine-reported `standby` still renders "Standby".
  [GAP-2] (per-path roles in config) dropped. Phase C `set_path_role` stays
  as future work with `use`/`off` only.
- **Redundant mode** (D1): `AppSettings.redundant: boolean` (default
  `false`); `scheduler` narrows to `'wlb' | 'minrtt'` (a stored `backup_fec`
  loads as `wlb`). Config always emits `"redundant"` (§8).
- §8: generated config also sets `tun_name: "mqvpn0"` and
  `log_level: "info"`; GUI-only state (theme, setupDone) stays in the
  frontend's localStorage because no §4 command carries it; the server must
  allow client scheduler choice for it to affect downloads.
- §7: close reason "connection closed" maps to `unreachable` (not `engine`):
  libmqvpn never emits `MQVPN_ERR_TIMEOUT`, so ordinary loss of the server
  arrives as "connection closed".
- §9.1.3: path line is `path <handle> (<iface>) -> <status_label>` (U1, D6);
  the join is by interface name, the handle-order fallback is dropped, and
  lines with iface `?` are ignored.
- §9.1.4: tunnel-wide rates and totals come from the TUN device counters
  (`mqvpn0`); per-path rates split that total by each NIC's share of the
  `paths`-member NIC counters, so the per-path values always sum to the total.
- §10: title dot degraded = a `use` path that was active this session and is
  no longer active (interface down or status not active); failover banner
  copy = the D7 templates, and no banner when no path remains (the reconnect
  banner takes over).

rev4 → rev5 (re-grounded on mqvpn main, v0.17.0, 2026-10-14):
- Grounding bumped to v0.17.0 / callback ABI 3; the four parsed log lines
  re-verified byte-identical on main.
- §8: generated config sets `request_server_scheduler: true` so the user's
  scheduler choice actually reaches a v0.17.0 server; note that the server
  may decline (`AllowClientScheduler` off) and where the effective value is
  readable.

rev3 → rev4 (review round 3):
- **Handle↔ifname join corrected**: handles are a monotonic counter, never
  reused — a drop→re-add recovery breaks config-order mapping exactly in the
  failover scenario. The upstream ask now includes carrying the interface
  name in the path status line; until then, recovered paths are honestly
  unattributed in Phase A (§9.1.3).
- Path status line: `unknown` label tolerated (§9.1.3); `other` interface
  kind defaults to `use` (§8); stale-rule sweep actor corrected to the
  helper (§9.1.2); Phase C re-enable cost single-homed in companion §5.6.

rev2 → rev3 (review round 2):
- **Phase B sourcing fixed**: the stderr log stream stays authoritative for
  `conn-state` transitions and `reconnect-pending` in every phase; IPC
  polling supplies counters/paths/latency only. A 500 ms poll can skip
  intermediate connect states entirely, and `reconnect-pending` has no IPC
  source (§9).
- **Phase A path status sourced**: the parsed log set gains the platform's
  path-event line; handle↔ifname join assumption stated (§9). Without it,
  Phase A could never show "Lost"/"Standby" or the failover banner.
- **Helper escalation made fail-safe**: after SIGKILL the helper sweeps the
  engine's PID-tagged kill-switch rules and restores DNS; it also sweeps
  stale rules at the start of the next `connect` (§9.1). SIGKILL previously stranded a
  kernel-level DROP + resolv.conf override — a blackholed host.
- Event/invoke FIFO delivery declared a backend obligation (§1.2).
- Phase B/C `disconnect` = IPC command; stdin-EOF retained as crash-safety
  net (§4, §9).
- `pathRoles` defaults are kind-based — cellular defaults to `backup`,
  matching the mock (§8).
- `backend.ipc = null` defined (§3); kill-switch caveat stripped of internal
  symbol names (§6); Off re-enable caveat aligned with companion §5.6.
- Companion renumbered (§10 stub removed): references updated
  (asks now companion §12).

rev1 → rev2 highlights: `off` role redesigned to PATH_ABANDON (frozen has no
draft-21 wire codepoint); kill-switch reconnect leak documented; Phase-A
privilege model (elevated helper, stdin-EOF lifetime); orphaned
surface removed (TunnelInfo, list_interfaces, dev-simulate, masking split,
seq/tick); subscribe→buffer→snapshot→replay; 256 KB cap; labels-only.

KEPT (defended): five `ConnState`s (handoff requires explicit error state and
reconnect banner); three observable `ConnPhase`s + presentation note;
traceability table (§10); helper stdin-EOF lifetime for Phase A.
</details>

This document is the contract between the Svelte frontend (`src/`) and the Rust
backend (`src-tauri/`) of mqvpn-desktop. The frontend never talks to the mqvpn
process directly; everything crosses this boundary.

Grounding: written against mqvpn v0.17.0 (`libmqvpn.h`, callback ABI 3) and
`mqvpn/docs/control-api.md`; the bundled M2 binary is the pinned commit in
`scripts/mqvpn-pin` — mqvpn `main` after v0.18.0 (scheduler negotiation,
redundant mode, and #411: the interface name in the path line). Where the GUI needs something mqvpn does not
provide today, the item is marked **[GAP]** with the planned resolution in the
companion document.

---

## 1. Principles

1. **Backend owns the truth.** Connection state, path state, stats, and
   settings live in the Rust backend. The frontend is a view: it renders
   snapshots and events, and expresses intent via commands. The frontend
   never extrapolates state (e.g. it must not flip to "Connected" because it
   sent `connect`; it waits for `conn-state`).
2. **Snapshot + events.** Startup order is normative: the frontend
   **subscribes to all events first**, buffers anything that arrives, then
   calls `get_snapshot`, applies it, and replays the buffered events in
   order. Every event payload is self-contained (full state for its domain),
   so replay always converges on current state. No initial-state event is
   emitted on subscribe (the backend cannot observe `listen()` attaching).
   Backend obligation making the replay rule exact: events are emitted and
   invokes answered from one serialized actor, so delivery order matches
   emission order.
3. **No silent failures.** Every backend-detected failure surfaces as a
   `backend-error` event with a typed code and an English user-facing string.
   If the mqvpn process dies or the control channel is unreachable, the
   backend emits `conn-state: error` — the UI must never show a stale
   "Connected" or a blank window.
4. **Commands are idempotent where possible** and return quickly; long
   operations (connecting) are tracked via events, not the command's return.

## 2. Conventions

- Transport: Tauri v2 `invoke` (commands) and `emit` (events, backend → UI).
- All payloads are JSON, field names **camelCase**.
- All commands return `Result<T, ApiError>`; `ApiError` serializes as
  `{ code, message, detail? }` (§7).
- Timestamps: `epochMs` (i64, Unix ms). Durations: `…Sec` / `…Ms` integers.
- Rates: `…Mbps` (f64, megabits/s). Byte counters: `…Bytes` (u64, cumulative).

## 3. Data model (TypeScript)

```ts
export type ConnState =
  | 'off'          // no mqvpn process / IDLE / CLOSED
  | 'connecting'   // CONNECTING | AUTHENTICATING | TUNNEL_READY
  | 'on'           // ESTABLISHED
  | 'reconnecting' // RECONNECTING (auto-reconnect active)
  | 'error';       // backend cannot reach mqvpn / spawn failed

export type ConnPhase =
  | 'contacting'      // libmqvpn CONNECTING
  | 'authenticating'  // libmqvpn AUTHENTICATING
  | 'tunnelSetup';    // libmqvpn TUNNEL_READY

export type PathRole = 'use' | 'off'; // a stored/incoming 'backup' loads as 'use'

/** Mirrors mqvpn_path_status_t (libmqvpn.h). */
export type PathStatus = 'pending' | 'active' | 'degraded' | 'standby' | 'closed';

export type IfKind = 'wifi' | 'cellular' | 'ethernet' | 'other';

export interface NetInterface {
  ifname: string;        // "wlan0" — join key across this API (§3.1)
  kind: IfKind;
  displayName: string;   // "Wi-Fi" / "Ethernet" — backend-derived
  networkName: string | null; // SSID, carrier, or null ("No cable" is UI copy)
  up: boolean;           // operstate UP with a usable source address
}

export interface PathSnapshot {
  ifname: string;
  role: PathRole;            // desired role (backend-owned, persisted)
  status: PathStatus | null; // null when not connected (no mqvpn path exists)
  wasActive: boolean;        // reported active since its status appeared this session;
                             // false when status is null. Drives the degraded rule (§10)
}

export interface StatsTick {
  epochMs: number;
  dlMbps: number;            // tunnel-wide
  ulMbps: number;
  perPath: { ifname: string; dlMbps: number; ulMbps: number }[];
  totalRxBytes: number;      // session cumulative
  totalTxBytes: number;
  latencyMs: number | null;  // aggregate srtt; null when unavailable (Phase A)
  lossPct: number | null;    // windowed loss; null when unavailable (Phase A)
}

export interface AppSettings {
  serverAddr: string;        // "203.0.113.10:443"
  tlsServerName: string;     // "" = verify against serverAddr's host
  authKey?: string;          // ONLY present in get_settings responses (§4)
  insecure: boolean;
  killSwitch: boolean;
  autoReconnect: boolean;    // reconnect_interval fixed at 5 s (UI copy says so)
  dnsOn: boolean;
  dns: string;               // "1.1.1.1"
  scheduler: 'wlb' | 'minrtt'; // a stored 'backup_fec' loads as 'wlb'
  redundant: boolean;        // duplicate upload UDP on every path (default false)
  ipv6: boolean;             // [GAP-1] → companion §7.3
  pathRoles: Record<string, PathRole>; // ifname → role
  traySpeed: boolean;        // ↓↑ Mbps beside the tray icon (default true)
}

/** One mqvpn warning/error or redundant-mode notice: a stderr line (Phase A, §9.1.3) or an event-log record (§9.2.1). */
export interface EngineMessage {
  epochMs: number;
  level: 'info' | 'warn' | 'error';
  text: string;                  // message after the level tag, `[lib] ` and `[conn:N] ` removed
  code: 'redundant-paused' | 'redundant-resumed' | null; // curated notices; null otherwise
  notify: boolean;               // false: list-only, never raise a banner (xquic diagnostics)
}

/** What the server applied for the current session (§9.1.3). */
export interface SchedulerStatus {
  requested: 'wlb' | 'minrtt';   // settings.scheduler when this session was connected
  server: string | null;         // server's scheduler name ('wlb', 'minrtt', 'wlb_udp_pin', 'backup_fec', …);
                                 // null = the server did not report one
}

export interface Snapshot {
  conn: ConnState;
  phase: ConnPhase | null;
  connectedAtMs: number | null;  // frontend derives MM:SS from this
  interfaces: NetInterface[];
  paths: PathSnapshot[];
  settings: AppSettings;         // authKey absent
  backend: {
    mqvpnVersion: string | null;
    // null until a session process has been started this app run
    ipc: 'sidecar-log' | 'control-socket' | null;
  };
  messages: EngineMessage[];                // oldest first, at most 200; reset by each new connect
  serverScheduler: SchedulerStatus | null;  // null until the server's report arrives; null again once the session ends
}
```

### 3.1 Join key

`ifname` joins `NetInterface`, `PathSnapshot`, and `StatsTick.perPath`. The
backend always sets the interface name in the mqvpn config `paths` entries it
generates, so GUI-managed sessions never see the empty path name that
`mqvpn_path_desc_t.iface` permits in the general case.

`interfaces` is the OS list, plus one entry per interface that has vanished
from it (a USB adapter pulled) while mqvpn still reports a path on it, shown
with `up: false` and its last-known kind and names. mqvpn closes such a path
(`RTM_DELLINK` → platform drop → `closed`); keeping the row lets the degraded
rule, the failover banner and the tray see the loss. It disappears when the
interface returns, mqvpn drops the path, or the session ends.

## 4. Commands (frontend → backend)

| Command | Args | Returns | Notes |
|---|---|---|---|
| `get_snapshot` | — | `Snapshot` | Called on mount / reload after subscribing (§1.2). Never fails; degraded fields are `null`. |
| `connect` | — | `()` | Validates settings, generates the mqvpn config, starts the session (§9). Progress via `conn-state`. Errors before spawn return `ApiError`; after spawn they arrive as events. No-op if already `connecting`/`on`. |
| `disconnect` | — | `()` | Also cancels an in-progress connect. Phase A: helper stdin EOF (§9.1). Phases B/C: IPC `disconnect` (companion §5.5), with stdin EOF retained as the crash-safety net and escalation path. No-op if `off`. |
| `set_path_role` | `{ ifname, role }` | `()` | Persists the desired role; live behavior is phase-dependent (below). Confirmed via `path-update`. |
| `get_settings` | — | `AppSettings` | The only surface that includes `authKey`. Frontend must not log it. |
| `save_settings` | `{ patch: Partial<AppSettings> }` | `AppSettings` | Merge-write to the settings store (§8). Returns effective settings (`authKey` absent). Fields apply at next connect (§8); a live session is never disturbed. |

`set_path_role` behavior by IPC phase (`Snapshot.backend.ipc`):

- **Phase A/B** (`sidecar-log`, or `control-socket` without the
  `set_path_role` capability): role is persisted and reflected in
  `path-update`; **membership** (`off` ⇄ `use`) applies at next connect;
  the engine's traffic placement is unchanged until then. The UI renders the
  desired role (see §11 approximation note).
- **Phase C** (`set_path_role` capability present): additionally applied live
  via companion §5.6. `off` abandons the path; re-enabling re-validates it —
  "Off → Use" is fast but not instantaneous (cost caveats: companion §5.6).

Rules:

- `connect` with empty `serverAddr` or `authKey` →
  `ApiError{ code: 'invalid-settings' }` (frontend routes user to Settings).
- Commands never block on network operations longer than 1 s; anything
  slower is event-driven.

## 5. Events (backend → frontend)

| Event | Payload | Cadence |
|---|---|---|
| `conn-state` | `{ conn, phase, connectedAtMs, error? }` | On every transition. `error` (an `ApiError`) present when `conn` is `'error'`, or when entering `'off'`/`'reconnecting'` due to a failure. |
| `path-update` | `{ paths: PathSnapshot[], interfaces: NetInterface[] }` | Full arrays, on any path/interface change (link up/down, role change, status change). N ≤ 8 (`MQVPN_MAX_PATHS`), so full-array is cheap and removes ordering bugs. |
| `stats-tick` | `StatsTick` | Every 500 ms while `conn === 'on'`. Stops in every other state. |
| `reconnect-pending` | `{ delaySec, attempt }` | When auto-reconnect schedules a retry. `attempt` is backend-counted (the engine reports only `delaySec`). UI shows the retry countdown in the red banner. |
| `backend-error` | `ApiError` | Any failure not tied to a `conn-state` transition (settings write failed, elevation refused, health check failed). |
| `engine-message` | `EngineMessage` | Phase A: one per mqvpn `[WRN]`/`[ERR]` stderr line and per redundant-mode notice (§9.1.3). Resident service: one per event-log record of §9.2.1. In order. An append, not full state: the frontend appends it to its list (cap 200, drop oldest). |
| `server-scheduler` | `SchedulerStatus` | Once per tunnel-up, when mqvpn reports which scheduler the server applied (§9.1.3). Full state; the latest wins. |

Invariants:

- `stats-tick` fires **only** in `on`. A frontend receiving one in another
  state ignores it (races at disconnect are possible).
- After `conn-state{ conn:'off' }`, path `status` fields become `null` in the
  next `path-update`; desired `role`s persist.
- Session scoping of the two rev7 domains (no dedicated clearing events):
  a `conn-state` entering `connecting` from `off`/`error` starts a new
  session, which empties the message list; messages otherwise survive the
  session's end so a failure can still be read. `serverScheduler` is `null`
  from any `conn-state` of `off`/`error` until the next report.
- Replay (§1.2) exception: `engine-message` is an append, so an event buffered
  during startup that the snapshot already contains is appended twice. The
  window is the webview reload of a live session; the duplicate is harmless.

## 6. Connection state machine

Backend states map from `mqvpn_client_state_t` (libmqvpn.h):

```
libmqvpn                 GUI ConnState    GUI phase / copy (Home subtitle)
─────────────────────    ─────────────    ─────────────────────────────────
IDLE, CLOSED             off              —
CONNECTING               connecting       'contacting'     → "Contacting server…"
AUTHENTICATING           connecting       'authenticating' → "Verifying server identity…"
                                          then              "Authenticating…"  (see note)
TUNNEL_READY             connecting       'tunnelSetup'    → "Bringing up secure tunnel…"
ESTABLISHED              on               —                 "Protected · MM:SS"
RECONNECTING             reconnecting     —                 red banner + retry countdown
(spawn/IPC failure)      error            —                 explicit error banner/state
```

Note — "Verifying server identity…": TLS server-certificate verification
completes inside the QUIC handshake, i.e. within libmqvpn's CONNECTING; there
is no separate observable state for it. The design mock's four visible steps
are preserved as **presentation** (non-normative): on entering AUTHENTICATING
the frontend shows "Verifying server identity…" briefly, then
"Authenticating…". The wire (`phase`) carries only real, observable states —
the backend never synthesizes a phase it cannot observe.

`reconnecting` renders as: title "Connecting…", red banner
"Server unreachable — retrying in Ns" (from `reconnect-pending`), per the
handoff README §Interactions.

**Kill-switch caveat (v0.15.1):** the engine removes its kill-switch rules on
entering RECONNECTING and re-installs them only once the tunnel is back up.
Traffic can leak during the reconnect window even with "Kill switch" ON. The
GUI must not claim otherwise; leak-free reconnect is filed as an upstream ask
(companion §12.3). Until it lands, the Settings caption stays as designed but
the reconnect banner copy must not say traffic is blocked.

## 7. Error model

```ts
export interface ApiError {
  code: ErrorCode;
  message: string;      // English, user-facing, plain language
  detail?: string;      // technical detail for logs/tooltips
}
```

`code` values are the contract; `message` strings below are the current
backend-owned copy (informative — copy tweaks are not contract changes):

| code | mqvpn source | message (EN, current) |
|---|---|---|
| `invalid-settings` | (pre-flight) | "Server address and access key are required." |
| `elevation-denied` | pkexec/UAC non-zero | "mqvpn needs administrator access to create the tunnel." |
| `spawn-failed` | exec error | "Couldn't start the VPN engine." |
| `unreachable` | MQVPN_ERR_TIMEOUT, MQVPN_ERR_CLOSED ("connection closed") | "Can't reach the server. Check the address and your connection." |
| `tls-failed` | MQVPN_ERR_TLS | "The server's identity couldn't be verified." |
| `auth-failed` | MQVPN_ERR_AUTH | "The access key was rejected. Check it with your server admin." |
| `protocol` | MQVPN_ERR_PROTOCOL | "The server doesn't support this version of mqvpn." |
| `engine` | MQVPN_ERR_ENGINE and all unmapped values | "The VPN engine hit an internal error." |
| `ipc-lost` | control channel EOF / health check | "Lost contact with the VPN engine." |
| `config-io` | settings write failed | "Couldn't save settings." |

`MQVPN_ERR_CLOSED` maps to `unreachable` rather than `engine`: libmqvpn never
emits `MQVPN_ERR_TIMEOUT`, so ordinary loss of the server (and a failed first
connect) arrives as the close reason "connection closed".

Every `mqvpn_error_t` value maps to exactly one code (default `engine`), so
new library errors cannot break the mapping. `detail` carries the raw error
string (`mqvpn_error_string()` name, or the parsed log token in Phase A).

## 8. Settings persistence & config mapping

One persisted store, backend-owned:

- Linux: `$XDG_CONFIG_HOME/mqvpn-desktop/settings.json` (user-readable only)
- Windows: `%APPDATA%\mqvpn-desktop\settings.json`

It holds `AppSettings` (including `authKey` and `pathRoles`). GUI-only state
(theme, setupDone) stays in the frontend's `localStorage`: no §4 command
carries it. The mqvpn client config file is a **transient
artifact generated at `connect` time** from `AppSettings`, passed to the
spawned process, and not treated as a settings source. JSON format is used
(mqvpn auto-detects it); the INI surface would work equally.
Importing an existing `/etc/mqvpn/client.conf` is a later feature.

| AppSettings | default | mqvpn client JSON key |
|---|---|---|
| `serverAddr` | — (setup) | `server_addr` |
| `tlsServerName` | `""` | `tls_server_name`, trimmed, present iff non-empty — the name the certificate is checked against (and SNI); empty means `serverAddr`'s host |
| `authKey` | — (setup) | `auth_key` |
| `insecure` | `false`* | `insecure` |
| `killSwitch` | `true` | `kill_switch` |
| `autoReconnect` | `true` | `reconnect` + `reconnect_interval: 5` |
| `dnsOn`, `dns` | `true`, `"1.1.1.1"` | `dns: [dns]` present iff `dnsOn`; `save_settings` refuses a `dns` that is not an IPv4 or IPv6 address literal (`invalid-settings`) |
| `scheduler` | `"wlb"` | `scheduler` + `request_server_scheduler: true` — the bundled mqvpn (v0.18.0+) negotiates per connection; the client's choice affects downloads only when the server allows it (`[Multipath] AllowClientScheduler = true`), otherwise the server's choice wins (the GUI says so, §10; uploads still follow the client's). The effective scheduler arrives as `server-scheduler` / `Snapshot.serverScheduler` (§9.1.3); companion §5.2 `tunnel.scheduler` (Phase B) is the structured source. |
| `redundant` | `false` | `redundant: true\|false` (always emitted) — duplicates upload UDP packets on every path (TCP and downloads unchanged; up to N× data; no RedundantPorts). The GUI's mode radio: Throughput = `{wlb, false}`, Low latency = `{minrtt, false}`, Redundant = `{minrtt, true}`. |
| — (follows `redundant`) | — | `cc: "bbr"` when `redundant`, else `"bbr2"` (mqvpn's default) — mqvpn recommends `bbr` with redundant mode: `bbr2` slows a path after random losses, which can leave it too slow for its full copy. Covers what the client sends; the server keeps its own for downloads. |
| `pathRoles` | `use` for every kind (the Backup role is not offered) | `paths`: the `use` members |
| — | — | `tun_name: "mqvpn-desktop"`, `log_level: "info"` (fixed; the GUI reads the TUN counters by name and parses `[INF]` lines, §9.1) |
| `traySpeed` | `true` | — (the backend's tray reads it; changeable while connected) |
| `ipv6` | `true` | — until [GAP-1] lands (companion §7.3); persisted but inert, per the mock |

\* The mock's demo default is `true`; the shipped default is `false`
(secure-by-default), with the setup assistant toggle as designed.

All fields apply at next connect. `role: 'off'` paths are excluded from the
generated `paths` array.

**[GAP-1] `ipv6`** is an upstream config addition; syntax and semantics are
single-homed in the companion document (§7.3). **[GAP-2] path roles** is
**dropped (2026-10-18): the GUI no longer offers Backup**; the companion's
§7.1/§7.2 remain as an upstream proposal that mqvpn-desktop no longer
needs.

## 9. Backend ⇄ mqvpn process (M2 architecture)

**In every phase, the mqvpn stderr log stream (forwarded by the helper) is
the authoritative source for `conn-state` transitions and
`reconnect-pending`.** IPC polling (Phase B+) supplies counters, paths,
latency, and loss — not lifecycle edges: a 500 ms poll can miss intermediate
connect states outright (CONNECTING→ESTABLISHED completes in a few RTTs),
and the reconnect delay has no IPC source.

### 9.1 Phase A (M2, ships first) — sidecar + log bridge

1. `connect`: generate config (§8) → launch the elevated **helper**
   (`pkexec mqvpn-desktop-helper …` on Linux; UAC-elevated helper on
   Windows). The GUI and backend stay unprivileged; the helper is the only
   privileged piece. The helper spawns `mqvpn --config <file>`, forwards its
   stderr to the backend, and **terminates the child when its stdin reaches
   EOF** (backend closes the pipe on `disconnect`; backend crash ⇒ pipe
   closes ⇒ VPN stops). Direct signaling from the backend is impossible
   (unprivileged → root, EPERM), which is why lifetime is pipe-based.
2. Escalation: SIGTERM; SIGKILL after 3 s. mqvpn's own cleanup (kill-switch
   rules, DNS restore) runs only on the graceful path — and a process that
   ignored SIGTERM is exactly one whose cleanup won't run. **After SIGKILL
   the helper must sweep the engine's PID-tagged kill-switch rules and
   restore DNS itself**; the helper additionally sweeps stale rules at the
   start of the next `connect` (covers helper death — the backend is
   unprivileged and cannot). "Stale" = rules whose PID tag no longer
   matches a live process, so the sweep can never strip a still-running
   instance. The helper also binds the child's lifetime to its own (Linux:
   `PR_SET_PDEATHSIG` before exec; Windows: kill-on-close job object) so a
   crashed helper cannot orphan a live root tunnel. Without this, a SIGKILL
   with Kill switch ON (the default) leaves a kernel-level DROP + DNS
   override behind — a blackholed host. A backend crash also closes the
   stderr pipe, so the helper starts mqvpn with SIGPIPE ignored: Linux
   mqvpn leaves it fatal, and its "shutting down" log line would kill it
   before its own cleanup. The sweep matches the PID tag as `iptables -S`
   prints it, quoted (`--comment "mqvpn-ks:<pid>"`).
3. State: parsed stderr line set (upstream stability ask, companion §11
   Phase A — this table is the single home for the grammar):
   - `state: <OLD> → <NEW>` — authoritative `conn-state` transitions
     (UTF-8 arrow; the path line below uses ASCII `->`)
   - `path <handle> (<iface>) -> <status_label>` — per-path status
     (`path-update`). Labels are lowercase on every platform; `status_label`
     may also be `unknown`, which the parser maps to `null`. `<iface>` is `?`
     when the engine cannot name the interface; such lines are ignored. The
     interface-name form is mqvpn upstream change U1, merged as mqvpn #411
     (companion §11).
   - `reconnect scheduled in <N> seconds` → `reconnect-pending`
   - `tunnel closed: <reason>` → `ApiError.detail` / code mapping (§7)
   - `[lib] server scheduler: <server> (requested <requested>)` and
     `[lib] server did not report its scheduler (requested <requested>)` →
     `server-scheduler` (`server` = the name, or `null` for the second form).
     Emitted by libmqvpn after the tunnel is up whenever the client asked the
     server to use its scheduler (always, §8). Like every line of the client
     library's own (not xquic's), the message follows a `[conn:<N>] ` tag:
     `[INF] [lib] [conn:1] server scheduler: …`; the parser skips the tag. `requested` in the event is
     the backend's own value, captured at connect.
   Join: by interface name only. Handles are engine-assigned from a
   **monotonic counter and never reused** (a mid-session drop → re-add
   recovery allocates a fresh handle), so the handle is not used to attribute
   a path. The bundled build is pinned to a commit that carries `(<iface>)`
   (spec D6), so the handle-order fallback of earlier revisions is dropped.
   A path line whose iface is `?` or not a config `paths` member is ignored.
   Besides this grammar, `[WRN]`/`[ERR]` lines (with or without the `[lib] `
   prefix), bare `error: …` lines (printed by mqvpn's `main` without
   timestamp or level tag → level `error`, `text` = the whole line) and the
   library's two redundant-mode INF lines
   (`redundant mode: no path can carry the stream alone; sending without copies`
   → level `warn`,
   code `redundant-paused`; `redundant mode: sending copies on every path
   again` → level `info`, code `redundant-resumed`) become `engine-message`.
   `text` is the message after the level tag with `[lib] ` and the
   `[conn:<N>] ` tag removed;
   `notify` is `false` when it starts with `[xquic]` (xquic's own diagnostics,
   including routine close reports: list-only) or when the line is also one
   of the grammar events above (the TLS rejection, which already ends in a
   `tls-failed` error). The two parses are otherwise independent: a line may
   produce both.
4. Stats: tunnel-wide rates (`dlMbps`/`ulMbps`) and session totals come from
   the TUN device counters (`mqvpn-desktop`, `/proc/net/dev`; `GetIfEntry2` on
   Windows), which count tunnel payload only. Per-path rates are the tunnel
   total split by each `paths`-member NIC's share of the summed NIC counters
   (per direction; 0 when no member NIC moved bytes), so they always sum to
   the total. The NIC counters themselves are only the split key: they also
   count QUIC overhead, the ACKs of the other direction, LAN and non-VPN
   traffic, which would otherwise make a path exceed the total (seen on the
   Upload chart during a download). **Caveat:** non-VPN traffic on a member
   NIC skews the split toward that NIC. `latencyMs`/`lossPct` are `null` (UI renders "—").
5. Health: helper/child exit → `conn-state 'off'` + mapped error or
   `backend-error(ipc-lost)`.

### 9.2 Phase B — control socket

When `get_build_info.capabilities` contains `client_control_v1` (companion
doc), the backend polls `get_state`/`get_stats`/`get_paths` at the 500 ms
tick for real per-path counters, latency, and loss, and uses IPC
`disconnect`. Lifecycle edges stay log-sourced (top of §9). The log bridge
remains the full fallback. `Snapshot.backend.ipc` tells the UI which mode is
active.

#### 9.2.1 Engine messages from the event log (resident service)

With the resident service (mqvpn #584) the client runs as a system service
and the GUI talks to it over the client management socket (CMP). Its stderr
and log file are readable by administrators only, so the log bridge of
§9.1.3 has no input, and `engine-message` comes from the CMP event log
(`events.subscribe`; after a reconnect of the socket, `since` = the last
`sequence` seen, so no record is lost or repeated). Mapping per event record
(mqvpn `docs/client-mgmt-api.md` §8):

| Event record | `EngineMessage` |
|---|---|
| `type` `multipath.redundant_paused` | level `warn`, code `redundant-paused`, `notify: true` |
| `type` `multipath.redundant_resumed` | level `info`, code `redundant-resumed`, `notify: true` |
| other, `severity` `warning` / `error` | level `warn` / `error`, code `null`; `notify: false` for `session.*` and `path.*` (they already drive `conn-state`, `reconnect-pending` and the failover banner), `true` for any other type |
| other, `severity` `info` | none |

`epochMs` is the record's `timestamp`, `text` its `message`. A redundant
banner is also cleared by any `session.*` event: the service resets the
paused state without an event when the session leaves `connected`. Library
and xquic diagnostics are not in the event log, so the list holds fewer
messages than in Phase A.

### 9.3 Phase C

`set_path_role` capability: live role control (§4).

## 10. Traceability — every mock element has a data source

| Mock element (design README) | API source |
|---|---|
| Title-bar status dot (and tray icon) | `conn-state.conn` (+ degraded: while `on`, a `use` path with `wasActive` that is no longer active — interface down or status not `active` — from `path-update`; a path that never became active does not count) |
| Tray icon + Connect/Disconnect menu (M3) | same sources as title dot; menu → `connect`/`disconnect` |
| Home connect button / status title | `conn-state` |
| Connect sub-steps ×4 | `conn-state.phase` (§6 note) |
| "Protected · MM:SS" | `connectedAtMs` (frontend clock) |
| ↓/↑ Mbps cards | `stats-tick.dlMbps/ulMbps` |
| "Using N of M connections" + bars | `stats-tick.perPath` — carrying = `dlMbps + ulMbps > 1`; share = path rate / total |
| Paths cards: status dot/label | §11 mapping over `path-update` |
| Use/Off segmented | `set_path_role` → confirmed by `path-update` |
| Settings lock | `conn-state.conn` ∈ {`connecting`, `on`, `reconnecting`}: every Settings control and the Paths Use/Off control are disabled, and Settings shows "Disconnect to change settings." at the top |
| Server scheduler warning banner | `serverScheduler`: `server == null` → warn "The server doesn't report its traffic mode — your choice may only affect uploads."; `server != requested` → warn "The server kept `<server label>` — your `<requested label>` setting isn't applied. Check AllowClientScheduler on the server."; equal → no banner. Labels: `wlb` → "Throughput", `minrtt` → "Low latency", anything else → the raw name; `<requested label>` is "Redundant" when `settings.redundant` (it requests `minrtt`). Both banners auto-dismiss after 8 s and are soft (a generic error may replace them) |
| Settings "✓ applied by the server" | `serverScheduler` while connected, on the selected "How traffic is split" row: equal → "✓ applied by the server" (`--t2`); different → "not applied by the server" (`--orange`); unknown (`null`) or not connected → nothing |
| Settings "Engine messages (N)" list | `Snapshot.messages` + `engine-message`; newest first; row = time `HH:MM:SS` from `epochMs`, level dot (error `--red`, warn `--orange`, info `--t2`), `text`; empty → "No messages." |
| Engine message banners | `engine-message`: code `redundant-paused` → warn "Redundant paused — no connection can carry your uploads alone, so each packet is sent once until one can."; `redundant-resumed` → ok "Redundant resumed — sending copies on every connection again."; other with `notify: true` → error "mqvpn reported an error — see Engine messages in Settings." / warn "mqvpn reported a warning — see Engine messages in Settings.". The generic two auto-dismiss after 8 s and fill an empty slot only, except that a generic error also replaces a generic warning or a scheduler banner; they never replace failover, reconnect, TLS, redundant or another generic error banner |
| Failover banner | derived: a `use` path leaves `active` while `on` (frontend rule). Copy: "`<lost>` lost — traffic continues on `<remaining>`." / "`<path>` is back — sharing traffic across both connections again."; names are the interface display name, or the ifname when two paths share one; several names join with " and "; no remaining path → no failover banner, the reconnect banner takes over |
| Reconnect banner + countdown | `reconnect-pending` |
| Stats Download/Upload charts + details | `stats-tick` — totals from `dlMbps`/`ulMbps`, one line per path from `perPath[].dlMbps`/`ulMbps` (60-sample ring, frontend) |
| Settings rows | `get_settings` / `save_settings` |
| Server footer | `settings.serverAddr` |
| Setup step 3 interface list | `Snapshot.interfaces` + `path-update` |
| "mqvpn 0.5.0 · MASQUE…" fine print | `Snapshot.backend.mqvpnVersion` |
| Demo: simulate a Wi‑Fi drop (dev builds) | frontend-only: dev builds retain the mock store's simulation; not a backend API (an unprivileged backend cannot induce a real drop) |

## 11. Path presentation mapping (normative)

Evaluated top-down per path; first match wins:

| # | Condition | GUI label |
|---|---|---|
| 1 | `interfaces[ifname].up == false` | "Not connected" (dimmed) |
| 2 | `role == 'off'` | "Off" |
| 3 | `status ∈ {degraded, closed}` (interface up) | "Lost" |
| 4 | `on` ∧ `status == 'standby'` | "Standby" *(engine-reported only; the GUI has no Backup role)* |
| 5 | `on` ∧ `status == 'active'` | "Active" |
| 6 | otherwise (`pending`, or session not on) | "Ready" |

Real causes behind row 3: `degraded` = transport failing while the link is
up (retry/backoff in progress); `closed` with the interface up = retries
exhausted or peer abandoned the path. Carrier loss usually flips
`up == false` first and lands in row 1, matching the mock's "Not connected";
the mock's red "Lost" moment corresponds to rows where the link still looks
up. Colors/opacity per the design README (owned there, not here).

## 12. Versioning

This contract is versioned with mqvpn-desktop (currently v1, pre-1.0: fields
may be added freely; renames/removals require a migration note in this file).
The frontend must tolerate unknown fields in every payload.

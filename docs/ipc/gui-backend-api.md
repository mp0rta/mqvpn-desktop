# mqvpn-desktop — GUI ⇄ Backend API Specification (v1)

This document is the contract between the Svelte frontend (`src/`) and the Rust
backend (`src-tauri/`) of mqvpn-desktop. The frontend never talks to the mqvpn
service directly; everything crosses this boundary.

Grounding: written against mqvpn's client management protocol (CMP 1.0,
mqvpn `docs/client-mgmt-api.md`) served by the resident service (Linux unit
`mqvpn-desktop.service`, macOS LaunchDaemon `dev.mp0rta.mqvpn.client`,
Windows service `mqvpn`), from mqvpn 0.22.0 or later: its `system.hello`
result carries `instance_id`, and it knows the keys for the Backup split,
reorder, TCP boost, PMTUD and redundant ports (an older service ignores those
keys silently). Where the GUI needs something mqvpn does not provide, the
item is marked **[GAP]**.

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
   Backend obligation making the replay rule exact: the session worker
   (§9.1) is the serialized actor. It is the only caller of the core's
   session updates (`apply`/`link`/`connect_accepted`/`on_record`/
   `stats_tick`), and every emit — the worker's and a
   command's — happens while holding the one lock on that state, from which
   `get_snapshot` also reads; so delivery order matches emission order.
3. **No silent failures.** Every backend-detected failure surfaces as a
   `backend-error` event with a typed code and an English user-facing string.
   If the mqvpn service cannot be reached (not running, permission denied,
   the socket lost or silent), the backend emits `conn-state: error` — the
   UI must never show a stale "Connected" or a blank window.
4. **Commands are idempotent where possible** and return quickly; long
   operations (connecting) are tracked via events, not the command's return.
5. **One app per login session.** A second start does not open another
   window or tray icon: it tells the running app, which shows its window,
   and exits (Tauri's single-instance plugin).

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
  | 'off'          // CMP session state closed / starting
  | 'connecting'   // connecting | authenticating | tunnel_ready; also from the service's
                   // acceptance of `session.connect` until the first status of that session
  | 'on'           // connected
  | 'reconnecting' // reconnecting (auto-reconnect active)
  | 'error';       // the backend cannot reach the service (§7)

export type ConnPhase =
  | 'contacting'      // CMP connecting
  | 'authenticating'  // CMP authenticating
  | 'tunnelSetup';    // CMP tunnel_ready

export type PathRole = 'use' | 'off'; // a stored/incoming 'backup' loads as 'use'; backups are AppSettings.pathBackup

/** CMP path state: adding → 'pending'; active, standby, degraded, closed as named. */
export type PathStatus = 'pending' | 'active' | 'degraded' | 'standby' | 'closed';

export type IfKind = 'wifi' | 'cellular' | 'ethernet' | 'other';

export interface NetInterface {
  ifname: string;        // "wlan0" (Linux), "en0" (macOS), the adapter's name such as "Wi-Fi" (Windows) — join key across this API (§3.1)
  kind: IfKind;
  displayName: string;   // "Wi-Fi" / "Ethernet" — backend-derived
  networkName: string | null; // SSID, carrier, on macOS the port's name when it differs from displayName ("Pixel 9a"), or null ("No cable" is UI copy)
  up: boolean;           // Linux: operstate UP with a usable source address; macOS, Windows: operational state up
}

export interface PathSnapshot {
  ifname: string;
  role: PathRole;            // desired role (backend-owned, persisted)
  backup: boolean;           // a backup under the Backup split: pathBackup[ifname], absent = kind == 'cellular';
                             // reported whatever the split, the GUI decides what to show
  status: PathStatus | null; // null when not connected (no mqvpn path exists)
  wasActive: boolean;        // reported active since its status appeared this session;
                             // false when status is null. Drives the degraded rule (§10)
}

export interface StatsTick {
  epochMs: number;
  dlMbps: number;            // tunnel-wide
  ulMbps: number;
  perPath: { ifname: string; dlMbps: number; ulMbps: number }[];
  totalRxBytes: number;      // session cumulative (the service's tunnel counters)
  totalTxBytes: number;
  latencyMs: number | null;  // per-path srtt weighted by traffic share; null when no bytes moved and no path is active (§9.6)
  lossPct: number | null;    // datagram loss over the last 5 s; null when nothing was sent (§9.6)
}

/** parse_link's result; goes only to the settings form (it carries the key). */
export interface ParsedLink {
  serverAddr: string;        // "host:port", an IPv6 host in brackets; port 443 when the link has none
  authKey: string;           // percent-decoded
  serverPin: string;         // "" when the link has no pin
}

/** parse_link's error: not a valid link, or a key that is not valid UTF-8 or has whitespace at either end. */
export type LinkReject = 'invalid' | 'unusableKey';

export interface AppSettings {
  serverAddr: string;        // "203.0.113.10:443"
  tlsServerName: string;     // "" = verify against serverAddr's host
  authKey?: string;          // ONLY present in get_settings responses (§4)
  insecure: boolean;
  serverPin: string;         // server-key pin from a connection link (43-char base64url); "" = none (default)
  killSwitch: boolean;
  autoReconnect: boolean;    // reconnect_interval fixed at 5 s (UI copy says so)
  dnsOn: boolean;
  dns: string;               // "1.1.1.1"
  scheduler: 'wlb' | 'minrtt' | 'failover'; // a stored 'backup_fec' loads as 'wlb'
  redundant: boolean;        // duplicate upload UDP on every path (default false)
  redundantPorts: string;    // "" = all UDP; else ≤ 16 comma-separated ports 1–65535, under 255 chars (default "")
  reorderEnabled: boolean;   // default false
  reorderProfile: 'cellular_bond' | 'fiber_lte'; // default 'cellular_bond'
  reorderPorts: string;      // default "443"; bad tokens ignored, first 16 distinct ports used
  hybridEnabled: boolean;    // TCP boost (default false)
  hybridTcpMode: 'auto' | 'stream' | 'raw'; // default 'auto'
  pmtud: boolean;            // default false
  ipv6: boolean;             // [GAP-1]: stored, not applied (§8)
  pathRoles: Record<string, PathRole>; // ifname → role
  pathBackup: Record<string, boolean>; // ifname → backup; absent = kind == 'cellular'
  traySpeed: boolean;        // ↓↑ Mbps beside the tray icon (default true)
}

/** One warning/error or redundant-mode record from the service's event log (§9.4). */
export interface EngineMessage {
  epochMs: number;               // the record's timestamp
  level: 'info' | 'warn' | 'error';
  text: string;                  // the record's message (+ ": " + its error's message, §9.4)
  notify: boolean;               // false: list-only, never raise a banner
}

/** What the server applied for the current session (§9.3). */
export interface SchedulerStatus {
  requested: string;             // the scheduler the service requested for this session ('wlb', 'minrtt', …)
  server: string | null;         // server's scheduler name ('wlb', 'minrtt', 'wlb_udp_pin', 'backup_fec', …);
                                 // null = the server did not report one
}

// Whether the reorder buffer and TCP boost are in effect on this connection,
// from `negotiated` of `status.get` (engine 0.23.0+). No screen shows it yet.
export type Negotiation = 'on' | 'refused' | 'off';
export interface Negotiated {
  reorder: Negotiation | null;   // null = unknown: an older engine does not report it
  hybrid: Negotiation | null;    // 'on' = not refused so far; 'refused' from the first TCP connection the server rejects
}

export interface Snapshot {
  conn: ConnState;
  phase: ConnPhase | null;       // null unless conn is 'connecting' (also null right after a connect is accepted)
  connectedAtMs: number | null;  // frontend derives MM:SS from this
  sessionSeq: number;            // the session shown (§5 invariants); 0 until the first one this app run
  interfaces: NetInterface[];
  paths: PathSnapshot[];
  settings: AppSettings;         // authKey absent
  backend: {
    mqvpnVersion: string | null; // from the service's hello; kept while detached; null until the first attach
    ipc: 'cmp' | null;           // null while the backend is not attached to the service
  };
  messages: EngineMessage[];                // oldest first, at most 200; emptied when sessionSeq changes
  serverScheduler: SchedulerStatus | null;  // null until the server's report arrives; null again once the session ends
  negotiated: Negotiated | null;            // same lifetime as serverScheduler
  redundantPaused: boolean;      // redundant mode paused (only ever true while conn is 'on')
  error: ApiError | null;        // the link error while conn is 'error'; null otherwise
}
```

### 3.1 Join key

`ifname` joins `NetInterface`, `PathSnapshot`, and `StatsTick.perPath`. The
backend always sets the interface name in the mqvpn config `paths` entries it
generates, so GUI-managed sessions never see the empty path name that
`mqvpn_path_desc_t.iface` permits in the general case. A path the service
reports without an interface name (possible in a session another program
started) is not shown.

`interfaces` is the OS list of physical Wi-Fi, Ethernet and cellular interfaces, plus one entry per interface that has vanished
from it (a USB adapter pulled) while mqvpn still reports a path on it, shown
with `up: false` and its last-known kind and names. mqvpn closes such a path
(on Linux `RTM_DELLINK` → platform drop → `closed`); keeping the row lets the degraded
rule, the failover banner and the tray see the loss. It disappears when the
interface returns, mqvpn drops the path, or the session ends.

## 4. Commands (frontend → backend)

| Command | Args | Returns | Notes |
|---|---|---|---|
| `get_snapshot` | — | `Snapshot` | Called on mount / reload after subscribing (§1.2). Never fails; degraded fields are `null`. |
| `connect` | — | `()` | Rescans the interfaces, validates settings, generates the mqvpn config (§8) and hands it to the session worker, which sends `session.connect` (§9.5). Returns before the service answers: only `invalid-settings` or `no-path` from validation is returned as `ApiError`; the service's refusal arrives as `backend-error`, progress as `conn-state`. While the backend is not attached to the service, the worker emits `backend-error` with the link error instead. macOS: while the administrator prompt of §9.2 is open, the worker sends no `session.connect` and emits `backend-error` `service-unavailable` instead. If a session is already starting or up, the service refuses (`1015`) and nothing is shown. |
| `disconnect` | — | `()` | The session worker sends `session.disconnect` (§9.5). Returns before the service answers; the end of the session arrives as `conn-state`. Ignored while the backend is not attached to the service. |
| `set_path_role` | `{ ifname, role, backup? }` | `()` | Persists the desired role and, when `backup` is given, `pathBackup[ifname]`; absent leaves the flag as stored (Off keeps an interface among the backups). Applies at the next connect (below). Confirmed via `path-update`. |
| `get_settings` | — | `AppSettings` | The only surface that includes `authKey`. Frontend must not log it. |
| `parse_link` | `{ text }` | `ParsedLink` | Trims `text`, then parses it as mqvpn's `mqvpn_link_parse` does (`mqvpn://HOST[:PORT]?key=…[&pin=…]`, only `key` and `pin`, anything malformed or ambiguous refused). Fails with `LinkReject` (a bare string, not an `ApiError`). Reads no state, saves nothing, logs nothing; the result goes only to the settings form, never into an event, error or log line. Applying it is a `save_settings`. |
| `save_settings` | `{ patch: Partial<AppSettings> }` | `AppSettings` | Merge-write to the settings store (§8). Returns effective settings (`authKey` absent). Fields apply at next connect (§8); a live session is never disturbed. |

`set_path_role` behavior: the role is persisted and reflected in
`path-update`; **membership** (`off` ⇄ `use`) and a change of the backup
flag apply at next connect; the engine's traffic placement is unchanged until then. The UI renders the
desired role (see §11 approximation note). CMP 1.0 has no method to change a
path's role live.

Rules:

- `connect` with empty `serverAddr` or `authKey` →
  `ApiError{ code: 'invalid-settings' }` (frontend routes user to Settings).
- `connect` while interfaces are listed and every one is Off →
  `ApiError{ code: 'no-path' }` (frontend routes user to Paths). mqvpn reads an
  empty `paths` as "the default route" (Windows refuses it), which is not what
  the user set. With no interface listed, `connect` goes ahead.
- Commands never wait for the service; everything it does is
  event-driven.

## 5. Events (backend → frontend)

| Event | Payload | Cadence |
|---|---|---|
| `conn-state` | `{ conn, phase, connectedAtMs, sessionSeq, error? }` | On every change of `conn`, `phase`, `connectedAtMs` or `sessionSeq`, and to deliver a failure's error. `error` (an `ApiError`) present when `conn` is `'error'` (the link error; a `sessionSeq` change while `conn` stays `'error'` carries none), or when entering `'off'`/`'reconnecting'` due to a failure (§9.4). |
| `path-update` | `{ paths: PathSnapshot[], interfaces: NetInterface[] }` | Full arrays, on any path/interface change (link up/down, role change, status change). N ≤ 8 (`MQVPN_MAX_PATHS`), so full-array is cheap and removes ordering bugs. |
| `stats-tick` | `StatsTick` | About every 500 ms while `conn === 'on'`, from the service's counters (§9.6). Stops in every other state. |
| `reorder-stats` | `{ epochMs, delivered, gap, gapFilled, gapTimeout, residenceBuckets }` | About every 1000 ms while `conn === 'on'` and `reorderEnabled`, from the service's `stats.reorder` (§9.6). None from a service without the method. |
| `reconnect-pending` | `{ delaySec, attempt }` | When the service schedules a retry (a new `next_retry_at`). `delaySec` = time to it, rounded up. `attempt` is backend-counted: +1 per new retry time, 0 again once connected or in a new session. UI shows the retry countdown in the red banner. |
| `backend-error` | `ApiError` | Any failure not tied to a `conn-state` transition: settings write failed, the service refused a `connect`, `connect` while the backend is not attached, a session failure that leaves `conn` at `off` (§9.4). |
| `engine-message` | `EngineMessage` | One per event-log record that carries a message (§9.4), in order. An append, not full state: the frontend appends it to its list (cap 200, drop oldest). |
| `server-scheduler` | `SchedulerStatus` | While the session is `tunnel_ready` or `connected`, whenever the service's scheduler report differs from the last one emitted — normally once per tunnel-up, and for a session the GUI adopted (§9.3). Full state; the latest wins. |
| `negotiated` | `Negotiated` | While the session is `tunnel_ready` or `connected`, whenever the service's report differs from the last one emitted. Full state; the latest wins. |
| `redundant` | `{ paused: boolean }` | When `Snapshot.redundantPaused` changes. `paused` is `true` only while `conn` is `'on'` and the service reports redundant mode paused; it turns `false` when the session leaves `connected` or the link is lost. |
| `backend-info` | `{ mqvpnVersion, ipc }` (= `Snapshot.backend`) | On every attach to the service (`ipc: 'cmp'`, `mqvpnVersion` from its hello) and every loss of the link (`ipc: null`; `mqvpnVersion` keeps the last value). |

Invariants:

- `stats-tick` and `reorder-stats` fire **only** in `on`. A frontend
  receiving a `stats-tick` in another state ignores it (races at disconnect
  are possible).
- After `conn-state{ conn:'off' }`, path `status` fields become `null` in the
  next `path-update`; desired `role`s persist.
- **Session scope is `sessionSeq`.** It is a counter local to this app run,
  carried by `conn-state` and `Snapshot`. It increases when the backend shows
  a newer session of the service than before — the first one it sees after
  attaching (the first attach of the run, or an attach to another service
  instance), one whose `session.connect` it sent and the service accepted,
  one started by another program, a `session.reconnect` — and on nothing
  else: not when a session closes, not when the link is lost. When it
  changes, the backend has already emptied the message list and reset the
  reconnect `attempt`, `wasActive` and the rate history, and the frontend
  empties its message list and chart history and drops the banner on show
  (the last session's). Messages otherwise survive the
  session's end and a loss of the link, so a failure can still be read.
  Pressing Connect therefore clears the screen as soon as the service accepts
  the start, even while it is still resolving the server name.
- `serverScheduler` is cleared (no dedicated event) on a `sessionSeq` change
  and on any `conn-state` of `off`/`error`; it stays `null` until the next
  `server-scheduler`. `negotiated` follows the same rule with its event
  `negotiated`.
- Every `Snapshot` field that can change has an event that carries its new
  value: `conn`, `phase`, `connectedAtMs`, `sessionSeq` and `error` →
  `conn-state`; `interfaces`, `paths` → `path-update`; `messages` →
  `engine-message` (+ the `sessionSeq` rule); `serverScheduler` →
  `server-scheduler` (+ the rule above); `negotiated` → `negotiated` (same
  rule); `redundantPaused` → `redundant`;
  `backend` → `backend-info`; `settings` change only through the
  frontend's own `save_settings` / `set_path_role`. A window that took its
  snapshot before the backend attached, or that stays open across a service
  restart, ends up identical to one that reloads.
- Replay (§1.2) exception: `engine-message` is an append, so an event buffered
  during startup that the snapshot already contains is appended twice. The
  window is the webview reload of a live session; the duplicate is harmless.

## 6. Connection state machine

Backend states map from `mqvpn_client_state_t` (libmqvpn.h), which CMP
`session.state` reports by the same names in lowercase, except `IDLE` =
`starting` and `ESTABLISHED` = `connected` (§9.3):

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
(service unreachable)    error            —                 explicit error banner/state
```

Note — "Verifying server identity…": TLS server-certificate verification
completes inside the QUIC handshake, i.e. within libmqvpn's CONNECTING; there
is no separate observable state for it. The UI's four visible steps
are preserved as **presentation** (non-normative): on entering AUTHENTICATING
the frontend shows "Verifying server identity…" briefly, then
"Authenticating…". The wire (`phase`) carries only real, observable states —
the backend never synthesizes a phase it cannot observe.

`reconnecting` renders as: title "Connecting…", red banner
"Server unreachable — retrying in Ns" (from `reconnect-pending`).

**Kill switch while reconnecting:** from engine v0.23.0 the block holds
while the engine reconnects, on Linux, macOS and Windows (Windows through
v0.23.0-beta1 removed it on entering RECONNECTING: mqvpn#601). It starts with
the first connection on macOS and Windows, before it on Linux, and ends when
the session closes. The Linux package uses the system's engine, so this
depends on the installed `mqvpn` version there.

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
| `invalid-settings` | (pre-flight); `session.connect` error `1002` | "Server address and access key are required." |
| `no-path` | (pre-flight) | "Turn on at least one connection type" |
| `service-unavailable` | socket not found or refused; a hello without `instance_id` or the `session` capability; an error reply to `system.hello`, `events.list` or `events.subscribe` | "The mqvpn service isn't running." |
| `service-denied` | socket permission denied (the user is not in group `mqvpn`; macOS: the account is not an administrator) | "You don't have permission to use the mqvpn service. If you were just added to the mqvpn group, sign out and back in."; macOS: "Only administrator accounts can use mqvpn on this Mac." |
| `unreachable` | session `last_error.code` `1004`, `1005`, `1012` | "Can't reach the server. Check the address and your connection." |
| `tls-failed` | session `last_error.code` `1006` | "The server's identity couldn't be verified." |
| `auth-failed` | session `last_error.code` `1007` | "The access key was rejected. Check it with your server admin." |
| `protocol` | session `last_error.code` `1013` | "The server doesn't support this version of mqvpn." |
| `engine` | every other session `last_error.code`; a `session.connect` error other than `1002`/`1015` | "The VPN engine hit an internal error." |
| `ipc-lost` | socket EOF, read or write error; a request unanswered for 60 s | "Lost contact with the VPN engine." |
| `config-io` | settings write failed | "Couldn't save settings." |

`conn: 'error'` means only that the service cannot be reached: its error is
always `service-unavailable`, `service-denied` or `ipc-lost`. A session that
ends by itself is `off` with an error (§9.4), as before.

Every CMP error code maps to exactly one code (default `engine`), so new
service errors cannot break the mapping. `detail` carries the CMP error
message (or, for the link codes, the OS error or what the hello lacked).
The error banner shows `message`, with `detail` as its tooltip.

## 8. Settings persistence & config mapping

One persisted store, backend-owned:

- Linux: `$XDG_CONFIG_HOME/mqvpn-desktop/settings.json` (user-readable only)
- macOS: `~/Library/Application Support/mqvpn-desktop/settings.json` (user-readable only)
- Windows: `%APPDATA%\mqvpn-desktop\settings.json`

It holds `AppSettings` (including `authKey`, `pathRoles`, `pathBackup` and `serverPin`). A file
that does not parse is renamed to `settings.json.bad` (replacing an older
one) and the defaults load, so the next save does not overwrite it. GUI-only state
(theme, setupDone) stays in the frontend's `localStorage`: no §4 command
carries it. The mqvpn client config is a **JSON object generated at
`connect` time** from `AppSettings` and sent as the `config` member of
`session.connect` (§9.5); no config file is written, and the config is not
treated as a settings source.
Importing an existing `/etc/mqvpn/client.conf` is a later feature.

| AppSettings | default | mqvpn client JSON key |
|---|---|---|
| `serverAddr` | — (setup) | `server_addr` |
| `tlsServerName` | `""` | `tls_server_name`, trimmed, present iff non-empty — the name the certificate is checked against (and SNI); empty means `serverAddr`'s host |
| `authKey` | — (setup) | `auth_key` |
| `insecure` | `false`* | `insecure` |
| `serverPin` | `""` | `pin`, present iff non-empty. No check against `insecure: true`: the engine refuses both together (`CONFIG_INVALID`) |
| `killSwitch` | `true` | `kill_switch` |
| `autoReconnect` | `true` | `reconnect` + `reconnect_interval: 5` |
| `dnsOn`, `dns` | `true`, `"1.1.1.1"` | `dns: [dns]` present iff `dnsOn`; `save_settings` refuses a `dns` that is not an IPv4 or IPv6 address literal (`invalid-settings`) |
| `scheduler` | `"wlb"` | `scheduler` (`wlb` / `minrtt` / `failover`) + `request_server_scheduler: true` — mqvpn (v0.18.0+) negotiates per connection; the client's choice affects downloads only when the server allows it (`[Multipath] AllowClientScheduler = true`), otherwise the server's choice wins (the GUI says so, §10; uploads still follow the client's). The effective scheduler arrives as `server-scheduler` / `Snapshot.serverScheduler`, from `status.get` (§9.3). |
| `redundant` | `false` | `redundant: true\|false` (always emitted) — duplicates upload UDP packets on every path (TCP and downloads unchanged; up to N× data; only the `redundantPorts` when set). The GUI's mode radio: Throughput = `{wlb, false}`, Low latency = `{minrtt, false}`, Redundant = `{minrtt, true}`, Backup = `{failover, false}`. |
| — (follows `redundant`) | — | `cc: "bbr"` when `redundant`, else `"bbr2"` (mqvpn's default) — mqvpn recommends `bbr` with redundant mode: `bbr2` slows a path after random losses, which can leave it too slow for its full copy. Covers what the client sends; the server keeps its own for downloads. |
| `redundantPorts` | `""` | `redundant_ports: "4200,9000"` (the distinct ports, joined with `,`), present iff `redundant` and the list is non-empty. `save_settings` refuses an invalid list while `redundant` is on: `detail` "redundantPorts: Enter ports as a comma-separated list (1-65535)". An invalid stored list (a hand-edited file) is sent as its trimmed text, so the engine refuses the config rather than duplicating all UDP |
| `pathRoles`, `pathBackup` | `use` for every kind; backup = cellular | Backup split (`scheduler: failover`, `redundant: false`): `paths` = the `use` members that are not backups, `backup_paths` = those that are (present iff non-empty). Any other split: `paths` = every `use` member. The engine keeps 8 names, `paths` first (`MQVPN_MAX_PATHS`), under every split: of P primaries and B backups (B = 0 outside Backup) the backend keeps p = 0 if P = 0, else min(P, max(1, 8 − min(B, 8))) primaries and min(B, 8 − p) backups, the first of each. Spec `docs/superpowers/specs/2026-12-07-mobile-parity-design.md` "Split choice and Backup" |
| `reorderEnabled`, `reorderProfile`, `reorderPorts` | `false`, `cellular_bond`, `"443"` | iff `reorderEnabled`: `reorder: {"enabled": true}` and `reorder_rules: [{"proto":"udp","port":P,"profile":PROFILE}, …]` for the first 16 distinct valid ports. `save_settings` refuses no valid port while on: `detail` "reorderPorts: Enter at least one valid port" |
| `hybridEnabled`, `hybridTcpMode` | `false`, `auto` | iff `hybridEnabled`: `hybrid: {"enabled": true, "tcp": MODE}` |
| `pmtud` | `false` | `pmtud: true` iff on |
| — | — | `mode: "client"`, `tun_name: "mqvpn-desktop"`, `log_level: "info"` (fixed; the TUN name is not mqvpn's default `mqvpn0`, which `mqvpn-client@` units use: the two cannot both run with the same name) |
| `traySpeed` | `true` | — (the backend's tray reads it; changeable while connected) |
| `ipv6` | `true` | — until [GAP-1] lands; persisted but inert |

\* The default is `false` (secure by default); the setup assistant has a
toggle for it.

All fields apply at next connect. `role: 'off'` paths are excluded from the
generated `paths` array. Within `paths` and within `backup_paths`, interfaces
that are up come first: the engine starts on the first name and waits 5 s on a
dead one before it moves on.

**[GAP-1] `ipv6`**: mqvpn's client has no setting that turns IPv6 in the
tunnel on or off, so the value is stored and not applied.

## 9. Backend ⇄ mqvpn service

The client runs as a resident system service (Linux unit
`mqvpn-desktop.service`, macOS LaunchDaemon `dev.mp0rta.mqvpn.client`,
Windows service `mqvpn`); the backend is unprivileged and talks to it over the client management socket
(CMP, mqvpn `docs/client-mgmt-api.md`). **`status.get` is the only source of
connection, path, scheduler and redundant state and of the stats
counters**: state and counters come from one reply, so they cannot describe
two different sessions. Event records never write that state; they feed
`engine-message` and trigger error delivery (§9.4), and a notification wakes
the next `status.get`. A connect phase that lasts less than one poll round
trip can go unseen (the §6 sub-steps are presentation already).

### 9.1 Endpoint and the session worker

Endpoint: `MQVPN_CLIENT_ENDPOINT` when set and non-empty (only that path),
else per system: Linux `/run/mqvpn/client.sock`, then
`/var/run/mqvpn/client.sock`; macOS `/var/run/mqvpn/client.sock`; Windows
`%ProgramData%\mqvpn\client.sock` (`C:\ProgramData` when `ProgramData` is
unset or empty), an AF_UNIX socket as on the others. An open
that fails with permission denied is `service-denied`; any other failure is
`service-unavailable` (§7).

One worker thread owns the link. It is the only code that talks to the
service and the only caller of the core's session updates (`apply`,
`link`, `connect_accepted`, `on_record`, `stats_tick`); it also runs the
periodic interface scan. It handles one channel of messages:

| Message | From | Effect |
|---|---|---|
| `Line(n, text)` | reader thread of attach `n` | a reply or a notification (dropped unless `n` is the current attach) |
| `Gone(n, error)` | reader thread of attach `n`, or a failed write | EOF or error: `ipc-lost` with the error text as `detail` (dropped unless `n` is current) |
| `Connect(config)` | `connect` (already validated) | `session.connect` (§9.5); macOS: dropped with `backend-error` while a §9.2 prompt is open |
| `Disconnect` | `disconnect` | `session.disconnect` (§9.5) |
| `Visible(bool)` | window shown / hidden, tray menu | sets the cadence below; `true` also polls now, or attaches now if detached |
| `Quit(reply)` | app exit | §9.5 |

Nothing in it blocks on a reply. A request is written with an id and
recorded as pending under that id; its reply is handled when its line
arrives, however late. The core lock is taken only for a core call and its
emits (§1.2), never across I/O or the interface scan.

Deadlines (monotonic clock):

- *Poll*: at most one `status.get` in flight. A wake while one is in flight
  marks the poll dirty, and exactly one more is sent when it returns, so a
  burst of notifications costs at most two polls. No poll is sent while a
  `session.connect` awaits its reply: the service may start the session
  (and block on name resolution) before its reply leaves, and holding the
  poll keeps "Connecting…" immediate.
- *Cadence*: the periodic poll and the interface scan run every 500 ms
  while `conn` is not `off` or the window is visible, every 5 s otherwise
  (`off` and hidden in the tray). Notifications, command replies
  and `Visible(true)` wake the poll at once.
- *Watchdog*: a request unanswered for 60 s → the link is aborted with
  `ipc-lost`. Other lines do not make a request younger. The limit is above
  the longest name resolution: the service answers nothing while a session
  start resolves the server name.
- *Attach back-off*: 0.5 s, doubling to 5 s; reset by `Visible(true)` and by
  a completed attach.

The tray has its own thread; it sleeps until the worker signals that it
emitted something (plus a 1 s tick while a session is live). The worker only
signals and never waits on the UI.

### 9.2 Attach

0. Linux, first run: the socket is open to group `mqvpn` only. The first
   time in an app run that opening it is refused, the backend adds the user
   to the group through polkit (`pkexec usermod -aG mqvpn <user>`), unless
   the account already is a member — then only the login session is stale.
   Either way `service-denied` stays up until the user signs in again.
   Windows, first run: the same, once per app run, but the backend adds the
   account (by SID) to the local group `mqvpn` through a UAC prompt, unless
   it already is a member. Administrator accounts need this too: the app is
   not elevated.
   macOS: the first time in an app run that opening the endpoint fails for a
   reason other than permission and no LaunchDaemon plist exists, the
   backend runs the bundled install script through the system's
   administrator prompt, if the account is in group `admin` (a standard
   account could not use the service). After an attach whose first status
   shows no session, a service older than the bundled engine is replaced the
   same way. Refusing either prompt leaves things as they are until the app
   restarts. Neither happens while `MQVPN_CLIENT_ENDPOINT` is set: the script
   replaces the system LaunchDaemon, not the service the app talks to then.
   While a prompt is open, `connect` is refused (§4): the password, typed
   later, replaces the service and would drop a session started meanwhile.
1. Open the endpoint (§9.1) and send `system.hello`. The result must carry
   `instance_id` and the capability `session`, else `service-unavailable`.
   On success the core is linked: `backend-info` with `ipc: 'cmp'` and the
   hello's `endpoint_version` as `mqvpnVersion`. If `instance_id` names
   another instance than the last one, the core clears the session data
   (messages, `serverScheduler`, `wasActive`, `attempt`, rate history) and
   forgets the session it showed: generations are comparable only within one
   instance. If it is not the instance the event cursor belongs to, the
   cursor goes back to 0 (CMP sequences restart with the service process).
2. `events.list` from the cursor, page by page (`limit` 100), until a page
   adds nothing; then `events.subscribe` with `since` = the cursor.
   Notifications are taken only after the subscribe reply. A gap in the
   notified sequences, or `stream.overflow`, re-reads with `events.list`
   from the cursor. The cursor is the highest sequence handed to the core.
3. `status.get` → the core (§9.3).

An error reply to `system.hello`, `events.list` or `events.subscribe` is
`service-unavailable`. Any of these, `Gone`, or the watchdog detaches: the
core gets the link error — `conn-state` `error` with it, `backend-info` with
`ipc: null`, a `path-update` with every status `null`, `redundant` `false`
if it was paused — and the worker attaches again after the back-off.
Session data (the message list, `sessionSeq`) is kept across a detach.

### 9.3 State from `status.get`

| `status.get` member | Used as |
|---|---|
| `session.state` | `closed`, `starting` → `off`; `connecting` / `authenticating` / `tunnel_ready` → `connecting` with phase `contacting` / `authenticating` / `tunnelSetup`; `connected` → `on`; `reconnecting` → `reconnecting` |
| `session.generation` | the session the reply describes |
| `session.connected_at` | `connectedAtMs` |
| `session.next_retry_at` | `reconnect-pending` (§5) |
| `session.last_error` | the error content of §9.4, mapped per §7 |
| `paths[]`: `interface`, `state` | path status by interface name (`adding` → `pending`); a path without an interface name has no row (it only counts for `latencyMs`, §9.6); a `closed` entry gives way to a live path on the same interface |
| `paths[]`: `rx_bytes`, `tx_bytes`, `srtt_ms`; `traffic`: `rx_bytes`, `tx_bytes`, `dgram_sent`, `dgram_lost` | stats (§9.6) |
| `multipath.scheduler`: `requested`, `applied` | `SchedulerStatus.requested` / `server` |
| `multipath.redundant_paused` | `redundantPaused` |

A reply without `session.state` or `session.generation`, or with an unknown
state, is ignored.

Session rule: the core holds the generation it shows. A view, an accepted
connect (§9.5) or an event record (§9.4) of a higher generation first
switches the core to it — the session data is cleared, `sessionSeq`
increases, `conn-state` and `path-update` are emitted — and one of a lower
generation is ignored whole. Nothing else resets session data: not a
`closed` state (`session.reconnect` goes `connected → connecting` with no
`closed` between), not a loss of the link. The rule does not depend on what
arrives first.

From each view the core emits only what changed (§5): `conn-state`,
`path-update`, `reconnect-pending`, `server-scheduler`, `redundant`, and
`backend-error` for a failure delivered while `off` (§9.4). Path
statuses are shown while the session is live; `wasActive` is set only from
`connected` views (while reconnecting, mqvpn's paths describe the last
connection) and cleared when the path disappears. `server-scheduler` is
emitted in `tunnel_ready` and `connected` whenever `{requested, applied}`
differs from the last emitted value; there `applied` absent means the
server did not report one.

### 9.4 Event records: engine messages and failures

Each record, notified or listed, is handed to the core with its
`session_generation` (a record without one only moves the cursor) and
obeys the session rule. A record yields up to two things:

| Record | `EngineMessage` |
|---|---|
| `severity` `warning` / `error` | level `warn` / `error` |
| `type` `multipath.redundant_paused` / `multipath.redundant_resumed`, other severity | level `info` |
| any other | none |

`epochMs` is the record's `timestamp`; `text` its `message`, followed by
`": "` and `data.last_error.message` when the record has one. `notify` is
`true` only for a live record whose type is not `session.*`, `path.*` or
`multipath.*` (those already drive `conn-state`, `reconnect-pending`, the
failover banner and `redundant`). CMP 1.0 defines no other type that has a
message, so no record has `notify: true` today; the rule is for types a
later CMP adds.

**Failure**: a live `session.closed` or `session.reconnecting` record whose
`data.last_error` is not null. "Live" means not old: a notification, or a
listed record the GUI missed (listed while subscribed, or after a re-attach
to the same instance). Only the backlog listed from cursor 0 (first attach,
new instance) is old, so replaying it fills the list with the newest
session's messages without raising banners or errors. An accepted connect
(§9.5) ends the old backlog: what is listed after it is live, and the
session rule drops the records of older sessions.

Errors: the record is the trigger, the view is the content. A failure
marks its generation "failure due". The next `status.get` view of that
generation clears the mark and, if the view's `session.last_error` is set,
delivers it: attached to the `conn-state` it emits if `conn` changed to
`off` or `reconnecting`; else as `backend-error` if `conn` is `off`; else
dropped (the record is in the message list either way). If `last_error` is
empty, nothing is delivered: the service has withdrawn it (e.g. another
program disconnected right after the failure), and that reads "off without
an error". The trigger cannot be the view: a start that fails with no state
change (`closed` → `closed`), or fails twice the same way, leaves identical
views.

### 9.5 Commands and Quit

- `connect`: `session.connect` with `{ config }` (§8). A success reply names
  the `session_generation` the start will have: the core switches to it at
  once — `conn-state` `connecting` (phase `null`) with a new `sessionSeq`,
  and a `path-update` — and shows `connecting` until a view of that
  generation arrives. An error reply `1002` → `backend-error`
  (`invalid-settings`, `detail` = the service's message); `1015` (a session
  is already active) → nothing, the next poll shows that session; any other
  error → `backend-error` (`engine`). While not attached: `backend-error`
  with `Snapshot.error` (`service-unavailable` when there is none yet),
  and a detached worker tries to attach at once.
  A connect from the tray menu has no window to report to: if it ends in an
  error (a `backend-error`, or a `conn-state` with `error`) before `on`, the
  backend shows the window, where the banner is.
- `disconnect`: `session.disconnect`; its reply wakes the poll. Ignored while
  not attached.
- Quit (app exit; closing the window to the tray is not Quit): the worker
  drops later `Connect`s, sends `session.disconnect` (once attached, if an
  attach is under way), and after its reply polls `status.get` until a view
  reads `closed`; then it answers. The app waits at most 4 s. Detached, it
  attaches at once, without the back-off, and does the same; if that attach
  fails it answers. If the service is busy resolving a name for longer, the
  app exits with the disconnect sent but not yet handled. A GUI crash leaves
  the session up; the next start adopts it (§9.3).

### 9.6 Stats

A `status.get` sent at least 500 ms after the last sample is a sample.
Samples feed the rate meter only for the session the core shows; any view
while `conn` is not `on` resets the meter, as does a session switch. A sample whose poll is delayed is skipped, never queued. The first
sample after a reset yields no `stats-tick`, nor does one taken when the
clock did not advance; the latter leaves the last tick in place.

- `dlMbps` / `ulMbps`: Δ`traffic.rx_bytes` / Δ`traffic.tx_bytes` between two
  samples, divided by the measured time between them. `totalRxBytes` /
  `totalTxBytes` are the counters themselves.
- `perPath`: one entry per interface; the tunnel rate split by each
  interface's share of the summed per-path `rx_bytes` / `tx_bytes` deltas
  (per direction; 0 when no path moved bytes), so the values always sum to
  the total. Paths on the same interface are summed.
- `latencyMs`: the paths' `srtt_ms` weighted by their byte deltas (both
  directions); when no bytes moved, the lowest `srtt_ms` of the `active`
  paths; `null` when there is none. A path without an interface name counts
  here but has no `perPath` entry.
- `lossPct`: 100 × Δ`traffic.dgram_lost` / Δ`traffic.dgram_sent` over the
  samples of the last 5 s; `null` when nothing was sent.
- A counter that goes backwards counts as 0.

`reorder-stats`: while the last `status.get` showed `conn` `on` and
`reorderEnabled` is set, a `status.get` sent at least 1000 ms after the last
`stats.reorder` also sends one, never while one is unanswered. Each reply is
one event: `epochMs` is when it arrived; `delivered`, `gap`, `gapFilled` and
`gapTimeout` are the members `delivered`, `gap`, `gap_filled` and
`gap_timeout` (a missing one reads 0), cumulative for the service's current
connection, so a decrease means a new connection. `residenceBuckets` is
`residence_buckets`, the 12 cumulative wait-histogram counts, or `null` when
the member is not an array of 12 unsigned integers (a service older than it).
An error reply raises no error. JSON-RPC `-32601` (method not found) stops
the requests until the next attach; any other error, such as 1000
`unavailable` between sessions, is dropped and the next one goes out as usual.

## 10. Traceability — every UI element has a data source

| UI element | API source |
|---|---|
| Title-bar status dot (and tray icon) | `conn-state.conn` (+ degraded: while `on`, a `use` path with `wasActive` that is no longer active — interface down or status neither `active` nor `standby` (idle by design) — from `path-update`; a path that never became active does not count) |
| Tray icon + Connect/Disconnect menu | same sources as title dot; menu → `connect`/`disconnect` |
| Home connect button / status title | `conn-state` |
| Connect sub-steps ×4 | `conn-state.phase` (§6 note) |
| "Protected · MM:SS" | `connectedAtMs` (frontend clock) |
| ↓/↑ Mbps cards | `stats-tick.dlMbps/ulMbps` |
| "Using N of M connections" + bars | N = paths in use whose `status` is `active`, M = paths in use on a connected interface; bars from `stats-tick.perPath`, share = path rate / total |
| Paths cards: status dot/label | §11 mapping over `path-update` |
| Paths role segmented (Use / Backup / Off under the Backup split, else Use / Off; Setup: Use / Off under every split) | §11 over `path-update` (`role`, `backup`) and `settings` (split); `set_path_role` → confirmed by `path-update` |
| Paths intro line | `settings` split: Backup → "Use carries your traffic. Backup stays idle until no Use connection works. Off leaves it out."; else the Use / Off line |
| Settings lock | `conn-state.conn` ∈ {`connecting`, `on`, `reconnecting`}: every Settings control and the Paths role control are disabled, and Settings shows "Disconnect to change settings." at the top |
| Server scheduler warning banner | `serverScheduler`: `server == null` → warn "The server doesn't report its traffic mode — your choice may only affect uploads."; `server != requested` → warn "The server kept `<server label>` — your `<requested label>` setting isn't applied. Check AllowClientScheduler on the server."; equal → no banner. Labels: `wlb` → "Throughput", `minrtt` → "Low latency", `failover` → "Backup", anything else → the raw name; `<requested label>` is "Redundant" when `settings.redundant` (it requests `minrtt`). Both banners auto-dismiss after 8 s and are soft (a generic error may replace them) |
| Settings "✓ applied by the server" | `serverScheduler` while connected, on the "How traffic is split" row of the saved split (the selected row unless an edit is held back or a save failed): equal → "✓ applied by the server" (`--t2`); different → "not applied by the server" (`--orange`); unknown (`null`) or not connected → nothing |
| Settings "How traffic is split" rows | `settings.scheduler` + `redundant` (§8 radio): Throughput, Low latency, Redundant, Backup |
| Settings Redundant "UDP ports" field | `settings.redundantPorts`, shown under the selected Redundant row; helper "Leave empty to copy all UDP. Up to 16 ports, comma-separated." or the field error (frontend rule, same as `save_settings`) |
| Settings "Choose backup connections ›" | frontend-only: under the selected Backup row, switches to Paths |
| Settings "Smooth out packet order" + Profile, "UDP ports" | `settings.reorderEnabled` / `reorderProfile` / `reorderPorts`; open while on; field error or helper "Comma-separated, e.g. 443"; warnings (`--orange`) "Only the first 16 ports take effect" (more than 16 distinct valid ports) and "Invalid ports ignored: …" (frontend scan of the text) |
| Settings "TCP boost" + "TCP mode" | `settings.hybridEnabled` / `hybridTcpMode`; caption "Carry TCP over its own lane — `<Auto\|Stream\|Raw>`"; open while on |
| Settings "Adjust packet size automatically" | `settings.pmtud` |
| Settings field errors (`--red`) and Home connect dimmed | frontend rule (§8, as `save_settings` checks): an invalid field holds back its own group from saving; while any field is invalid and `conn` is `off`/`error`, the connect button is at 50 % opacity and does nothing |
| Settings "Engine messages (N)" list | `Snapshot.messages` + `engine-message`; newest first; row = time `HH:MM:SS` from `epochMs`, level dot (error `--red`, warn `--orange`, info `--t2`), `text`; empty → "No messages." |
| Redundant banners | `redundant` (and `Snapshot.redundantPaused` on load): `paused: true` → warn "Redundant paused — no connection can carry your uploads alone, so each packet is sent once until one can."; `paused: false` while `on` → ok "Redundant resumed — sending copies on every connection again."; `paused: false` in any other state → no banner (mqvpn resets the pause without notice when the session leaves `connected`) |
| Engine message banners | `engine-message` with `notify: true` → error "mqvpn reported an error — see Engine messages in Settings." / warn "mqvpn reported a warning — see Engine messages in Settings.". The generic two auto-dismiss after 8 s and fill an empty slot only, except that a generic error also replaces a generic warning or a scheduler banner; they never replace failover, reconnect, TLS, redundant or another generic error banner |
| Failover banner | derived: a `use` path leaves `active` while `on` (frontend rule). Copy: "`<lost>` lost — traffic continues on `<remaining>`." / "`<path>` is back — sharing traffic across both connections again."; names are the interface display name, or the ifname when two paths share one; several names join with " and "; no remaining path → no failover banner, the reconnect banner takes over; under the Backup split only a non-backup path is announced: its loss shows the "lost" copy while a backup is `active` or `standby`, its return clears the banner without the "is back" copy, and a backup leaving or returning to `active` shows nothing (the Paths status and rate bar carry that) |
| Reconnect banner + countdown | `reconnect-pending` |
| Stats Download/Upload charts + details | `stats-tick` — totals from `dlMbps`/`ulMbps`, one line per path from `perPath[].dlMbps`/`ulMbps` (60-sample ring, frontend) |
| Stats "Reorder recovery" / "Buffer wait" charts | `reorder-stats` (frontend history of the last 30 s, one sample per event; emitted by the backend only in `on` (§5); the first event, and one where any counter or bucket went down, is a new baseline with no sample; cleared on a `sessionSeq` change). Recovery: stacked bars of Δ`gapFilled` / Δt (`--green`, "recovered") and Δ`gapTimeout` / Δt (`--red`, "lost"), legend "%.1f/s" of the last sample, top label "<N>/s". Wait: paired bars of the p50 (`--accent`) and p99 (`--orange`) wait of each second from the `residenceBuckets` deltas (bucket 0 excluded), the overflow bucket drawn at 512 ms and shown ">512 ms"; `residenceBuckets` `null` → no wait bars and "-"; top label on the 1-2-5 ladder in ms. Shown while `on`, `settings.reorderEnabled` and at least one `reorder-stats` arrived this session, so a service without `stats.reorder` leaves them out |
| Stats "Packets delivered", "Out-of-order gaps", "Recovered in buffer", "Lost to timeout" | the last `reorder-stats` `delivered` / `gap` / `gapFilled` / `gapTimeout`, with thousands separators; shown with the reorder charts |
| Stats Latency / Packet loss | `stats-tick.latencyMs` / `lossPct` — real values from the service's per-path srtt and datagram counters (§9.6); `null` → "—" |
| Settings rows | `get_settings` / `save_settings` |
| "Paste connection link" (Settings → Server, Setup server step) | frontend reads the clipboard only when clicked → `parse_link`; enabled while connected. `"invalid"` → dialog "This is not a valid mqvpn link", `"unusableKey"` → "This link's access key can't be used in the app" (button "OK"); a second paste while a dialog is shown is ignored |
| Link dialog "Add this server?" | the `parse_link` result, kept outside the view state (it carries the key): "Server" `serverAddr`, "Security" "Server key pinned" (`serverPin` non-empty) / "Verified by certificate"; "This replaces your current server (`<settings.serverAddr>`)." when one is set; while the Settings lock holds, "Disconnect first" (`--orange`) and "Use server" disabled. "Use server": settings invalid with the link applied → "Fix this in Settings first: `<first field error>`"; else earlier edits are saved, then one `save_settings` with `serverAddr`, `authKey`, `serverPin`, `insecure: false`, `tlsServerName: ""`; the form changes only after it succeeds (and hides a shown key); a failed save → "Couldn't save the server. Try again." and nothing changes. "Cancel" / Escape close it, except while saving |
| "Server key pinned" + "Remove" (Settings → Server, Setup) | `settings.serverPin` non-empty: replaces the "Trust self-signed certificate" row; "Remove" saves `serverPin: ""` |
| Server footer | `settings.serverAddr` |
| Setup step 3 interface list | `Snapshot.interfaces` + `path-update` |
| "mqvpn 0.5.0 · MASQUE…" fine print | `Snapshot.backend.mqvpnVersion` + `backend-info` |
| Demo: simulate a Wi‑Fi drop (dev builds) | frontend-only: dev builds keep a simulated store; not a backend API (an unprivileged backend cannot induce a real drop) |

## 11. Path presentation mapping (normative)

Role shown: `off` when `role == 'off'`; otherwise, while the split on screen
is Backup (`scheduler: failover`, `redundant: false`), "Backup" when
`backup`, else "Use"; under any other split "Use" (`backup` is kept, not
shown). Setting "Backup" sends `{ role: 'use', backup: true }`, "Use" under
Backup `{ role: 'use', backup: false }`, "Off" `{ role: 'off' }`; Use / Off
outside Backup and on Setup send no `backup`. Under Backup a backup leaving or
returning to `active` raises no failover banner (§10); its row here carries
the change.

Evaluated top-down per path; first match wins:

| # | Condition | GUI label |
|---|---|---|
| 1 | `interfaces[ifname].up == false` | "Not connected" (dimmed) |
| 2 | `role == 'off'` | "Off" |
| 3 | `status ∈ {degraded, closed}` (interface up) | "Lost" |
| 4 | `on` ∧ `status == 'standby'` | "Standby" *(engine-reported; a backup path stays `standby` also while it carries traffic)* |
| 5 | `on` ∧ `status == 'active'` | "Active" |
| 6 | otherwise (`pending`, or session not on) | "Ready" |

Real causes behind row 3: `degraded` = transport failing while the link is
up (retry/backoff in progress); `closed` with the interface up = retries
exhausted or peer abandoned the path. Carrier loss usually flips
`up == false` first and lands in row 1, "Not connected"; the red "Lost"
state corresponds to rows where the link still looks up. Colors and opacity
are the frontend's, not this document's.

## 12. Versioning

This contract is versioned with mqvpn-desktop (currently v1, pre-1.0: fields
may be added freely; renames/removals require a migration note in this file).
The frontend must tolerate unknown fields in every payload.

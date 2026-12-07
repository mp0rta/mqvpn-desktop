# mqvpn Client-Mode Control API — Design Proposal (v1, rev7)

> **Superseded** by mqvpn's `docs/client-mgmt-api.md` (the client management
> protocol the backend uses, [`gui-backend-api.md`](./gui-backend-api.md) §9).
> Kept for the open upstream asks it lists: the client `ipv6` knob (§7.3) and
> leak-free reconnect (§12.3).

Status: **draft — to be proposed upstream** (target repo: `mp0rta/mqvpn`,
eventually as `docs/control-api-client.md` + implementation)
Consumer: mqvpn-desktop backend ([`gui-backend-api.md`](./gui-backend-api.md) §9).
Written against mqvpn v0.17.0 (`libmqvpn.h` callback ABI 3,
`docs/control-api.md`, `src/platform/linux/control_socket.c`).

<details><summary>Revision changelog — remove at merge</summary>

rev6 → rev7 (2026-10-20):
- §11 Phase A: the per-path status line with `(<iface>)` is merged upstream
  as mqvpn #411 (on `main` after v0.18.0).
- Scheduler negotiation ships in v0.18.0 (§5.2 note).

rev5 → rev6 (M2 sidecar decisions, 2026-10-18):
- §11 Phase A: the per-path status line `path <handle> (<iface>) -> <status_label>`
  is implemented on mqvpn branch `feat/path-line-iface` (pending merge after
  v0.18.0; no PR number yet). `<iface>` is `?` when unknown; status labels
  are lowercase on every platform.
- §7.1/§7.2 (and §5.6 role terms): mqvpn-desktop dropped the Backup role
  (2026-10-18) and no longer needs per-path roles ([GAP-2] dropped). The
  sections stay as an upstream proposal.
- Scheduler negotiation (`RequestServerScheduler`/`AllowClientScheduler`)
  landed on mqvpn `main` after v0.17.0, not in the tag; rev5's wording that
  v0.17.0 negotiates it is corrected in the §5.2 note.

rev4 → rev5 (re-grounded on mqvpn main, v0.17.0, 2026-10-14):
- Grounding bumped v0.15.1 → v0.17.0 / callback ABI 2 → 3. Re-verified on
  main: control socket is still server-only, no role API, no `unix:` support
  — the proposal's gaps all remain open; the four Phase-A log lines are
  byte-identical (platform_linux.c:212/232/275/302).
- §3.3 added: sidecar operation (socket path/ownership handoff via
  `--control-socket-owner`, ready log line, residue sweep). §3.1 scoped to
  daemon mode.
- §5.2: `tunnel` gains `scheduler` — mqvpn `main` after v0.17.0 negotiates the scheduler per
  connection (`RequestServerScheduler`/`AllowClientScheduler`) and reports
  the effective one in `mqvpn_tunnel_info_t` (ABI 3).

rev3 → rev4 (review round 3):
- §11 Phase A: the stability ask now includes extending the per-path status
  line with the interface name — the handle alone cannot be joined to an
  interface after mid-session path recovery (handles are monotonic, never
  reused).
- §5.1: corrected what Phase B replaces — the OS-interface-counter stats
  approximation; log parsing is retained for lifecycle transitions until
  `watch`.

rev2 → rev3 (review round 2):
- §10 stub removed; former §11–13 renumbered §10–12; internal and companion
  references updated.
- §5.5 `disconnect` restated behaviorally: the listener must also trigger
  the platform's shutdown path — merely reaching CLOSED does not exit the
  CLI. Flag mechanics left to the implementing PR.
- §5.6 re-enable cost qualified: ≈ 1 RTT only when the peer has path-ID/CID
  budget; otherwise the library's backoff retry applies, and repeated
  off/on toggling consumes path-IDs against the peer's MAX_PATH_ID budget.
- §6 scope corrected: 500 ms polling bounds *edge detection* only; consumers
  needing every intermediate transition (the GUI's connect phases) keep a
  push source (stderr log) until `watch` ships. Liveness/heartbeat noted as
  an open Phase-D question.
- §7.1: runtime-role vs config-role precedence defined (runtime wins for the
  slot's lifetime; config seeds the initial role).
- §11 Phase A: log-line grammar single-homed in `gui-backend-api.md` §9.1
  (that section is gone since rev11: the backend no longer parses the log)
  (it gains a fourth line — the platform's per-path status line); concrete
  strings get pasted into the upstream issue when filed.
- §4 stale-docs aside shortened to a reference.

rev1 → rev2 highlights: `off` role redesigned from frozen (no draft-21 wire
codepoint — server would keep scheduling downlink) to orderly PATH_ABANDON;
256 KB response cap corrected; `disconnect` shutdown semantics fixed;
labels-only responses; `role` capability-gated; `watch` deferred to Phase D
and trimmed (no seq/tick); required internal getters listed (§7.4).

KEPT (defended): `disconnect` in v1 (daemon path + tooling); `watch` retained
as the fixed Phase-D shape; dual role vocabulary (transport terms here,
`use`/`backup`/`off` in the GUI — two audiences, single-homed per audience).
</details>

---

## 1. Motivation

mqvpn's control API (`docs/control-api.md`) is **server-mode only**. A GUI
client (and any local tooling: status bars, scripts, a client-side
`mqvpn --status`) needs the same observability on the client side:

- connection lifecycle (the 7-state `mqvpn_client_state_t` machine),
- per-path status and counters (`mqvpn_client_get_paths` already exposes
  per-path `status`, `srtt_ms`, `bytes_tx/rx` in-process — nothing publishes
  them out-of-process today; the sole control-socket instantiation is the
  server path),
- aggregate stats (`mqvpn_client_get_stats`),
- runtime path-role control (Use / Backup / Off per interface) — the one
  genuinely new capability (§5.6, §7).

Non-goals (v1): remote administration (endpoint stays local-only), config
reload, session start (`connect` — see §11 Phase D), client FEC/reorder
introspection (future, capability-gated).

## 2. Design constraints

1. **Maximum reuse of the server control API.** Same JSON conventions, same
   `{"ok":…}` envelope, same framing and size limits, same compatibility
   rules (`control-api.md` §7). One mental model, and the
   `src/platform/linux/control_socket.c` structure/helpers carry over.
2. **The sans-I/O core stays sans-I/O.** The listener lives in the platform
   layer (like the server's), calls only getter APIs from the tick thread,
   and never blocks it.
3. Events (Phase D `watch`) serialize the existing **callback ABI v3**
   (`state_changed`, `path_event`, `mtu_updated`, `tunnel_config_ready`,
   `tunnel_closed`, `reconnect_scheduled`) 1:1 — no new observation points.
   The core additions v1 does need are small and listed in §7.4.

## 3. Transport & endpoint

### 3.1 Default: local socket (daemon mode)

| Platform | Endpoint | Authorization model |
|---|---|---|
| Linux (and future macOS) | `unix:/run/mqvpn/client.sock` | Filesystem permissions: dir `0750 root:mqvpn`, socket `0660 root:mqvpn` — the GUI user joins group `mqvpn`. |
| Windows | `\\.\pipe\mqvpn-client` | Pipe ACL restricted to SYSTEM, Administrators, and the interactive user that launched the session; exact mechanism defined in the Windows implementation phase. |

Rationale — the server API chose TCP loopback and documents "no auth"; that
is acceptable for a server host but not for a client desktop, where any local
process could otherwise disconnect the VPN or read the server address. A
filesystem-permission (resp. ACL) model gives per-user authorization with
zero protocol-level auth machinery.

### 3.2 Configuration

Reuses the existing `[Control]` section / `control_listen` config key
(`src/config.c:584`) with a scheme prefix, plus a CLI flag:

```ini
[Control]
Listen = unix:/run/mqvpn/client.sock   # client default when GUI-spawned
# Listen = 127.0.0.1:9091              # TCP loopback opt-in (same "no auth" warning as server)
```

```bash
mqvpn --config client.conf --control-socket /run/mqvpn/client.sock
```

- No `[Control]`/flag → **no listener** (today's behavior; zero-cost opt-in).
- Parser note: today's `control_listen` value parser requires `host:port`
  and hard-errors on anything else, so accepting `unix:` is part of this
  change — and a `unix:` value handed to an **old** binary is a startup
  config error, not silently ignored. Packaging/docs must say so.
- In server mode, `unix:` values become valid too (additive; TCP stays the
  server default for exporter compatibility).
- Non-loopback TCP emits the same startup WARN as the server API.

### 3.3 Sidecar operation (GUI-spawned, pre-daemon)

§3.1's group model assumes an installed daemon; a GUI-spawned sidecar runs
as root but belongs to one user, so ownership is handed to that user
instead:

- The spawner chooses the path (short, under the user's runtime dir —
  `sun_path` is 108 bytes) and passes
  `--control-socket <PATH> --control-socket-owner <uid>`; the elevated
  helper fills `<uid>` from `PKEXEC_UID`. mqvpn binds, then
  `fchown(uid)` + `chmod 0600` before listening — only that user's
  processes can control the VPN, with no group setup at install time.
- Listener readiness is announced on stderr. The in-flight CMP
  implementation (`feat/client-mgmt-ipc-phase1`) already emits
  `mgmt ipc listening on <path>` — that exact line is the ready marker and
  belongs in the stable-log-line set (consumers connect only after seeing
  it, so no ECONNREFUSED retry loop is needed).
- A stale socket file (previous crash) is unlinked at bind; the spawner
  also sweeps leftovers before launch.

Rejected alternatives, for the record: fd passing (pkexec preserves stdio
only), reverse connection (mqvpn dials the GUI — solves ownership but
breaks the one-request-per-connection framing shared with the server API),
proxying commands through the elevated helper (privileged code should stay
too dumb to parse JSON).

## 4. Framing & limits

Identical to `control-api.md` §1/§3/§4:

- newline-terminated UTF-8 JSON objects; request ≤ 4 096 bytes (`CTRL_MAX_REQ`)
- one request per connection; response `{"ok":…}\n`, then close
  (Phase D `watch` is the sole streaming exception, §6)
- idle timeout 5 s pre-request; max 8 concurrent connections
- response overflow guard at `CTRL_MAX_RESP_BYTES` = **256 KB** →
  `{"ok":false,"error":"response too large"}` (stale upstream figure —
  see §12.1). `MQVPN_MAX_PATHS = 8` keeps every v1 response well under 4 KB
  in practice.

## 5. Commands

### 5.1 `get_build_info`

Server-compatible, extended with mode and capability discovery (additive):

```json
{"ok":true,"version":"0.16.0","scheduler":"wlb","fec_enabled":0,
 "mode":"client",
 "capabilities":["client_control_v1"]}
```

`capabilities` is the feature-detection mechanism for consumers (with
`client_control_v1` the GUI replaces its OS-interface-counter stats
approximation with real counters; log parsing stays for lifecycle
transitions until `watch`). Defined strings: `client_control_v1`
(§5.2–5.5), `set_path_role`
(§5.6), `watch` (§6), `session_control` (Phase D `connect`). Unknown strings
are no-ops for consumers.

### 5.2 `get_state`

```json
{"cmd":"get_state"}
```

```json
{"ok":true,
 "state":"established",
 "state_since_sec":128,
 "server":"203.0.113.1:443",
 "tunnel":{"assigned_ip":"10.0.0.2","assigned_prefix":24,
           "server_ip":"10.0.0.1","mtu":1382,
           "assigned_ip6":null,"scheduler":"wlb"}}
```

| Field | Type | Description |
|---|---|---|
| `state` | string | `idle` \| `connecting` \| `authenticating` \| `tunnel_ready` \| `established` \| `reconnecting` \| `closed`. Labels only — this API ships no raw enum values (§10). |
| `state_since_sec` | uint64 | Seconds in the current state (getter: §7.4) |
| `server` | string | Configured server endpoint (as configured; no DNS re-resolution) |
| `tunnel` | object \| null | From `mqvpn_tunnel_info_t`; `null` unless a tunnel config has been received this session. `assigned_ip6` null when `has_v6 == 0`. `tunnel.scheduler` = the server's effective scheduler for this connection (ABI 3; scheduler negotiation since v0.18.0); `null` when `has_server_scheduler == 0` (older server). |

### 5.3 `get_stats`

Client-side serialization of `mqvpn_client_get_stats` (`mqvpn_stats_t`),
field names matching the server's `get_stats` where semantics match:

```json
{"ok":true,
 "bytes_tx":123456,"bytes_rx":654321,
 "dgram_sent":1000,"dgram_recv":990,"dgram_lost":4,"dgram_acked":992,
 "srtt_ms":23,
 "pkts_lane_tcp":0,"pkts_lane_dgram":0,"pkts_lane_raw":0,
 "pkts_lane_tcp_dropped":0,"tcp_flows_active":0,"tcp_flows_total":0,
 "tcp_flows_rejected":0,"raw_markers_active":0}
```

`srtt_ms` is the client-only addition (aggregate smoothed RTT). Hybrid-lane
counters follow `control-api.md` §5.4 semantics (client column). Session
duration comes from `get_state.state_since_sec`, not a stats field.

### 5.4 `get_paths`

Serialization of `mqvpn_client_get_paths` (`mqvpn_path_info_t[]`):

```json
{"ok":true,"n_paths":2,"paths":[
  {"handle":0,"name":"wlan0","status":"active",
   "role":"available","srtt_ms":21,"bytes_tx":9000,"bytes_rx":81000},
  {"handle":1,"name":"eth0","status":"standby",
   "role":"standby","srtt_ms":34,"bytes_tx":100,"bytes_rx":90}]}
```

| Field | Type | Description |
|---|---|---|
| `handle` | int64 | `mqvpn_path_handle_t` — stable for the path slot's lifetime; the addressing key for `set_path_role` |
| `name` | string | Interface name from `mqvpn_path_desc_t.iface`. May be `""` for embedders that omit it; consumers then key on `handle` (config-file-driven sessions always have names). |
| `status` | string | `pending` \| `active` \| `degraded` \| `standby` \| `closed` (via `mqvpn_path_status_string`) |
| `role` | string | **Only with the `set_path_role` capability.** Desired role: `available` \| `standby` \| `off` (§5.6). Role is intent; `status` is observed lifecycle. Absent before Phase C. |
| `srtt_ms`, `bytes_tx`, `bytes_rx` | int / uint64 | From `mqvpn_path_info_t` |

Per-path **rates** are intentionally not in the API: consumers derive them by
polling deltas at their own cadence. (This corrects the earlier
mqvpn-desktop assumption that client rates require OS interface counters —
the library already accounts per-path bytes.)

### 5.5 `disconnect`

```json
{"cmd":"disconnect"}
```
```json
{"ok":true}
{"ok":false,"error":"not connected"}
```

Calls `mqvpn_client_disconnect()` on the tick thread and **requests process
shutdown**: the listener must trigger the platform's shutdown path, because
merely reaching CLOSED does not exit the CLI (only the signal handler's
shutdown request does today). The process exits once the state machine
reaches CLOSED. A future daemon mode replaces the exit policy (process stays
alive), same IPC.

### 5.6 `set_path_role` *(capability: `set_path_role`)*

```json
{"cmd":"set_path_role","handle":1,"role":"standby"}
```
```json
{"ok":true}
{"ok":false,"error":"unknown handle"}
{"ok":false,"error":"invalid role"}
{"ok":false,"error":"last available path"}
```

Sets the **desired role** of a path slot; requires the new core API (§7.1).

mqvpn-desktop no longer needs the `standby`/Backup role (2026-10-18); its GUI uses `available` (Use) and `off` only.

| role | Wire mechanism (draft-21 / RFC-track multipath) | Meaning | GUI term |
|---|---|---|---|
| `available` | PATH_STATUS: Available (`xqc_conn_mark_path_available`) | Carries traffic under the scheduler's policy | Use |
| `standby` | PATH_STATUS: Backup (`xqc_conn_mark_path_standby`) | Validated, kept warm; used only when no available path can carry traffic | Backup |
| `off` | Orderly path abandon (`PATH_ABANDON`, non-blocking; slot's platform fd retained) | No traffic in either direction, guaranteed — the path ceases to exist at the transport | Off |

Design note — why `off` is an abandon, not a freeze: xquic exposes
`xqc_conn_mark_path_frozen`, but MP_FROZEN is an xquic vendor extension with
**no wire codepoint on draft-21** (the operative multipath version); marking
a path frozen is local-only — the server would keep scheduling downlink onto
it, silently violating "Off". Abandon is signaled to the peer, both
directions stop, and draft-21's dynamic path-ID issuance makes the slot
reusable.

Re-enable cost (`off → available|standby`): the path is re-added and
re-validated — ≈ 1 RTT (PATH_CHALLENGE) **when the peer has path-ID/CID
budget available**; when issuance lags, the library's backoff retry applies.
Repeated off/on toggling consumes path-IDs against the peer's MAX_PATH_ID
budget, so implementations should not rapid-cycle roles.

`"last available path"`: a role change is rejected if it would leave zero
`available`, non-degraded paths while ESTABLISHED. The caller must first
promote another path (the GUI prevents this state too).

## 6. `watch` — event stream *(capability: `watch`, Phase D)*

Deferred to Phase D. Through Phase C, consumers poll §5.2–5.4 — which bounds
**edge detection** to the poll interval but does not capture every
intermediate transition; consumers that need each transition (e.g. the GUI's
connect phases) keep a push source meanwhile (the GUI keeps mqvpn's stderr
log stream authoritative for transitions — `gui-backend-api.md` §9). The
Phase-D shape, fixed now so Phase B/C don't paint it out:

```json
{"cmd":"watch"}
```

Response: one initial snapshot line (§5.2 + §5.4 merged), then one JSON
object per event, until either side closes:

```json
{"ok":true,"snapshot":{"state":"connecting","paths":[…]}}
{"event":"state","old":"connecting","new":"authenticating"}
{"event":"path","handle":0,"name":"wlan0","status":"degraded"}
{"event":"tunnel_config","tunnel":{…}}
{"event":"mtu","mtu":1360}
{"event":"reconnect_scheduled","delay_sec":5}
{"event":"closed","reason":"timeout"}
```

- Events serialize the client callback ABI v3 1:1 (`state` ↔
  `state_changed`, `path` ↔ `path_event`, `tunnel_config` ↔
  `tunnel_config_ready`, `mtu` ↔ `mtu_updated`, `closed` ↔ `tunnel_closed`,
  `reconnect_scheduled` ↔ same). No IPC-only event kinds.
- **Slow consumer policy:** if an event cannot be written without blocking,
  the server closes the connection. Recovery is uniform: reconnect +
  snapshot. This keeps the tick thread non-blocking with no queues. A close
  may truncate the final line — consumers must discard a partial trailing
  line at EOF.
- Stats are **not** streamed: counters are pull-only, keeping `watch`
  traffic proportional to real state changes.
- `watch` connections count toward the 8-connection cap.
- Open question for Phase D: socket EOF detects a dead process but not a
  wedged-alive one; whether `watch` needs a heartbeat (or consumers pair it
  with polling) is decided when Phase D lands.

## 7. New core surface required

### 7.1 `mqvpn_client_set_path_role`

> mqvpn-desktop no longer needs this (2026-10-18): the GUI dropped the Backup role and offers only Use / Off. Kept as an upstream proposal.

```c
typedef enum {
    MQVPN_PATH_ROLE_AVAILABLE = 0,
    MQVPN_PATH_ROLE_STANDBY   = 1,
    MQVPN_PATH_ROLE_OFF       = 2,
} mqvpn_path_role_t;

/* Set the desired role for a path slot. Persists for the slot's lifetime
 * (survives DEGRADED→recovery and reconnects); applied whenever the path
 * is in an operational class. OFF abandons the transport path but keeps
 * the slot + fd platform-attached for re-add. Returns MQVPN_OK,
 * MQVPN_ERR_INVALID_ARG (bad handle / role), MQVPN_ERR_INVALID_STATE
 * (would leave zero available paths). Tick-thread only. */
MQVPN_API int mqvpn_client_set_path_role(mqvpn_client_t *c,
                                         mqvpn_path_handle_t path,
                                         mqvpn_path_role_t role);
```

Behavioral requirements (implementation detail belongs to the PR):

- Role survives path recovery and Level-2 reconnects; the FSM re-applies it
  when the path re-enters an operational class, and the existing
  peer-notification mirror announces the class via PATH_STATUS.
- Precedence: the config (§7.2) seeds each slot's initial role; a
  runtime-set role wins for the slot's lifetime, including across
  reconnects.
- The public `status` projection is **not** overloaded: role is reported
  separately (§5.4).
- **Scheduler audit required before landing:** each mqvpn scheduler
  (`minrtt`, `wlb`, `wlb_udp_pin`, `backup_fec`) must be audited for how it
  treats standby paths — unverified today. `backup_fec`'s own standby
  designation must compose with user roles (proposal: user roles narrow the
  candidate set the scheduler picks from).

### 7.2 Config: per-path roles

> mqvpn-desktop no longer needs this (2026-10-18; [GAP-2] dropped): the GUI offers only Use / Off, and Off is simply omission from `paths`. Kept as an upstream proposal.

```json
"paths": ["eth0", {"iface":"wlan0","role":"standby"}]
```
```ini
[Multipath]
Path = eth0
Path = wlan0, role=standby
```

Valid `role` tokens: `available` (default), `standby`. (`off` is not a
config token — an "off" path is simply omitted from `paths`; the GUI owns
that translation.) String/bare entries keep today's semantics. Additive for
both loaders. Formerly resolved mqvpn-desktop [GAP-2] (dropped).

### 7.3 Config: client `ipv6` knob

```json
"ipv6": true
```

Client-side: when `false`, the platform layer skips configuring the assigned
v6 address/routes even if the server assigns one (`has_v6 == 1`). Default
`true` (today's behavior). Resolves mqvpn-desktop [GAP-1].

### 7.4 Internal getters (Phase B)

Small additions, platform-consumable (not necessarily public ABI):

- state-entry timestamp (for `get_state.state_since_sec`) — the client
  tracks state but exposes no residence time today
- read access to the last-received `mqvpn_tunnel_info_t`
  (for `get_state.tunnel`) if the platform layer doesn't already cache it

## 8. Error reference (client-mode additions)

| Error string | Returned by |
|---|---|
| `"unknown handle"` | `set_path_role` |
| `"invalid role"` | `set_path_role` |
| `"last available path"` | `set_path_role` |
| `"not connected"` | `disconnect` when state is IDLE/CLOSED |
| (all `control-api.md` §6 generic errors) | any command |

## 9. Security considerations

- The socket exposes: server endpoint (host:port), interface names, traffic
  counters, and control verbs (disconnect, role changes). It does **not**
  expose the auth key or TLS material — nothing in §5 carries secrets, and
  that is an invariant for future commands.
- UDS/pipe permissions are the authorization model (§3.1). TCP loopback
  opt-in inherits the server API's documented "no auth" posture and WARN.
- `watch` consumers cannot slow the data plane: the slow-consumer policy
  (§6) sheds them instead of buffering.

## 10. Compatibility & versioning

`control-api.md` §7 rules apply unchanged (additive = minor; rename/remove =
major). Capability strings (§5.1) gate consumer behavior; version numbers
are for humans.

Deviation from the server API, deliberate: responses carry **labels only**
(no raw `state`/`status` integers). The server API ships both because its
numerics predate the labels; a new API has no consumers to keep compatible,
and the server doc itself marks its numerics "legacy — prefer the label".
Command namespaces stay disjoint where semantics differ (`get_state` vs
`get_status`) and shared where they match (`get_build_info`, `get_stats`).

## 11. Rollout

| Phase | Upstream scope |
|---|---|
| A | Nothing upstream except a **stability declaration** for the client stderr log lines mqvpn-desktop parses meanwhile — the four line formats enumerated in `gui-backend-api.md` §9.1 up to rev10 (removed in rev11 with the sidecar; state transition, per-path status, reconnect schedule, tunnel closed), pasted verbatim into the upstream issue when filed — plus one line **extension**: the per-path status line carries the interface name (`path <handle> (<iface>) -> <status_label>`), because the handle alone cannot be joined to an interface after mid-session path recovery (handles are monotonic, never reused). `<iface>` is `?` when unknown; status labels are lowercase on every platform (Windows used to print uppercase). **Merged upstream as mqvpn #411** (on `main` after v0.18.0); the desktop build pins that commit. |
| B | `[Control]` client-mode listener (`unix:` scheme + parser change §3.2); commands §5.1–5.5; capability `client_control_v1`. Linux first; Windows named pipe next. Core: only §7.4 getters. |
| C | §5.6 `set_path_role` + §7.1 core API + §7.2/§7.3 config keys; capability `set_path_role`. |
| D | Daemon mode: process outlives sessions; adds `connect` (capability `session_control`) and `watch` (§6, capability `watch`). |

Suggested PR slicing: B is one PR (listener + serializers + §7.4). C is two:
core `set_path_role` with the scheduler audit, then config syntax. Consumer
behavior per phase is specified in `gui-backend-api.md` §9.

## 12. Upstream asks filed alongside this proposal

1. `control-api.md` §4 says the response cap is 128 KB; the code's
   `CTRL_MAX_RESP_BYTES` is 256 KB — docs fix.
2. Log-line stability declaration (§11 Phase A).
3. Leak-free reconnect: the platform tears kill-switch rules down on
   RECONNECTING (`cleanup_killswitch` in `cb_state_changed`) and re-installs
   them only on tunnel re-establishment (`setup_killswitch` from
   `cb_tunnel_config_ready`), leaving a leak window while the GUI's
   "Kill switch" toggle promises "nothing leaks". Independent of this IPC,
   but surfaced by the same GUI work.

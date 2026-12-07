# Handoff: mqvpn GUI (Tauri desktop client)

## Overview
A cross-platform desktop GUI for [mqvpn](https://github.com/mp0rta/mqvpn) — a multipath VPN (MASQUE / Multipath QUIC). The GUI targets both non-technical and technical users: plain language first, technical detail behind progressive disclosure. Visual language follows Apple Human Interface Guidelines (clarity, deference, restraint) while remaining cross-platform.

Deliberate improvements over Speedify (the closest existing product): connection status is always visible (title-bar dot + banners — never a silent VPN drop); per-connection settings reduced to a single 2-way choice (Use / Off); no interrupting confirmation dialogs (banners only); advanced options collapsed by default.

## About the Design Files
`mqvpn GUI.dc.html` is a **design reference built in HTML** — a working prototype showing intended look and behavior. Do **not** ship it. Recreate it in a **Tauri v2 app (React + TypeScript frontend, Rust backend)**, following that stack's established patterns. Open the HTML file in a browser to inspect live behavior (connect demo, failover banner, theme toggle).

## Fidelity
**High-fidelity.** Colors, typography, spacing, radii, and copy are final. Recreate pixel-perfectly. All copy is English, verbatim from the mock.

## App shell
- Single fixed window **384 × 700 px**, not resizable. Use **native OS window decorations** (the traffic lights and desktop backdrop in the mock are presentation only). System tray icon with Connect/Disconnect and status (see **Tray** below). Closing the window keeps mqvpn running in the tray; "Quit mqvpn" in the tray menu exits. Where the desktop shows no tray icons (e.g. GNOME without the AppIndicator extension), closing quits as usual.
- Custom in-window header row (below native titlebar or as the titlebar via Tauri decorations, implementer's choice): centered app name `mqvpn` (13px, 600) with a 7px status dot to its left (colors below), theme toggle button (sun/moon icon) at right.
- Content area scrolls; bottom tab bar fixed, height 58px, top border 1px `--sep`. 4 tabs: Home, Paths, Stats, Settings — 21px stroke icons + 10px/500 labels; active color `--accent`, inactive `--t2`.
- Font: system stack `-apple-system, BlinkMacSystemFont, 'SF Pro Text', 'Segoe UI', sans-serif`.

## Design Tokens
CSS variables, two themes (follow OS `prefers-color-scheme`, manual override persisted):

| Token | Light | Dark |
|---|---|---|
| `--win` (window bg) | `#f5f5f7` | `#1e1e20` |
| `--card` | `#ffffff` | `#2b2b2e` |
| `--text` | `#1d1d1f` | `#f5f5f7` |
| `--t2` (secondary text) | `#86868b` | `#98989d` |
| `--sep` (separators) | `rgba(0,0,0,0.08)` | `rgba(255,255,255,0.10)` |
| `--accent` | `#0071e3` | `#0a84ff` |
| `--green` | `#34c759` | `#30d158` |
| `--red` | `#ff3b30` | `#ff453a` |
| `--orange` | `#ff9500` | `#ff9f0a` |
| `--fill` (control bg) | `rgba(120,120,128,0.10)` | `rgba(120,120,128,0.20)` |
| `--fill2` (toggle off) | `rgba(120,120,128,0.22)` | `rgba(120,120,128,0.36)` |
| seg. selected shadow | `0 1px 3px rgba(0,0,0,0.16)` | `0 1px 3px rgba(0,0,0,0.5)` |

Type scale: 22/700 (status title), 20/700 (screen titles, letter-spacing -0.3px), 19/700 (big numbers, tabular-nums), 15/600 (primary buttons), 13 (body/inputs), 12.5 (list rows), 12 (labels, 600 where emphasized), 11 (captions), 10.5–10 (fine print/tab labels).
Spacing/radii: screen padding 20px; card radius 12px; primary button radius 10px, padding 13px; inputs radius 8px, padding 10px 12px; segmented control: container `--fill` radius 8 padding 2, segments radius 7 padding 6; toggle 42×26, knob 22 white with shadow, travel 16px, on = `--green`; card gaps 10–12px.

## Screens / Views

### 1. Setup assistant (first run; re-runnable from Settings)
Step label "Step N of 3" (11px/600 `--t2`) top-left. Bottom buttons: primary full-width accent; "Back" as `--fill` neutral button from step 2.
- **Step 1 — value proposition.** Centered diagram (three colored lines — accent/green/orange — merging into an accent shield with checkmark), headline 22px/700 centered: "Several connections. / One steady, secure link." Three checkmark bullets (13px, green ✓): "Uses Wi‑Fi, Ethernet and Cellular at the same time for more speed" / "If one connection drops, the others take over instantly — calls and downloads keep going" / "All traffic is encrypted, end to end". Buttons: **Get Started**, text link "Skip setup".
- **Step 2 — server.** Title "Connect to your server". Helper (13px `--t2`): "Your server admin gives you these two values. On your own server, run `mqvpn --genkey` to create a key." (inline code chip: mono 12px on `--fill`). Fields: "Server address" text input; "Access key" password input with Show/Hide text button. Card row with toggle: "Trust self-signed certificate" + caption "Only for test servers you own. Turn off once your server has a real certificate." Buttons: Back / **Continue**.
- **Step 3 — connections.** Title "Your connections". Helper: "We found these on your device. **Use** carries traffic; **Off** leaves a connection out. Change this anytime in Paths." Cards per detected interface (icon, name, `dev · network`, Use/Off segmented; unavailable interface at 55% opacity, no segmented control). Buttons: Back / **Finish Setup**.

### 2. Home
Vertical, centered:
- **Connect button**: 148px circle, white power icon (52px, stroke 2). Disconnected/connecting: `--accent` bg, glow `0 10px 30px rgba(0,113,227,0.3)`. Connected: `--green`, glow `rgba(52,199,89,0.35)`. While connecting: a rotating dashed arc ring (r≈78, accent, dasharray 120/370, 1.1s linear infinite) around it. Click toggles connect/disconnect (click during connecting cancels).
- **Status title** 22px/700, 22px below button; **status subtitle** 13px, 5px below:
  - Off: "Not Connected" / "Click the button to connect and protect your traffic" (`--t2`)
  - Connecting: "Connecting…" / current step text, pulsing (opacity 1→0.45, 1.2s)
  - On: "Connected" / "Protected · MM:SS" in `--green`; if a path is down: "… · 1 connection down, still protected" in `--orange`
- **Connected only**: two stat cards side by side (↓ Download in accent, ↑ Upload in green; value 19px/700 tabular + "Mbps" 11px). Below, "Using N of M connections" card with "Manage" accent link (→ Paths) and one row per active path: name (11.5px, 64px col) + contribution bar (5px track `--fill`, fill = path color, width = % share, 0.4s transition) + rate text right-aligned.
- **Disconnected only**: card with crossed-shield icon: "Your traffic is **not encrypted** right now. Connect to protect it and combine your connections."
- Footer text button: "Server 203.0.113.10:443 Change" (→ Settings).

### 3. Paths
Title "Paths". Helper: "**Use** carries your traffic. If one connection fails, the others take over. **Off** leaves it out."
Per-path card: 22px icon (stroke, path color) — Wi-Fi arcs / cellular bars / ethernet port; name 14px/600 + sub 11px `--t2` (`en0 · HomeNet-5G`, `pdp0 · LTE`, `en1 · No cable`); right: 8px status dot + 12px label. Status logic: unavailable → dot `--sep`, "Not connected", card 55% opacity, no controls; lost → `--red` "Lost"; connected & carrying traffic → `--green` "Active"; engine-reported standby → `--orange` "Standby"; role off → "Off"; else "Ready".
When connected and role ≠ off: contribution bar + rate row (as Home). Then Use/Off segmented control (selected: `--card` bg + shadow; unselected: transparent, `--t2`). While connecting, connected or reconnecting the control is disabled (55% opacity, default cursor): connection roles, like all settings, only change while disconnected.
Path colors: Wi-Fi `--accent`, Cellular `--green`, Ethernet `--orange`.
Dev builds only: dashed-border ghost button "Demo: simulate a Wi‑Fi drop" pinned to bottom (visible only while connected).

### 4. Stats
Title "Statistics".
- Connected: two rate cards, "Download" then "Upload" — header "<Download|Upload> · last 30 s" + right-aligned "N Mbps max"; 84px-tall line chart with dashed top/mid gridlines and a solid baseline (`--sep`): the total as a 2.5px `--text` line over a 6%-opacity `--text` area, plus a 1.5px line per carrying path in its path color (as the Android app's bandwidth chart); legend chips below with live values ("Total N Mbps", then each path's display name and value). Details card (rows separated by 1px `--sep`, label `--t2` left / value 12.5px/500 tabular right): Session time, Data received, Data sent, Latency, Packet loss. (Owner revision: these per-path charts replace the original single throughput chart and the "Share per connection" card; the .dc.html mock still shows the original.)
- Not connected: centered empty state — bars icon, "Connect to see live statistics", accent link "Go to Home".

### 5. Settings
Title "Settings". While connecting, connected or reconnecting (Android parity) every control below is disabled (55% opacity, default cursor; the key's Show/Hide and the two collapsible headers stay live) and a 12.5px `--t2` note sits under the title: "Disconnect to change settings." Grouped cards with 11px uppercase section headers (`--t2`, letter-spacing 0.5px), rows divided by 1px `--sep`:
- **SERVER**: Address (labeled input on `--fill`); Access key (password input + Show/Hide); toggle "Trust self-signed certificate" — caption "Only for test servers you own".
- **PROTECTION**: toggle "Kill switch" — "If the VPN drops, block all traffic so nothing leaks" (default ON); toggle "Reconnect automatically" — "Retry every 5 seconds if the server is unreachable" (ON); toggle "Private DNS" — "Send name lookups through the tunnel (1.1.1.1) so they can't leak" (ON).
- **ADVANCED** (collapsed by default; header is a button with rotating ▸ chevron): radio group "How traffic is split": "Throughput (recommended) — by each connection’s capacity" (`wlb`, default) / "Low latency — always pick the fastest-responding path" (`minrtt`) / "Redundant — sends UDP uploads on every connection at once, for streams that tolerate duplicates (SRT, RIST, RTP); uses more data" (`minrtt` + `redundant`); toggle "IPv6 inside the tunnel" (ON). While connected, the selected mode row carries an 11px second line once the server has reported its traffic mode: "✓ applied by the server" in `--t2` when it matches, "not applied by the server" in `--orange` when it doesn't; nothing when unknown.
- **ENGINE MESSAGES** (collapsed by default; same collapsible header as ADVANCED, header text "Engine messages (N)" with N = the count): every warning and error mqvpn printed this session, newest first, in a card. Row: time `HH:MM:SS` (11px `--t2`, tabular), 7px level dot (error `--red`, warn `--orange`, info `--t2`), text 12px `--text`, wraps, selectable. Empty: "No messages." (12px `--t2`).
- **MENU BAR**: toggle "Show speed in menu bar" (ON). Not locked while connected.
- Card-style button "Run setup assistant again" (accent text) → setup step 1.
- Fine print centered: "mqvpn 0.5.0 · MASQUE over Multipath QUIC".

## Interactions & Behavior
- **Connect sequence**: status subtitle steps through "Contacting server…" → "Verifying server identity…" → "Authenticating…" → "Bringing up secure tunnel…" (mock: 650ms each; real: driven by backend events, keep the same 4 user-visible phases) → Connected. On failure show a red banner with a plain-language reason and (if auto-reconnect on) retry countdown.
- **Failover**: when a Use-path drops while connected, remaining paths absorb traffic immediately; orange banner "`<lost>` lost — traffic continues on `<remaining>`."; on recovery, green banner "`<path>` is back — sharing traffic across both connections again." (auto-dismiss ~3.5s). `<…>` is the connection's display name ("Ethernet", "Wi‑Fi"), or its interface name when two paths share a display name; several remaining names join with " and ". If no path remains, no failover banner is shown — the red reconnect banner takes over. Banners: floating card, top of content, 10px inset, radius 10, white 12.5px/500 text on `--orange`/`--green`, shadow `0 6px 18px rgba(0,0,0,0.25)`. **Never use modal dialogs for status changes.**
- **Server traffic mode** (after the tunnel is up, once the server reports which scheduler it applied): the server name maps `wlb` → "Throughput", `minrtt` → "Low latency", anything else shows as reported. Orange banner when the server reported nothing: "The server doesn't report its traffic mode — your choice may only affect uploads."; when it kept another mode: "The server kept `<server mode>` — your `<chosen mode>` setting isn't applied. Check AllowClientScheduler on the server." (`<chosen mode>` is "Redundant" when that mode is selected); no banner when it matches. These two banners dismiss themselves after 8 s; the Settings line below keeps the result.
- **Engine messages**: orange banner "Redundant paused — no connection can carry your uploads alone, so each packet is sent once until one can." when Redundant mode has no connection that can carry the stream alone; green banner (auto-dismiss ~3.5s) "Redundant resumed — sending copies on every connection again." when it recovers. Any other mqvpn warning/error raises "mqvpn reported a warning — see Engine messages in Settings." (orange) / "mqvpn reported an error — see Engine messages in Settings." (red), dismissing itself after 8 s. It only fills an empty banner slot, except that an error may replace such a warning (or the server-traffic-mode banner); it never replaces a failover, reconnect, certificate or Redundant banner. The QUIC library's own diagnostics are listed in Engine messages without a banner.
- **Title-bar status dot**: one colour per state, mirrored in the tray icon: `--green` connected, `--orange` connected with a connection down, `--accent` connecting, `--red` reconnecting, gray `--t2` off.
- **Tray**: icon = shield + the status dot. Beside it (macOS menu bar, Linux panel label) the speed `↓45 ↑3` — whole Mbps, no unit — while connected, `…` while reconnecting, nothing otherwise; hidden entirely when "Show speed in menu bar" is off. Windows has no text beside the icon; its hover text is the first line below, then `↓45.2 ↑3.1 Mbps`, then one `<path> ↓32.0 ↑2.1` line per path while it fits in 127 characters, else `+N more`. Menu (all systems; gray rows are disabled info, the first with the state dot):
  - Connected: "Connected · 12:04" / "↓ 45.2 Mbps   ↑ 3.1 Mbps" / ― / "Wi-Fi — ↓32.0 ↑2.1" per Use path / ― / "Disconnect" / ― / "Open mqvpn" / ― / "Quit mqvpn"
  - Connection down: "Connected · 1 connection down" (N connections), path rows show their status word ("Lost", "Not connected", "Standby", "Ready") instead of a speed
  - Connecting: "Connecting… <current step>" / ― / "Cancel" / …
  - Reconnecting: "Server unreachable — retrying in 5s" (counts down) / ― / "Disconnect" / …
  - Not Connected: "Not Connected" / ― / "Connect" / …
  - Windows hover first line: "mqvpn · Connected 12:04", "mqvpn · Connected · 1 connection down", "mqvpn · Connecting… <step>", "mqvpn · Server unreachable — retrying in 5s", "mqvpn · Not Connected".
- Toggles/segmented/theme animate 0.15–0.4s ease; bars animate width 0.4s.
- Buttons: hover brighten (`filter: brightness(1.06–1.08)`) or `--fill` bg for ghost buttons; inputs focus → 1px `--accent` border.
- Charts/rates update every 500ms.

## State Management
Frontend store (mirror of mock's state machine):
- `conn: 'off' | 'connecting' | 'on'`, `connStep`, `elapsed`
- `paths[]: { id, name, dev, net, role: 'use'|'off', avail, rate }`
- `banner: { text, kind: 'warn'|'ok'|'error' } | null`
- samples `dl[]`, `ul[]` (60 × 500ms), totals, latency
- settings: `serverAddr`, `authKey`, `insecure`, `killSwitch`, `autoRe`, `dnsOn`, `dns`, `sched: 'wlb'|'minrtt'`, `redundant`, `ipv6`
- `theme`, `setupDone`, `screen`
Backend (Rust) owns the mqvpn process/daemon and emits Tauri events: `conn-state`, `path-update`, `stats-tick`, `error`. Frontend invokes commands: `connect`, `disconnect`, `set_role`, `save_settings`. Settings persist to the mqvpn client config format (INI `[Server]/[Auth]/[Interface]/[Multipath]` sections — see the mqvpn README).

## Integration notes (Rust side)
- Phase 1: bundle mqvpn CLI as a Tauri **sidecar**; generate client config from settings; spawn with elevation (Linux `pkexec`, Windows UAC) since TUN creation needs privileges; parse process stdout for state.
- mqvpn's control API is server-side only — derive per-path client rates from OS interface counters (`/proc/net/dev` / `GetIfEntry2`) until an upstream client API exists.
- Health-check the backend process; if the GUI cannot reach it, show an explicit error state (never a blank window).

## Assets
No external assets. All icons are inline SVG strokes (24px viewBox, stroke-width 1.8–2, round caps/joins) — copy path data from the mock: Wi-Fi arcs, cellular bars, ethernet port, shield, merging-paths, chart bars, sliders (settings), power, sun/moon.

## Files
- `mqvpn GUI.dc.html` — the interactive hi-fi mock (single file; template markup + `Component` logic class at bottom contains all state logic and copy).
- `screenshots/` — reference captures of every screen and state:
  01 setup step 1 (welcome) · 02 setup step 2 (server) · 03 setup step 3 (connections) · 04 Home disconnected · 05 Home connected · 06 Paths connected · 07 Paths during failover (orange banner, Cellular absorbing traffic) · 08 Stats connected (graph shows the failover dip) · 09 Settings with Advanced expanded · 10 Home connected, dark theme.

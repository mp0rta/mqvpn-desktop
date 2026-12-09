import type { ConnStateEvent, EngineMessage, ParsedLink, SchedulerStatus } from './api';
import type { AppState, Banner, ConnState, Path, PathKind, Role, Settings, ShownRole } from './types';

// Presentation logic lifted from the mock's renderVals().

export const PATH_COLOR: Record<PathKind, string> = {
  wifi: 'var(--accent)',
  cell: 'var(--green)',
  eth: 'var(--orange)',
};

export interface PathView extends Path {
  sub: string;
  color: string;
  opacity: number;
  dot: string;
  label: string;
  showBar: boolean;
  barPct: string;
  rateText: string;
}

/** §11 path presentation table, rows in order. */
export function pathStatus(conn: ConnState, p: Path): { label: string; dot: string } {
  void conn; // status is null whenever no session exists, so it alone drives the table
  if (!p.avail) return { label: 'Not connected', dot: 'var(--sep)' };
  if (p.role === 'off') return { label: 'Off', dot: 'var(--t2)' };
  if (p.status === 'closed' || p.status === 'degraded') return { label: 'Lost', dot: 'var(--red)' };
  if (p.status === 'standby') return { label: 'Standby', dot: 'var(--orange)' };
  if (p.status === 'active') return { label: 'Active', dot: 'var(--green)' };
  return { label: 'Ready', dot: 'var(--t2)' };
}

export const isOk = (p: Path): boolean => p.avail && p.status === 'active';

/** A waiting backup (standby) is not down while its interface is up (§10). */
export const isUp = (p: Path): boolean => p.avail && (p.status === 'active' || p.status === 'standby');

/** Degraded rule: a `use` path that carried traffic this session and no longer does. */
export function downPaths(s: AppState): Path[] {
  return s.conn === 'on' ? s.paths.filter((p) => p.role === 'use' && p.wasActive && !isUp(p)) : [];
}

// ---- split choice and Use / Backup / Off (mobile `DemoSettings.splitChoice`, `withRole`) ----

export type Split = 'throughput' | 'lowLatency' | 'redundant' | 'backup';

export function splitOf(s: Pick<Settings, 'scheduler' | 'redundant'>): Split {
  if (s.redundant) return 'redundant';
  return s.scheduler === 'failover' ? 'backup' : s.scheduler === 'wlb' ? 'throughput' : 'lowLatency';
}

export const SPLIT_PATCH: Record<Split, Pick<Settings, 'scheduler' | 'redundant'>> = {
  throughput: { scheduler: 'wlb', redundant: false },
  lowLatency: { scheduler: 'minrtt', redundant: false },
  redundant: { scheduler: 'minrtt', redundant: true },
  backup: { scheduler: 'failover', redundant: false },
};

export const backupMode = (s: Pick<Settings, 'scheduler' | 'redundant'>): boolean => splitOf(s) === 'backup';

/** §11: Backup is shown only under the Backup split; elsewhere the flag is kept, not shown. */
export function shownRole(p: Pick<Path, 'role' | 'backup'>, backup: boolean): ShownRole {
  if (p.role === 'off') return 'off';
  return backup && p.backup ? 'backup' : 'use';
}

/** Off and Use outside Backup send no flag, so the stored one stays. */
export function rolePatch(want: ShownRole, backup: boolean): { role: Role; backup?: boolean } {
  if (want === 'off') return { role: 'off' };
  if (want === 'backup') return { role: 'use', backup: true };
  return backup ? { role: 'use', backup: false } : { role: 'use' };
}

// ---- port fields and the save rule (Rust `settings.rs` checks the same two rules) ----

/** JS `trim` minus U+FEFF, i.e. Rust `settings::trim` and mobile Kotlin `trim`: White_Space without U+0085. */
const WS = /[^\S\ufeff]/;
const trim = (t: string): string => {
  let a = 0, b = t.length;
  while (a < b && WS.test(t[a])) a++;
  while (b > a && WS.test(t[b - 1])) b--;
  return t.slice(a, b);
};

const port = (t: string): number | null => {
  const n = /^\+?\d+$/.test(trim(t)) ? Number(trim(t)) : 0;
  return n >= 1 && n <= 65535 ? n : null;
};

/** Lenient, as mobile's `ReorderPlan.kt`: `valid` = distinct ports in order, `invalid` = the bad tokens. */
export function scanReorderPorts(text: string): { valid: number[]; invalid: string[] } {
  const valid: number[] = [];
  const seen = new Set<number>();
  const invalid: string[] = [];
  for (const tok of text.split(',')) {
    const p = port(tok);
    if (p === null) {
      if (trim(tok)) invalid.push(trim(tok));
    } else if (!seen.has(p)) {
      seen.add(p);
      valid.push(p);
    }
  }
  return { valid, invalid };
}

/** All-or-nothing, as Rust `parse_redundant_ports`: blank = all UDP; ≤ 16 ports, under 255 chars. */
export function redundantPortsOk(text: string): boolean {
  const t = trim(text);
  if (!t) return true;
  const tokens = t.split(',');
  return t.length < 255 && tokens.length <= 16 && tokens.every((x) => port(x) !== null);
}

export function fieldErrors(s: Settings): { reorderPorts?: string; redundantPorts?: string } {
  return {
    ...(s.reorderEnabled && !scanReorderPorts(s.reorderPorts).valid.length ? { reorderPorts: 'Enter at least one valid port' } : {}),
    ...(s.redundant && !redundantPortsOk(s.redundantPorts) ? { redundantPorts: 'Enter ports as a comma-separated list (1-65535)' } : {}),
  };
}

/** The keys an error in each field holds back: the field and the switch that turns it on. */
export const GATES: Record<'redundantPorts' | 'reorderPorts', (keyof Settings)[]> = {
  redundantPorts: ['scheduler', 'redundant', 'redundantPorts'],
  reorderPorts: ['reorderEnabled', 'reorderPorts'],
};

export function gatePatch(
  patch: Partial<Settings>,
  errors: ReturnType<typeof fieldErrors>,
): { now: Partial<Settings>; held: Partial<Settings> } {
  const gated = (Object.keys(GATES) as (keyof typeof GATES)[]).filter((k) => errors[k]).flatMap((k) => GATES[k]);
  const now: Partial<Settings> = {};
  const held: Partial<Settings> = {};
  for (const [k, v] of Object.entries(patch)) Object.assign(gated.includes(k as keyof Settings) ? held : now, { [k]: v });
  return { now, held };
}

export function dirtyPatch(form: Settings, saved: Settings): Partial<Settings> {
  return Object.fromEntries(Object.entries(form).filter(([k, v]) => v !== saved[k as keyof Settings]));
}

/** The server part a link replaces (mobile `DemoSettings.withLink`). */
export const linkPatch = (l: ParsedLink): Partial<Settings> => ({
  serverAddr: l.serverAddr, authKey: l.authKey, serverPin: l.serverPin, insecure: false, tlsServerName: '',
});

export const withLink = (s: Settings, l: ParsedLink): Settings => ({ ...s, ...linkPatch(l) });

export function reorderCaption(s: Settings): string {
  const ports = trim(s.reorderPorts);
  const base = 'Re-order packets that arrive mixed-up across connections';
  return ports ? `${base} (UDP ${ports.includes(',') ? 'ports' : 'port'} ${ports})` : base;
}

export const displayName = (paths: Path[], p: Path): string =>
  paths.some((o) => o !== p && o.name === p.name) ? p.dev : p.name;

const names = (paths: Path[], all: Path[]) => paths.map((p) => displayName(all, p)).join(' and ');

/** undefined = no change, null = clear the banner. */
export function failoverBanner(prev: Path[], next: Path[], backup: boolean): Banner | null | undefined {
  const prevOf = (p: Path) => prev.find((o) => o.id === p.id);
  // Under Backup only a primary is announced: a backup going idle, lost or back is the plan (§10).
  const watched = (p: Path) => p.role === 'use' && !(backup && p.backup);
  const lost = next.filter((p) => watched(p) && !isOk(p) && prevOf(p) && isOk(prevOf(p)!));
  if (lost.length) {
    // a backup may still read standby in the snapshot that reports the loss
    const remaining = next.filter((p) => p.role === 'use' && (backup ? isUp(p) : isOk(p)));
    return remaining.length
      ? { kind: 'warn', text: `${names(lost, next)} lost — traffic continues on ${names(remaining, next)}.` }
      : null;
  }
  const back = next.filter((p) => (!backup || watched(p)) && isOk(p) && prevOf(p)?.wasActive && !isOk(prevOf(p)!));
  if (back.length)
    return backup // nothing is shared under Backup: the primary's return only clears the notice
      ? null
      : { kind: 'ok', text: `${names(back, next)} ${back.length > 1 ? 'are' : 'is'} back — sharing traffic across both connections again.` };
  return undefined;
}

export function pathViews(s: AppState): PathView[] {
  const isOn = s.conn === 'on';
  const total = s.paths.reduce((a, p) => a + p.rate, 0);
  return s.paths.map((p) => {
    const { label, dot } = pathStatus(s.conn, p);
    return {
      ...p,
      name: displayName(s.paths, p),
      sub: `${p.dev} · ${p.net}`,
      color: PATH_COLOR[p.kind],
      opacity: p.avail ? 1 : 0.55,
      dot,
      label,
      showBar: isOn && p.avail && p.role !== 'off',
      barPct: `${total > 0.5 && p.rate > 0.5 ? Math.max(2, Math.round((p.rate / total) * 100)) : 0}%`,
      rateText: fmtRate(p.rate),
    };
  });
}

export function activePathViews(s: AppState): PathView[] {
  return pathViews(s).filter((p) => p.avail && p.role !== 'off');
}

export function titleDotColor(s: AppState): string {
  if (s.conn === 'on') return downPaths(s).length ? 'var(--orange)' : 'var(--green)';
  if (s.conn === 'connecting') return 'var(--accent)';
  if (s.conn === 'reconnecting') return 'var(--red)';
  return 'var(--t2)';
}

export interface StatusView {
  title: string;
  sub: string;
  subColor: string;
  pulsing: boolean;
}

export function statusView(s: AppState): StatusView {
  if (s.conn === 'connecting' || s.conn === 'reconnecting') {
    return { title: 'Connecting…', sub: s.connStep, subColor: 'var(--t2)', pulsing: true };
  }
  if (s.conn === 'on') {
    const n = downPaths(s).length;
    return {
      title: 'Connected',
      sub:
        `Protected · ${fmtEl(s.elapsed)}` +
        (n ? ` · ${n} connection${n > 1 ? 's' : ''} down, still protected` : ''),
      subColor: n ? 'var(--orange)' : 'var(--green)',
      pulsing: false,
    };
  }
  return {
    title: 'Not Connected',
    sub: 'Click the button to connect and protect your traffic',
    subColor: 'var(--t2)',
    pulsing: false,
  };
}

/** Settings can't change while a session is live (Android parity). */
export const settingsLocked = (conn: ConnState): boolean =>
  conn === 'connecting' || conn === 'on' || conn === 'reconnecting';

export const schedulerLabel = (name: string): string =>
  name === 'wlb' ? 'Throughput' : name === 'minrtt' ? 'Low latency' : name === 'failover' ? 'Backup' : name;

/** null = nothing to warn about (the server applied the request, or hasn't reported yet). Redundant requests minrtt, so it needs `redundant` to be named. */
export function schedulerBanner(st: SchedulerStatus | null, redundant: boolean): Banner | null {
  if (!st || st.server === st.requested) return null;
  if (st.server === null)
    return { kind: 'warn', soft: true, text: "The server doesn't report its traffic mode — your choice may only affect uploads." };
  return {
    kind: 'warn',
    soft: true,
    text: `The server kept ${schedulerLabel(st.server)} — your ${redundant ? 'Redundant' : schedulerLabel(st.requested)} setting isn't applied. Check AllowClientScheduler on the server.`,
  };
}

/** null = unknown (not connected, or the server didn't say). */
export const schedulerApplied = (st: SchedulerStatus | null): boolean | null =>
  st && st.server !== null ? st.server === st.requested : null;

/**
 * Banner for an engine message, or null for list-only. Generic ones (warn/error) fill an empty slot only;
 * a generic error may also replace a soft banner (generic warning, scheduler) so one warning can't hide later errors.
 */
export function engineBanner(m: EngineMessage, shown: Banner | null): Banner | null {
  if (!m.notify || m.level === 'info' || (shown && !(m.level === 'error' && shown.soft))) return null;
  const error = m.level === 'error';
  return {
    kind: m.level,
    ...(error ? {} : { soft: true }),
    text: `mqvpn reported ${error ? 'an error' : 'a warning'} — see Engine messages in Settings.`,
  };
}

/** undefined = leave the banner alone. Resumed is announced only while connected: mqvpn resets the flag silently when the session leaves `connected`. */
export function redundantBanner(paused: boolean, conn: ConnState): Banner | undefined {
  if (paused)
    return { kind: 'warn', text: 'Redundant paused — no connection can carry your uploads alone, so each packet is sent once until one can.' };
  if (conn === 'on') return { kind: 'ok', text: 'Redundant resumed — sending copies on every connection again.' };
  return undefined;
}

export const BANNER_BG: Record<'warn' | 'ok' | 'error', string> = {
  warn: 'var(--orange)',
  ok: 'var(--green)',
  error: 'var(--red)',
};

// Stats rate charts (Download / Upload): the total plus one line per path in use over the
// 60-sample window. Scale and x/y mapping as the mock's throughput chart.
export const RATE_CHART_W = 336;
export const RATE_CHART_H = 84;
const CHART_CAP = 60;

export type RateDir = 'dl' | 'ul';

export interface RateChart {
  total: string;
  area: string;
  paths: { id: string; color: string; pts: string }[];
  /** y of the dashed top/mid gridlines and of the zero baseline */
  grid: { top: number; mid: number; zero: number };
  yMaxLabel: string;
  legend: { label: string; color: string; value: number }[];
}

export function rateChart(s: AppState, dir: RateDir): RateChart {
  const total = s[dir];
  const series = (id: string) => s.perPath.map((x) => x[id]?.[dir] ?? 0); // absent = carried nothing
  // an idle path in use keeps its line: without it the user reads one connection as the only one enabled
  const shown = s.paths.filter((p) => (p.avail && p.role !== 'off') || series(p.id).some((v) => v > 0.5));
  const maxV = Math.max(20, ...total, ...shown.flatMap((p) => series(p.id))) * 1.2;
  const px = (i: number) => (i / (CHART_CAP - 1)) * RATE_CHART_W;
  const py = (v: number) => RATE_CHART_H - 4 - (v / maxV) * (RATE_CHART_H - 14);
  const mk = (arr: number[]) =>
    (arr.length ? arr : [0]).map((v, i) => `${px(i).toFixed(1)},${py(v).toFixed(1)}`).join(' ');
  const last = (arr: number[]) => (arr.length ? arr[arr.length - 1] : 0);
  const totalPts = mk(total);
  return {
    total: totalPts,
    area: `0,${RATE_CHART_H} ${totalPts} ${px(Math.max(0, total.length - 1)).toFixed(1)},${RATE_CHART_H}`,
    paths: shown.map((p) => ({ id: p.id, color: PATH_COLOR[p.kind], pts: mk(series(p.id)) })),
    grid: { top: py(maxV), mid: py(maxV / 2), zero: py(0) },
    yMaxLabel: `${Math.round(maxV)} Mbps max`,
    legend: [
      { label: 'Total', color: 'var(--text)', value: last(total) },
      ...shown.map((p) => ({ label: displayName(s.paths, p), color: PATH_COLOR[p.kind], value: last(series(p.id)) })),
    ],
  };
}

// ---- formatting helpers (verbatim behavior from the mock) ----

export function fmtEl(sec: number): string {
  const s = Math.floor(sec);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const ss = s % 60;
  const p = (n: number) => String(n).padStart(2, '0');
  return h ? `${h}:${p(m)}:${p(ss)}` : `${p(m)}:${p(ss)}`;
}

export function fmtClock(ms: number): string {
  const d = new Date(ms);
  return [d.getHours(), d.getMinutes(), d.getSeconds()].map((n) => String(n).padStart(2, '0')).join(':');
}

export function fmtMB(mb: number): string {
  return mb < 1000 ? `${mb.toFixed(0)} MB` : `${(mb / 1000).toFixed(2)} GB`;
}

export function fmtRate(v: number): string {
  return v < 0.5 ? '—' : `${v >= 100 ? v.toFixed(0) : v.toFixed(1)} Mbps`;
}

export function fmtMbps(v: number): string {
  return v >= 100 ? v.toFixed(0) : v.toFixed(1);
}

/** What a `conn-state` resets in the view (§5). `seq` is the session shown before it; a snapshot passes its own. */
export function connEffects(prev: ConnState, seq: number | undefined, e: ConnStateEvent) {
  // a new session starts with empty charts and message list, and without the last session's
  // banner: a start from the tray or another program does not pass toggleConn
  const newSession = e.sessionSeq !== seq;
  return {
    newSession,
    // leaving reconnecting drops the countdown; leaving on drops stale failover copy; error ends by itself
    clearBanner: newSession || ((prev === 'reconnecting' || prev === 'on' || prev === 'error') && e.conn !== prev),
    // the scheduler report ends with the session
    clearScheduler: newSession || e.conn === 'off' || e.conn === 'error',
  };
}

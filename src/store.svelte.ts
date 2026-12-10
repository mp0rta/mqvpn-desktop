import { isTauri } from '@tauri-apps/api/core';
import { readText } from '@tauri-apps/plugin-clipboard-manager';
import type { ApiError, AppSettings, ConnPhase, ConnStateEvent, ParsedLink, SchedulerStatus, Snapshot } from './api';
import { cmd, start, toPaths, type BackendEvent } from './backend';
import {
  backupMode, connEffects, dirtyPatch, engineBanner, failoverBanner, fieldErrors, gatePatch, linkPatch, redundantBanner, rolePatch, schedulerBanner,
  settingsLocked, withLink,
} from './derive';
import { pushReorder } from './reorder';
import type { AppState, Banner, Path, Screen, Settings, ShownRole } from './types';

// Inside Tauri the backend events drive the state; in a plain browser the mock
// tick/connect/failover simulation below stands in for them.
export const REAL = isTauri();

const CONNECT_STEPS = [
  'Contacting server…',
  'Verifying server identity…',
  'Authenticating…',
  'Bringing up secure tunnel…',
];

const DEFAULT_SETTINGS: Settings = {
  serverAddr: '203.0.113.10:443',
  tlsServerName: '',
  authKey: 'mPyVpoQWcp5gr404xvS1',
  insecure: true,
  killSwitch: true,
  autoReconnect: true,
  dnsOn: true,
  dns: '1.1.1.1',
  scheduler: 'wlb',
  redundant: false,
  ipv6: true,
  traySpeed: true,
  redundantPorts: '',
  reorderEnabled: false,
  reorderProfile: 'cellular_bond',
  reorderPorts: '443',
  hybridEnabled: false,
  hybridTcpMode: 'auto',
  pmtud: false,
  serverPin: '',
};

// Real mode shows blanks until get_settings answers; the mock's demo values never leak in.
const INITIAL_SETTINGS: Settings = REAL ? { ...DEFAULT_SETTINGS, serverAddr: '', authKey: '' } : DEFAULT_SETTINGS;

export const STORAGE_KEY = 'mqvpn.mock.v1';

// Real mode persists only theme/setupDone: settings (incl. the key) live in the backend store.
interface Persisted {
  theme: 'light' | 'dark' | null;
  setupDone: boolean;
  settings?: Settings;
}

function loadPersisted(): Required<Persisted> {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw) {
      const p = JSON.parse(raw) as Partial<Persisted>;
      return {
        theme: p.theme ?? null,
        setupDone: p.setupDone ?? false,
        settings: REAL ? INITIAL_SETTINGS : { ...DEFAULT_SETTINGS, ...p.settings },
      };
    }
  } catch {
    /* corrupted storage falls back to defaults */
  }
  return { theme: null, setupDone: false, settings: INITIAL_SETTINGS };
}

// Dev-only URL presets for screenshots/manual testing, mirroring the mock's
// `startConnected` demo prop: ?setup=done&conn=on&screen=paths&adv=1&drop=1&theme=dark&ob=2
const DEV_Q = import.meta.env.DEV
  ? new URLSearchParams(window.location.search)
  : new URLSearchParams();

function applyDevPreset(s: AppState): AppState {
  if ([...DEV_Q.keys()].length === 0) return s;
  const screen = DEV_Q.get('screen');
  if (screen === 'home' || screen === 'paths' || screen === 'stats' || screen === 'settings') {
    s = { ...s, screen };
  }
  if (DEV_Q.get('setup') === 'done') s = { ...s, setupDone: true };
  const ob = Number(DEV_Q.get('ob'));
  if (ob === 1 || ob === 2) s = { ...s, setupDone: false, obStep: ob };
  if (DEV_Q.get('adv') === '1') s = { ...s, advOpen: true };
  if (REAL) return s; // presets below fake backend state
  if (DEV_Q.get('conn') === 'on') s = { ...s, conn: 'on' };
  if (DEV_Q.get('drop') === '1' && s.conn === 'on') {
    s = {
      ...s,
      wifiDown: true,
      paths: s.paths.map((p) =>
        p.kind === 'wifi'
          ? { ...p, status: 'closed' as const, wasActive: true }
          : p.avail
            ? { ...p, status: 'active' as const, wasActive: true }
            : p,
      ),
      banner: { text: 'Wi-Fi lost — traffic continues on Cellular.', kind: 'warn' },
    };
  }
  return s;
}

function initialState(p: Required<Persisted>): AppState {
  return applyDevPreset({
    screen: 'home',
    setupDone: p.setupDone,
    obStep: 0,
    conn: 'off',
    connStep: '',
    elapsed: 0,
    wifiDown: false,
    banner: null,
    dl: [],
    ul: [],
    perPath: [],
    totDl: 0,
    totUl: 0,
    latency: REAL ? null : 24,
    loss: REAL ? null : 0,
    reorder: { hist: { prev: null, samples: [] }, last: null },
    mqvpnVersion: REAL ? null : '0.17.0',
    messages: [],
    serverScheduler: null,
    paths: REAL ? [] : [
      { id: 'en0', kind: 'wifi', name: 'Wi-Fi', dev: 'en0', net: 'iPhone', role: 'use', avail: true, status: null, wasActive: false, backup: false, base: 96, rate: 0 },
      { id: 'pdp0', kind: 'cell', name: 'Cellular', dev: 'pdp0', net: 'LTE', role: 'use', avail: true, status: null, wasActive: false, backup: true, base: 44, rate: 0 },
      { id: 'en1', kind: 'eth', name: 'Ethernet', dev: 'en1', net: 'No cable', role: 'off', avail: false, status: null, wasActive: false, backup: false, base: 0, rate: 0 },
    ],
    settings: p.settings,
    keyShown: false,
    linkPrompt: null,
    advOpen: false,
    msgsOpen: false,
  });
}

const persisted = loadPersisted();

export const app = $state<AppState>(initialState(persisted));

const devTheme = DEV_Q.get('theme');
const mq = window.matchMedia('(prefers-color-scheme: dark)');

export const prefs = $state<{ themeOverride: 'light' | 'dark' | null; systemDark: boolean }>({
  themeOverride: devTheme === 'dark' || devTheme === 'light' ? devTheme : persisted.theme,
  systemDark: mq.matches,
});

// App-lifetime singletons: they die with the window (dev HMR teardown at the bottom).
const onSchemeChange = (e: MediaQueryListEvent) => (prefs.systemDark = e.matches);
mq.addEventListener('change', onSchemeChange);

export function currentTheme(): 'light' | 'dark' {
  return prefs.themeOverride ?? (prefs.systemDark ? 'dark' : 'light');
}

export function toggleTheme() {
  prefs.themeOverride = currentTheme() === 'light' ? 'dark' : 'light';
}

export function persistSnapshot(): string {
  const p: Persisted = { theme: prefs.themeOverride, setupDone: app.setupDone };
  if (!REAL) p.settings = app.settings;
  return JSON.stringify(p);
}

let timers: ReturnType<typeof setTimeout>[] = [];

function clearTm() {
  timers.forEach(clearTimeout);
  timers = [];
}

// Every banner write goes through here, so a pending dismiss/countdown never touches a newer banner.
let bannerTimer: ReturnType<typeof setTimeout> | undefined;

function setBanner(b: Banner | null, dismissMs?: number) {
  clearTimeout(bannerTimer);
  app.banner = b;
  if (b && dismissMs) bannerTimer = setTimeout(() => (app.banner = null), dismissMs);
}

// Generic engine and scheduler notices clear themselves; the Settings note and Engine messages list are the record.
const NOTICE_MS = 8000;

const errorBanner = (e: ApiError) => setBanner({ kind: 'error', text: e.message, detail: e.detail });

function countdown(sec: number) {
  setBanner({ kind: 'error', text: `Server unreachable — retrying in ${sec}s` });
  if (sec > 1) bannerTimer = setTimeout(() => countdown(sec - 1), 1000);
}

// Single entry point for path changes (mock tick and backend alike): derives the
// failover banner from the transition, then publishes the new paths. Failover copy
// only applies to a live session; otherwise it would wipe a teardown error banner.
export function applyPaths(next: Path[]) {
  const b = app.conn === 'on' ? failoverBanner(app.paths, next, backupMode(saved)) : undefined;
  if (b !== undefined) setBanner(b, b?.kind === 'ok' ? 3500 : undefined);
  app.paths = next;
}

// Traffic simulation tick — 500ms, mirrors the mock's state machine.
const tick = REAL ? undefined : setInterval(() => {
  if (app.conn !== 'on') return;
  const down = (p: Path) => !p.avail || (p.kind === 'wifi' && app.wifiDown);
  const paths = app.paths.map((p) => {
    const up = p.avail && p.role !== 'off';
    const status = !up ? p.status : p.kind === 'wifi' && app.wifiDown ? ('closed' as const) : ('active' as const);
    let t = 0;
    if (up && !down(p)) {
      if (p.role === 'use') t = p.base;
    }
    let r = p.rate + (t - p.rate) * 0.35;
    if (t > 1) r += (Math.random() - 0.5) * t * 0.12;
    return { ...p, status, wasActive: p.wasActive || status === 'active', rate: Math.max(0, r) };
  });
  const sample = Object.fromEntries(
    paths.map((p) => [p.id, { dl: p.rate, ul: p.rate * 0.13 + (p.rate > 1 ? Math.random() * 0.8 : 0) }]),
  );
  const dlNow = paths.reduce((a, p) => a + p.rate, 0);
  const ulNow = Object.values(sample).reduce((a, x) => a + x.ul, 0);
  applyPaths(paths);
  app.dl = [...app.dl, dlNow].slice(-60);
  app.ul = [...app.ul, ulNow].slice(-60);
  app.perPath = [...app.perPath, sample].slice(-60);
  app.elapsed += 0.5;
  app.totDl += dlNow * 0.0625;
  app.totUl += ulNow * 0.0625;
  app.latency = (app.wifiDown ? 33 : 21) + Math.random() * 7;
}, 500);

export function toggleConn() {
  const off = app.conn === 'off' || app.conn === 'error';
  if (off && !canConnect()) return;
  if (REAL) {
    setBanner(null);
    // connect uses the form only once every edit is saved (mobile `HomeScreen.kt`)
    (off ? flushSettings().then((ok) => (ok ? cmd.connect() : undefined)) : cmd.disconnect()).catch((e: ApiError) => {
      if (e.code === 'invalid-settings') nav('settings');
      if (e.code === 'no-path') nav('paths');
      errorBanner(e);
    });
    return;
  }
  clearTm();
  if (app.conn !== 'off') {
    app.conn = 'off';
    app.wifiDown = false;
    setBanner(null);
    app.paths = app.paths.map((p) => ({ ...p, rate: 0, status: null, wasActive: false }));
    return;
  }
  app.conn = 'connecting';
  app.connStep = CONNECT_STEPS[0];
  CONNECT_STEPS.slice(1).forEach((t, i) =>
    timers.push(setTimeout(() => (app.connStep = t), (i + 1) * 650)),
  );
  timers.push(
    setTimeout(() => {
      app.conn = 'on';
      app.elapsed = 0;
      app.dl = [];
      app.ul = [];
      app.perPath = [];
      app.totDl = 0;
      app.totUl = 0;
    }, CONNECT_STEPS.length * 650 + 300),
  );
}

export function simulateDrop() {
  if (REAL || app.conn !== 'on' || app.wifiDown) return;
  app.wifiDown = true;
  timers.push(setTimeout(() => (app.wifiDown = false), 6000));
}

export const nav = (screen: Screen) => (app.screen = screen);

/** Setup passes backup = false, so its Use / Off never touches the backup flag. */
export function setShownRole(id: string, want: ShownRole, backup = backupMode(app.settings)) {
  const patch = rolePatch(want, backup);
  // real mode: the backend confirms the role via path-update
  if (REAL) cmd.setPathRole(id, patch.role, patch.backup).catch(errorBanner);
  else app.paths = app.paths.map((p) => (p.id === id ? { ...p, ...patch } : p));
}

// What the backend last confirmed. Not the save_settings reply: it omits authKey, and the form may have
// moved on since the request. Unsaved edits are always dirtyPatch(app.settings, saved).
let saved = $state<Settings>({ ...persisted.settings });
export const savedSettings = (): Settings => saved;
let saving: Promise<boolean> = Promise.resolve(true);

/** Saves every unsaved edit not held back by an error in its own group; false = a save failed (not retried by itself). */
function sync(): Promise<boolean> {
  saving = saving.then(async () => {
    for (;;) {
      const { now } = gatePatch(dirtyPatch(app.settings, saved), fieldErrors(app.settings));
      if (!Object.keys(now).length) return true;
      try {
        await cmd.saveSettings(now);
      } catch (e) {
        errorBanner(e as ApiError);
        return false;
      }
      saved = { ...saved, ...now };
    }
  });
  return saving;
}

// Unlike mobile, only the invalid field's group is held: the tray connects with the saved settings.
export function setSettings(patch: Partial<Settings>) {
  app.settings = { ...app.settings, ...patch };
  if (REAL) sync();
  else saved = app.settings; // mock mode has no backend: every edit counts as saved
}

export const canConnect = (): boolean => !Object.keys(fieldErrors(app.settings)).length;

/** true = every edit is saved. */
export async function flushSettings(): Promise<boolean> {
  if (!canConnect()) return false;
  if (!REAL) return true; // mock mode has no backend to save to
  await sync();
  return !Object.keys(dirtyPatch(app.settings, saved)).length;
}

// ---- connection link (mobile `SettingsViewModel` offerLink / confirmLink / dismissLink) ----

// The parsed link carries the access key, so it stays here and never enters `app`.
let pendingLink: ParsedLink | null = null;

export async function offerLink(text: string) {
  if (app.linkPrompt) return;
  try {
    const l = await cmd.parseLink(text);
    if (app.linkPrompt) return; // another paste answered first
    pendingLink = l;
    app.linkPrompt = { kind: 'confirm', server: l.serverAddr, pinned: l.serverPin !== '', busy: false, error: null };
  } catch (e) {
    if (app.linkPrompt) return;
    const message = e === 'unusableKey' ? "This link's access key can't be used in the app" : 'This is not a valid mqvpn link';
    app.linkPrompt = { kind: 'rejected', message };
  }
}

/** Reads the clipboard only when asked; an unreadable or empty clipboard is an invalid link. */
export async function pasteLink() {
  if (app.linkPrompt) return;
  // through the plugin: WebKitGTK refuses navigator.clipboard.readText() with NotAllowedError
  offerLink(await readText().catch(() => ''));
}

export async function confirmLink() {
  const shown = app.linkPrompt;
  const l = pendingLink;
  if (!l || shown?.kind !== 'confirm' || shown.busy) return;
  const fail = (error: string) => (app.linkPrompt = { ...shown, busy: false, error });
  if (settingsLocked(app.conn)) return fail('Disconnect first');
  // checked on the result without applying it: the form changes only once the backend has the link
  const first = Object.values(fieldErrors(withLink(app.settings, l)))[0];
  if (first) return fail(`Fix this in Settings first: ${first}`);
  app.linkPrompt = { ...shown, busy: true, error: null };
  const patch = linkPatch(l);
  try {
    if (!(await flushSettings())) throw new Error();
    if (REAL) await cmd.saveSettings(patch);
  } catch {
    return fail("Couldn't save the server. Try again."); // fixed text: a save error may quote anything
  }
  app.settings = { ...app.settings, ...patch };
  saved = { ...saved, ...patch };
  app.keyShown = false;
  pendingLink = null;
  app.linkPrompt = null;
}

export function dismissLink() {
  if (app.linkPrompt?.kind === 'confirm' && app.linkPrompt.busy) return;
  pendingLink = null;
  app.linkPrompt = null;
}

export const toggleKeyShown = () => (app.keyShown = !app.keyShown);
export const toggleAdv = () => (app.advOpen = !app.advOpen);
export const toggleMsgs = () => (app.msgsOpen = !app.msgsOpen);
export const obNext = () => (app.obStep += 1);
export const obBack = () => (app.obStep = Math.max(0, app.obStep - 1));

export function finishSetup() {
  app.setupDone = true;
  app.screen = 'home';
}

export function rerunSetup() {
  app.setupDone = false;
  app.obStep = 0;
}

// ---- real backend (§1.2 / §5) ----

const STEP: Record<ConnPhase, string> = {
  contacting: 'Contacting server…',
  authenticating: 'Verifying server identity…',
  tunnelSetup: 'Bringing up secure tunnel…',
};
let phase: ConnPhase | null | undefined;
let connectedAtMs: number | null = null;
let sessionSeq: number | undefined;

function applyConn(e: ConnStateEvent) {
  const fx = connEffects(app.conn, sessionSeq, e);
  app.conn = e.conn;
  connectedAtMs = e.connectedAtMs;
  if (e.phase !== phase) {
    clearTm();
    app.connStep = STEP[e.phase ?? 'contacting'];
    // presentation-only step (§6): the wire has no separate identity-verification phase
    if (e.phase === 'authenticating') timers.push(setTimeout(() => (app.connStep = 'Authenticating…'), 650));
    phase = e.phase;
  }
  if (fx.newSession) {
    sessionSeq = e.sessionSeq;
    app.messages = [];
    app.dl = [];
    app.ul = [];
    app.perPath = [];
    app.totDl = 0;
    app.totUl = 0;
    app.reorder = { hist: { prev: null, samples: [] }, last: null };
    app.elapsed = 0;
    app.paths = app.paths.map((p) => ({ ...p, rate: 0 }));
  }
  if (fx.clearBanner) setBanner(null);
  if (fx.clearScheduler) app.serverScheduler = null;
  if (e.error) errorBanner(e.error);
}

function applyScheduler(st: SchedulerStatus | null) {
  app.serverScheduler = st;
  const b = schedulerBanner(st, saved.redundant);
  if (b) setBanner(b, NOTICE_MS);
}

function applyRedundant(paused: boolean) {
  const b = redundantBanner(paused, app.conn);
  if (b) setBanner(b, b.kind === 'ok' ? 3500 : undefined);
}

function applySnapshot(s: Snapshot, settings: AppSettings) {
  // both are owned by set_path_role: the settings form never holds or saves them
  const { pathRoles: _r, pathBackup: _b, ...rest } = settings;
  app.settings = { ...app.settings, ...rest, authKey: rest.authKey ?? '' };
  saved = { ...app.settings };
  app.mqvpnVersion = s.backend.mqvpnVersion;
  sessionSeq = s.sessionSeq; // before applyConn, so it does not wipe s.messages
  applyConn({ conn: s.conn, phase: s.phase, connectedAtMs: s.connectedAtMs, sessionSeq: s.sessionSeq, error: s.error ?? undefined });
  applyPaths(toPaths(s.interfaces, s.paths, app.paths));
  app.messages = s.messages;
  applyScheduler(s.serverScheduler);
  if (s.redundantPaused) applyRedundant(true);
}

function applyEvent(e: BackendEvent) {
  switch (e.type) {
    case 'conn-state':
      return applyConn(e.payload);
    case 'path-update':
      return applyPaths(toPaths(e.payload.interfaces, e.payload.paths, app.paths));
    case 'stats-tick': {
      if (app.conn !== 'on') return; // §5: late ticks at disconnect are possible
      const t = e.payload;
      app.dl = [...app.dl, t.dlMbps].slice(-60);
      app.ul = [...app.ul, t.ulMbps].slice(-60);
      app.perPath = [
        ...app.perPath,
        Object.fromEntries(t.perPath.map((x) => [x.ifname, { dl: x.dlMbps, ul: x.ulMbps }])),
      ].slice(-60);
      app.totDl = t.totalRxBytes / 1e6;
      app.totUl = t.totalTxBytes / 1e6;
      app.paths = app.paths.map((p) => {
        const pp = t.perPath.find((x) => x.ifname === p.id);
        return { ...p, rate: pp ? pp.dlMbps + pp.ulMbps : 0 };
      });
      if (connectedAtMs !== null) app.elapsed = (t.epochMs - connectedAtMs) / 1000;
      app.latency = t.latencyMs;
      app.loss = t.lossPct;
      return;
    }
    case 'reorder-stats':
      app.reorder = { hist: pushReorder(app.reorder.hist, e.payload), last: e.payload };
      return;
    case 'reconnect-pending':
      return countdown(e.payload.delaySec);
    case 'backend-error':
      return errorBanner(e.payload);
    case 'engine-message': {
      app.messages = [...app.messages, e.payload].slice(-200);
      const b = engineBanner(e.payload, app.banner);
      if (b) setBanner(b, NOTICE_MS);
      return;
    }
    case 'redundant':
      return applyRedundant(e.payload.paused);
    case 'backend-info':
      app.mqvpnVersion = e.payload.mqvpnVersion;
      return;
    case 'server-scheduler':
      return applyScheduler(e.payload);
  }
}

let unlisten: (() => void) | undefined;
let disposed = false;
if (REAL) {
  start(applySnapshot, applyEvent)
    .then((u) => (disposed ? u() : (unlisten = u)))
    .catch((e: ApiError) => errorBanner(e));
}

// Dev HMR: dispose only fires on an accepted module, so self-accept to stop the old
// instance's tick/listener/timers, then invalidate so the importers pick up the new store.
if (import.meta.hot) {
  import.meta.hot.dispose(() => {
    clearInterval(tick);
    mq.removeEventListener('change', onSchemeChange);
    clearTm();
    clearTimeout(bannerTimer);
    disposed = true;
    unlisten?.();
  });
  import.meta.hot.accept(() => import.meta.hot?.invalidate());
}

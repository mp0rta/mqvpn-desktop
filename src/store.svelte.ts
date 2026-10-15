import { failoverBanner } from './derive';
import type { AppState, Path, Role, Scheduler, Screen, Settings } from './types';

// M1 mock: the tick/connect/failover simulation below stands in for the Rust
// backend events (`conn-state`, `path-update`, `stats-tick`) planned for M2.

const CONNECT_STEPS = [
  'Contacting server…',
  'Verifying server identity…',
  'Authenticating…',
  'Bringing up secure tunnel…',
];

const DEFAULT_SETTINGS: Settings = {
  serverAddr: '203.0.113.10:443',
  authKey: 'mPyVpoQWcp5gr404xvS1',
  insecure: true,
  killSwitch: true,
  autoReconnect: true,
  dnsOn: true,
  dns: '1.1.1.1',
  scheduler: 'wlb',
  ipv6: true,
};

export const STORAGE_KEY = 'mqvpn.mock.v1';

interface Persisted {
  theme: 'light' | 'dark' | null;
  setupDone: boolean;
  settings: Settings;
}

function loadPersisted(): Persisted {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw) {
      const p = JSON.parse(raw) as Partial<Persisted>;
      return {
        theme: p.theme ?? null,
        setupDone: p.setupDone ?? false,
        settings: { ...DEFAULT_SETTINGS, ...p.settings },
      };
    }
  } catch {
    /* corrupted storage falls back to defaults */
  }
  return { theme: null, setupDone: false, settings: DEFAULT_SETTINGS };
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
  if (DEV_Q.get('conn') === 'on') s = { ...s, conn: 'on' };
  if (DEV_Q.get('adv') === '1') s = { ...s, advOpen: true };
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

function initialState(p: Persisted): AppState {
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
    totDl: 0,
    totUl: 0,
    latency: 24,
    loss: null,
    mqvpnVersion: null,
    paths: [
      { id: 'en0', kind: 'wifi', name: 'Wi-Fi', dev: 'en0', net: 'HomeNet-5G', role: 'use', avail: true, status: null, wasActive: false, base: 96, rate: 0 },
      { id: 'pdp0', kind: 'cell', name: 'Cellular', dev: 'pdp0', net: 'LTE', role: 'use', avail: true, status: null, wasActive: false, base: 44, rate: 0 },
      { id: 'en1', kind: 'eth', name: 'Ethernet', dev: 'en1', net: 'No cable', role: 'off', avail: false, status: null, wasActive: false, base: 0, rate: 0 },
    ],
    settings: p.settings,
    keyShown: false,
    advOpen: false,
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
  const p: Persisted = { theme: prefs.themeOverride, setupDone: app.setupDone, settings: app.settings };
  return JSON.stringify(p);
}

let timers: ReturnType<typeof setTimeout>[] = [];

function clearTm() {
  clearTimeout(bannerTimer);
  timers.forEach(clearTimeout);
  timers = [];
}

// Single entry point for path changes (the real backend feeds this too): derives the
// failover banner from the transition, then publishes the new paths.
let bannerTimer: ReturnType<typeof setTimeout> | undefined;

export function applyPaths(next: Path[]) {
  const b = failoverBanner(app.paths, next);
  if (b !== undefined) {
    clearTimeout(bannerTimer);
    app.banner = b;
    if (b?.kind === 'ok') {
      // compare against the proxied object so only this banner is dismissed
      const shown = app.banner;
      bannerTimer = setTimeout(() => {
        if (app.banner === shown) app.banner = null;
      }, 3500);
    }
  }
  app.paths = next;
}

// Traffic simulation tick — 500ms, mirrors the mock's state machine.
const tick = setInterval(() => {
  if (app.conn !== 'on') return;
  const down = (p: Path) => !p.avail || (p.kind === 'wifi' && app.wifiDown);
  const useDown = app.paths.some((p) => p.role === 'use' && down(p));
  const paths = app.paths.map((p) => {
    const up = p.avail && p.role !== 'off';
    const status = !up ? p.status : p.kind === 'wifi' && app.wifiDown ? ('closed' as const) : ('active' as const);
    let t = 0;
    if (up && !down(p)) {
      if (p.role === 'use') t = p.base;
      else if (p.role === 'backup') t = useDown ? p.base * 1.25 : 0.3;
    }
    let r = p.rate + (t - p.rate) * 0.35;
    if (t > 1) r += (Math.random() - 0.5) * t * 0.12;
    return { ...p, status, wasActive: p.wasActive || status === 'active', rate: Math.max(0, r) };
  });
  const dlNow = paths.reduce((a, p) => a + p.rate, 0);
  const ulNow = dlNow * 0.13 + (dlNow > 1 ? Math.random() * 2 : 0);
  applyPaths(paths);
  app.dl = [...app.dl, dlNow].slice(-60);
  app.ul = [...app.ul, ulNow].slice(-60);
  app.elapsed += 0.5;
  app.totDl += dlNow * 0.0625;
  app.totUl += ulNow * 0.0625;
  app.latency = (app.wifiDown ? 33 : 21) + Math.random() * 7;
}, 500);

export function toggleConn() {
  clearTm();
  if (app.conn !== 'off') {
    app.conn = 'off';
    app.wifiDown = false;
    app.banner = null;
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
      app.totDl = 0;
      app.totUl = 0;
    }, CONNECT_STEPS.length * 650 + 300),
  );
}

export function simulateDrop() {
  if (app.conn !== 'on' || app.wifiDown) return;
  app.wifiDown = true;
  timers.push(setTimeout(() => (app.wifiDown = false), 6000));
}

export const nav = (screen: Screen) => (app.screen = screen);

export function setRole(id: string, role: Role) {
  app.paths = app.paths.map((p) => (p.id === id ? { ...p, role } : p));
}

export function setSettings(patch: Partial<Settings>) {
  app.settings = { ...app.settings, ...patch };
}

export function setSched(scheduler: Scheduler) {
  app.settings = { ...app.settings, scheduler };
}

export const toggleKeyShown = () => (app.keyShown = !app.keyShown);
export const toggleAdv = () => (app.advOpen = !app.advOpen);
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

// Dev HMR: dispose only fires on an accepted module, so self-accept to stop the old
// instance's tick/listener/timers, then invalidate so the importers pick up the new store.
if (import.meta.hot) {
  import.meta.hot.dispose(() => {
    clearInterval(tick);
    mq.removeEventListener('change', onSchemeChange);
    clearTm();
  });
  import.meta.hot.accept(() => import.meta.hot?.invalidate());
}

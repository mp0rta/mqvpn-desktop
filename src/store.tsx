import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from 'react';
import type { AppState, Banner, Role, Screen, Scheduler, Settings } from './types';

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
  autoRe: true,
  dnsOn: true,
  dns: '1.1.1.1',
  sched: 'wlb',
  ipv6: true,
};

const STORAGE_KEY = 'mqvpn.mock.v1';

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
      banner: {
        text: 'Wi‑Fi lost — traffic moved to Cellular instantly. Nothing was interrupted.',
        kind: 'warn',
      },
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
    paths: [
      { id: 'wifi', name: 'Wi-Fi', dev: 'en0', net: 'HomeNet-5G', role: 'use', avail: true, base: 96, rate: 0 },
      { id: 'cell', name: 'Cellular', dev: 'pdp0', net: 'LTE', role: 'backup', avail: true, base: 44, rate: 0 },
      { id: 'eth', name: 'Ethernet', dev: 'en1', net: 'No cable', role: 'off', avail: false, base: 0, rate: 0 },
    ],
    settings: p.settings,
    keyShown: false,
    advOpen: false,
  });
}

export interface Store {
  state: AppState;
  theme: 'light' | 'dark';
  toggleTheme: () => void;
  nav: (screen: Screen) => void;
  toggleConn: () => void;
  simulateDrop: () => void;
  setRole: (id: string, role: Role) => void;
  setSettings: (patch: Partial<Settings>) => void;
  setSched: (sched: Scheduler) => void;
  toggleKeyShown: () => void;
  toggleAdv: () => void;
  obNext: () => void;
  obBack: () => void;
  finishSetup: () => void;
  rerunSetup: () => void;
}

const StoreContext = createContext<Store | null>(null);

export function useStore(): Store {
  const store = useContext(StoreContext);
  if (!store) throw new Error('useStore outside StoreProvider');
  return store;
}

export function StoreProvider({ children }: { children: ReactNode }) {
  const persisted = useRef(loadPersisted());
  const [state, setState] = useState<AppState>(() => initialState(persisted.current));
  const [themeOverride, setThemeOverride] = useState<'light' | 'dark' | null>(() => {
    const t = DEV_Q.get('theme');
    return t === 'dark' || t === 'light' ? t : persisted.current.theme;
  });
  const [systemDark, setSystemDark] = useState(
    () => window.matchMedia('(prefers-color-scheme: dark)').matches,
  );
  const timeouts = useRef<ReturnType<typeof setTimeout>[]>([]);

  const theme = themeOverride ?? (systemDark ? 'dark' : 'light');

  useEffect(() => {
    const mq = window.matchMedia('(prefers-color-scheme: dark)');
    const onChange = (e: MediaQueryListEvent) => setSystemDark(e.matches);
    mq.addEventListener('change', onChange);
    return () => mq.removeEventListener('change', onChange);
  }, []);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  useEffect(() => {
    const p: Persisted = { theme: themeOverride, setupDone: state.setupDone, settings: state.settings };
    localStorage.setItem(STORAGE_KEY, JSON.stringify(p));
  }, [themeOverride, state.setupDone, state.settings]);

  // Traffic simulation tick — 500ms, mirrors the mock's state machine.
  useEffect(() => {
    const iv = setInterval(() => {
      setState((s) => {
        if (s.conn !== 'on') return s;
        const useDown = s.paths.some(
          (p) => p.role === 'use' && (!p.avail || (p.id === 'wifi' && s.wifiDown)),
        );
        const paths = s.paths.map((p) => {
          let t = 0;
          if (p.avail) {
            const down = p.id === 'wifi' && s.wifiDown;
            if (down) t = 0;
            else if (p.role === 'use') t = p.base;
            else if (p.role === 'backup') t = useDown ? p.base * 1.25 : 0.3;
          }
          let r = p.rate + (t - p.rate) * 0.35;
          if (t > 1) r += (Math.random() - 0.5) * t * 0.12;
          return { ...p, rate: Math.max(0, r) };
        });
        const dlNow = paths.reduce((a, p) => a + p.rate, 0);
        const ulNow = dlNow * 0.13 + (dlNow > 1 ? Math.random() * 2 : 0);
        return {
          ...s,
          paths,
          dl: [...s.dl, dlNow].slice(-60),
          ul: [...s.ul, ulNow].slice(-60),
          elapsed: s.elapsed + 0.5,
          totDl: s.totDl + dlNow * 0.0625,
          totUl: s.totUl + ulNow * 0.0625,
          latency: (s.wifiDown ? 33 : 21) + Math.random() * 7,
        };
      });
    }, 500);
    return () => clearInterval(iv);
  }, []);

  const clearTm = useCallback(() => {
    timeouts.current.forEach(clearTimeout);
    timeouts.current = [];
  }, []);

  useEffect(() => clearTm, [clearTm]);

  // Side effects (timeout scheduling) stay outside setState updaters so React
  // StrictMode's double-invocation can't schedule duplicates.
  const toggleConn = () => {
    clearTm();
    if (state.conn !== 'off') {
      setState((s) => ({
        ...s,
        conn: 'off',
        wifiDown: false,
        banner: null,
        paths: s.paths.map((p) => ({ ...p, rate: 0 })),
      }));
      return;
    }
    setState((s) => ({ ...s, conn: 'connecting', connStep: CONNECT_STEPS[0] }));
    CONNECT_STEPS.slice(1).forEach((t, i) =>
      timeouts.current.push(
        setTimeout(() => setState((s) => ({ ...s, connStep: t })), (i + 1) * 650),
      ),
    );
    timeouts.current.push(
      setTimeout(
        () =>
          setState((s) => ({ ...s, conn: 'on', elapsed: 0, dl: [], ul: [], totDl: 0, totUl: 0 })),
        CONNECT_STEPS.length * 650 + 300,
      ),
    );
  };

  const simulateDrop = () => {
    if (state.conn !== 'on' || state.wifiDown) return;
    const warn: Banner = {
      text: 'Wi‑Fi lost — traffic moved to Cellular instantly. Nothing was interrupted.',
      kind: 'warn',
    };
    const ok: Banner = {
      text: 'Wi‑Fi is back — sharing traffic across both connections again.',
      kind: 'ok',
    };
    setState((s) => ({ ...s, wifiDown: true, banner: warn }));
    timeouts.current.push(
      setTimeout(() => setState((s) => ({ ...s, wifiDown: false, banner: ok })), 6000),
    );
    timeouts.current.push(setTimeout(() => setState((s) => ({ ...s, banner: null })), 9500));
  };

  const store: Store = {
    state,
    theme,
    toggleTheme: () => setThemeOverride(theme === 'light' ? 'dark' : 'light'),
    nav: (screen) => setState((s) => ({ ...s, screen })),
    toggleConn,
    simulateDrop,
    setRole: (id, role) =>
      setState((s) => ({
        ...s,
        paths: s.paths.map((p) => (p.id === id ? { ...p, role } : p)),
      })),
    setSettings: (patch) => setState((s) => ({ ...s, settings: { ...s.settings, ...patch } })),
    setSched: (sched) => setState((s) => ({ ...s, settings: { ...s.settings, sched } })),
    toggleKeyShown: () => setState((s) => ({ ...s, keyShown: !s.keyShown })),
    toggleAdv: () => setState((s) => ({ ...s, advOpen: !s.advOpen })),
    obNext: () => setState((s) => ({ ...s, obStep: s.obStep + 1 })),
    obBack: () => setState((s) => ({ ...s, obStep: Math.max(0, s.obStep - 1) })),
    finishSetup: () => setState((s) => ({ ...s, setupDone: true, screen: 'home' })),
    rerunSetup: () => setState((s) => ({ ...s, setupDone: false, obStep: 0 })),
  };

  return <StoreContext.Provider value={store}>{children}</StoreContext.Provider>;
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

export function fmtMB(mb: number): string {
  return mb < 1000 ? `${mb.toFixed(0)} MB` : `${(mb / 1000).toFixed(2)} GB`;
}

export function fmtRate(v: number): string {
  return v < 0.5 ? '—' : `${v >= 100 ? v.toFixed(0) : v.toFixed(1)} Mbps`;
}

export function fmtMbps(v: number): string {
  return v >= 100 ? v.toFixed(0) : v.toFixed(1);
}

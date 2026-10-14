import type { AppState, Path, PathKind } from './types';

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
  dotColor: string;
  statusLabel: string;
  showBar: boolean;
  barPct: string;
  rateText: string;
}

export function isPathDown(s: AppState, p: Path): boolean {
  return p.id === 'wifi' && s.wifiDown;
}

export function pathViews(s: AppState): PathView[] {
  const isOn = s.conn === 'on';
  const total = s.paths.reduce((a, p) => a + p.rate, 0);
  return s.paths.map((p) => {
    const down = isPathDown(s, p);
    let dot = 'var(--t2)';
    let label = 'Ready';
    if (!p.avail) {
      dot = 'var(--sep)';
      label = 'Not connected';
    } else if (down) {
      dot = 'var(--red)';
      label = 'Lost';
    } else if (p.role === 'off') {
      label = 'Off';
    } else if (isOn) {
      if (p.rate > 1) {
        dot = 'var(--green)';
        label = 'Active';
      } else if (p.role === 'backup') {
        dot = 'var(--orange)';
        label = 'Standby';
      } else {
        dot = 'var(--green)';
        label = 'Active';
      }
    }
    return {
      ...p,
      sub: `${p.dev} · ${p.net}`,
      color: PATH_COLOR[p.id],
      opacity: p.avail ? 1 : 0.55,
      dotColor: dot,
      statusLabel: label,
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
  if (s.conn === 'on') return s.wifiDown ? 'var(--orange)' : 'var(--green)';
  if (s.conn === 'connecting') return 'var(--orange)';
  return 'var(--t2)';
}

export interface StatusView {
  title: string;
  sub: string;
  subColor: string;
  pulsing: boolean;
}

export function statusView(s: AppState): StatusView {
  if (s.conn === 'connecting') {
    return { title: 'Connecting…', sub: s.connStep, subColor: 'var(--t2)', pulsing: true };
  }
  if (s.conn === 'on') {
    return {
      title: 'Connected',
      sub:
        `Protected · ${fmtEl(s.elapsed)}` +
        (s.wifiDown ? ' · 1 connection down, still protected' : ''),
      subColor: s.wifiDown ? 'var(--orange)' : 'var(--green)',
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

export const BANNER_BG: Record<'warn' | 'ok' | 'error', string> = {
  warn: 'var(--orange)',
  ok: 'var(--green)',
  error: 'var(--red)',
};

// Throughput chart geometry (Stats screen), verbatim from the mock.
export const CHART_W = 336;
export const CHART_H = 110;
const CHART_CAP = 60;

export interface ChartView {
  dlPts: string;
  ulPts: string;
  dlArea: string;
  yMaxLabel: string;
}

export function chartView(s: AppState): ChartView {
  const maxV = Math.max(20, ...s.dl, ...s.ul) * 1.2;
  const px = (i: number) => (i / (CHART_CAP - 1)) * CHART_W;
  const py = (v: number) => CHART_H - 4 - (v / maxV) * (CHART_H - 14);
  const mk = (arr: number[]) =>
    arr.map((v, i) => `${px(i).toFixed(1)},${py(v).toFixed(1)}`).join(' ');
  const dlPts = mk(s.dl.length ? s.dl : [0]);
  return {
    dlPts,
    ulPts: mk(s.ul.length ? s.ul : [0]),
    dlArea: `0,${CHART_H} ${dlPts} ${px(Math.max(0, s.dl.length - 1)).toFixed(1)},${CHART_H}`,
    yMaxLabel: `${Math.round(maxV)} Mbps max`,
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

export function fmtMB(mb: number): string {
  return mb < 1000 ? `${mb.toFixed(0)} MB` : `${(mb / 1000).toFixed(2)} GB`;
}

export function fmtRate(v: number): string {
  return v < 0.5 ? '—' : `${v >= 100 ? v.toFixed(0) : v.toFixed(1)} Mbps`;
}

export function fmtMbps(v: number): string {
  return v >= 100 ? v.toFixed(0) : v.toFixed(1);
}

import type { ReorderStats } from './api';

// Port of mqvpn android ui/ReorderHistory.kt and ui/ChartGeometry.kt (reorderBars, waitBars).

/** Mirrors reorder_lat_bound_us[] in mqvpn src/reorder_rx.c; Infinity = the overflow bucket. */
export const LAT_BOUND_US = [0, 1000, 2000, 4000, 8000, 16000, 32000, 64000, 128000, 256000, 512000, Infinity];

const WINDOW_MS = 30_000;
/** Residence above the last finite bucket bound; drawn at this height and labelled ">512 ms". */
const OVERFLOW_MS = 512;

export interface ReorderSample {
  ms: number;
  recovered: number;
  lost: number;
  /** null = no buffered packets that second; Infinity = overflow bucket */
  p50: number | null;
  p99: number | null;
}

export interface ReorderHist {
  prev: ReorderStats | null;
  samples: ReorderSample[];
}

/** A decrease in any counter or bucket means the service's stats were recreated. */
function resetFrom(s: ReorderStats, p: ReorderStats): boolean {
  const b = s.residenceBuckets;
  const pb = p.residenceBuckets;
  return s.delivered < p.delivered || s.gap < p.gap || s.gapFilled < p.gapFilled || s.gapTimeout < p.gapTimeout ||
    (b !== null && pb !== null && b.length === pb.length && b.some((v, i) => v < pb[i]));
}

export function pushReorder(h: ReorderHist, s: ReorderStats): ReorderHist {
  const p = h.prev;
  if (p && s.epochMs <= p.epochMs) return h;
  // first tick or a new connection: baseline only, no sample
  if (!p || resetFrom(s, p)) return { prev: s, samples: h.samples };
  const sec = (s.epochMs - p.epochMs) / 1000;
  const sample: ReorderSample = {
    ms: s.epochMs,
    recovered: (s.gapFilled - p.gapFilled) / sec,
    lost: (s.gapTimeout - p.gapTimeout) / sec,
    p50: percentileMs(p.residenceBuckets, s.residenceBuckets, 0.5),
    p99: percentileMs(p.residenceBuckets, s.residenceBuckets, 0.99),
  };
  return { prev: s, samples: [...h.samples, sample].filter((x) => x.ms >= s.epochMs - WINDOW_MS) };
}

/** Percentile of bucket deltas 1..11 (bucket 0 = in-order pass-through is excluded). */
export function percentileMs(old: number[] | null, cur: number[] | null, q: number): number | null {
  const n = LAT_BOUND_US.length;
  if (old?.length !== n || cur?.length !== n) return null; // no bucket data
  const d = cur.map((v, i) => v - old[i]);
  const total = d.slice(1).reduce((a, v) => a + v, 0);
  if (total <= 0) return null;
  const rank = q * total;
  let cum = 0;
  for (let i = 1; i < n; i++) {
    if (d[i] > 0 && cum + d[i] >= rank) {
      if (i === n - 1) return Infinity;
      const lo = LAT_BOUND_US[i - 1];
      const hi = LAT_BOUND_US[i];
      return (lo + ((hi - lo) * (rank - cum)) / d[i]) / 1000;
    }
    cum += d[i];
  }
  return null; // unreachable: total > 0
}

const xFor = (ms: number, nowMs: number, w: number) => ((ms - (nowMs - WINDOW_MS)) / WINDOW_MS) * w;
const visible = (samples: ReorderSample[], nowMs: number) => samples.filter((s) => s.ms >= nowMs - WINDOW_MS);
const fmtRate = (v: number | undefined) => (v === undefined ? '-' : `${v.toFixed(1)}/s`);

export function reorderBars(samples: ReorderSample[], nowMs: number, w: number, h: number) {
  const vis = visible(samples, nowMs);
  const top = Math.max(1, Math.ceil(Math.max(0, ...vis.map((s) => s.recovered + s.lost))));
  const last = vis.at(-1);
  return {
    yMax: `${top}/s`,
    bars: vis.map((s) => ({ x: xFor(s.ms, nowMs, w), green: (s.recovered / top) * h, red: (s.lost / top) * h })),
    legend: [fmtRate(last?.recovered), fmtRate(last?.lost)] as [string, string],
  };
}

export function waitBars(samples: ReorderSample[], nowMs: number, w: number, h: number) {
  const vis = visible(samples, nowMs);
  const capped = (v: number | null) => (v === Infinity ? OVERFLOW_MS : v);
  const maxMs = Math.max(0, ...vis.map((s) => Math.max(capped(s.p50) ?? 0, capped(s.p99) ?? 0)));
  let top = 1;
  search: for (;;) {
    for (const m of [1, 2, 5]) if (maxMs <= top * m) { top *= m; break search; }
    top *= 10;
  }
  const bar = (v: number | null) => { const c = capped(v); return c === null ? null : (c / top) * h; };
  const txt = (v: number | null | undefined) => (v == null ? '-' : v === Infinity ? '>512 ms' : `${v.toFixed(1)} ms`);
  const last = vis.at(-1);
  return {
    yMax: `${top} ms`,
    bars: vis.map((s) => ({ x: xFor(s.ms, nowMs, w), p50: bar(s.p50), p99: bar(s.p99) })),
    legend: [txt(last?.p50), txt(last?.p99)] as [string, string],
  };
}

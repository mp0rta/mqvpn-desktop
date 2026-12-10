<script lang="ts">
  import type { Snippet } from 'svelte';
  import { fmtEl, fmtMB, fmtMbps, RATE_CHART_H, RATE_CHART_W, rateChart, type RateChart } from '../derive';
  import { statsEmptyIcon } from '../icons';
  import { reorderBars, waitBars } from '../reorder';
  import { app, nav, savedSettings } from '../store.svelte';

  const isOn = $derived(app.conn === 'on');
  const dl = $derived(rateChart(app, 'dl'));
  const ul = $derived(rateChart(app, 'ul'));
  // charts take the last event's time as now: a new event (1 Hz) is what moves them (mobile StatsScreen.kt)
  const reorderLast = $derived(isOn && savedSettings().reorderEnabled ? app.reorder.last : null);
  const rec = $derived(reorderLast && reorderBars(app.reorder.hist.samples, reorderLast.epochMs, RATE_CHART_W, RATE_CHART_H));
  const wait = $derived(reorderLast && waitBars(app.reorder.hist.samples, reorderLast.epochMs, RATE_CHART_W, RATE_CHART_H));
  const STACK_W = (RATE_CHART_W / 30) * 0.6;
  const PAIR_W = (RATE_CHART_W / 30) * 0.3;
  const clamp = (x: number, lo: number) => Math.min(Math.max(x, lo), RATE_CHART_W - lo);
  const count = (n: number) => n.toLocaleString('en-US');
</script>

{#snippet rateCard(title: string, c: RateChart)}
  <div class="card" style="padding: 14px; display: flex; flex-direction: column; gap: 8px">
    <div style="display: flex; align-items: baseline">
      <div style="flex: 1; font-size: 12px; font-weight: 600; color: var(--text)">
        {title} <span style="font-weight: 400; color: var(--t2)">· last 30 s</span>
      </div>
      <div style="font-size: 10.5px; color: var(--t2)">{c.yMaxLabel}</div>
    </div>
    <svg
      viewBox="0 0 {RATE_CHART_W} {RATE_CHART_H}"
      preserveAspectRatio="none"
      style="display: block; width: 100%"
      style:height="{RATE_CHART_H}px"
    >
      {#each [c.grid.top, c.grid.mid] as y (y)}
        <line x1="0" x2={RATE_CHART_W} y1={y} y2={y} stroke="var(--sep)" stroke-dasharray="4 4" />
      {/each}
      <line x1="0" x2={RATE_CHART_W} y1={c.grid.zero} y2={c.grid.zero} stroke="var(--sep)" />
      <polygon points={c.area} fill="var(--text)" opacity="0.06" />
      {#each c.paths as p (p.id)}
        <polyline points={p.pts} fill="none" stroke={p.color} stroke-width="1.5" stroke-linejoin="round" />
      {/each}
      <polyline points={c.total} fill="none" stroke="var(--text)" stroke-width="2.5" stroke-linejoin="round" />
    </svg>
    <div style="display: flex; flex-wrap: wrap; gap: 4px 14px">
      {#each c.legend as l, i (l.label)}
        <span style="font-size: 11px; color: var(--t2); display: flex; align-items: center; gap: 5px">
          <span style="width: 8px; border-radius: 2px" style:height="{i === 0 ? 3 : 2}px" style:background={l.color}></span>
          {l.label} {fmtMbps(l.value)}{i === 0 ? ' Mbps' : ''}
        </span>
      {/each}
    </div>
  </div>
{/snippet}

<!-- Reorder recovery / Buffer wait (mobile Charts.kt): bars over the last 30 s in the rate cards' frame -->
{#snippet barCard(title: string, yMax: string, legend: [string, string, string][], plot: Snippet)}
  <div class="card" style="padding: 14px; display: flex; flex-direction: column; gap: 8px">
    <div style="display: flex; align-items: baseline">
      <div style="flex: 1; font-size: 12px; font-weight: 600; color: var(--text)">
        {title} <span style="font-weight: 400; color: var(--t2)">· last 30 s</span>
      </div>
      <div style="font-size: 10.5px; color: var(--t2)">{yMax}</div>
    </div>
    <svg
      viewBox="0 0 {RATE_CHART_W} {RATE_CHART_H}"
      preserveAspectRatio="none"
      style="display: block; width: 100%"
      style:height="{RATE_CHART_H}px"
    >
      {#each [0, RATE_CHART_H / 2] as y (y)}
        <line x1="0" x2={RATE_CHART_W} y1={y} y2={y} stroke="var(--sep)" stroke-dasharray="4 4" />
      {/each}
      <line x1="0" x2={RATE_CHART_W} y1={RATE_CHART_H} y2={RATE_CHART_H} stroke="var(--sep)" />
      {@render plot()}
    </svg>
    <div style="display: flex; flex-wrap: wrap; gap: 4px 14px">
      {#each legend as [label, value, color] (label)}
        <span style="font-size: 11px; color: var(--t2); display: flex; align-items: center; gap: 5px">
          <span style="width: 8px; height: 2px; border-radius: 2px" style:background={color}></span>
          {label} {value}
        </span>
      {/each}
    </div>
  </div>
{/snippet}

{#snippet recBars()}
  {#each rec?.bars ?? [] as b, i (i)}
    {@const x = clamp(b.x, STACK_W / 2) - STACK_W / 2}
    <rect {x} y={RATE_CHART_H - b.green} width={STACK_W} height={b.green} fill="var(--green)" />
    <rect {x} y={RATE_CHART_H - b.green - b.red} width={STACK_W} height={b.red} fill="var(--red)" />
  {/each}
{/snippet}

{#snippet waitPairs()}
  {#each wait?.bars ?? [] as b, i (i)}
    {@const x = clamp(b.x, PAIR_W)}
    {#if b.p50 !== null}
      <rect x={x - PAIR_W} y={RATE_CHART_H - b.p50} width={PAIR_W} height={b.p50} fill="var(--accent)" />
    {/if}
    {#if b.p99 !== null}
      <rect {x} y={RATE_CHART_H - b.p99} width={PAIR_W} height={b.p99} fill="var(--orange)" />
    {/if}
  {/each}
{/snippet}

{#snippet detailRow(label: string, value: string, last: boolean)}
  <div style="display: flex; padding: 10px 0" style:border-bottom={last ? 'none' : '1px solid var(--sep)'}>
    <span style="flex: 1; font-size: 12.5px; color: var(--t2)">{label}</span>
    <span style="font-size: 12.5px; color: var(--text); font-weight: 500; font-variant-numeric: tabular-nums">
      {value}
    </span>
  </div>
{/snippet}

<div style="flex: 1; display: flex; flex-direction: column; padding: 20px; gap: 12px">
  <div style="font-size: 20px; font-weight: 700; color: var(--text); letter-spacing: -0.3px">Statistics</div>
  {#if isOn}
    {@render rateCard('Download', dl)}
    {@render rateCard('Upload', ul)}
    <div class="card" style="padding: 4px 14px">
      {@render detailRow('Session time', fmtEl(app.elapsed), false)}
      {@render detailRow('Data received', fmtMB(app.totDl), false)}
      {@render detailRow('Data sent', fmtMB(app.totUl), false)}
      {@render detailRow('Latency', app.latency == null ? '—' : `${Math.round(app.latency)} ms`, false)}
      {@render detailRow('Packet loss', app.loss == null ? '—' : `${app.loss.toFixed(1)}%`, true)}
    </div>
    {#if reorderLast && rec && wait}
      {@render barCard('Reorder recovery', rec.yMax, [['recovered', rec.legend[0], 'var(--green)'], ['lost', rec.legend[1], 'var(--red)']], recBars)}
      {@render barCard('Buffer wait', wait.yMax, [['p50', wait.legend[0], 'var(--accent)'], ['p99', wait.legend[1], 'var(--orange)']], waitPairs)}
      <div class="card" style="padding: 4px 14px">
        {@render detailRow('Packets delivered', count(reorderLast.delivered), false)}
        {@render detailRow('Out-of-order gaps', count(reorderLast.gap), false)}
        {@render detailRow('Recovered in buffer', count(reorderLast.gapFilled), false)}
        {@render detailRow('Lost to timeout', count(reorderLast.gapTimeout), true)}
      </div>
    {/if}
  {:else}
    <div
      style="flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 10px; color: var(--t2)"
    >
      {@html statsEmptyIcon()}
      <div style="font-size: 13px">Connect to see live statistics</div>
      <button
        class="btn-text"
        onclick={() => nav('home')}
        style="color: var(--accent); font-size: 13px; font-weight: 500"
      >
        Go to Home
      </button>
    </div>
  {/if}
</div>

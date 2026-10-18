<script lang="ts">
  import { fmtEl, fmtMB, fmtMbps, RATE_CHART_H, RATE_CHART_W, rateChart, type RateChart } from '../derive';
  import { statsEmptyIcon } from '../icons';
  import { app, nav } from '../store.svelte';

  const isOn = $derived(app.conn === 'on');
  const dl = $derived(rateChart(app, 'dl'));
  const ul = $derived(rateChart(app, 'ul'));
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

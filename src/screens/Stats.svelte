<script lang="ts">
  import ShareRow from '../components/ShareRow.svelte';
  import { activePathViews, CHART_H, CHART_W, chartView, fmtEl, fmtMB, fmtMbps } from '../derive';
  import { statsEmptyIcon } from '../icons';
  import { app, nav } from '../store.svelte';

  const isOn = $derived(app.conn === 'on');
  const active = $derived(activePathViews(app));
  const chart = $derived(chartView(app));
  const dlNow = $derived(app.dl.length ? app.dl[app.dl.length - 1] : 0);
  const ulNow = $derived(app.ul.length ? app.ul[app.ul.length - 1] : 0);
</script>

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
    <div class="card" style="padding: 14px; display: flex; flex-direction: column; gap: 8px">
      <div style="display: flex; align-items: baseline">
        <div style="flex: 1; font-size: 12px; font-weight: 600; color: var(--text)">
          Throughput <span style="font-weight: 400; color: var(--t2)">· last 30 s</span>
        </div>
        <div style="font-size: 10.5px; color: var(--t2)">{chart.yMaxLabel}</div>
      </div>
      <svg
        viewBox="0 0 {CHART_W} {CHART_H}"
        preserveAspectRatio="none"
        style="display: block; width: 100%"
        style:height="{CHART_H}px"
      >
        <polygon points={chart.dlArea} fill="var(--accent)" opacity="0.13" />
        <polyline points={chart.dlPts} fill="none" stroke="var(--accent)" stroke-width="2" stroke-linejoin="round" />
        <polyline points={chart.ulPts} fill="none" stroke="var(--green)" stroke-width="2" stroke-linejoin="round" />
      </svg>
      <div style="display: flex; gap: 14px">
        <span style="font-size: 11px; color: var(--t2); display: flex; align-items: center; gap: 5px">
          <span style="width: 8px; height: 3px; border-radius: 2px; background: var(--accent)"></span>
          Download {fmtMbps(dlNow)} Mbps
        </span>
        <span style="font-size: 11px; color: var(--t2); display: flex; align-items: center; gap: 5px">
          <span style="width: 8px; height: 3px; border-radius: 2px; background: var(--green)"></span>
          Upload {fmtMbps(ulNow)} Mbps
        </span>
      </div>
    </div>
    <div class="card" style="padding: 4px 14px">
      {@render detailRow('Session time', fmtEl(app.elapsed), false)}
      {@render detailRow('Data received', fmtMB(app.totDl), false)}
      {@render detailRow('Data sent', fmtMB(app.totUl), false)}
      {@render detailRow('Latency', app.latency == null ? '—' : `${Math.round(app.latency)} ms`, false)}
      {@render detailRow('Packet loss', app.loss == null ? '—' : `${app.loss.toFixed(1)}%`, true)}
    </div>
    <div class="card" style="padding: 12px 14px; display: flex; flex-direction: column; gap: 10px">
      <div style="font-size: 12px; font-weight: 600; color: var(--text)">Share per connection</div>
      {#each active as p (p.id)}
        <ShareRow path={p} right={p.barPct} rightWidth={36} />
      {/each}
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

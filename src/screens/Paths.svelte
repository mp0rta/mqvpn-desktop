<script lang="ts">
  import Segmented from '../components/Segmented.svelte';
  import { pathViews, settingsLocked } from '../derive';
  import { pathIcon } from '../icons';
  import { app, setShownRole, simulateDrop } from '../store.svelte';

  const DEV = import.meta.env.DEV;
  const isOn = $derived(app.conn === 'on');
  const locked = $derived(settingsLocked(app.conn));
</script>

<div style="flex: 1; display: flex; flex-direction: column; padding: 20px; gap: 12px">
  <div style="font-size: 20px; font-weight: 700; color: var(--text); letter-spacing: -0.3px">Paths</div>
  <div style="font-size: 12.5px; color: var(--t2); line-height: 1.5">
    <b style="color: var(--text); font-weight: 600">Use</b> carries your traffic. If one
    connection fails, the others take over. <b style="color: var(--text); font-weight: 600">Off</b> leaves it out.
  </div>
  {#each pathViews(app) as p (p.id)}
    <div
      class="card"
      style="padding: 12px 14px; display: flex; flex-direction: column; gap: 10px"
      style:opacity={p.opacity}
    >
      <div style="display: flex; align-items: center; gap: 10px">
        {@html pathIcon(p.kind, 22, p.color)}
        <div style="flex: 1; min-width: 0">
          <div style="font-size: 14px; font-weight: 600; color: var(--text)">{p.name}</div>
          <div style="font-size: 11px; color: var(--t2)">{p.sub}</div>
        </div>
        <div style="display: flex; align-items: center; gap: 6px">
          <span
            style="width: 8px; height: 8px; border-radius: 50%; transition: background 0.3s"
            style:background={p.dot}
          ></span>
          <span style="font-size: 12px; color: var(--t2)">{p.label}</span>
        </div>
      </div>
      {#if p.showBar}
        <div style="display: flex; align-items: center; gap: 8px">
          <div style="flex: 1; height: 6px; border-radius: 3px; background: var(--fill); overflow: hidden">
            <div
              style="height: 100%; border-radius: 3px; transition: width 0.4s"
              style:background={p.color}
              style:width={p.barPct}
            ></div>
          </div>
          <span style="font-size: 11px; color: var(--t2); width: 70px; text-align: right; font-variant-numeric: tabular-nums">
            {p.rateText}
          </span>
        </div>
      {/if}
      {#if p.avail}
        <Segmented value={p.role} onchange={(role) => setShownRole(p.id, role, false)} disabled={locked} />
      {/if}
    </div>
  {/each}
  <div style="flex: 1"></div>
  {#if DEV && isOn}
    <button class="btn-ghost" onclick={simulateDrop}>Demo: simulate a Wi‑Fi drop</button>
  {/if}
</div>

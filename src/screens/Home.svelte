<script lang="ts">
  import ShareRow from '../components/ShareRow.svelte';
  import { activePathViews, fmtMbps, isOk, statusView } from '../derive';
  import { crossedShieldIcon, powerIcon } from '../icons';
  import { app, canConnect, nav, toggleConn } from '../store.svelte';

  const isOn = $derived(app.conn === 'on');
  const isConnecting = $derived(app.conn === 'connecting');
  // toggleConn ignores the click then (mobile `HomeScreen.kt` canConnect)
  const blocked = $derived((app.conn === 'off' || app.conn === 'error') && !canConnect());
  const status = $derived(statusView(app));
  const active = $derived(activePathViews(app));
  const dlNow = $derived(app.dl.length ? app.dl[app.dl.length - 1] : 0);
  const ulNow = $derived(app.ul.length ? app.ul[app.ul.length - 1] : 0);
  // paths the engine has active, not paths carrying traffic this second
  const usingCount = $derived(active.filter(isOk).length);
</script>

<div style="flex: 1; display: flex; flex-direction: column; align-items: center; padding: 26px 20px 16px">
  <button
    class="connect-btn"
    onclick={toggleConn}
    aria-disabled={blocked || undefined}
    style:opacity={blocked ? 0.5 : undefined}
    style:background={isOn ? 'var(--green)' : 'var(--accent)'}
    style:box-shadow="0 10px 30px {isOn ? 'rgba(52,199,89,0.35)' : 'rgba(0,113,227,0.3)'}"
  >
    {#if isConnecting}
      <svg
        width="164"
        height="164"
        viewBox="0 0 164 164"
        style="position: absolute; top: -8px; left: -8px; animation: spin 1.1s linear infinite"
      >
        <circle
          cx="82"
          cy="82"
          r="78"
          fill="none"
          stroke="var(--accent)"
          stroke-width="3"
          stroke-dasharray="120 370"
          stroke-linecap="round"
          opacity="0.8"
        />
      </svg>
    {/if}
    {@html powerIcon()}
  </button>
  <div style="font-size: 22px; font-weight: 700; color: var(--text); letter-spacing: -0.3px; margin-top: 22px">
    {status.title}
  </div>
  <div
    style="font-size: 13px; margin-top: 5px; text-align: center"
    style:color={status.subColor}
    style:animation={status.pulsing ? 'pulse 1.2s ease-in-out infinite' : 'none'}
  >
    {status.sub}
  </div>

  {#if isOn}
    <div style="display: flex; gap: 10px; width: 100%; margin-top: 22px">
      <div class="card" style="flex: 1; padding: 12px 14px; display: flex; flex-direction: column; gap: 2px">
        <div style="font-size: 11px; color: var(--t2); display: flex; align-items: center; gap: 5px">
          <span style="color: var(--accent); font-weight: 700">↓</span> Download
        </div>
        <div style="font-size: 19px; font-weight: 700; color: var(--text); font-variant-numeric: tabular-nums">
          {fmtMbps(dlNow)} <span style="font-size: 11px; font-weight: 500; color: var(--t2)">Mbps</span>
        </div>
      </div>
      <div class="card" style="flex: 1; padding: 12px 14px; display: flex; flex-direction: column; gap: 2px">
        <div style="font-size: 11px; color: var(--t2); display: flex; align-items: center; gap: 5px">
          <span style="color: var(--green); font-weight: 700">↑</span> Upload
        </div>
        <div style="font-size: 19px; font-weight: 700; color: var(--text); font-variant-numeric: tabular-nums">
          {fmtMbps(ulNow)} <span style="font-size: 11px; font-weight: 500; color: var(--t2)">Mbps</span>
        </div>
      </div>
    </div>
    <div
      class="card"
      style="width: 100%; margin-top: 10px; padding: 12px 14px; display: flex; flex-direction: column; gap: 10px"
    >
      <div style="display: flex; align-items: center">
        <div style="flex: 1; font-size: 12px; font-weight: 600; color: var(--text)">
          Using {usingCount} of {active.length} connections
        </div>
        <button
          class="btn-text"
          onclick={() => nav('paths')}
          style="color: var(--accent); font-size: 12px; padding: 0"
        >
          Manage
        </button>
      </div>
      {#each active as p (p.id)}
        <ShareRow path={p} right={p.rateText} rightWidth={66} />
      {/each}
    </div>
  {/if}

  {#if app.conn === 'off'}
    <div
      class="card"
      style="width: 100%; margin-top: 22px; padding: 14px; display: flex; gap: 12px; align-items: flex-start"
    >
      {@html crossedShieldIcon()}
      <div style="font-size: 12.5px; color: var(--t2); line-height: 1.5">
        Your traffic is <b style="color: var(--text); font-weight: 600">not encrypted</b> right now. Connect to
        protect it and combine your connections.
      </div>
    </div>
  {/if}

  <div style="flex: 1"></div>
  <button
    class="btn-text"
    onclick={() => nav('settings')}
    style="color: var(--t2); font-size: 12px; padding: 8px; margin-top: 12px"
  >
    <!-- no whitespace between the inline runs: JSX dropped it, the layout depends on it -->
    Server&ensp;<span style="color: var(--text); font-weight: 500">{app.settings.serverAddr}</span>&ensp;<span
      style="color: var(--accent)">Change</span
    >
  </button>
</div>

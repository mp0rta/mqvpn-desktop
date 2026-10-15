<script lang="ts">
  import Toggle from '../components/Toggle.svelte';
  import { app, rerunSetup, setSched, setSettings, toggleAdv, toggleKeyShown } from '../store.svelte';
  import type { Scheduler } from '../types';

  const s = $derived(app.settings);
</script>

{#snippet sectionLabel(text: string)}
  <div
    style="font-size: 11px; font-weight: 600; color: var(--t2); letter-spacing: 0.5px; text-transform: uppercase; padding: 0 4px"
  >
    {text}
  </div>
{/snippet}

{#snippet toggleRow(title: string, caption: string | null, on: boolean, onclick: () => void, last: boolean)}
  <div
    style="display: flex; align-items: center; gap: 12px; padding: 11px 0"
    style:border-bottom={last ? 'none' : '1px solid var(--sep)'}
  >
    <div style="flex: 1">
      <div style="font-size: 13px; color: var(--text)">{title}</div>
      {#if caption}
        <div style="font-size: 11px; color: var(--t2); margin-top: 2px; line-height: 1.4">{caption}</div>
      {/if}
    </div>
    <Toggle {on} {onclick} />
  </div>
{/snippet}

<!-- sched null = not offered yet: greyed row with a "Coming soon" tag -->
{#snippet radio(sched: Scheduler | null, label: string, dim: string)}
  {@const selected = sched !== null && s.scheduler === sched}
  <button
    class="btn-text"
    disabled={sched === null}
    onclick={() => sched && setSched(sched)}
    style="display: flex; align-items: flex-start; gap: 10px; padding: 2px 0; text-align: left"
    style:opacity={sched === null ? 0.5 : undefined}
    style:cursor={sched === null ? 'default' : undefined}
  >
    <span
      style="width: 16px; height: 16px; border-radius: 50%; display: flex; align-items: center; justify-content: center; flex-shrink: 0; margin-top: 1px"
      style:border="1.5px solid {selected ? 'var(--accent)' : 'var(--t2)'}"
    >
      <span
        style="width: 8px; height: 8px; border-radius: 50%"
        style:background={selected ? 'var(--accent)' : 'transparent'}
      ></span>
    </span>
    <span style="font-size: 12.5px; color: var(--text); line-height: 1.4"
      >{label} <span style="color: var(--t2)">{dim}</span>{#if sched === null}{' '}<span
          style="font-size: 10px; color: var(--t2); background: var(--fill); border-radius: 4px; padding: 1px 5px"
          >Coming soon</span
        >{/if}</span
    >
  </button>
{/snippet}

<div style="flex: 1; display: flex; flex-direction: column; padding: 20px; gap: 14px">
  <div style="font-size: 20px; font-weight: 700; color: var(--text); letter-spacing: -0.3px">Settings</div>

  <div style="display: flex; flex-direction: column; gap: 7px">
    {@render sectionLabel('Server')}
    <div class="card" style="padding: 4px 14px">
      <div style="display: flex; flex-direction: column; gap: 5px; padding: 10px 0; border-bottom: 1px solid var(--sep)">
        <label for="settings-server" style="font-size: 12px; color: var(--t2)">Address</label>
        <input
          id="settings-server"
          class="input-fill"
          value={s.serverAddr}
          oninput={(e) => setSettings({ serverAddr: e.currentTarget.value })}
        />
      </div>
      <div style="display: flex; flex-direction: column; gap: 5px; padding: 10px 0; border-bottom: 1px solid var(--sep)">
        <div style="display: flex; align-items: center">
          <label for="settings-key" style="flex: 1; font-size: 12px; color: var(--t2)">Access key</label>
          <button class="btn-text" onclick={toggleKeyShown} style="color: var(--accent); font-size: 12px; padding: 0">
            {app.keyShown ? 'Hide' : 'Show'}
          </button>
        </div>
        <input
          id="settings-key"
          class="input-fill"
          type={app.keyShown ? 'text' : 'password'}
          value={s.authKey}
          oninput={(e) => setSettings({ authKey: e.currentTarget.value })}
        />
      </div>
      {@render toggleRow(
        'Trust self-signed certificate',
        'Only for test servers you own',
        s.insecure,
        () => setSettings({ insecure: !s.insecure }),
        true,
      )}
    </div>
  </div>

  <div style="display: flex; flex-direction: column; gap: 7px">
    {@render sectionLabel('Protection')}
    <div class="card" style="padding: 4px 14px">
      {@render toggleRow(
        'Kill switch',
        'If the VPN drops, block all traffic so nothing leaks',
        s.killSwitch,
        () => setSettings({ killSwitch: !s.killSwitch }),
        false,
      )}
      {@render toggleRow(
        'Reconnect automatically',
        'Retry every 5 seconds if the server is unreachable',
        s.autoReconnect,
        () => setSettings({ autoReconnect: !s.autoReconnect }),
        false,
      )}
      {@render toggleRow(
        'Private DNS',
        `Send name lookups through the tunnel (${s.dns}) so they can’t leak`,
        s.dnsOn,
        () => setSettings({ dnsOn: !s.dnsOn }),
        true,
      )}
    </div>
  </div>

  <div style="display: flex; flex-direction: column; gap: 7px">
    <button
      class="btn-text"
      onclick={toggleAdv}
      style="display: flex; align-items: center; gap: 6px; font-size: 11px; font-weight: 600; color: var(--t2); letter-spacing: 0.5px; text-transform: uppercase; padding: 0 4px"
    >
      Advanced<span
        style="display: inline-block; transition: transform 0.2s; font-size: 10px"
        style:transform="rotate({app.advOpen ? 90 : 0}deg)">▶</span
      >
    </button>
    {#if app.advOpen}
      <div class="card" style="padding: 4px 14px">
        <div style="display: flex; flex-direction: column; gap: 8px; padding: 11px 0; border-bottom: 1px solid var(--sep)">
          <div style="font-size: 13px; color: var(--text)">How traffic is split</div>
          {@render radio('wlb', 'Throughput', '(recommended) — by each connection’s capacity')}
          {@render radio('minrtt', 'Low latency', '— always pick the fastest-responding path')}
          {@render radio(null, 'Redundant', '— sends uploads on every connection at once')}
        </div>
        {@render toggleRow('IPv6 inside the tunnel', null, s.ipv6, () => setSettings({ ipv6: !s.ipv6 }), true)}
      </div>
    {/if}
  </div>

  <button
    class="btn-text"
    onclick={rerunSetup}
    style="border-radius: 12px; background: var(--card); color: var(--accent); font-size: 13px; font-weight: 500; padding: 12px"
  >
    Run setup assistant again
  </button>
  <div style="font-size: 10.5px; color: var(--t2); text-align: center; padding-bottom: 6px">
    mqvpn {app.mqvpnVersion ?? '—'} · MASQUE over Multipath QUIC
  </div>
</div>

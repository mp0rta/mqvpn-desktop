<script lang="ts">
  import Toggle from '../components/Toggle.svelte';
  import { fmtClock, schedulerApplied, settingsLocked } from '../derive';
  import { app, pasteLink, rerunSetup, setSettings, toggleAdv, toggleKeyShown, toggleMsgs } from '../store.svelte';
  import type { Settings } from '../types';

  const s = $derived(app.settings);
  const locked = $derived(settingsLocked(app.conn));
  const applied = $derived(schedulerApplied(app.serverScheduler));
  const newest = $derived([...app.messages].reverse());
  const LEVEL_DOT = { error: 'var(--red)', warn: 'var(--orange)', info: 'var(--t2)' };
</script>

{#snippet sectionLabel(text: string)}
  <div
    style="font-size: 11px; font-weight: 600; color: var(--t2); letter-spacing: 0.5px; text-transform: uppercase; padding: 0 4px"
  >
    {text}
  </div>
{/snippet}

{#snippet toggleRow(title: string, caption: string | null, on: boolean, onclick: () => void, last: boolean, lockable = true)}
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
    <Toggle {on} {onclick} label={title} disabled={lockable && locked} />
  </div>
{/snippet}

{#snippet radio(selected: boolean, patch: Partial<Settings>, label: string, dim: string)}
  <div>
    <button
      class="btn-text"
      disabled={locked}
      onclick={() => setSettings(patch)}
      style="display: flex; align-items: flex-start; gap: 10px; padding: 2px 0; text-align: left; width: 100%"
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
        >{label} <span style="color: var(--t2)">{dim}</span></span
      >
    </button>
    <!-- outside the button: stays at full strength while the controls are locked -->
    {#if selected && applied !== null}
      <div style="font-size: 11px; margin: 1px 0 0 26px" style:color={applied ? 'var(--t2)' : 'var(--orange)'}>
        {applied ? '✓ applied by the server' : 'not applied by the server'}
      </div>
    {/if}
  </div>
{/snippet}

{#snippet disclosure(label: string, open: boolean, ontoggle: () => void)}
  <button
    class="btn-text"
    onclick={ontoggle}
    style="display: flex; align-items: center; gap: 6px; font-size: 11px; font-weight: 600; color: var(--t2); letter-spacing: 0.5px; text-transform: uppercase; padding: 0 4px"
  >
    {label}<span
      style="display: inline-block; transition: transform 0.2s; font-size: 10px"
      style:transform="rotate({open ? 90 : 0}deg)">▶</span
    >
  </button>
{/snippet}

<div style="flex: 1; display: flex; flex-direction: column; padding: 20px; gap: 14px">
  <div style="font-size: 20px; font-weight: 700; color: var(--text); letter-spacing: -0.3px">Settings</div>
  {#if locked}
    <div style="font-size: 12.5px; color: var(--t2); line-height: 1.5">Disconnect to change settings.</div>
  {/if}

  <div style="display: flex; flex-direction: column; gap: 7px">
    {@render sectionLabel('Server')}
    <div class="card" style="padding: 4px 14px">
      <div style="display: flex; flex-direction: column; gap: 5px; padding: 10px 0; border-bottom: 1px solid var(--sep)">
        <label for="settings-server" style="font-size: 12px; color: var(--t2)">Address</label>
        <input
          id="settings-server"
          class="input-fill"
          disabled={locked}
          value={s.serverAddr}
          oninput={(e) => setSettings({ serverAddr: e.currentTarget.value })}
        />
      </div>
      <div style="display: flex; flex-direction: column; gap: 5px; padding: 10px 0; border-bottom: 1px solid var(--sep)">
        <label for="settings-server-name" style="font-size: 12px; color: var(--t2)">TLS server name</label>
        <input
          id="settings-server-name"
          class="input-fill"
          disabled={locked}
          placeholder="Same as the address"
          value={s.tlsServerName}
          oninput={(e) => setSettings({ tlsServerName: e.currentTarget.value })}
        />
        <div style="font-size: 11px; color: var(--t2); line-height: 1.4">
          The name on the server's certificate, if you connect by IP address
        </div>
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
          disabled={locked}
          type={app.keyShown ? 'text' : 'password'}
          value={s.authKey}
          oninput={(e) => setSettings({ authKey: e.currentTarget.value })}
        />
      </div>
      {#if s.serverPin}
        <div style="display: flex; align-items: center; gap: 12px; padding: 11px 0">
          <div style="flex: 1; font-size: 13px; color: var(--text)">Server key pinned</div>
          <button
            class="btn-text"
            disabled={locked}
            onclick={() => setSettings({ serverPin: '' })}
            style="color: var(--accent); font-size: 12px; padding: 0"
            style:opacity={locked ? 0.4 : 1}
          >
            Remove
          </button>
        </div>
      {:else}
        {@render toggleRow(
          'Trust self-signed certificate',
          'Only for test servers you own',
          s.insecure,
          () => setSettings({ insecure: !s.insecure }),
          true,
        )}
      {/if}
    </div>
    <button
      class="btn-text"
      disabled={locked}
      onclick={pasteLink}
      style="align-self: flex-start; color: var(--accent); font-size: 13px; padding: 2px 0"
      style:opacity={locked ? 0.4 : 1}
    >
      Paste connection link
    </button>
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
    {@render sectionLabel('Menu bar')}
    <div class="card" style="padding: 4px 14px">
      <!-- tray only: stays live while connected -->
      {@render toggleRow('Show speed in menu bar', null, s.traySpeed, () => setSettings({ traySpeed: !s.traySpeed }), true, false)}
    </div>
  </div>

  <div style="display: flex; flex-direction: column; gap: 7px">
    {@render disclosure('Advanced', app.advOpen, toggleAdv)}
    {#if app.advOpen}
      <div class="card" style="padding: 4px 14px">
        <div style="display: flex; flex-direction: column; gap: 8px; padding: 11px 0; border-bottom: 1px solid var(--sep)">
          <div style="font-size: 13px; color: var(--text)">How traffic is split</div>
          {@render radio(!s.redundant && s.scheduler === 'wlb', { scheduler: 'wlb', redundant: false }, 'Throughput', '(recommended) — by each connection’s capacity')}
          {@render radio(!s.redundant && s.scheduler === 'minrtt', { scheduler: 'minrtt', redundant: false }, 'Low latency', '— always pick the fastest-responding path')}
          {@render radio(s.redundant, { scheduler: 'minrtt', redundant: true }, 'Redundant', '— sends UDP uploads on every connection at once, for streams that tolerate duplicates (SRT, RIST, RTP); uses more data')}
        </div>
        {@render toggleRow('IPv6 inside the tunnel', null, s.ipv6, () => setSettings({ ipv6: !s.ipv6 }), true)}
      </div>
    {/if}
  </div>

  <div style="display: flex; flex-direction: column; gap: 7px">
    {@render disclosure(`Engine messages (${app.messages.length})`, app.msgsOpen, toggleMsgs)}
    {#if app.msgsOpen}
      <div class="card" style="padding: 4px 14px">
        {#each newest as m, i}
          <div
            style="display: flex; align-items: baseline; gap: 8px; padding: 8px 0"
            style:border-bottom={i === newest.length - 1 ? 'none' : '1px solid var(--sep)'}
          >
            <span style="font-size: 11px; color: var(--t2); font-variant-numeric: tabular-nums; flex-shrink: 0">{fmtClock(m.epochMs)}</span>
            <span style="width: 7px; height: 7px; border-radius: 50%; flex-shrink: 0" style:background={LEVEL_DOT[m.level]}></span>
            <span style="font-size: 12px; color: var(--text); line-height: 1.4; overflow-wrap: anywhere; user-select: text">{m.text}</span>
          </div>
        {:else}
          <div style="font-size: 12px; color: var(--t2); padding: 11px 0">No messages.</div>
        {/each}
      </div>
    {/if}
  </div>

  <button
    class="btn-text"
    disabled={locked}
    onclick={rerunSetup}
    style="border-radius: 12px; background: var(--card); color: var(--accent); font-size: 13px; font-weight: 500; padding: 12px"
  >
    Run setup assistant again
  </button>
  <div style="font-size: 10.5px; color: var(--t2); text-align: center; padding-bottom: 6px">
    mqvpn {app.mqvpnVersion ?? '—'} · MASQUE over Multipath QUIC
  </div>
</div>

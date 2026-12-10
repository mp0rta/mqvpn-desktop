<script lang="ts">
  import Toggle from '../components/Toggle.svelte';
  import type { HybridTcpMode, ReorderProfile } from '../api';
  import {
    fieldErrors,
    fmtClock,
    reorderCaption,
    scanReorderPorts,
    schedulerApplied,
    settingsLocked,
    SPLIT_PATCH,
    splitOf,
    type Split,
  } from '../derive';
  import { app, nav, pasteLink, rerunSetup, savedSettings, setSettings, toggleAdv, toggleKeyShown, toggleMsgs } from '../store.svelte';
  import type { Settings } from '../types';

  const s = $derived(app.settings);
  const locked = $derived(settingsLocked(app.conn));
  const applied = $derived(schedulerApplied(app.serverScheduler));
  const newest = $derived([...app.messages].reverse());
  const LEVEL_DOT = { error: 'var(--red)', warn: 'var(--orange)', info: 'var(--t2)' };
  const split = $derived(splitOf(s));
  const errors = $derived(fieldErrors(s));
  const reorderScan = $derived(scanReorderPorts(s.reorderPorts));
  const SPLITS: [Split, string, string][] = [
    ['throughput', 'Throughput', '(recommended) — by each connection’s capacity'],
    ['lowLatency', 'Low latency', '— always pick the fastest-responding path'],
    ['redundant', 'Redundant', '— sends UDP uploads on every connection at once, for streams that tolerate duplicates (SRT, RIST, RTP); uses more data'],
    ['backup', 'Backup', '— backup connections stay idle until the others fail'],
  ];
  const PROFILES: ReorderProfile[] = ['cellular_bond', 'fiber_lte'];
  const TCP_MODES: HybridTcpMode[] = ['stream', 'raw', 'auto']; // `MqvpnConfig.HybridTcpMode.entries` order
  // mobile display names: `name.replace("_", " ")` and `lowercase().replaceFirstChar(uppercase)`
  const profileName = (p: ReorderProfile) => p.toUpperCase().replace('_', ' ');
  const modeName = (m: HybridTcpMode) => m[0].toUpperCase() + m.slice(1);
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

{#snippet radio(selected: boolean, running: boolean, patch: Partial<Settings>, label: string, dim: string)}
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
    {#if running && applied !== null}
      <div style="font-size: 11px; margin: 1px 0 0 26px" style:color={applied ? 'var(--t2)' : 'var(--orange)'}>
        {applied ? '✓ applied by the server' : 'not applied by the server'}
      </div>
    {/if}
  </div>
{/snippet}

{#snippet portField(id: string, value: string, oninput: (v: string) => void, helper: string, error: string | undefined)}
  <div style="display: flex; flex-direction: column; gap: 5px">
    <label for={id} style="font-size: 12px; color: var(--t2)">UDP ports</label>
    <input
      {id}
      class="input-fill"
      disabled={locked}
      {value}
      aria-invalid={!!error}
      aria-describedby="{id}-note"
      oninput={(e) => oninput(e.currentTarget.value)}
    />
    <div id="{id}-note" style="font-size: 11px; line-height: 1.4" style:color={error ? 'var(--red)' : 'var(--t2)'}>{error ?? helper}</div>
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
      <!-- enabled while connected: the prompt then answers "Disconnect first" -->
      <div style="padding: 8px 0; border-bottom: 1px solid var(--sep)">
        <button class="btn-text" onclick={pasteLink} style="color: var(--accent); font-size: 13px; padding: 0">Paste connection link</button>
      </div>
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
          <button class="btn-text" disabled={locked} onclick={() => setSettings({ serverPin: '' })} style="color: var(--accent); font-size: 12px; padding: 0">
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
          {#each SPLITS as [k, label, dim] (k)}
            {@render radio(split === k, splitOf(savedSettings()) === k, SPLIT_PATCH[k], label, dim)}
            {#if split === k && k === 'redundant'}
              <div style="margin-left: 26px">
                {@render portField(
                  'settings-redundant-ports',
                  s.redundantPorts,
                  (v) => setSettings({ redundantPorts: v }),
                  'Leave empty to copy all UDP. Up to 16 ports, comma-separated.',
                  errors.redundantPorts,
                )}
              </div>
            {:else if split === k && k === 'backup'}
              <button
                class="btn-text"
                onclick={() => nav('paths')}
                style="color: var(--accent); font-size: 12px; padding: 0; margin-left: 26px; text-align: left"
              >
                Choose backup connections ›
              </button>
            {/if}
          {/each}
        </div>
        {@render toggleRow(
          'Smooth out packet order',
          reorderCaption(s),
          s.reorderEnabled,
          () => setSettings({ reorderEnabled: !s.reorderEnabled }),
          s.reorderEnabled,
        )}
        {#if s.reorderEnabled}
          <div style="display: flex; flex-direction: column; gap: 8px; padding: 0 0 11px; border-bottom: 1px solid var(--sep)">
            <div style="display: flex; flex-direction: column; gap: 5px">
              <label for="settings-reorder-profile" style="font-size: 12px; color: var(--t2)">Profile</label>
              <select
                id="settings-reorder-profile"
                class="input-fill"
                disabled={locked}
                value={s.reorderProfile}
                onchange={(e) => setSettings({ reorderProfile: e.currentTarget.value as ReorderProfile })}
              >
                {#each PROFILES as p (p)}<option value={p}>{profileName(p)}</option>{/each}
              </select>
            </div>
            {@render portField(
              'settings-reorder-ports',
              s.reorderPorts,
              (v) => setSettings({ reorderPorts: v }),
              'Comma-separated, e.g. 443',
              errors.reorderPorts,
            )}
            {#if reorderScan.valid.length > 16}
              <div style="font-size: 11px; color: var(--orange)">Only the first 16 ports take effect</div>
            {/if}
            {#if reorderScan.invalid.length}
              <div style="font-size: 11px; color: var(--orange)">Invalid ports ignored: {reorderScan.invalid.join(', ')}</div>
            {/if}
          </div>
        {/if}
        {@render toggleRow(
          'TCP boost',
          `Carry TCP over its own lane — ${modeName(s.hybridTcpMode)}`,
          s.hybridEnabled,
          () => setSettings({ hybridEnabled: !s.hybridEnabled }),
          s.hybridEnabled,
        )}
        {#if s.hybridEnabled}
          <div style="display: flex; flex-direction: column; gap: 8px; padding: 0 0 11px; border-bottom: 1px solid var(--sep)">
            <div style="font-size: 11px; color: var(--t2); line-height: 1.4">
              Carries TCP over its own lane so it can use several connections. Needs hybrid support on the server; TCP
              connections fail otherwise.
            </div>
            <div style="display: flex; flex-direction: column; gap: 5px">
              <label for="settings-tcp-mode" style="font-size: 12px; color: var(--t2)">TCP mode</label>
              <select
                id="settings-tcp-mode"
                class="input-fill"
                disabled={locked}
                value={s.hybridTcpMode}
                onchange={(e) => setSettings({ hybridTcpMode: e.currentTarget.value as HybridTcpMode })}
              >
                {#each TCP_MODES as m (m)}<option value={m}>{modeName(m)}</option>{/each}
              </select>
            </div>
            <div style="font-size: 11px; color: var(--t2); line-height: 1.4">
              Auto decides per connection. Stream always uses the lane. Raw never does.
            </div>
          </div>
        {/if}
        {@render toggleRow(
          'Adjust packet size automatically',
          'For networks that drop large packets. The server must have PMTUD on too.',
          s.pmtud,
          () => setSettings({ pmtud: !s.pmtud }),
          false,
        )}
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

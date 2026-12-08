<script lang="ts">
  import Segmented from '../components/Segmented.svelte';
  import Toggle from '../components/Toggle.svelte';
  import { pathViews, shownRole } from '../derive';
  import { mqvpnMark, pathIcon } from '../icons';
  import { app, finishSetup, obBack, obNext, pasteLink, setSettings, setShownRole, toggleKeyShown } from '../store.svelte';

  const s = $derived(app.settings);
  const step = $derived(app.obStep);
</script>

{#snippet bullet(text: string)}
  <div style="display: flex; gap: 10px; align-items: flex-start">
    <span style="color: var(--green); font-weight: 700">✓</span>
    <span style="font-size: 13px; color: var(--text); line-height: 1.5">{text}</span>
  </div>
{/snippet}

<div style="flex: 1; display: flex; flex-direction: column; padding: 24px 24px 20px; overflow-y: auto">
  <div style="font-size: 11px; font-weight: 600; color: var(--t2); letter-spacing: 0.4px">
    Step {step + 1} of 3
  </div>

  {#if step === 0}
    <div style="flex: 1; display: flex; flex-direction: column; gap: 16px">
      <div style="display: flex; flex-direction: column; gap: 18px; padding-top: 28px">
        {@html mqvpnMark()}
        <div
          style="font-size: 22px; font-weight: 700; color: var(--text); text-align: center; letter-spacing: -0.3px; text-wrap: balance"
        >
          All your connections.<br />One stronger connection.
        </div>
      </div>
      <div style="display: flex; flex-direction: column; gap: 12px">
        {@render bullet('Uses Wi‑Fi, Ethernet and Cellular at the same time for more speed')}
        {@render bullet('If one connection drops, the others take over instantly — calls and downloads keep going')}
        {@render bullet('All traffic is encrypted, end to end')}
      </div>
    </div>
    <div style="display: flex; flex-direction: column; gap: 10px">
      <button class="btn-primary" onclick={obNext}>Get Started</button>
      <button class="btn-text" onclick={finishSetup} style="color: var(--t2); font-size: 13px; padding: 6px">
        Skip setup
      </button>
    </div>
  {/if}

  {#if step === 1}
    <div style="flex: 1; display: flex; flex-direction: column; gap: 16px; padding-top: 14px">
      <div style="font-size: 20px; font-weight: 700; color: var(--text); letter-spacing: -0.3px">
        Connect to your server
      </div>
      <div style="font-size: 13px; color: var(--t2); line-height: 1.5">
        Your server admin gives you these two values. On your own server, run <span
          style="font-family: ui-monospace, Menlo, monospace; font-size: 12px; background: var(--fill); border-radius: 4px; padding: 1px 5px"
          >mqvpn --genkey</span
        > to create a key.
      </div>
      <button class="btn-text" onclick={pasteLink} style="align-self: flex-start; color: var(--accent); font-size: 13px; padding: 2px 0">
        Paste connection link
      </button>
      <div style="display: flex; flex-direction: column; gap: 6px">
        <label for="setup-server" style="font-size: 12px; font-weight: 600; color: var(--text)">Server address</label>
        <input
          id="setup-server"
          class="input"
          value={s.serverAddr}
          oninput={(e) => setSettings({ serverAddr: e.currentTarget.value })}
        />
      </div>
      <div style="display: flex; flex-direction: column; gap: 6px">
        <label for="setup-key" style="font-size: 12px; font-weight: 600; color: var(--text)">Access key</label>
        <input
          id="setup-key"
          class="input"
          type={app.keyShown ? 'text' : 'password'}
          value={s.authKey}
          oninput={(e) => setSettings({ authKey: e.currentTarget.value })}
        />
        <button
          class="btn-text"
          onclick={toggleKeyShown}
          style="align-self: flex-start; color: var(--accent); font-size: 12px; padding: 2px 0"
        >
          {app.keyShown ? 'Hide' : 'Show'}
        </button>
      </div>
      <div
        style="display: flex; align-items: center; gap: 12px; background: var(--card); border-radius: 10px; padding: 11px 14px"
      >
        {#if s.serverPin}
          <div style="flex: 1; font-size: 13px; color: var(--text)">Server key pinned</div>
          <button class="btn-text" onclick={() => setSettings({ serverPin: '' })} style="color: var(--accent); font-size: 12px; padding: 0">
            Remove
          </button>
        {:else}
          <div style="flex: 1">
            <div style="font-size: 13px; color: var(--text)">Trust self-signed certificate</div>
            <div style="font-size: 11px; color: var(--t2); margin-top: 2px; line-height: 1.4">
              Only for test servers you own. Turn off once your server has a real certificate.
            </div>
          </div>
          <Toggle on={s.insecure} onclick={() => setSettings({ insecure: !s.insecure })} label="Trust self-signed certificate" />
        {/if}
      </div>
    </div>
    <div style="display: flex; gap: 10px">
      <button class="btn-neutral" onclick={obBack}>Back</button>
      <button class="btn-primary" onclick={obNext} style="flex: 1">Continue</button>
    </div>
  {/if}

  {#if step === 2}
    <div style="flex: 1; display: flex; flex-direction: column; gap: 14px; padding-top: 14px">
      <div style="font-size: 20px; font-weight: 700; color: var(--text); letter-spacing: -0.3px">
        Your connections
      </div>
      <div style="font-size: 13px; color: var(--t2); line-height: 1.5">
        We found these on your device. <b style="color: var(--text); font-weight: 600">Use</b> carries
        traffic; <b style="color: var(--text); font-weight: 600">Off</b> leaves a connection out. Change this anytime in Paths.
      </div>
      {#each pathViews(app) as p (p.id)}
        <div
          class="card"
          style="padding: 12px 14px; display: flex; flex-direction: column; gap: 10px"
          style:opacity={p.opacity}
        >
          <div style="display: flex; align-items: center; gap: 10px">
            {@html pathIcon(p.kind, 20, p.color)}
            <div style="flex: 1; min-width: 0">
              <div style="font-size: 13px; font-weight: 600; color: var(--text)">{p.name}</div>
              <div style="font-size: 11px; color: var(--t2)">{p.sub}</div>
            </div>
          </div>
          {#if p.avail}
            <Segmented value={shownRole(p, false)} onchange={(r) => setShownRole(p.id, r, false)} />
          {/if}
        </div>
      {/each}
    </div>
    <div style="display: flex; gap: 10px">
      <button class="btn-neutral" onclick={obBack}>Back</button>
      <button class="btn-primary" onclick={finishSetup} style="flex: 1">Finish Setup</button>
    </div>
  {/if}
</div>

<script lang="ts">
  // Copy and layout: mobile `ui/LinkPromptDialog.kt`.
  import { settingsLocked } from '../derive';
  import { app, confirmLink, dismissLink } from '../store.svelte';

  const p = $derived(app.linkPrompt);
  const canApply = $derived(!settingsLocked(app.conn));
  const current = $derived(app.settings.serverAddr.trim());

  // Native modal dialog: focus moves in and the page behind is inert; focus goes back when it closes.
  function modal(d: HTMLDialogElement) {
    const before = document.activeElement as HTMLElement | null;
    d.showModal();
    return () => before?.focus();
  }
</script>

{#snippet infoRow(label: string, value: string)}
  <div style="display: flex; gap: 12px; font-size: 13px">
    <span style="color: var(--t2)">{label}</span>
    <span style="color: var(--text); font-weight: 500; overflow-wrap: anywhere">{value}</span>
  </div>
{/snippet}

{#if p}
  <dialog
    class="card"
    {@attach modal}
    aria-labelledby="link-prompt-title"
    oncancel={(e) => {
      e.preventDefault(); // the store closes it, and keeps it open while saving
      dismissLink();
    }}
    style="border: none; padding: 20px; width: 300px; color: var(--text); box-shadow: var(--segsh)"
  >
    {#if p.kind === 'confirm'}
      <div id="link-prompt-title" style="font-size: 17px; font-weight: 600; margin-bottom: 14px">Add this server?</div>
      <div style="display: flex; flex-direction: column; gap: 10px">
        {@render infoRow('Server', p.server)}
        {@render infoRow('Security', p.pinned ? 'Server key pinned' : 'Verified by certificate')}
        {#if current}
          <div style="font-size: 12px; color: var(--t2); line-height: 1.4">This replaces your current server ({current}).</div>
        {/if}
        {#if !canApply}
          <div style="font-size: 12px; color: var(--orange)">Disconnect first</div>
        {/if}
        {#if p.error && p.error !== 'Disconnect first'}
          <div role="alert" style="font-size: 12px; color: var(--red)">{p.error}</div>
        {/if}
      </div>
      <div style="display: flex; justify-content: flex-end; gap: 16px; margin-top: 18px">
        <button class="btn-text" onclick={dismissLink} style="color: var(--accent); font-size: 13px">Cancel</button>
        <button class="btn-text" onclick={confirmLink} disabled={!canApply || p.busy} style="color: var(--accent); font-size: 13px">
          Use server
        </button>
      </div>
    {:else}
      <div id="link-prompt-title" style="font-size: 14px">{p.message}</div>
      <div style="display: flex; justify-content: flex-end; margin-top: 18px">
        <button class="btn-text" onclick={dismissLink} style="color: var(--accent); font-size: 13px">OK</button>
      </div>
    {/if}
  </dialog>
{/if}

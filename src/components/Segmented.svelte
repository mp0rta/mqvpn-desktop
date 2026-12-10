<script lang="ts">
  import type { ShownRole } from '../types';

  let {
    value,
    onchange,
    backup = false,
    disabled = false,
  }: { value: ShownRole; onchange: (r: ShownRole) => void; backup?: boolean; disabled?: boolean } = $props();

  const opts = $derived<{ role: ShownRole; label: string }[]>([
    { role: 'use', label: 'Use' },
    ...(backup ? [{ role: 'backup' as const, label: 'Backup' }] : []),
    { role: 'off', label: 'Off' },
  ]);
</script>

<div class="seg">
  {#each opts as o (o.role)}
    <button
      class={value === o.role ? 'selected' : undefined}
      {disabled}
      onclick={() => onchange(o.role)}
    >
      {o.label}
    </button>
  {/each}
</div>

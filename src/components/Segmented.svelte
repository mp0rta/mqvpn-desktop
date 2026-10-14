<script lang="ts">
  import type { Role } from '../types';

  let { value, onchange }: { value: Role; onchange: (r: Role) => void } = $props();

  const opts: { role: Role; label: string }[] = [
    { role: 'use', label: 'Use' },
    { role: 'backup', label: 'Backup' },
    { role: 'off', label: 'Off' },
  ];
</script>

<div class="seg">
  {#each opts as o (o.role)}
    <button class={value === o.role ? 'selected' : undefined} onclick={() => onchange(o.role)}>
      {o.label}
    </button>
  {/each}
</div>

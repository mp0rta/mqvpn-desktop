<script lang="ts">
  import type { Role } from '../types';

  let { value, onchange, disabled = false }: { value: Role; onchange: (r: Role) => void; disabled?: boolean } = $props();

  const opts: { role: Role; label: string }[] = [
    { role: 'use', label: 'Use' },
    { role: 'off', label: 'Off' },
  ];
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

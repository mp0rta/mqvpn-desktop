<script lang="ts">
  let { on, onclick, disabled = false }: { on: boolean; onclick: () => void; disabled?: boolean } = $props();
</script>

<button class="toggle" {disabled} style:background={on ? 'var(--green)' : 'var(--fill2)'} {onclick}>
  <span class="knob" style:transform="translateX({on ? 16 : 0}px)"></span>
</button>

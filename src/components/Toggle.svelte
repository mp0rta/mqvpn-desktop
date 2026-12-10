<script lang="ts">
  // `label` is the row's visible title: the button itself has no text for a screen reader
  let { on, onclick, label, disabled = false }: { on: boolean; onclick: () => void; label: string; disabled?: boolean } = $props();
</script>

<button class="toggle" role="switch" aria-checked={on} aria-label={label} {disabled} style:background={on ? 'var(--green)' : 'var(--fill2)'} {onclick}>
  <span class="knob" style:transform="translateX({on ? 16 : 0}px)"></span>
</button>

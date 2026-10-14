<script lang="ts">
  let { on, onclick }: { on: boolean; onclick: () => void } = $props();
</script>

<button class="toggle" style:background={on ? 'var(--green)' : 'var(--fill2)'} {onclick}>
  <span class="knob" style:transform="translateX({on ? 16 : 0}px)"></span>
</button>

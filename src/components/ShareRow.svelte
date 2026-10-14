<!-- Path name + contribution bar + right-aligned text (Home / Stats share rows). -->
<script lang="ts">
  import type { PathView } from '../derive';

  let { path, right, rightWidth }: { path: PathView; right: string; rightWidth: number } = $props();
</script>

<div style="display: flex; align-items: center; gap: 8px">
  <span style="font-size: 11.5px; color: var(--t2); width: 64px">{path.name}</span>
  <div style="flex: 1; height: 5px; border-radius: 3px; background: var(--fill); overflow: hidden">
    <div
      style="height: 100%; border-radius: 3px; transition: width 0.4s"
      style:background={path.color}
      style:width={path.barPct}
    ></div>
  </div>
  <span
    style="font-size: 11px; color: var(--t2); text-align: right; font-variant-numeric: tabular-nums"
    style:width="{rightWidth}px"
  >
    {right}
  </span>
</div>

<script lang="ts">
  import { BANNER_BG } from '../derive';
  import { app } from '../store.svelte';
</script>

{#if app.banner}
  <div class="banner" style:background={BANNER_BG[app.banner.kind]}>
    {app.banner.text}
  </div>
{/if}

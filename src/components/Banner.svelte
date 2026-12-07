<script lang="ts">
  import { BANNER_BG } from '../derive';
  import { app } from '../store.svelte';
</script>

{#if app.banner}
  <div class="banner" style:background={BANNER_BG[app.banner.kind]} title={app.banner.detail}>
    {app.banner.text}
  </div>
{/if}

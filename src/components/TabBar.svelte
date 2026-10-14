<script lang="ts">
  import { tabHomeIcon, tabPathsIcon, tabSettingsIcon, tabStatsIcon } from '../icons';
  import { app, nav } from '../store.svelte';
  import type { Screen } from '../types';

  const TABS: { screen: Screen; label: string; icon: () => string }[] = [
    { screen: 'home', label: 'Home', icon: tabHomeIcon },
    { screen: 'paths', label: 'Paths', icon: tabPathsIcon },
    { screen: 'stats', label: 'Stats', icon: tabStatsIcon },
    { screen: 'settings', label: 'Settings', icon: tabSettingsIcon },
  ];
</script>

<div class="tabbar">
  {#each TABS as t (t.screen)}
    <button onclick={() => nav(t.screen)} style:color={app.screen === t.screen ? 'var(--accent)' : 'var(--t2)'}>
      {@html t.icon()}
      <span style="font-size: 10px; font-weight: 500">{t.label}</span>
    </button>
  {/each}
</div>

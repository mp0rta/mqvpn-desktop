<script lang="ts">
  import Banner from './components/Banner.svelte';
  import Header from './components/Header.svelte';
  import LinkPrompt from './components/LinkPrompt.svelte';
  import TabBar from './components/TabBar.svelte';
  import Home from './screens/Home.svelte';
  import Paths from './screens/Paths.svelte';
  import Settings from './screens/Settings.svelte';
  import Setup from './screens/Setup.svelte';
  import Stats from './screens/Stats.svelte';
  import { app, currentTheme, persistSnapshot, STORAGE_KEY } from './store.svelte';

  $effect(() => {
    document.documentElement.dataset.theme = currentTheme();
  });

  $effect(() => {
    localStorage.setItem(STORAGE_KEY, persistSnapshot());
  });
</script>

<div class="app">
  <Header />
  {#if !app.setupDone}
    <!-- the banner here too: a first run can already be refused by the service -->
    <div class="content">
      <Banner />
      <Setup />
    </div>
  {:else}
    <div class="content">
      <Banner />
      {#if app.screen === 'home'}<Home />{/if}
      {#if app.screen === 'paths'}<Paths />{/if}
      {#if app.screen === 'stats'}<Stats />{/if}
      {#if app.screen === 'settings'}<Settings />{/if}
    </div>
    <TabBar />
  {/if}
  <LinkPrompt />
</div>

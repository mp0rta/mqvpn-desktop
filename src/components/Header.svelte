<script lang="ts">
  import { titleDotColor } from '../derive';
  import { moonIcon, sunIcon } from '../icons';
  import { app, currentTheme, toggleTheme } from '../store.svelte';
</script>

<div class="header">
  <!-- left spacer keeps the title centered against the theme button -->
  <span style="width: 26px; flex-shrink: 0"></span>
  <div style="flex: 1; display: flex; align-items: center; justify-content: center; gap: 7px">
    <span
      style="width: 7px; height: 7px; border-radius: 50%; transition: background 0.3s"
      style:background={titleDotColor(app)}
    ></span>
    <span style="font-size: 13px; font-weight: 600; color: var(--text)">mqvpn</span>
  </div>
  <button class="icon-btn" title="Toggle appearance" onclick={toggleTheme}>
    {@html currentTheme() === 'light' ? moonIcon() : sunIcon()}
  </button>
</div>

# mqvpn-desktop
- Frontend is Svelte 5, runes only ($state/$derived/$effect/$props). Never
  introduce Svelte 4 patterns: no svelte/store, no on:click, no export let.
- When unsure about a Svelte 5 API, verify against Context7 docs before
  writing; do not guess from Svelte 4 idioms.
- npm run build = svelte-check + vite build; run it before claiming done.
- UI copy and design tokens come from design-mock/design_handoff_mqvpn_gui/
  and are final — do not reword or restyle.
- docs/ipc/ is the GUI⇄backend contract; frontend must not invent state
  the contract does not provide.

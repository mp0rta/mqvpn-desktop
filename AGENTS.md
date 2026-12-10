# mqvpn-desktop

Notes for people and coding agents who change this repository.

- The frontend is Svelte 5 with runes only (`$state`, `$derived`, `$effect`,
  `$props`). No Svelte 4 patterns: no `svelte/store`, no `on:click`, no
  `export let`.
- Before a change is done, run `npm run build` (type check and production
  build), `npm test`, and `cargo test --manifest-path src-tauri/Cargo.toml`.
- Do not reword or restyle the UI text and design tokens without asking.
- The frontend shows only what the backend reports; it does not invent state.
- Commit subjects are one line, `type(scope): subject`.

How to build and run the app: [docs/DEVELOPING.md](docs/DEVELOPING.md).

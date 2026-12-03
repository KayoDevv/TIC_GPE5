# `@charon/ui` — Shared Design System & Vue 3 Components

Canonical graphic chart tokens, pure verdict-presentation helpers, and transport-agnostic Vue 3 components shared across Charon surfaces (`apps/desktop`, `apps/website`, `apps/frontend`).

## Design Rules

- **Canonical palette:** Light Parchment (`#F4F1E8` / `#FBF9F3` / `#1C1B16`) and Dark Obsidian (`#1C1B16` / `#26251E` / `#F4F1E8`), Gold accents (`#B08D57` / `#C7A66E` / `#936F3C`), and semantic states (`--safe`, `--warn`, `--danger`).
- **No CSS framework or remote assets:** Pure scoped SFC CSS on custom properties; `Cinzel`, `Spectral`, and `Space Mono` are bundled locally via `@fontsource/*`.
- **Output trust:** Components render untrusted backend and LLM strings exclusively via text interpolation (`{{ ... }}`) — never `v-html`.
- **Transport-agnostic:** Components accept props and emit events with zero `chrome.*` or `@tauri-apps/*` coupling.

## Commands

```bash
make -C packages/ui install
make -C packages/ui typecheck
make -C packages/ui test
```

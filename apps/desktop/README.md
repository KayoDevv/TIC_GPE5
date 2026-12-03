# Charon Desktop

Cross-platform **Tauri v2 + Vue 3 + Rust** desktop agent that intercepts downloaded PDFs across every browser and desktop application, quarantines them locally, streams them to `core-backend`, and releases or purges them according to the verdict.

## Stack

- **Frontend:** Vue 3 + TypeScript + Vite consuming `@charon/ui` (`packages/ui`)
- **Backend shell:** Rust + Tauri v2 (system tray, native notifications, cross-folder watcher, atomic quarantine, concurrent REST + WebSocket verdict client)
- **Timeout contract:** `340 s` client deadline aligned above `core-backend`'s `330 s` WebSocket timeout (`sandbox 300 s <= reaper 315 s <= WS 330 s <= Job 360 s`)
- **Cache retention:** `120 min` (`7200 s`) local SHA-256 cache matching the RGPD policy

## Commands

```bash
make -C apps/desktop install
make -C apps/desktop lint
make -C apps/desktop typecheck
make -C apps/desktop test
make -C apps/desktop run
```

Or via the root orchestrator:

```bash
make lint DESKTOP
make typecheck DESKTOP
make test DESKTOP
```

## Architecture

- `src-tauri/src/core/` — Pure functional core (zero I/O, TDD unit-tested): PDF magic-byte filter, OS download-tag & browser-config parsers, quarantine rules, SHA-256 verdict cache.
- `src-tauri/src/shell/` — Imperative shell (I/O at the edges): OS download watcher, atomic quarantine store, concurrent REST/WS verdict client, job registry, system tray & window shell.
- `src/bridge/` — Typed Tauri IPC client and reactive multi-job Vue composable.

# Task 1: Scaffold Tauri app + list page shell

**Status:** In Progress

**What to build:** A Tauri v2 project in `AppHub/` that opens a native window
showing the list page: top menu bar (title "AppHub", Add App + Sort buttons
present but inert), an empty state ("No apps yet — add your first one"), dark
background with pink accents. Rust backend has a `list_apps` command that
reads `~/.apphub/apps.json` (returns `[]` if the file is missing) and the
frontend renders the result. No Add/Run logic yet.

**Blocked by:** None (can start immediately)

**Acceptance criteria**
- [ ] `pnpm tauri dev` opens a native window (no browser) on CachyOS.
- [ ] List page renders the empty state; menu bar has title, Add, Sort.
- [ ] `list_apps` Tauri command exists; frontend calls it and renders `[]`.
- [ ] Dark + pink theme applied (CSS hand-written, vanilla TS + Vite, no React).

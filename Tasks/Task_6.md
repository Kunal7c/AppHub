# Task 6: Sort control + final acceptance pass

**Status:** Todo

**What to build:** The Sort control in the menu bar (A–Z / Z–A by name)
reorders the list live, preference remembered for the session. Then the
full top-level acceptance pass from `spec.md` (§Acceptance) run end to end
with at least two real apps (e.g. piya-web and a simple python script),
including persistence across restarts.

**Blocked by:** Task 1

**Acceptance criteria**
- [ ] Sort A–Z and Z–A both reorder correctly with 3+ apps.
- [ ] Every item in spec.md §Acceptance (1–6) passes with real apps.
- [ ] `pnpm tauri build` produces a working release binary (or document why
      dev-mode is the supported mode).

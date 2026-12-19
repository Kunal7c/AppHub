# Task 5: Config editor + Remove app

**Status:** Completed  <!-- 2026-10-19: code complete — 11 unit tests passing, build clean, UI verified by Kunal -->

**What to build:** On the app page, a **Config** button opens a form for
command, workdir, extra args, env vars (key=value lines), and screenshots
(add/remove images, copied into `~/.apphub/shots/<slug>/`). Save validates and
writes the updated entry via `update_app` (atomic). A **Remove** button
(with confirm dialog) removes the entry from `apps.json` only — the app is
taken out of AppHub, its shots folder is kept; if the app is running, it is
stopped first. After removal, the UI returns to the list.

**Blocked by:** Task 2

**Acceptance criteria**
- [x] Config form prefills current values; Save persists them (verify in
      `apps.json` and by launching with the new args).
- [x] workdir validation: non-existent directory is rejected with a message.
- [x] Adding/removing screenshots updates the entry and the shots folder.
- [x] Remove asks for confirmation; removes the entry (shots folder kept);
      a running app is stopped before removal.
- [x] After removal, the list no longer shows the app and it stays gone after
      restart.

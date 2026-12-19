# Task 2: Add App end-to-end

**Status:** In Progress

**What to build:** The Add App flow: form (name, command, workdir,
description, screenshots picker) → Rust `add_app` validates (name + command
required, workdir must exist), slugifies the id, copies picked screenshots
into `~/.apphub/shots/<slug>/`, atomically writes `~/.apphub/apps.json`, and
the new app appears as a row in the list (name + description snippet).
List re-fetches after add. Persists across an AppHub restart.

**Blocked by:** Task 1

**Acceptance criteria**
- [ ] Add form opens from the menu bar; validation rejects empty name/command.
- [ ] Adding "piya-web" (`pnpm dev`, workdir `~/Pi/piya-web`)
      creates `~/.apphub/apps.json` with the entry and the row appears.
- [ ] Picked screenshots are copied to `~/.apphub/shots/piya-web/` and stored
      by relative path in the entry.
- [ ] Restarting AppHub still shows the app (persistence).
- [ ] Duplicate name is rejected with a visible message.

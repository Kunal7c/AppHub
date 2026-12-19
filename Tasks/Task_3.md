# Task 3: Run/Stop from the list (launch, kill, live status)

**Status:** In Progress

**Implementation notes (2026-10-19):** `ProcessRunner` in `src-tauri/src/lib.rs`
(spawn via `sh -c 'exec setsid sh -c <cmd>'` ⇒ pgid == child pid; group kill
SIGTERM → SIGKILL after 5 s; zombie reaping via `try_wait`; 2 s status loop
emitting `app-status`). 8 unit tests passing incl. group-kill, no-op
re-launch, external-kill, args/env. GUI acceptance pending Kunal's run.

**What to build:** `launch_app(id)`: runs `command + extra args` via `sh -c`
in `workdir` with merged `env`, in a new process group (setsid), stores the
PID; no-op if already running. `stop_app(id)`: SIGTERM to the process group,
SIGKILL after 5 s if still alive. Rust checks every running app's PID
liveness every 2 s and emits an `app-status` Tauri event with the running
set. List rows show a status dot (green when running) and a single Run/Stop
button that appears on hover and toggles label by state. Stale PIDs (app
died on its own or AppHub was restarted) clear automatically.

**Blocked by:** Task 2

**Acceptance criteria**
- [ ] Hover a row → Run button appears; click → process starts (verify with
      `ps`), button flips to "Stop", dot goes green within ~2 s.
- [ ] Click Stop → whole process group is killed (no orphan child
      processes), state flips back within ~2 s.
- [ ] Kill the process externally → status returns to stopped without a Stop
      click.
- [ ] Launching while already running is a no-op (no second instance).
- [ ] A `python3 -c "import time; time.sleep(600)"` style app: Stop kills it
      cleanly with SIGTERM.

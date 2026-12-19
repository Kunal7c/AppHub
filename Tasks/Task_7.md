# Task 7: Adopt externally-running apps (restart + outside launches)

Status: Completed (2026-11-13) — 15/15 tests, release built. Manual restart-check by Kunal pending.

Spec: `spec.md` → "Feature: adopting externally-running apps (2026-11-12)"

## Problem
Apps launched by a previous AppHub instance keep running after a restart, but
the new instance has no record of them (PID map is in-memory) → status dot
dark, Stop does nothing. Apps launched outside AppHub are invisible too.

## Changes (all in `src-tauri/src/lib.rs`)
- `ProcessRunner` gains `adopted: Arc<Mutex<HashMap<String, i32>>>` (id → pid).
- New detection pass, run on every 2 s status tick and before `launch`/`stop`,
  for each app in `apps.json` not in `children` or `adopted`:
  1. Port detection: parse `url` for a port; scan `/proc/net/tcp` and
     `/proc/net/tcp6` for LISTEN (`0A`) on that port → socket inode → scan
     `/proc/<pid>/fd/*` for `socket:<inode>` → PID.
  2. Fallback: `pgrep -f <command + args>`, first matching PID.
  Found → insert into `adopted`.
- `running()` returns live children ∪ live adopted (drop dead PIDs).
- `launch()` on an adopted app → no-op.
- `stop()` on an adopted app → SIGTERM the PID only (no group kill),
  SIGKILL after 5 s if still alive; drop from `adopted`.
- Status loop in `run()` calls the detection pass before emitting
  `app-status`.

## Acceptance
- [ ] `cargo test` green — all existing tests plus new ones.
- [ ] New test: process started OUTSIDE the runner (e.g. spawn `sleep 45`
      directly in the test) is adopted via command match; `running()`
      includes it; `stop()` kills it.
- [ ] New test: port detection — open a listener on a free port, adopt via
      `url`; found; after the listener is killed, the next refresh drops it.
- [ ] New test: `stop()` on an adopted PID sends the signal to the PID, not
      `-pgid` (verify a sibling process in the same group survives).
- [ ] New test: `launch()` on an adopted app is a no-op (no new child).
- [ ] Manual (Kunal): launch Voice from AppHub → restart AppHub → dot green,
      Stop kills the daemon.

Blocked by: none.

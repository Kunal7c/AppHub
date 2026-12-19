# AppHub — Spec

A desktop app-hub for all of Kunal's programs. Stores every app in one list,
launches/stops them with one button, and shows a detail page per app.
Built with **Tauri v2** (Rust backend + web UI in a native window).

Project dir: `~/Pi/AppHub/`

## Goals
- One place to see, launch, and stop every program Kunal has (python scripts,
  html apps, terminal commands).
- Two pages: **list** and **app detail**.
- Apps are plain terminal commands — AppHub runs the command, tracks the
  process, and can kill it.

## Data
- Storage: `~/.apphub/apps.json` (created on first add).
- Screenshots: `~/.apphub/shots/<slug>/` (images copied there on add/edit).
- App entry:
  ```json
  {
    "id": "piya-web",
    "name": "piya-web",
    "description": "Web console for pi",
    "command": "pnpm dev",
    "workdir": "~/Pi/piya-web",
    "args": [],
    "env": {},
    "screenshots": ["shots/piya-web/1.png"]
  }
  ```
- `command` is split on whitespace into program + base args; `args` are extra
  launch options appended at the end; `env` is merged over the inherited
  environment. All of `command`, `workdir`, `args`, `env` editable via the
  Config button.

## UI — Page 1: List
- Top menu bar: app title, **Add App** button, **Sort** control (A–Z / Z–A).
- One row per app: name on the left, a small status dot (green = running).
- **Run/Stop button on the same row, appears only on hover**; one button that
  toggles: shows "Run" when stopped, "Stop" when running.
- Clicking the row (not the button) opens the app page.
- Empty state: friendly "No apps yet — add your first one" message.

## UI — Page 2: App detail
- Big app name, screenshots (horizontal, scrollable), description.
- **Start** and **Stop** buttons — both shown, only one enabled at a time.
- **Config** button → form for command, workdir, extra args, env vars,
  screenshots (pick/add/remove images); Save writes back to apps.json.
- **Remove** button (with confirm) — removes the app from AppHub (entry
  only; its shots folder is kept).
- Back button → list page.

## Rust backend (Tauri commands)
- `list_apps()`, `add_app(entry)`, `update_app(entry)`, `delete_app(id)`
- `launch_app(id)`: spawns `command + args` via a shell (`sh -c`) in `workdir`
  with `env`, in a **new process group** (setsid), stores the PID.
  Re-launching a running app = no-op.
- `stop_app(id)`: SIGTERM to the whole process group; if still alive after
  5 s, SIGKILL.
- Status: Rust checks PID liveness (`kill(pid, 0)`) for every app every 2 s
  and emits a Tauri event `app-status` with the updated running set; the
  frontend updates dots/buttons live.
- Persistence: atomic write of `apps.json` (write temp + rename).
- If AppHub itself is closed while apps run: apps keep running (detached);
  on next launch, stale PIDs are re-checked and cleared if dead.

## Design
- Dark background, pink accents (Kunal's piya-web style).
- Vanilla TypeScript + Vite frontend (no React), CSS hand-written.
- Font: system sans; clean, generous spacing, hover transitions.

## Tech / environment (all verified installed 2026-10-19)
- Tauri v2, Rust 1.99, Node v26, pnpm 12, webkit2gtk-4.1, librsvg.
- Rust crates: `tauri`, `serde`, `serde_json`, `tokio`, `nix` (process
  groups/signal), `tauri-plugin-dialog` (image picker).

## Feature: adopting externally-running apps (2026-11-12)

AppHub loses track of apps it launched once it restarts (they keep running
by design, but the PID map is in-memory), and apps started outside AppHub
are invisible. Fix: **adoption**.

- `ProcessRunner` gains an `adopted: HashMap<id, pid>` map alongside `children`.
- Every 2 s status tick (and before `launch`/`stop`), for each app in
  `apps.json` not already in `children` or `adopted`, try to detect it:
  1. If `url` contains a port → find the PID listening on that port
     (parse `/proc/net/tcp` + `/proc/net/tcp6` for LISTEN entries, match the
     socket inode via `/proc/<pid>/fd` symlinks — no root needed).
  2. Else → `pgrep -f <command + args>`, take the first match.
  If found → insert into `adopted`; the app counts as running.
- `running()` = live children ∪ live adopted PIDs (dead PIDs dropped).
- `launch()` on an adopted app = no-op (already running).
- `stop()` on an adopted app = SIGTERM to the **PID only** (NOT the process
  group — it may belong to a user's terminal session), SIGKILL after 5 s.
- Adoption runs continuously (every tick), not only at startup — an app
  started from a terminal while AppHub is open lights up on its own.
- Known limitation: command matching only finds processes whose command
  line matches the stored command; web apps are covered by the port check.

## Out of scope (v1)
- Running the same app twice (one instance per app).
- Auto-detecting/importing existing apps.
- Auto-capture of screenshots, tray icon, autostart, theming switch.
- Apps launched outside AppHub are not tracked → shown as "not running".

## Acceptance (top-level)
1. `pnpm tauri dev` opens a native window with the list page.
2. Add an app (e.g. piya-web: `pnpm dev`) via the Add form; it appears in the
   list and persists across an AppHub restart.
3. Hover a row → Run button appears; click → app starts, button flips to
   Stop, status dot goes green.
4. Click Stop (from list or app page) → process group is killed, state flips
   back.
5. App page shows name, screenshots, description; Start/Stop with only one
   enabled at a time; Config edits args/workdir/env and persists; Remove
   removes the app with confirmation (shots folder kept).
6. Sort A–Z / Z–A reorders the list.

## Assumptions (flagged for Kunal — say the word to change any)
- A1: storage in `~/.apphub/` (apps.json + shots/).
- A2: Config = command, workdir, extra args, env vars, screenshots.
- A3: Remove (entry only, shots kept) is in v1.
- A4: one instance per app; outside launches not tracked.
- A5: sort = name A–Z / Z–A only.
- A6: stop = SIGTERM → SIGKILL after 5 s.

## Verified technical notes (2026-10-19, researcher)

Verified against primary docs — v2.tauri.app, docs.rs, create-tauri-app repo (links below).

**Scaffold:** `pnpm create tauri-app . --template vanilla-ts --manager pnpm`
→ `src/` (TS+Vite) + `src-tauri/` (Cargo.toml, tauri.conf.json,
capabilities/default.json, src/main.rs, src/lib.rs).

**Crates:** tauri 2, tauri-plugin-dialog 2, serde, serde_json, tokio 1,
nix 0.31 (features `process`+`signal`). NPM: @tauri-apps/api, @tauri-apps/plugin-dialog.

**Spawn/kill (pseudo-Rust):**
  let child = Command::new("sh").arg("-c").arg(cmd)
    .current_dir(&workdir).envs(env)
    .pre_exec(|| { nix::unistd::setsid().map(|_| ()) }).spawn()?;
  let pgid = child.id() as i32;                 // setsid ⇒ pgid == child pid
  nix::sys::signal::kill(Pid::from_raw(-pgid), Signal::SIGTERM); // group kill
  // liveness: kill(Pid::from_raw(pid), Signal::from_raw(0)) →
  // Ok = alive, Err(ESRCH) = dead, Err(EPERM) = alive (no permission)

**Pitfalls:** (1) `kill(pid,0)` returns Ok for zombies — the status loop must
`child.try_wait()` first; keep the `Child` in a `Mutex<HashMap<id, Child>>`.
(2) Negative `Pid::from_raw(-pgid)` is the documented group-kill path.
(3) Children keep running after AppHub exits (reparented) — matches spec.
(4) Status loop: `tauri::async_runtime::spawn` + 2 s `interval` in `setup()`.

**v2 API names:** Rust `use tauri::Emitter; app_handle.emit("app-status", &payload)`
(serde payload); TS `listen("app-status", cb)` from `@tauri-apps/api/event`;
`#[tauri::command]` + `generate_handler![]` in lib.rs; TS `invoke()` from
`@tauri-apps/api/core`.

**Dialog:** register `tauri_plugin_dialog::init()` in lib.rs, add
`"dialog:default"` to capabilities/default.json; TS `open({ multiple: true,
filters: [{ extensions: ["png","jpg","jpeg","webp"] }] })` → `string[]` of paths.

**Screenshots — chosen: asset protocol + `convertFileSrc`** (no base64 IPC
payloads, no custom-protocol code). tauri.conf.json:
  "security": { "assetProtocol": { "enable": true,
    "scope": ["$HOME/.apphub/shots/**/*"] },
    "csp": { "img-src": "'self' asset: http://asset.localhost blob: data:" } }
TS: `img.src = convertFileSrc(absolutePath)` (@tauri-apps/api/core).
`.apphub` is a dot segment — the scope pattern must name it literally (it does).

**Corrections:** no earlier section is wrong — the Rust backend plan is
sound. Missing items added here: zombie reaping, dialog capability,
asset-protocol/CSP config, scaffold command.

Sources: v2.tauri.app/start/create-project · /security/asset-protocol ·
/security/csp · /develop/calling-frontend · /plugin/dialog ·
docs.rs/nix/latest (setsid, kill, Pid) · github.com/tauri-apps/create-tauri-app

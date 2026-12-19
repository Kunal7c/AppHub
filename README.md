# AppHub

A desktop **app launcher / hub** built with [Tauri v2](https://v2.tauri.app) — one
native window that lists all of your programs (terminal commands, scripts, web
apps), launches and stops them with one click, and shows a detail page per app.

![AppHub list view](screenshots/list.png)
![AppHub app detail view](screenshots/detail.png)

## Features

- **App list** with live status dots (green = running), A–Z / Z–A sort, and a
  Run/Stop button that appears on row hover.
- **App detail page** — screenshots, description, Start/Stop, Config
  (command, workdir, extra args, env vars), Remove with confirmation.
- **Process tracking** — apps are spawned in their own process group
  (`setsid`) and stopped with SIGTERM → SIGKILL after 5 s. Apps keep running
  when AppHub itself closes.
- **Adoption** — apps started outside AppHub are detected automatically via
  listening ports (`/proc/net/tcp`) or `pgrep`, and light up on their own.
- **Screenshots** per app, stored via Tauri's asset protocol.

## Data

Everything AppHub stores lives in `~/.apphub/`:

- `apps.json` — the app registry (a JSON array; see [ADD-APP.md](ADD-APP.md))
- `shots/<slug>/` — per-app screenshots

## Run from source

Requires [Rust](https://rustup.rs), Node, pnpm, and the
[Tauri v2 Linux prerequisites](https://v2.tauri.app/start/prerequisites/)
(webkit2gtk, librsvg) — see [requirements.txt](requirements.txt) for the full
package list.

```bash
pnpm install
pnpm tauri dev      # develop with hot reload
pnpm tauri build    # produce a release executable
```

The built binary lands in `src-tauri/target/release/` (and bundled packages in
`src-tauri/target/release/bundle/`).

## Tech

- **Backend:** Rust — `tauri`, `serde`, `tokio`, `nix` (process groups/signals),
  `tauri-plugin-dialog` (image picker).
- **Frontend:** vanilla TypeScript + Vite, hand-written CSS (dark theme, pink
  accents). No React.

See [ADD-APP.md](ADD-APP.md) for the `apps.json` entry format.

## License

MIT
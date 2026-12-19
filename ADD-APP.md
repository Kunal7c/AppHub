# Adding an app to AppHub

AppHub is Kunal's Tauri app-launcher (`~/Pi/AppHub`).
It lists programs / web apps in a JSON registry; clicking a tile runs the
app's `command` in its `workdir` and opens its `url` (if it's a web app).

## Registry
- **Path:** `~/.apphub/apps.json` — a JSON **array** of app objects.
- AppHub reads this file **fresh each launch** — no daemon, no rebuild.
  If AppHub is already open, **reopen it** to see a new tile.
- **Out-of-workspace write:** this file is *outside* the pi workspace, so
  editing it triggers a **user-confirmation popup**. Tell Kunal to approve it.

## Entry fields
| field         | meaning                                                   |
|---------------|-----------------------------------------------------------|
| `id`          | unique, lowercase, no spaces (e.g. `realtime-talk`)       |
| `name`        | display name                                              |
| `description` | one-line summary — include the port if it's a web app     |
| `command`     | executable / relative command to run (e.g. `./run.sh`)    |
| `workdir`     | **absolute** directory the command runs in                |
| `url`         | `http://127.0.0.1:<port>` for web apps, else `""`         |
| `args`        | extra CLI args (usually `[]`)                             |
| `env`         | env vars (usually `{}`)                                   |
| `screenshots` | shot paths under `~/.apphub/shots/<slug>/` (usually `[]`) |

## Steps
1. Find the app's **start command**, **workdir**, and (if web) **port/URL**.
   - Check for a `run.sh` / `start.sh` / `package.json` script first.
2. Pick a unique lowercase `id` (no spaces).
3. Append the entry to `~/.apphub/apps.json` (keep valid JSON; it's an array).
4. **Validate:** `python3 -c "import json; json.load(open('$HOME/.apphub/apps.json'))"`
5. Tell Kunal: if AppHub is open, reopen it to see the tile.

## Gotchas
- **Port already in use:** if the app's server is already running, launching
  from AppHub won't start a second instance (the new process exits on the
  bind). Stop the running one first — same behaviour as every other app.
- **No duplicate `id`s.**
- Keep the `description` honest (what it does + port).

## Example
```json
{
  "id": "realtime-talk",
  "name": "AI Real Time Talk",
  "description": "Real-time voice talk with Piya \u2014 mic \u2192 STT \u2192 LLM \u2192 TTS (port 8000)",
  "command": "./run.sh",
  "workdir": "~/Pi/AI Real Time Talk",
  "url": "http://127.0.0.1:8000",
  "args": [],
  "env": {},
  "screenshots": []
}
```

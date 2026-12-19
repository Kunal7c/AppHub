import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";

interface App {
  id: string;
  name: string;
  description: string;
  command: string;
  workdir: string;
  url: string;
  args: string[];
  env: Record<string, string>;
  screenshots: string[];
}

const listViewEl = document.querySelector<HTMLElement>("#list-view")!;
const rowsEl = document.querySelector<HTMLDivElement>("#rows")!;
const emptyStateEl = document.querySelector<HTMLDivElement>("#empty-state")!;
const addFormEl = document.querySelector<HTMLElement>("#add-form")!;
const addAppBtn = document.querySelector<HTMLButtonElement>("#add-app-btn")!;
const sortBtn = document.querySelector<HTMLButtonElement>("#sort-btn")!;
const cancelAddBtn = document.querySelector<HTMLButtonElement>("#cancel-add-btn")!;
const submitAddBtn = document.querySelector<HTMLButtonElement>("#submit-add-btn")!;
const pickShotsBtn = document.querySelector<HTMLButtonElement>("#pick-shots-btn")!;
const shotsListEl = document.querySelector<HTMLUListElement>("#shots-list")!;
const formErrorEl = document.querySelector<HTMLParagraphElement>("#form-error")!;
const nameInput = document.querySelector<HTMLInputElement>("#f-name")!;
const commandInput = document.querySelector<HTMLInputElement>("#f-command")!;
const workdirInput = document.querySelector<HTMLInputElement>("#f-workdir")!;
const urlInput = document.querySelector<HTMLInputElement>("#f-url")!;
const descriptionInput = document.querySelector<HTMLTextAreaElement>("#f-description")!;

let pickedShots: string[] = [];
let shotsBase = ""; // absolute ~/.apphub/shots (for the asset protocol)
let currentApp: App | null = null;
let runningIds: string[] = [];
let allApps: App[] = [];
let sortDir: "asc" | "desc" = "asc"; // session-only sort preference

const detailEl = document.querySelector<HTMLElement>("#app-detail")!;
const backBtn = document.querySelector<HTMLButtonElement>("#back-btn")!;
const dName = document.querySelector<HTMLElement>("#d-name")!;
const dShots = document.querySelector<HTMLDivElement>("#d-shots")!;
const dDesc = document.querySelector<HTMLParagraphElement>("#d-desc")!;
const dUrl = document.querySelector<HTMLElement>("#d-url")!;
const dStart = document.querySelector<HTMLButtonElement>("#d-start")!;
const dStop = document.querySelector<HTMLButtonElement>("#d-stop")!;
const dConfigBtn = document.querySelector<HTMLButtonElement>("#d-config-btn")!;
const dRemoveBtn = document.querySelector<HTMLButtonElement>("#d-remove-btn")!;

const configFormEl = document.querySelector<HTMLElement>("#config-form")!;
const cCommand = document.querySelector<HTMLInputElement>("#c-command")!;
const cWorkdir = document.querySelector<HTMLInputElement>("#c-workdir")!;
const cUrl = document.querySelector<HTMLInputElement>("#c-url")!;
const cArgs = document.querySelector<HTMLInputElement>("#c-args")!;
const cEnvRows = document.querySelector<HTMLDivElement>("#c-env-rows")!;
const cEnvAdd = document.querySelector<HTMLButtonElement>("#c-env-add")!;
const cPickShotsBtn = document.querySelector<HTMLButtonElement>("#c-pick-shots-btn")!;
const cShotsList = document.querySelector<HTMLUListElement>("#c-shots-list")!;
const cFormError = document.querySelector<HTMLParagraphElement>("#c-form-error")!;
const cCancelBtn = document.querySelector<HTMLButtonElement>("#c-cancel-btn")!;
const cSaveBtn = document.querySelector<HTMLButtonElement>("#c-save-btn")!;
let configShots: string[] = [];

function renderRow(app: App): HTMLDivElement {
  const row = document.createElement("div");
  row.className = "app-row";
  row.tabIndex = 0;
  row.dataset.id = app.id;

  const dot = document.createElement("span");
  dot.className = "status-dot";
  dot.setAttribute("aria-label", "stopped");

  const name = document.createElement("span");
  name.className = "app-name";
  name.textContent = app.name;

  const btn = document.createElement("button");
  btn.type = "button";
  btn.className = "run-stop-btn btn";
  btn.textContent = "Run";
  btn.setAttribute("aria-label", `Run ${app.name}`);
  btn.addEventListener("click", (e) => {
    e.stopPropagation();
    void toggleRunStop(app, btn);
  });

  row.append(dot, name, btn);

  row.addEventListener("click", () => openDetail(app));
  row.addEventListener("keydown", (e) => {
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      openDetail(app);
    }
  });

  if (app.description) {
    const desc = document.createElement("span");
    desc.className = "app-desc";
    desc.textContent = app.description;
    // Insert before the button so the button stays right-aligned.
    row.insertBefore(desc, btn);
  }

  return row;
}

async function toggleRunStop(app: App, btn: HTMLButtonElement): Promise<void> {
  const running = btn.textContent === "Stop";
  try {
    if (running) {
      await invoke("stop_app", { appId: app.id });
    } else {
      await invoke("launch_app", { appId: app.id });
    }
  } catch (err) {
    console.error(`launch/stop ${app.id} failed:`, String(err));
  }
  // The `app-status` event (≤ 2 s) flips the button and dot.
}

/** Apply a running-ids payload to every visible row and the detail page. */
function applyStatus(running: string[]): void {
  runningIds = running;
  for (const row of Array.from(rowsEl.children)) {
    const el = row as HTMLElement;
    const dot = el.querySelector<HTMLSpanElement>(".status-dot");
    const btn = el.querySelector<HTMLButtonElement>(".run-stop-btn");
    if (!dot || !btn) continue;
    const isRunning = running.includes(el.dataset.id ?? "");
    dot.classList.toggle("running", isRunning);
    dot.setAttribute("aria-label", isRunning ? "running" : "stopped");
    btn.textContent = isRunning ? "Stop" : "Run";
    btn.setAttribute(
      "aria-label",
      `${isRunning ? "Stop" : "Run"} ${el.querySelector(".app-name")?.textContent ?? ""}`,
    );

    // Small url chip next to the name — only while running and if set.
    const rowApp = allApps.find((a) => a.id === el.dataset.id);
    const showUrl = isRunning && !!rowApp && rowApp.url !== "";
    let urlSpan = el.querySelector<HTMLSpanElement>(".app-url");
    if (showUrl && rowApp) {
      if (!urlSpan) {
        urlSpan = document.createElement("span");
        urlSpan.className = "app-url";
        const url = rowApp.url;
        urlSpan.addEventListener("click", (e) => {
          e.stopPropagation();
          void invoke("open_url", { url });
        });
        el.querySelector<HTMLSpanElement>(".app-name")?.after(urlSpan);
      }
      urlSpan.textContent = rowApp.url;
      urlSpan.hidden = false;
    }
    if (urlSpan) urlSpan.hidden = !showUrl;
  }
  applyDetailStatus();
}

/** Paint the detail page from `app`. */
function renderDetail(app: App): void {
  currentApp = app;
  dName.textContent = app.name;
  dDesc.textContent = app.description;
  dDesc.hidden = app.description === "";
  dShots.replaceChildren(
    ...app.screenshots.map((rel) => {
      const img = document.createElement("img");
      img.alt = `${app.name} screenshot`;
      if (shotsBase) {
        img.src = convertFileSrc(`${shotsBase}/${rel}`);
      }
      return img;
    }),
  );
  applyDetailStatus();
}

/** Open the app page for `app`; the list view is hidden while it is open. */
function openDetail(app: App): void {
  closeConfig();
  renderDetail(app);
  listViewEl.hidden = true;
  detailEl.hidden = false;
  backBtn.focus();
}

/** Return to the list page. */
function closeDetail(): void {
  currentApp = null;
  detailEl.hidden = true;
  listViewEl.hidden = false;
}

/** Only one of Start/Stop enabled, based on live status; the url line is
 * shown only while the app is running and has a non-empty url. */
function applyDetailStatus(): void {
  if (!currentApp) {
    dUrl.hidden = true;
    return;
  }
  const isRunning = runningIds.includes(currentApp.id);
  dStart.disabled = isRunning;
  dStop.disabled = !isRunning;
  const showUrl = isRunning && currentApp.url !== "";
  if (showUrl) {
    dUrl.textContent = currentApp.url;
    dUrl.hidden = false;
  } else {
    dUrl.hidden = true;
  }
}

async function detailToggle(start: boolean): Promise<void> {
  if (!currentApp) return;
  try {
    await invoke(start ? "launch_app" : "stop_app", { appId: currentApp.id });
  } catch (err) {
    console.error(`${start ? "start" : "stop"} ${currentApp.id} failed:`, String(err));
  }
  // The `app-status` event (≤ 2 s) flips the buttons on both pages.
}

/* ── Config editor ──────────────────────────────────────── */

function renderEnvRows(pairs: [string, string][]): void {
  cEnvRows.replaceChildren(
    ...pairs.map(([key, value]) => {
      const row = document.createElement("div");
      row.className = "env-row";

      const k = document.createElement("input");
      k.type = "text";
      k.placeholder = "KEY";
      k.value = key;
      k.setAttribute("aria-label", "Env var key");

      const v = document.createElement("input");
      v.type = "text";
      v.placeholder = "value";
      v.value = value;
      v.setAttribute("aria-label", "Env var value");

      const x = document.createElement("button");
      x.type = "button";
      x.className = "env-row-remove";
      x.setAttribute("aria-label", `Remove env var ${key || ""}`);
      x.textContent = "✕";
      x.addEventListener("click", () => row.remove());

      row.append(k, v, x);
      return row;
    }),
  );
}

function setConfigError(message: string): void {
  cFormError.textContent = message;
  cFormError.hidden = message === "";
}

/** Prefill the Config form from `currentApp` and show it. */
function openConfig(): void {
  if (!currentApp) return;
  cCommand.value = currentApp.command;
  cWorkdir.value = currentApp.workdir;
  cUrl.value = currentApp.url;
  cArgs.value = currentApp.args.join(" ");
  renderEnvRows(Object.entries(currentApp.env));
  configShots = currentApp.screenshots.map(
    (rel) => (shotsBase ? `${shotsBase}/${rel}` : rel),
  );
  renderConfigShots();
  setConfigError("");
  configFormEl.hidden = false;
  cCommand.focus();
}

function closeConfig(): void {
  configFormEl.hidden = true;
  cCommand.value = "";
  cWorkdir.value = "";
  cUrl.value = "";
  cArgs.value = "";
  renderEnvRows([]);
  configShots = [];
  renderConfigShots();
  setConfigError("");
}

function renderConfigShots(): void {
  cShotsList.replaceChildren(
    ...configShots.map((path) => {
      const li = document.createElement("li");
      li.className = "shot-chip";
      li.textContent = path.split("/").pop() ?? path;

      const remove = document.createElement("button");
      remove.type = "button";
      remove.setAttribute("aria-label", `Remove ${li.textContent}`);
      remove.textContent = "✕";
      remove.addEventListener("click", () => {
        configShots = configShots.filter((p) => p !== path);
        renderConfigShots();
      });

      li.append(remove);
      return li;
    }),
  );
}

async function pickConfigShots(): Promise<void> {
  const result = await open({
    multiple: true,
    filters: [
      {
        name: "Images",
        extensions: ["png", "jpg", "jpeg", "webp", "gif", "bmp"],
      },
    ],
  });
  if (Array.isArray(result)) {
    configShots.push(...result.filter((p) => !configShots.includes(p)));
    renderConfigShots();
  }
}

async function submitConfig(): Promise<void> {
  if (!currentApp) return;
  cSaveBtn.disabled = true;
  setConfigError("");
  const env: Record<string, string> = {};
  for (const row of Array.from(cEnvRows.children) as HTMLDivElement[]) {
    const [k, v] = Array.from(row.querySelectorAll("input")) as HTMLInputElement[];
    const key = k.value.trim();
    if (key) env[key] = v.value;
  }
  try {
    const updated = await invoke<App>("update_app", {
      app: {
        id: currentApp.id,
        command: cCommand.value,
        workdir: cWorkdir.value,
        url: cUrl.value,
        args: cArgs.value.trim().split(/\s+/).filter(Boolean),
        env,
        screenshots: configShots,
      },
    });
    closeConfig();
    renderDetail(updated);
    await loadApps();
  } catch (err) {
    setConfigError(String(err));
  } finally {
    cSaveBtn.disabled = false;
  }
}

/** Remove the app from AppHub (entry only; shots are kept). */
const confirmModalEl = document.querySelector<HTMLElement>("#confirm-modal")!;
const confirmModalText = document.querySelector<HTMLElement>("#confirm-modal-text")!;
const confirmModalOk = document.querySelector<HTMLButtonElement>("#confirm-modal-ok")!;
const confirmModalCancel = document.querySelector<HTMLButtonElement>("#confirm-modal-cancel")!;

function showConfirmModal(message: string): Promise<boolean> {
  return new Promise((resolve) => {
    confirmModalText.textContent = message;
    confirmModalEl.hidden = false;
    const cleanup = (result: boolean) => {
      confirmModalEl.hidden = true;
      confirmModalOk.removeEventListener("click", onOk);
      confirmModalCancel.removeEventListener("click", onCancel);
      resolve(result);
    };
    const onOk = () => cleanup(true);
    const onCancel = () => cleanup(false);
    confirmModalOk.addEventListener("click", onOk);
    confirmModalCancel.addEventListener("click", onCancel);
  });
}

async function removeCurrentApp(): Promise<void> {
  if (!currentApp) return;
  const ok = await showConfirmModal(
    `Remove "${currentApp.name}" from AppHub?\n\nThis only removes it from the list — its files and screenshots are kept.`,
  );
  if (!ok) return;
  dRemoveBtn.disabled = true;
  try {
    await invoke("remove_app", { appId: currentApp.id });
    closeDetail();
    await loadApps();
  } catch (err) {
    console.error(`remove ${currentApp.id} failed:`, String(err));
  } finally {
    dRemoveBtn.disabled = false;
  }
}

function render(apps: App[]): void {
  allApps = apps;
  const sorted = [...apps].sort((a, b) =>
    sortDir === "asc"
      ? a.name.localeCompare(b.name)
      : b.name.localeCompare(a.name),
  );
  rowsEl.replaceChildren(...sorted.map(renderRow));
  const empty = apps.length === 0;
  rowsEl.hidden = empty;
  emptyStateEl.hidden = !empty;
}

/** Toggle the sort direction (A–Z ↔ Z–A) and re-render the list. */
function toggleSort(): void {
  sortDir = sortDir === "asc" ? "desc" : "asc";
  setSortLabel();
  render(allApps);
}

function setSortLabel(): void {
  sortBtn.textContent = sortDir === "asc" ? "Sort: A–Z" : "Sort: Z–A";
  sortBtn.setAttribute(
    "aria-label",
    `Sort ${sortDir === "asc" ? "A to Z" : "Z to A"} (click to toggle)`,
  );
}

async function loadApps(): Promise<void> {
  try {
    const apps = await invoke<App[]>("list_apps");
    render(apps);
  } catch {
    // Outside the Tauri runtime (plain browser) — show the empty state.
    render([]);
  }
}

function renderShotChips(): void {
  shotsListEl.replaceChildren(
    ...pickedShots.map((path) => {
      const li = document.createElement("li");
      li.className = "shot-chip";
      li.textContent = path.split("/").pop() ?? path;

      const remove = document.createElement("button");
      remove.type = "button";
      remove.setAttribute("aria-label", `Remove ${li.textContent}`);
      remove.textContent = "✕";
      remove.addEventListener("click", () => {
        pickedShots = pickedShots.filter((p) => p !== path);
        renderShotChips();
      });

      li.append(remove);
      return li;
    }),
  );
}

function setFormError(message: string): void {
  formErrorEl.textContent = message;
  formErrorEl.hidden = message === "";
}

function openAddForm(): void {
  addFormEl.hidden = false;
  setFormError("");
  nameInput.focus();
}

function closeAddForm(): void {
  addFormEl.hidden = true;
  nameInput.value = "";
  commandInput.value = "";
  workdirInput.value = "";
  urlInput.value = "";
  descriptionInput.value = "";
  pickedShots = [];
  renderShotChips();
  setFormError("");
}

async function pickScreenshots(): Promise<void> {
  const result = await open({
    multiple: true,
    filters: [
      {
        name: "Images",
        extensions: ["png", "jpg", "jpeg", "webp", "gif", "bmp"],
      },
    ],
  });
  if (Array.isArray(result)) {
    pickedShots.push(...result.filter((p) => !pickedShots.includes(p)));
    renderShotChips();
  }
}

async function submitAddForm(): Promise<void> {
  submitAddBtn.disabled = true;
  setFormError("");
  try {
    await invoke("add_app", {
      app: {
        name: nameInput.value,
        command: commandInput.value,
        workdir: workdirInput.value,
        url: urlInput.value,
        description: descriptionInput.value,
        screenshots: pickedShots,
      },
    });
    closeAddForm();
    await loadApps();
  } catch (err) {
    setFormError(String(err));
  } finally {
    submitAddBtn.disabled = false;
  }
}

window.addEventListener("DOMContentLoaded", async () => {
  try {
    shotsBase = await invoke<string>("get_shots_dir");
  } catch {
    // Outside the Tauri runtime (plain browser) — no asset protocol.
  }
  void loadApps();
  try {
    // Rust emits the running set every 2 s (and immediately on start).
    void listen<string[]>("app-status", (event) => applyStatus(event.payload));
  } catch {
    // Outside the Tauri runtime (plain browser) — no live status.
  }
  backBtn.addEventListener("click", closeDetail);
  dStart.addEventListener("click", () => void detailToggle(true));
  dStop.addEventListener("click", () => void detailToggle(false));
  dUrl.addEventListener("click", () => {
    if (currentApp && currentApp.url) {
      void invoke("open_url", { url: currentApp.url });
    }
  });
  dConfigBtn.addEventListener("click", openConfig);
  dRemoveBtn.addEventListener("click", () => void removeCurrentApp());
  addAppBtn.addEventListener("click", openAddForm);
  sortBtn.addEventListener("click", toggleSort);
  setSortLabel();
  cancelAddBtn.addEventListener("click", closeAddForm);
  submitAddBtn.addEventListener("click", () => void submitAddForm());
  pickShotsBtn.addEventListener("click", () => void pickScreenshots());
  cEnvAdd.addEventListener("click", () => {
    renderEnvRows([...readEnvRows(), ["", ""]]);
    (cEnvRows.lastElementChild?.querySelector("input") ?? null)?.focus();
  });
  cPickShotsBtn.addEventListener("click", () => void pickConfigShots());
  cCancelBtn.addEventListener("click", closeConfig);
  cSaveBtn.addEventListener("click", () => void submitConfig());
});

/** Read the current env rows as [key, value] pairs (empty rows kept as ""). */
function readEnvRows(): [string, string][] {
  return (Array.from(cEnvRows.children) as HTMLDivElement[]).map((row) => {
    const [k, v] = Array.from(row.querySelectorAll("input")) as HTMLInputElement[];
    return [k.value, v.value];
  });
}

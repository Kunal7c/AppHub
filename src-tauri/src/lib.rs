use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{Emitter, Manager};

use nix::sys::signal::{kill, Signal};
use nix::unistd::Pid;

/// One entry in `~/.apphub/apps.json` (shape per spec).
#[derive(Serialize, Deserialize, Clone)]
pub struct App {
    pub id: String,
    pub name: String,
    pub description: String,
    pub command: String,
    pub workdir: String,
    #[serde(default)]
    pub url: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub screenshots: Vec<String>,
}

fn apps_path() -> Result<PathBuf, String> {
    let home = std::env::var("HOME").map_err(|_| "no HOME set".to_string())?;
    Ok(PathBuf::from(home).join(".apphub").join("apps.json"))
}

/// Returns all stored apps; an empty list if the file is missing or unparseable.
#[tauri::command]
fn list_apps() -> Result<Vec<App>, String> {
    let path = apps_path()?;
    match fs::read_to_string(path) {
        Ok(content) => match serde_json::from_str::<Vec<App>>(&content) {
            Ok(apps) => Ok(apps),
            Err(_) => Ok(Vec::new()),
        },
        Err(_) => Ok(Vec::new()),
    }
}

/// Payload from the Add App form. `screenshots` are absolute paths of
/// picked image files; Rust copies them into `~/.apphub/shots/<slug>/`.
#[derive(Deserialize, Clone)]
struct NewApp {
    name: String,
    command: String,
    workdir: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    screenshots: Vec<String>,
}

/// Lowercase, non-alphanumeric runs → single `-`, trimmed.
fn slugify(s: &str) -> String {
    let mut out = String::new();
    for c in s.trim().to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "app".to_string()
    } else {
        out
    }
}

/// Atomic write: temp file in the same directory, then rename over apps.json.
fn save_apps(apps: &[App]) -> Result<(), String> {
    let path = apps_path()?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_file_name(format!("apps.json.tmp.{}", std::process::id()));
    let content = serde_json::to_string_pretty(apps).map_err(|e| e.to_string())?;
    fs::write(&tmp, content).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    Ok(())
}

/// Validates the form, slugifies the id, copies picked screenshots into
/// `~/.apphub/shots/<slug>/`, and atomically appends to `~/.apphub/apps.json`.
fn add_app_inner(app: &NewApp) -> Result<App, String> {
    let name = app.name.trim().to_string();
    let command = app.command.trim().to_string();
    let workdir = app.workdir.trim().to_string();
    let description = app.description.trim().to_string();
    let url = app.url.trim().to_string();

    if name.is_empty() {
        return Err("Name is required".to_string());
    }
    if command.is_empty() {
        return Err("Command is required".to_string());
    }
    if workdir.is_empty() {
        return Err("Workdir is required".to_string());
    }
    if !Path::new(&workdir).is_dir() {
        return Err(format!("Workdir does not exist: {workdir}"));
    }

    let mut apps = list_apps()?;
    if apps.iter().any(|a| a.name.eq_ignore_ascii_case(&name)) {
        return Err(format!("An app named \"{name}\" already exists"));
    }

    let id = slugify(&name);
    let shots_dir = apps_path()?.parent().unwrap().join("shots").join(&id);
    let mut screenshots = Vec::new();
    for src in &app.screenshots {
        let file_name = Path::new(src)
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| format!("Invalid screenshot path: {src}"))?;
        fs::create_dir_all(&shots_dir).map_err(|e| e.to_string())?;
        fs::copy(src, shots_dir.join(file_name)).map_err(|e| e.to_string())?;
        screenshots.push(format!("shots/{id}/{file_name}"));
    }

    let entry = App {
        id,
        name,
        description,
        command,
        workdir,
        url,
        args: Vec::new(),
        env: BTreeMap::new(),
        screenshots,
    };
    apps.push(entry.clone());
    save_apps(&apps)?;
    Ok(entry)
}

#[tauri::command]
fn add_app(app: NewApp) -> Result<App, String> {
    add_app_inner(&app)
}

/// Payload from the Config editor form. `screenshots` are absolute paths of
/// the currently selected image files (existing ones re-sent, new picks
/// included); files no longer selected are removed from the shots folder.
#[derive(Deserialize, Clone)]
struct UpdateApp {
    id: String,
    command: String,
    workdir: String,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
    #[serde(default)]
    url: String,
    #[serde(default)]
    screenshots: Vec<String>,
}

/// Validates the Config form, copies selected screenshots into
/// `~/.apphub/shots/<id>/` (removing ones no longer selected), and
/// atomically writes the updated entry. Name and id stay unchanged.
fn update_app_inner(app: &UpdateApp) -> Result<App, String> {
    let command = app.command.trim().to_string();
    let workdir = app.workdir.trim().to_string();

    if command.is_empty() {
        return Err("Command is required".to_string());
    }
    if workdir.is_empty() {
        return Err("Workdir is required".to_string());
    }
    if !Path::new(&workdir).is_dir() {
        return Err(format!("Workdir does not exist: {workdir}"));
    }

    let mut apps = list_apps()?;
    let Some(entry) = apps.iter_mut().find(|a| a.id == app.id) else {
        return Err(format!("No app with id \"{}\"", app.id));
    };

    let shots_dir = apps_path()?.parent().unwrap().join("shots").join(&entry.id);
    let mut screenshots = Vec::new();
    for src in &app.screenshots {
        let file_name = Path::new(src)
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| format!("Invalid screenshot path: {src}"))?;
        fs::create_dir_all(&shots_dir).map_err(|e| e.to_string())?;
        fs::copy(src, shots_dir.join(file_name)).map_err(|e| e.to_string())?;
        let rel = format!("shots/{}/{file_name}", entry.id);
        if !screenshots.contains(&rel) {
            screenshots.push(rel);
        }
    }
    for old in &entry.screenshots {
        if !screenshots.contains(old) {
            let _ = fs::remove_file(apps_path()?.parent().unwrap().join(old));
        }
    }

    entry.command = command;
    entry.workdir = workdir;
    entry.url = app.url.trim().to_string();
    entry.args = app.args.clone();
    entry.env = app.env.clone();
    entry.screenshots = screenshots;
    let updated = entry.clone();
    save_apps(&apps)?;
    Ok(updated)
}

#[tauri::command]
fn update_app(app: UpdateApp) -> Result<App, String> {
    update_app_inner(&app)
}

/// Stops the app (if running), then removes its entry from `apps.json`.
/// The shots folder is kept — Remove only takes the app out of AppHub.
fn remove_app_inner(runner: &ProcessRunner, id: &str) -> Result<(), String> {
    runner.stop(id);
    let mut apps = list_apps()?;
    let before = apps.len();
    apps.retain(|a| a.id != id);
    if apps.len() == before {
        return Err(format!("No app with id \"{id}\""));
    }
    save_apps(&apps)
}

#[tauri::command]
fn remove_app(state: tauri::State<'_, ProcessRunner>, app_id: String) -> Result<(), String> {
    remove_app_inner(&state, &app_id)
}

/// Opens `url` in the default browser via `xdg-open`. Only `http://` and
/// `https://` URLs are allowed; the process is spawned and not waited on.
#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("Only http:// and https:// URLs are allowed".to_string());
    }
    Command::new("xdg-open")
        .arg(&url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Absolute path of `~/.apphub`, so the frontend can build
/// `convertFileSrc` URLs for the asset protocol. Stored screenshot paths
/// are relative to this directory (e.g. `shots/aichat/shot.png`).
#[tauri::command]
fn get_shots_dir() -> Result<String, String> {
    let dir = apps_path()?;
    let path = dir.parent().unwrap();
    Ok(path.to_string_lossy().to_string())
}

/// Tracks child processes launched by AppHub, plus externally-running apps
/// we have *adopted* (detected, not spawned by us). `children` maps app id →
/// the `Child` we spawned (kept so we can `try_wait()` and reap zombies);
/// `adopted` maps app id → the live pid we found on our own.
pub struct ProcessRunner {
    children: Arc<Mutex<HashMap<String, Child>>>,
    adopted: Arc<Mutex<HashMap<String, i32>>>,
}

impl ProcessRunner {
    pub fn new() -> Self {
        Self {
            children: Arc::new(Mutex::new(HashMap::new())),
            adopted: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Child>> {
        self.children.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn lock_adopted(&self) -> std::sync::MutexGuard<'_, HashMap<String, i32>> {
        self.adopted.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// True if `pid` exists. EPERM (alive, but not ours) counts as alive.
    fn pid_alive(pid: i32) -> bool {
        match unsafe { libc::kill(pid, 0) } {
            0 => true,
            _ => std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM),
        }
    }

    /// Adoption pass: for each app in `apps.json` not in `children` or
    /// `adopted`, try to find its live pid (listening port from the url, else
    /// `pgrep -f <command + args>`) and record it in `adopted`. Dead adopted
    /// pids are dropped. Run on every status tick and before launch/stop.
    pub fn detect(&self) {
        let apps = list_apps().unwrap_or_default();
        let children: Vec<String> = self.lock().keys().cloned().collect();
        let mut adopted = self.lock_adopted();
        adopted.retain(|_id, pid| Self::pid_alive(*pid));
        for app in &apps {
            if children.contains(&app.id) || adopted.contains_key(&app.id) {
                continue;
            }
            if let Some(pid) = find_app_pid(app) {
                adopted.insert(app.id.clone(), pid);
            }
        }
    }

    /// Launch `app` in a new process group (setsid). No-op if already running
    /// (self-launched or adopted).
    pub fn launch(&self, app: &App) -> Result<(), String> {
        self.detect();
        {
            let mut adopted = self.lock_adopted();
            match adopted.get(&app.id) {
                Some(pid) if Self::pid_alive(*pid) => return Ok(()), // adopted, no-op
                Some(_) => { adopted.remove(&app.id); }
                None => {}
            }
        }

        let mut map = self.lock();
        reap_dead(&mut map);
        if map.contains_key(&app.id) {
            return Ok(()); // already running — no-op
        }

        let mut cmdline = app.command.clone();
        if !app.args.is_empty() {
            cmdline.push(' ');
            cmdline.push_str(&app.args.join(" "));
        }

        // `exec setsid sh -c <cmd>`: the exec keeps our child's pid, and
        // setsid() (valid because we are not a group leader) makes that pid
        // the new session + process-group leader, so pgid == child pid and
        // a group kill reaches every descendant. (std's pre_exec is unstable
        // and a parent-side setpgid races with the child's execve.)
        let quoted = format!("'{}'", cmdline.replace('\'', "'\\''"));
        let wrapper = format!("exec setsid sh -c {quoted}");

        let mut cmd = Command::new("sh");
        cmd.arg("-c")
            .arg(&wrapper)
            .current_dir(&app.workdir)
            .envs(&app.env)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let child = cmd.spawn().map_err(|e| e.to_string())?;
        map.insert(app.id.clone(), child);
        Ok(())
    }

    /// Stop the app. Self-launched children get SIGTERM to the whole process
    /// group; adopted pids get SIGTERM to the **pid only** (they may belong
    /// to a user's terminal session). SIGKILL after 5 s if still alive.
    /// No-op if the app is not tracked (or already dead).
    pub fn stop(&self, id: &str) {
        self.detect();

        // Self-launched child? Group kill (setpgid ⇒ pgid == our child's pid).
        let child_pid = {
            let mut map = self.lock();
            reap_dead(&mut map);
            map.get(id).map(|c| c.id() as i32)
        };
        if let Some(pid) = child_pid {
            let _ = kill(Pid::from_raw(-pid), Signal::SIGTERM);
            // Escalate to SIGKILL after 5 s if the group is still alive.
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(5));
                if Self::pid_alive(pid) {
                    let _ = kill(Pid::from_raw(-pid), Signal::SIGKILL);
                }
            });
            return;
        }

        // Adopted? Signal the pid only, then drop it from `adopted`.
        let pid = {
            let mut adopted = self.lock_adopted();
            let p = adopted.get(id).copied();
            match p {
                Some(p) if Self::pid_alive(p) => { adopted.remove(id); p }
                _ => return,
            }
        };
        let _ = kill(Pid::from_raw(pid), Signal::SIGTERM);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(5));
            if Self::pid_alive(pid) {
                let _ = kill(Pid::from_raw(pid), Signal::SIGKILL);
            }
        });
    }

    /// Ids of live children ∪ live adopted apps (dead adopted pids dropped).
    pub fn running(&self) -> Vec<String> {
        let mut map = self.lock();
        reap_dead(&mut map);
        let mut adopted = self.lock_adopted();
        adopted.retain(|_id, pid| Self::pid_alive(*pid));
        let mut ids: Vec<String> = map.keys().cloned().chain(adopted.keys().cloned()).collect();
        ids.sort();
        ids
    }

    /// Process-group id for a running app (its spawn pid), for tests.
    pub fn pgid(&self, id: &str) -> Option<i32> {
        self.lock().get(id).map(|c| c.id() as i32)
    }
}

impl Clone for ProcessRunner {
    fn clone(&self) -> Self {
        Self {
            children: Arc::clone(&self.children),
            adopted: Arc::clone(&self.adopted),
        }
    }
}

/// Find the live pid of an externally-running app, if any:
/// listening port (from the url) first, then `pgrep -f <command + args>`.
fn find_app_pid(app: &App) -> Option<i32> {
    if let Some(port) = url_port(&app.url) {
        if let Some(pid) = pid_listening_on(port) {
            return Some(pid);
        }
    }
    let mut pattern = app.command.clone();
    if !app.args.is_empty() {
        pattern.push(' ');
        pattern.push_str(&app.args.join(" "));
    }
    pgrep_first(&pattern)
}

/// The TCP port in `url`, if it has an explicit one (`http://h:8322/…`).
fn url_port(url: &str) -> Option<u16> {
    let rest = url.split("://").nth(1)?;
    let hostport = rest.split(['/', '?', '#']).next()?;
    let port = hostport.rsplit(':').next()?;
    port.parse().ok().filter(|p| *p != 0)
}

/// PID listening on `port`: LISTEN (state 0A) entries in /proc/net/tcp{,6}
/// → socket inode → the process whose /proc/<pid>/fd contains `socket:<inode>`.
fn pid_listening_on(port: u16) -> Option<i32> {
    let mut inodes: Vec<u64> = Vec::new();
    for path in ["/proc/net/tcp", "/proc/net/tcp6"] {
        let Ok(content) = fs::read_to_string(path) else { continue };
        for line in content.lines().skip(1) {
            let f: Vec<&str> = line.trim().split_whitespace().collect();
            // sl local_address rem_address st … uid timeout inode
            if f.len() < 10 || f[3] != "0A" { continue; }
            let port_ok = f[1].rsplit(':').next().and_then(|h| u16::from_str_radix(h, 16).ok());
            if port_ok == Some(port) {
                if let Ok(inode) = f[9].parse() {
                    inodes.push(inode);
                }
            }
        }
    }
    inodes.into_iter().find_map(pid_with_socket)
}

/// Scan /proc/<pid>/fd of every process for a `socket:<inode>` symlink.
fn pid_with_socket(inode: u64) -> Option<i32> {
    let target = format!("socket:[{inode}]");
    let entries = fs::read_dir("/proc").ok()?.into_iter().flatten();
    for entry in entries {
        let name = entry.file_name().to_string_lossy().to_string();
        let Ok(pid) = name.parse::<i32>() else { continue };
        let Ok(fds) = fs::read_dir(format!("/proc/{pid}/fd")) else { continue };
        for fd in fds.flatten() {
            if let Ok(link) = fs::read_link(fd.path()) {
                if link.to_string_lossy() == target {
                    return Some(pid);
                }
            }
        }
    }
    None
}

/// First pid matching `pgrep -f <pattern>`, if any.
fn pgrep_first(pattern: &str) -> Option<i32> {
    let out = Command::new("pgrep")
        .arg("-f")
        .arg(pattern)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .and_then(|l| l.trim().parse().ok())
}

/// Remove entries whose child has exited (zombies get reaped by try_wait).
fn reap_dead(map: &mut HashMap<String, Child>) {
    map.retain(|_id, child| match child.try_wait() {
        Ok(None) => true, // still running
        _ => false,       // exited, reaped, or ECHILD
    });
}

/// Starts `command + args` via `sh -c` in `workdir` with merged env.
/// Re-launching a running app is a no-op.
#[tauri::command]
fn launch_app(state: tauri::State<'_, ProcessRunner>, app_id: String) -> Result<(), String> {
    let app = list_apps()?
        .into_iter()
        .find(|a| a.id == app_id)
        .ok_or_else(|| format!("No app with id \"{app_id}\""))?;
    state.launch(&app)
}

/// SIGTERMs the app's process group (SIGKILL after 5 s if needed).
#[tauri::command]
fn stop_app(state: tauri::State<'_, ProcessRunner>, app_id: String) -> Result<(), String> {
    state.stop(&app_id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufRead;
    use std::sync::Mutex;

    // add_app reads HOME; tests must not run in parallel against it.
    static HOME_LOCK: Mutex<()> = Mutex::new(());

    fn with_home(home: &Path, f: impl FnOnce()) {
        let _guard = HOME_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let old = std::env::var("HOME").ok();
        unsafe { std::env::set_var("HOME", home) };
        f();
        match old {
            Some(v) => unsafe { std::env::set_var("HOME", v) },
            None => unsafe { std::env::remove_var("HOME") },
        }
    }

    fn temp_home(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("apphub-test-{}-{name}", std::process::id()))
    }

    #[test]
    fn slugify_basics() {
        assert_eq!(slugify("piya-web"), "piya-web");
        assert_eq!(slugify("Piya  Web"), "piya-web");
        assert_eq!(slugify("  My App!  "), "my-app");
        assert_eq!(slugify("???"), "app");
    }

    #[test]
    fn add_app_validates_required_fields() {
        let home = temp_home("validate");
        let wd = home.join("wd");
        let _ = fs::remove_dir_all(&home);
        with_home(&home, || {
            fs::create_dir_all(&wd).unwrap();
            let base = NewApp {
                name: "test".into(),
                command: "echo hi".into(),
                workdir: wd.to_str().unwrap().into(),
                description: String::new(),
                url: String::new(),
                screenshots: Vec::new(),
            };
            assert!(NewApp {
                name: "  ".into(),
                ..base.clone()
            }
            .is_err_and_contains("Name"));
            assert!(NewApp {
                command: "".into(),
                ..base.clone()
            }
            .is_err_and_contains("Command"));
            assert!(NewApp {
                workdir: "".into(),
                ..base.clone()
            }
            .is_err_and_contains("Workdir"));
            assert!(NewApp {
                workdir: home.join("nope").to_str().unwrap().into(),
                ..base.clone()
            }
            .is_err_and_contains("does not exist"));
        });
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn add_app_persists_and_rejects_duplicates() {
        let home = temp_home("persist");
        let wd = home.join("wd");
        let _ = fs::remove_dir_all(&home);
        with_home(&home, || {
            fs::create_dir_all(&wd).unwrap();
            let app = NewApp {
                name: "My App".into(),
                command: "echo hi".into(),
                workdir: wd.to_str().unwrap().into(),
                description: "desc".into(),
                url: String::new(),
                screenshots: Vec::new(),
            };
            let created = app.run().unwrap();
            assert_eq!(created.id, "my-app");

            // apps.json exists with the entry.
            let saved: Vec<App> =
                serde_json::from_str(&fs::read_to_string(apps_path().unwrap()).unwrap()).unwrap();
            assert_eq!(saved.len(), 1);
            assert_eq!(saved[0].id, "my-app");

            // Duplicate name (case-insensitive) rejected.
            let dup = NewApp {
                name: "my app".into(),
                ..app.clone()
            };
            assert!(dup.is_err_and_contains("already exists"));

            // Second, differently-named app appends (atomic rewrite keeps both).
            let second = NewApp {
                name: "other".into(),
                ..app.clone()
            };
            second.run().unwrap();
            let saved: Vec<App> =
                serde_json::from_str(&fs::read_to_string(apps_path().unwrap()).unwrap()).unwrap();
            assert_eq!(saved.len(), 2);
        });
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn add_app_copies_screenshots() {
        let home = temp_home("shots");
        let wd = home.join("wd");
        let _ = fs::remove_dir_all(&home);
        with_home(&home, || {
            fs::create_dir_all(&wd).unwrap();
            let src = home.join("pick.png");
            fs::write(&src, b"png-bytes").unwrap();

            let app = NewApp {
                name: "shot app".into(),
                command: "echo hi".into(),
                workdir: wd.to_str().unwrap().into(),
                description: String::new(),
                url: String::new(),
                screenshots: vec![src.to_str().unwrap().into()],
            };
            let created = app.run().unwrap();
            assert_eq!(created.screenshots, vec!["shots/shot-app/pick.png"]);
            let copied = home.join(".apphub/shots/shot-app/pick.png");
            assert_eq!(fs::read(&copied).unwrap(), b"png-bytes");
        });
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn update_app_persists_and_validates() {
        let home = temp_home("update");
        let wd = home.join("wd");
        let _ = fs::remove_dir_all(&home);
        with_home(&home, || {
            fs::create_dir_all(&wd).unwrap();
            let base = NewApp {
                name: "upd".into(),
                command: "echo a".into(),
                workdir: wd.to_str().unwrap().into(),
                description: String::new(),
                url: String::new(),
                screenshots: Vec::new(),
            };
            let created = base.run().unwrap();

            let upd = |command: &str, workdir: &str| UpdateApp {
                id: created.id.clone(),
                command: command.into(),
                workdir: workdir.into(),
                args: vec!["x".into()],
                env: BTreeMap::from([("K".into(), "V".into())]),
                url: String::new(),
                screenshots: Vec::new(),
            };

            // Non-existent workdir is rejected.
            assert!(upd(
                "echo b",
                home.join("nope").to_str().unwrap()
            )
            .is_err_and_contains("does not exist"));
            // Empty command is rejected.
            assert!(upd("", wd.to_str().unwrap()).is_err_and_contains("Command"));
            // Unknown id is rejected.
            assert!(UpdateApp {
                id: "ghost".into(),
                ..upd("echo b", wd.to_str().unwrap())
            }
            .is_err_and_contains("No app"));

            // Valid update persists; name and id stay unchanged.
            let updated = upd("echo b", wd.to_str().unwrap()).run_update().unwrap();
            assert_eq!(updated.id, created.id);
            assert_eq!(updated.name, "upd");
            assert_eq!(updated.command, "echo b");
            assert_eq!(updated.args, vec!["x".to_string()]);
            assert_eq!(updated.env.get("K"), Some(&"V".to_string()));
            let saved: Vec<App> =
                serde_json::from_str(&fs::read_to_string(apps_path().unwrap()).unwrap()).unwrap();
            assert_eq!(saved.len(), 1);
            assert_eq!(saved[0].command, "echo b");
            assert_eq!(saved[0].args, vec!["x".to_string()]);
        });
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn update_app_updates_screenshots() {
        let home = temp_home("update-shots");
        let wd = home.join("wd");
        let _ = fs::remove_dir_all(&home);
        with_home(&home, || {
            fs::create_dir_all(&wd).unwrap();
            let keep = home.join("keep.png");
            let drop = home.join("drop.png");
            let add = home.join("add.png");
            fs::write(&keep, b"keep").unwrap();
            fs::write(&drop, b"drop").unwrap();
            fs::write(&add, b"add").unwrap();

            let created = NewApp {
                name: "shot-upd".into(),
                command: "echo hi".into(),
                workdir: wd.to_str().unwrap().into(),
                description: String::new(),
                url: String::new(),
                screenshots: vec![
                    keep.to_str().unwrap().into(),
                    drop.to_str().unwrap().into(),
                ],
            }
            .run()
            .unwrap();

            // Keep keep.png, drop drop.png, add add.png.
            let upd = UpdateApp {
                id: created.id.clone(),
                command: "echo hi".into(),
                workdir: wd.to_str().unwrap().into(),
                args: Vec::new(),
                env: BTreeMap::new(),
                url: String::new(),
                screenshots: vec![
                    keep.to_str().unwrap().into(),
                    add.to_str().unwrap().into(),
                ],
            };
            let updated = upd.run_update().unwrap();
            assert_eq!(
                updated.screenshots,
                vec!["shots/shot-upd/keep.png", "shots/shot-upd/add.png"]
            );
            let shots = home.join(".apphub/shots/shot-upd");
            assert!(shots.join("keep.png").exists());
            assert!(shots.join("add.png").exists());
            assert!(!shots.join("drop.png").exists());
        });
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn remove_app_removes_entry_and_stops_running() {
        let home = temp_home("remove");
        let wd = home.join("wd");
        let _ = fs::remove_dir_all(&home);
        with_home(&home, || {
            fs::create_dir_all(&wd).unwrap();
            let created = NewApp {
                name: "gone".into(),
                command: "sleep 30".into(),
                workdir: wd.to_str().unwrap().into(),
                description: String::new(),
                url: String::new(),
                screenshots: Vec::new(),
            }
            .run()
            .unwrap();

            let runner = ProcessRunner::new();
            runner.launch(&created).unwrap();
            assert_eq!(runner.running(), vec![created.id.clone()]);

            remove_app_inner(&runner, &created.id).unwrap();
            assert!(list_apps().unwrap().is_empty());
            // The running app is stopped before removal completes.
            wait_until_empty(&runner);

            // Unknown id is rejected.
            assert!(remove_app_inner(&runner, "ghost").unwrap_err().contains("No app"));
        });
        let _ = fs::remove_dir_all(&home);
    }

    fn test_app(command: &str) -> App {
        App {
            id: "t".into(),
            name: "t".into(),
            description: String::new(),
            command: command.into(),
            workdir: "/".into(),
            url: String::new(),
            args: Vec::new(),
            env: BTreeMap::new(),
            screenshots: Vec::new(),
        }
    }

    fn wait_until_empty(runner: &ProcessRunner) {
        for _ in 0..100 {
            if runner.running().is_empty() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        panic!("app did not stop in time");
    }

    // launch/stop run the adoption pass against $HOME/.apphub/apps.json,
    // so process tests get a temp HOME with no apps (hermetic).
    fn with_empty_home(name: &str, f: impl FnOnce()) {
        let home = temp_home(name);
        let _ = fs::remove_dir_all(&home);
        with_home(&home, f);
        let _ = fs::remove_dir_all(&home);
    }

    /// Poll until `child` has exited AND been reaped. (A killed-but-unreaped
    /// child is a zombie, which `kill(pid, 0)` still reports as alive.)
    fn wait_reaped(child: &mut Child) {
        for _ in 0..50 {
            if child.try_wait().unwrap().is_some() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        panic!("child {} did not die in time", child.id());
    }

    #[test]
    fn launch_runs_tracks_and_noop_on_relaunch() {
        with_empty_home("launch", || {
            let runner = ProcessRunner::new();
            let app = test_app("sleep 30");
            runner.launch(&app).unwrap();
            assert_eq!(runner.running(), vec!["t"]);

            // Re-launch while running = no-op (still exactly one child).
            runner.launch(&app).unwrap();
            assert_eq!(runner.running(), vec!["t"]);
            assert_eq!(runner.children.lock().unwrap().len(), 1);

            runner.stop("t");
            wait_until_empty(&runner);
        });
    }

    #[test]
    fn stop_kills_whole_process_group() {
        with_empty_home("group-kill", || {
            let runner = ProcessRunner::new();
            // Outer sh (setsid) → inner sh → two sleep children in the group.
            let app = test_app("sh -c 'sleep 30 & sleep 30 & wait'");
            runner.launch(&app).unwrap();
            let pgid = runner.pgid("t").unwrap();
            assert_eq!(runner.running(), vec!["t"]);

            runner.stop("t");
            wait_until_empty(&runner);

            // The whole group must be gone (no orphaned sleeps).
            let res = unsafe { libc::kill(-pgid, 0) };
            assert_eq!(res, -1);
            assert_eq!(
                std::io::Error::last_os_error().raw_os_error(),
                Some(libc::ESRCH)
            );
        });
    }

    #[test]
    fn externally_killed_app_clears_from_running() {
        with_empty_home("ext-kill", || {
            let runner = ProcessRunner::new();
            let app = test_app("sleep 30");
            runner.launch(&app).unwrap();
            let pid = runner.pgid("t").unwrap();

            // Kill it from outside (no Stop click).
            kill(Pid::from_raw(pid), Signal::SIGKILL).unwrap();
            // Next liveness check reaps it and drops it from the running set.
            wait_until_empty(&runner);
        });
    }

    #[test]
    fn launch_args_and_env_are_passed() {
        with_empty_home("args-env", || {
            // `args` are appended to the shell command line, so a script
            // file receives them as positional parameters ($1).
            let runner = ProcessRunner::new();
            let dir = temp_home("args-env");
            let _ = fs::create_dir_all(&dir);
            let out = dir.join("out.txt");
            let script = dir.join("run.sh");
            fs::write(&script, format!("printf \"%s %s\" \"$FOO\" \"$1\" > {}\n", out.display()))
                .unwrap();
            let _ = fs::remove_file(&out);
            let mut app = test_app(&format!("sh {}", script.display()));
            app.args = vec!["bar".into()];
            app.env = BTreeMap::from([("FOO".into(), "baz".into())]);
            runner.launch(&app).unwrap();

            // Poll until the child has written the file.
            for _ in 0..50 {
                if fs::read_to_string(&out).is_ok() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            assert_eq!(fs::read_to_string(&out).unwrap(), "baz bar");

            runner.stop("t");
            wait_until_empty(&runner);
            let _ = fs::remove_file(&out);
        });
    }

    // --- Task 7: adopting externally-running apps ---

    /// App entry for the adoption tests (id `ext`, command `sleep 45`).
    fn ext_app(id: &str) -> App {
        App {
            id: id.into(),
            name: id.into(),
            description: String::new(),
            command: "sleep".into(),
            workdir: "/".into(),
            url: String::new(),
            args: vec!["45".into()],
            env: BTreeMap::new(),
            screenshots: Vec::new(),
        }
    }

    fn write_apps(apps: &[App]) {
        save_apps(apps).unwrap();
    }

    #[test]
    fn adopts_outside_process_via_command_match() {
        let home = temp_home("adopt-cmd");
        let _ = fs::remove_dir_all(&home);
        with_home(&home, || {
            let app = ext_app("ext-sleep");
            write_apps(&[app.clone()]);

            // Start OUTSIDE the runner.
            let mut child = Command::new("sleep").arg("45").spawn().unwrap();
            let ext_pid = child.id() as i32;

            let runner = ProcessRunner::new();
            runner.detect();
            assert_eq!(runner.running(), vec!["ext-sleep"]);
            assert_eq!(
                runner.adopted.lock().unwrap().get("ext-sleep"),
                Some(&ext_pid)
            );

            runner.stop("ext-sleep");
            wait_reaped(&mut child);
            assert!(runner.running().is_empty());
        });
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn adopts_via_port_detection_and_drops_dead_listener() {
        let home = temp_home("adopt-port");
        let _ = fs::remove_dir_all(&home);
        with_home(&home, || {
            // A child process listens on a free port (it prints the port,
            // then keeps the socket open).
            let script = r#"
import socket, time
s = socket.socket()
s.bind(("127.0.0.1", 0))
s.listen()
print(s.getsockname()[1], flush=True)
time.sleep(60)
"#;
            let mut child = Command::new("python3")
                .arg("-c")
                .arg(script)
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let out = child.stdout.take().unwrap();
            let mut line = String::new();
            std::io::BufReader::new(out).read_line(&mut line).unwrap();
            let port: u16 = line.trim().parse().unwrap();

            let app = App {
                id: "port-app".into(),
                name: "port-app".into(),
                description: String::new(),
                command: "echo never-matches".into(), // port check wins
                workdir: "/".into(),
                url: format!("http://127.0.0.1:{port}"),
                args: Vec::new(),
                env: BTreeMap::new(),
                screenshots: Vec::new(),
            };
            write_apps(&[app.clone()]);

            let runner = ProcessRunner::new();
            runner.detect();
            assert_eq!(
                runner.adopted.lock().unwrap().get("port-app"),
                Some(&(child.id() as i32))
            );
            assert_eq!(runner.running(), vec!["port-app"]);

            // Listener dies → the next detection pass drops it.
            child.kill().unwrap();
            let _ = child.wait();
            runner.detect();
            assert!(runner.adopted.lock().unwrap().is_empty());
            assert!(runner.running().is_empty());
        });
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn stop_adopted_signals_pid_not_group() {
        with_empty_home("adopt-stop", || {
            // Two sleeps in the SAME process group (this test process's).
            let mut a = Command::new("sleep").arg("45").spawn().unwrap();
            let mut b = Command::new("sleep").arg("45").spawn().unwrap();
            let a_pid = a.id() as i32;
            let b_pid = b.id() as i32;
            let pgid_a = unsafe { libc::getpgid(a_pid) };
            let pgid_b = unsafe { libc::getpgid(b_pid) };
            assert_eq!(pgid_a, pgid_b, "siblings must share a group");

            let runner = ProcessRunner::new();
            runner.adopted.lock().unwrap().insert("ext".to_string(), a_pid);
            runner.stop("ext");

            wait_reaped(&mut a);
            // A group kill would have taken the sibling down too.
            assert!(ProcessRunner::pid_alive(b_pid), "sibling must survive");
            kill(Pid::from_raw(b_pid), Signal::SIGKILL).unwrap();
            let _ = a.wait();
            let _ = b.wait();
        });
    }

    #[test]
    fn launch_adopted_is_noop() {
        let home = temp_home("adopt-launch");
        let _ = fs::remove_dir_all(&home);
        with_home(&home, || {
            let app = ext_app("noop-app");
            write_apps(&[app.clone()]);

            let mut child = Command::new("sleep").arg("45").spawn().unwrap();
            let ext_pid = child.id() as i32;

            let runner = ProcessRunner::new();
            runner.detect();
            assert_eq!(runner.running(), vec!["noop-app"]);

            // Launching an adopted app is a no-op: no child, same pid.
            runner.launch(&app).unwrap();
            assert_eq!(runner.children.lock().unwrap().len(), 0);
            assert_eq!(
                runner.adopted.lock().unwrap().get("noop-app"),
                Some(&ext_pid)
            );

            runner.stop("noop-app");
            wait_reaped(&mut child);
            assert!(runner.running().is_empty());
        });
        let _ = fs::remove_dir_all(&home);
    }

    trait RunNewApp {
        fn run(&self) -> Result<App, String>;
        fn is_err_and_contains(&self, needle: &str) -> bool;
    }

    impl RunNewApp for NewApp {
        fn run(&self) -> Result<App, String> {
            // Mirror the Tauri command wrapper (serde round-trip not needed in tests).
            add_app_inner(self)
        }
        fn is_err_and_contains(&self, needle: &str) -> bool {
            match self.run() {
                Err(e) => e.contains(needle),
                Ok(_) => false,
            }
        }
    }

    trait RunUpdateApp {
        fn run_update(&self) -> Result<App, String>;
        fn is_err_and_contains(&self, needle: &str) -> bool;
    }

    impl RunUpdateApp for UpdateApp {
        fn run_update(&self) -> Result<App, String> {
            update_app_inner(self)
        }
        fn is_err_and_contains(&self, needle: &str) -> bool {
            match self.run_update() {
                Err(e) => e.contains(needle),
                Ok(_) => false,
            }
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(ProcessRunner::new())
        .setup(|app| {
            // Every 2 s: reap dead children, emit the running set.
            let runner = app.state::<ProcessRunner>().inner().clone();
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let mut ticker = tokio::time::interval(Duration::from_secs(2));
                loop {
                    ticker.tick().await;
                    runner.detect();
                    let running = runner.running();
                    let _ = handle.emit("app-status", &running);
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
        list_apps, add_app, update_app, remove_app, launch_app, stop_app, get_shots_dir, open_url
    ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

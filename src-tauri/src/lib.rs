// NEONWORKSPACE — neon workspace manager. Part of NeonTools.
// SPDX-License-Identifier: GPL-3.0-or-later

mod neondock;
pub mod cli;
mod fsops;
mod gitinfo;
mod registry;
mod templates;

use notify::{RecursiveMode, Watcher};
use parking_lot::Mutex;
use registry::{Registry, Settings, Workspace};
use serde::Serialize;
use std::collections::HashSet;
use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

struct State {
    reg: Registry,
    watched: HashSet<String>,
    dir_watcher: Option<notify::RecommendedWatcher>,
}

fn st() -> &'static Mutex<State> {
    static S: OnceLock<Mutex<State>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(State { reg: registry::load(), watched: HashSet::new(), dir_watcher: None }))
}

#[allow(unused_variables, dead_code)]
fn quiet(c: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

fn allow_asset_dir(app: &AppHandle, p: &str) {
    let _ = app.asset_protocol_scope().allow_directory(p, true);
}

fn emit_registry(app: &AppHandle) {
    let r = st().lock().reg.clone();
    let _ = app.emit("registry", r);
}

fn save(app: &AppHandle) -> Result<(), String> {
    let r = st().lock().reg.clone();
    registry::save(&r)?;
    emit_registry(app);
    Ok(())
}

// ───────────────────────── registry commands ─────────────────────────

#[derive(Serialize)]
struct Boot {
    registry: Registry,
    kinds: Vec<templates::Kind>,
    exe: String,
    data_dir: String,
}

#[tauri::command(async)]
fn boot() -> Boot {
    Boot {
        registry: st().lock().reg.clone(),
        kinds: templates::kinds(),
        exe: std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
        data_dir: registry::dir().to_string_lossy().to_string(),
    }
}

#[tauri::command(async)]
fn add_workspace(app: AppHandle, path: String, name: Option<String>) -> Result<Workspace, String> {
    let (w, _) = st().lock().reg.add(&path, name.as_deref(), &[], "app")?;
    allow_asset_dir(&app, &w.path);
    save(&app)?;
    Ok(w)
}

#[tauri::command(async)]
fn remove_workspace(app: AppHandle, id: String) -> Result<(), String> {
    st().lock().reg.remove(&id);
    save(&app)
}

#[tauri::command(async)]
fn update_workspace(app: AppHandle, ws: Workspace) -> Result<(), String> {
    {
        let mut g = st().lock();
        if let Some(w) = g.reg.workspaces.iter_mut().find(|w| w.id == ws.id) {
            w.name = ws.name;
            w.tags = ws.tags;
            w.pinned = ws.pinned;
        }
    }
    save(&app)
}

#[tauri::command(async)]
fn save_settings(app: AppHandle, settings: Settings) -> Result<(), String> {
    let auto = settings.autostart;
    st().lock().reg.settings = settings;
    if std::env::var_os("NEONWS_NO_AUTOSTART").is_none() {
        let al = app.autolaunch();
        let cur = al.is_enabled().unwrap_or(false);
        if auto != cur {
            let _ = if auto { al.enable() } else { al.disable() };
        }
    }
    save(&app)
}

#[derive(Serialize)]
struct Info {
    detection: templates::Detection,
    git: Option<gitinfo::GitInfo>,
}

#[tauri::command(async)]
fn workspace_info(path: String) -> Info {
    Info { detection: templates::detect(Path::new(&path)), git: gitinfo::info(&path) }
}

#[tauri::command(async)]
fn workspace_size(path: String, noise: Vec<String>) -> fsops::Size {
    fsops::dir_size(&path, &noise)
}

// ───────────────────────── file commands ─────────────────────────

#[tauri::command(async)]
fn list_dir(path: String, show_hidden: bool, noise: Vec<String>) -> Result<Vec<fsops::Entry>, String> {
    fsops::list(&path, show_hidden, &noise)
}
#[tauri::command(async)]
fn make_dir(parent: String, name: String) -> Result<String, String> {
    fsops::mkdir(&parent, &name)
}
#[tauri::command(async)]
fn make_file(parent: String, name: String) -> Result<String, String> {
    fsops::mkfile(&parent, &name)
}
#[tauri::command(async)]
fn rename_path(path: String, name: String) -> Result<String, String> {
    fsops::rename(&path, &name)
}
#[tauri::command(async)]
fn copy_paths(paths: Vec<String>, dest: String) -> Result<Vec<String>, String> {
    paths.iter().map(|p| fsops::copy_into(p, &dest)).collect()
}
#[tauri::command(async)]
fn move_paths(paths: Vec<String>, dest: String) -> Result<Vec<String>, String> {
    paths.iter().map(|p| fsops::move_into(p, &dest)).collect()
}
#[tauri::command(async)]
fn trash_paths(paths: Vec<String>) -> Result<(), String> {
    fsops::to_trash(&paths)
}
#[tauri::command(async)]
fn read_text(path: String) -> Result<fsops::TextFile, String> {
    fsops::read_text(&path)
}
#[tauri::command(async)]
fn write_text(path: String, text: String, crlf: bool) -> Result<(), String> {
    fsops::write_text(&path, &text, crlf)
}

/// Watch these folders (non-recursive) and emit "dir-changed" when their contents change.
#[tauri::command(async)]
fn watch_dirs(app: AppHandle, paths: Vec<String>) {
    let want: HashSet<String> = paths.into_iter().collect();
    let mut g = st().lock();
    if g.dir_watcher.is_none() {
        let app2 = app.clone();
        let w = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            let Ok(ev) = res else { return };
            if matches!(ev.kind, notify::EventKind::Access(_)) {
                return;
            }
            let dirs: HashSet<String> = ev.paths.iter().filter_map(|p| p.parent().map(|d| d.to_string_lossy().to_string())).collect();
            for d in dirs {
                let _ = app2.emit("dir-changed", d);
            }
        });
        g.dir_watcher = w.ok();
    }
    let current: Vec<String> = g.watched.iter().cloned().collect();
    let Some(w) = g.dir_watcher.as_mut() else { return };
    for p in &current {
        if !want.contains(p) {
            let _ = w.unwatch(Path::new(p));
        }
    }
    for p in &want {
        if !current.contains(p) {
            let _ = w.watch(Path::new(p), RecursiveMode::NonRecursive);
        }
    }
    g.watched = want;
}

// ───────────────────────── open with… ─────────────────────────

#[tauri::command(async)]
fn open_default(path: String) -> Result<(), String> {
    #[cfg(windows)]
    let r = quiet(Command::new("cmd").args(["/C", "start", "", &path])).spawn();
    #[cfg(target_os = "macos")]
    let r = Command::new("open").arg(&path).spawn();
    r.map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn reveal(path: String) -> Result<(), String> {
    #[cfg(windows)]
    let r = if Path::new(&path).is_dir() {
        Command::new("explorer").arg(&path).spawn()
    } else {
        Command::new("explorer").arg(format!("/select,{path}")).spawn()
    };
    #[cfg(target_os = "macos")]
    let r = Command::new("open").args(["-R", &path]).spawn();
    r.map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn open_vscode(path: String) -> Result<(), String> {
    let cmd = st().lock().reg.settings.vscode_cmd.clone();
    #[cfg(windows)]
    let r = quiet(Command::new("cmd").args(["/C", &cmd, &path])).spawn();
    #[cfg(target_os = "macos")]
    let r = Command::new(&cmd).arg(&path).spawn().or_else(|_| Command::new("open").args(["-a", "Visual Studio Code", &path]).spawn());
    r.map(|_| ()).map_err(|e| format!("couldn't start VS Code ({cmd}): {e}"))
}

/// Open a terminal in `dir`, optionally running `cmd` (the terminal stays open afterwards).
#[tauri::command(async)]
fn open_terminal(dir: String, cmd: Option<String>) -> Result<(), String> {
    #[cfg(windows)]
    {
        let has_wt = quiet(Command::new("where").arg("wt")).output().map(|o| o.status.success()).unwrap_or(false);
        let r = if has_wt {
            let mut c = Command::new("wt");
            c.args(["-d", &dir]);
            if let Some(cm) = &cmd {
                c.args(["cmd", "/K", cm]);
            }
            c.spawn()
        } else {
            let line = match &cmd {
                Some(cm) => format!("cd /d \"{dir}\" && {cm}"),
                None => format!("cd /d \"{dir}\""),
            };
            quiet(Command::new("cmd").args(["/C", "start", "cmd", "/K", &line])).spawn()
        };
        r.map(|_| ()).map_err(|e| e.to_string())
    }
    #[cfg(target_os = "macos")]
    {
        let script = match cmd {
            Some(cm) => format!("tell application \"Terminal\" to do script \"cd '{dir}'; {cm}\""),
            None => format!("tell application \"Terminal\" to do script \"cd '{dir}'\""),
        };
        Command::new("osascript").args(["-e", &script, "-e", "tell application \"Terminal\" to activate"]).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
}

#[tauri::command(async)]
fn run_program(target: String, args: Vec<String>) -> Result<(), String> {
    Command::new(&target).args(&args).spawn().map(|_| ()).map_err(|e| e.to_string())
}

// ───────────────────────── CLI install ─────────────────────────

#[derive(Serialize)]
struct CliInfo {
    exe: String,
    shim: String,
    on_path: bool,
    mcp_add: String,
    snippet: String,
}

fn shim_dir() -> std::path::PathBuf {
    #[cfg(windows)]
    {
        dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("NeonWorkspace").join("bin")
    }
    #[cfg(not(windows))]
    {
        dirs::home_dir().unwrap_or_default().join(".local").join("bin")
    }
}

#[tauri::command(async)]
fn cli_info() -> CliInfo {
    let exe = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
    let shim = shim_dir().join(if cfg!(windows) { "neonws.cmd" } else { "neonws" });
    CliInfo {
        mcp_add: format!("claude mcp add neonworkspace -- \"{exe}\" mcp"),
        snippet: "## Workspaces\nWhen I ask you to add, track or remember a project/workspace folder, add it to NeonWorkspace:\n- MCP: use the `neonworkspace` server's `add_workspace` tool, or\n- shell: `neonws add \"<absolute path>\" --name \"<name>\"`\nUse `neonws list` to see what's already there.\n".into(),
        on_path: shim.exists(),
        shim: shim.to_string_lossy().to_string(),
        exe,
    }
}

/// Writes a `neonws` shim and adds its folder to the user's PATH (Windows: user environment).
#[tauri::command(async)]
fn install_cli() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = shim_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    {
        std::fs::write(dir.join("neonws.cmd"), format!("@echo off\r\n\"{}\" %*\r\n", exe.display())).map_err(|e| e.to_string())?;
        // append to the *user* PATH through .NET (keeps the value type, notifies Explorer)
        let d = dir.to_string_lossy().to_string();
        let ps = format!(
            "$d='{d}'; $p=[Environment]::GetEnvironmentVariable('Path','User'); if(-not $p){{$p=''}}; if(($p -split ';') -notcontains $d){{ [Environment]::SetEnvironmentVariable('Path', ($p.TrimEnd(';') + ';' + $d).TrimStart(';'), 'User') }}"
        );
        let o = quiet(Command::new("powershell").args(["-NoProfile", "-Command", &ps])).output().map_err(|e| e.to_string())?;
        if !o.status.success() {
            return Err(String::from_utf8_lossy(&o.stderr).to_string());
        }
        Ok(format!("Installed `neonws` in {d}. Open a new terminal to use it."))
    }
    #[cfg(not(windows))]
    {
        let p = dir.join("neonws");
        std::fs::write(&p, format!("#!/bin/sh\nexec \"{}\" \"$@\"\n", exe.display())).map_err(|e| e.to_string())?;
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755));
        Ok(format!("Installed `neonws` to {}. Make sure ~/.local/bin is on your PATH.", p.display()))
    }
}

// ───────────────────────── app ─────────────────────────

fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// Watch the registry folder: CLI / MCP edits and "open" requests show up live.
fn watch_registry(app: AppHandle) {
    std::thread::spawn(move || {
        let (tx, rx) = std::sync::mpsc::channel();
        let Ok(mut w) = notify::recommended_watcher(tx) else { return };
        if w.watch(&registry::dir(), RecursiveMode::NonRecursive).is_err() {
            return;
        }
        let mut last_focus = 0i64;
        for res in rx {
            let Ok(ev) = res else { continue };
            let names: Vec<String> = ev.paths.iter().filter_map(|p| p.file_name().map(|n| n.to_string_lossy().to_string())).collect();
            if names.iter().any(|n| n == "registry.json") {
                std::thread::sleep(Duration::from_millis(60));
                let fresh = registry::load();
                let changed = {
                    let mut g = st().lock();
                    let ch = serde_json::to_string(&fresh.workspaces).ok() != serde_json::to_string(&g.reg.workspaces).ok();
                    g.reg.workspaces = fresh.workspaces;
                    ch
                };
                if changed {
                    for wsp in st().lock().reg.workspaces.clone() {
                        allow_asset_dir(&app, &wsp.path);
                    }
                    emit_registry(&app);
                }
            }
            if names.iter().any(|n| n == "focus.json") {
                std::thread::sleep(Duration::from_millis(40));
                if let Some(v) = std::fs::read_to_string(registry::dir().join("focus.json")).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) {
                    let at = v.get("at").and_then(|x| x.as_i64()).unwrap_or(0);
                    if at > last_focus {
                        last_focus = at;
                        let path = v.get("path").and_then(|x| x.as_str()).unwrap_or("").to_string();
                        let a = app.clone();
                        let _ = app.run_on_main_thread(move || show(&a));
                        let _ = app.emit("focus", path);
                    }
                }
            }
        }
    });
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open NeonWorkspace", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit_i = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &sep, &quit_i])?;
    let mut b = TrayIconBuilder::with_id("main")
        .tooltip("NEONWORKSPACE")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, ev| match ev.id().as_ref() {
            "open" => show(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                show(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        b = b.icon(icon.clone());
    }
    b.build(app)?;
    Ok(())
}

#[tauri::command(async)]
fn hide_window(app: AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
}

#[tauri::command(async)]
fn quit(app: AppHandle) {
    neondock::shutdown();
    app.exit(0);
}

/// Maximize button: fills the screen minus any docked Neon panels (NeonDock).
#[tauri::command(async)]
fn toggle_max(app: tauri::AppHandle) {
    use tauri::Manager;
    if let Some(w) = app.get_webview_window("main") {
        neondock::toggle_max(&w);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)))
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec!["--autostart"])))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            neondock::start(app.handle(), "neonworkspace", "main", neondock::Kind::Window, None, None);
            let h = app.handle().clone();
            for w in st().lock().reg.workspaces.clone() {
                allow_asset_dir(&h, &w.path);
            }
            let _ = build_tray(&h);
            let sc = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyW);
            let _ = h.global_shortcut().on_shortcut(sc, |app, _, ev| {
                if ev.state == ShortcutState::Pressed {
                    let a = app.clone();
                    std::thread::spawn(move || show(&a));
                }
            });
            watch_registry(h.clone());
            let started_by_os = std::env::args().any(|a| a == "--autostart");
            if let Some(w) = app.get_webview_window("main") {
                if !started_by_os {
                    let _ = w.show();
                }
            }
            if std::env::var("NEONWS_TEST").as_deref() == Ok("smoke") {
                smoke(h.clone());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            toggle_max,
            boot,
            add_workspace,
            remove_workspace,
            update_workspace,
            save_settings,
            workspace_info,
            workspace_size,
            list_dir,
            make_dir,
            make_file,
            rename_path,
            copy_paths,
            move_paths,
            trash_paths,
            read_text,
            write_text,
            watch_dirs,
            open_default,
            reveal,
            open_vscode,
            open_terminal,
            run_program,
            cli_info,
            install_cli,
            hide_window,
            quit
        ])
        .run(tauri::generate_context!())
        .expect("error while running NEONWORKSPACE");
}

/// Dev aid (`NEONWS_TEST=smoke`, with NEONWS_DATA=<temp> and NEONWS_SMOKE_DIR=<folder>): the CLI
/// adds a workspace while the app runs; the app must pick it up live, then surface it on "open".
fn smoke(app: AppHandle) {
    std::thread::spawn(move || {
        let ok = |n: &str, p: bool| println!("SMOKE {} {n}", if p { "PASS" } else { "FAIL" });
        std::thread::sleep(Duration::from_secs(3));
        println!("SMOKE stage empty");
        let target = std::env::var("NEONWS_SMOKE_DIR").unwrap_or_default();
        let exe = std::env::current_exe().unwrap();
        let out = Command::new(&exe).args(["add", &target, "--name", "Smoke project"]).output();
        ok("cli add exits 0", out.map(|o| o.status.success()).unwrap_or(false));
        std::thread::sleep(Duration::from_millis(1500));
        ok("app picked up cli add live", st().lock().reg.workspaces.iter().any(|w| w.name == "Smoke project"));
        let _ = cli::request_focus(&target);
        std::thread::sleep(Duration::from_millis(2500));
        println!("SMOKE stage loaded");
        std::thread::sleep(Duration::from_secs(4));
        println!("SMOKE stage panes");
        std::thread::sleep(Duration::from_secs(2));
        println!("SMOKE done");
        app.exit(0);
    });
}

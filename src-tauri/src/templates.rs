//! Workspace templates: detect what kind of workspace a folder is and describe how to view it.
//!
//! Each template has markers, a priority (more specific = higher), folders to pin for quick
//! access, "noise" folders (build output, caches) to dim or hide, facts pulled from project
//! files, and quick actions. Several templates can match: the highest priority is primary and
//! the rest become badges; their pins, noise, facts and actions are merged.

use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Kind {
    pub id: &'static str,
    pub name: &'static str,
    /// colour key used by the UI ("cyan" | "magenta" | "amber" | "green" | "violet" | "red" | "blue" | "grey")
    pub color: &'static str,
    /// icon key for the UI's SVG set
    pub icon: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct Fact {
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Action {
    pub label: String,
    /// "open" (default app) | "vscode" | "terminal" | "terminal_cmd" | "edit" (built-in editor) | "run" | "reveal"
    pub kind: String,
    pub target: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Detection {
    pub primary: Kind,
    pub badges: Vec<Kind>,
    /// relative paths that exist, in display order
    pub pinned: Vec<String>,
    /// folder names (matched anywhere in the tree) that are build output / caches
    pub noise: Vec<String>,
    pub facts: Vec<Fact>,
    pub actions: Vec<Action>,
}

struct Probe {
    root: PathBuf,
    names: Vec<String>, // root entry names, original case
}

impl Probe {
    fn new(root: &Path) -> Probe {
        let names = std::fs::read_dir(root)
            .map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect())
            .unwrap_or_default();
        Probe { root: root.to_path_buf(), names }
    }
    fn has(&self, rel: &str) -> bool {
        self.root.join(rel).exists()
    }
    fn dir(&self, rel: &str) -> bool {
        self.root.join(rel).is_dir()
    }
    /// first root entry with this extension
    fn ext(&self, ext: &str) -> Option<String> {
        let e = format!(".{}", ext.to_ascii_lowercase());
        self.names.iter().find(|n| n.to_ascii_lowercase().ends_with(&e)).cloned()
    }
    fn count_ext(&self, ext: &str) -> usize {
        let e = format!(".{}", ext.to_ascii_lowercase());
        self.names.iter().filter(|n| n.to_ascii_lowercase().ends_with(&e)).count()
    }
    fn read(&self, rel: &str) -> Option<String> {
        std::fs::read_to_string(self.root.join(rel)).ok()
    }
    fn p(&self, rel: &str) -> String {
        self.root.join(rel).to_string_lossy().to_string()
    }
}

/// Bounded walk: count files matching `pred` up to `max_depth`, skipping noise-ish folders.
fn count_files(dir: &Path, max_depth: usize, pred: &dyn Fn(&str) -> bool) -> usize {
    fn go(d: &Path, depth: usize, max: usize, pred: &dyn Fn(&str) -> bool, n: &mut usize) {
        if *n > 50_000 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                if depth < max && !matches!(name.as_str(), "node_modules" | ".git" | "Library" | "Temp" | "target" | ".venv" | "__pycache__") {
                    go(&e.path(), depth + 1, max, pred, n);
                }
            } else if pred(&name.to_ascii_lowercase()) {
                *n += 1;
            }
        }
    }
    let mut n = 0;
    go(dir, 0, max_depth, pred, &mut n);
    n
}

fn fact(l: &str, v: impl Into<String>) -> Fact {
    Fact { label: l.into(), value: v.into() }
}
fn act(label: &str, kind: &str, target: impl Into<String>) -> Action {
    Action { label: label.into(), kind: kind.into(), target: target.into(), args: vec![] }
}

struct Template {
    kind: Kind,
    priority: u8,
    matches: fn(&Probe) -> bool,
    pinned: &'static [&'static str],
    noise: &'static [&'static str],
    extra: fn(&Probe, &mut Vec<Fact>, &mut Vec<Action>),
}

macro_rules! k {
    ($id:expr, $name:expr, $color:expr, $icon:expr) => {
        Kind { id: $id, name: $name, color: $color, icon: $icon }
    };
}

fn none(_: &Probe, _: &mut Vec<Fact>, _: &mut Vec<Action>) {}

// ───────────────────────── per-template facts / actions ─────────────────────────

fn unity_extra(p: &Probe, f: &mut Vec<Fact>, a: &mut Vec<Action>) {
    let ver = p
        .read("ProjectSettings/ProjectVersion.txt")
        .and_then(|t| t.lines().find_map(|l| l.strip_prefix("m_EditorVersion:").map(|v| v.trim().to_string())));
    if let Some(v) = &ver {
        f.push(fact("Unity", v.clone()));
        // Unity Hub's default install location
        let exe = if cfg!(windows) {
            format!(r"C:\Program Files\Unity\Hub\Editor\{v}\Editor\Unity.exe")
        } else {
            format!("/Applications/Unity/Hub/Editor/{v}/Unity.app/Contents/MacOS/Unity")
        };
        if Path::new(&exe).exists() {
            a.push(Action { label: format!("Open in Unity {v}"), kind: "run".into(), target: exe, args: vec!["-projectPath".into(), p.root.to_string_lossy().to_string()] });
        }
    }
    if let Some(m) = p.read("Packages/manifest.json").and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) {
        if let Some(d) = m.get("dependencies").and_then(|d| d.as_object()) {
            f.push(fact("Packages", d.len().to_string()));
        }
    }
    let scenes = count_files(&p.root.join("Assets"), 6, &|n| n.ends_with(".unity"));
    f.push(fact("Scenes", scenes.to_string()));
    if let Some(sln) = p.ext("sln") {
        a.push(act("Open solution", "open", p.p(&sln)));
    }
}

fn unreal_extra(p: &Probe, f: &mut Vec<Fact>, a: &mut Vec<Action>) {
    if let Some(up) = p.ext("uproject") {
        if let Some(v) = p.read(&up).and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) {
            if let Some(e) = v.get("EngineAssociation").and_then(|e| e.as_str()) {
                f.push(fact("Engine", format!("Unreal {e}")));
            }
            if let Some(m) = v.get("Modules").and_then(|m| m.as_array()) {
                f.push(fact("Modules", m.len().to_string()));
            }
        }
        a.push(act("Open .uproject", "open", p.p(&up)));
    }
}

fn godot_extra(p: &Probe, f: &mut Vec<Fact>, a: &mut Vec<Action>) {
    if let Some(t) = p.read("project.godot") {
        for l in t.lines() {
            if let Some(v) = l.strip_prefix("config/name=") {
                f.push(fact("Game", v.trim_matches('"')));
            }
            if let Some(v) = l.strip_prefix("config/features=") {
                if let Some(ver) = v.split('"').nth(1) {
                    f.push(fact("Godot", ver));
                }
            }
        }
        a.push(act("Open project.godot", "open", p.p("project.godot")));
    }
}

fn comfy_extra(p: &Probe, f: &mut Vec<Fact>, a: &mut Vec<Action>) {
    let nodes = std::fs::read_dir(p.root.join("custom_nodes")).map(|r| r.flatten().filter(|e| e.path().is_dir() && !e.file_name().to_string_lossy().starts_with("__")).count()).unwrap_or(0);
    f.push(fact("Custom nodes", nodes.to_string()));
    let models = count_files(&p.root.join("models"), 3, &|n| [".safetensors", ".ckpt", ".pt", ".pth", ".gguf", ".bin"].iter().any(|e| n.ends_with(e)));
    f.push(fact("Models", models.to_string()));
    if p.dir("output") {
        a.push(act("Open output", "reveal", p.p("output")));
    }
}

fn ai_extra(p: &Probe, f: &mut Vec<Fact>, a: &mut Vec<Action>) {
    let agents: Vec<&str> = [("CLAUDE.md", "Claude"), ("AGENTS.md", "Agents"), ("GEMINI.md", "Gemini"), (".cursor", "Cursor"), (".codex", "Codex"), (".github/copilot-instructions.md", "Copilot")]
        .iter()
        .filter(|(m, _)| p.has(m))
        .map(|(_, n)| *n)
        .collect();
    if !agents.is_empty() {
        f.push(fact("Agents", agents.join(" · ")));
    }
    let skills = std::fs::read_dir(p.root.join(".claude/skills")).map(|r| r.flatten().count()).unwrap_or(0);
    if skills > 0 {
        f.push(fact("Skills", skills.to_string()));
    }
    if let Some(v) = p.read(".mcp.json").and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) {
        if let Some(s) = v.get("mcpServers").and_then(|s| s.as_object()) {
            f.push(fact("MCP servers", s.len().to_string()));
        }
    }
    for file in ["CLAUDE.md", "AGENTS.md", "GEMINI.md"] {
        if p.has(file) {
            a.push(act(&format!("Edit {file}"), "edit", p.p(file)));
        }
    }
}

fn ml_extra(p: &Probe, f: &mut Vec<Fact>, _a: &mut Vec<Action>) {
    f.push(fact("Notebooks", count_files(&p.root, 3, &|n| n.ends_with(".ipynb")).to_string()));
}

fn node_extra(p: &Probe, f: &mut Vec<Fact>, a: &mut Vec<Action>) {
    let Some(v) = p.read("package.json").and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) else { return };
    let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("");
    let ver = v.get("version").and_then(|x| x.as_str()).unwrap_or("");
    if !name.is_empty() {
        f.push(fact("Package", if ver.is_empty() { name.to_string() } else { format!("{name}@{ver}") }));
    }
    let deps: Vec<String> = ["dependencies", "devDependencies"]
        .iter()
        .filter_map(|k| v.get(k).and_then(|d| d.as_object()))
        .flat_map(|o| o.keys().cloned())
        .collect();
    let fw = [("next", "Next.js"), ("@sveltejs/kit", "SvelteKit"), ("svelte", "Svelte"), ("vue", "Vue"), ("react", "React"), ("electron", "Electron"), ("@tauri-apps/cli", "Tauri"), ("vite", "Vite"), ("express", "Express")]
        .iter()
        .filter(|(d, _)| deps.iter().any(|x| x == d))
        .map(|(_, n)| *n)
        .collect::<Vec<_>>();
    if !fw.is_empty() {
        f.push(fact("Stack", fw.join(" · ")));
    }
    let pm = if p.has("pnpm-lock.yaml") { "pnpm" } else if p.has("yarn.lock") { "yarn" } else if p.has("bun.lockb") || p.has("bun.lock") { "bun" } else { "npm" };
    if let Some(s) = v.get("scripts").and_then(|s| s.as_object()) {
        f.push(fact("Scripts", s.len().to_string()));
        for key in ["dev", "start", "build", "test", "tauri"] {
            if s.contains_key(key) {
                let cmd = if key == "tauri" { format!("{pm} run tauri dev") } else { format!("{pm} run {key}") };
                a.push(act(&cmd, "terminal_cmd", cmd.clone()));
            }
        }
    }
}

fn tauri_extra(p: &Probe, f: &mut Vec<Fact>, _a: &mut Vec<Action>) {
    if let Some(v) = p.read("src-tauri/tauri.conf.json").and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) {
        let n = v.get("productName").and_then(|x| x.as_str()).unwrap_or("");
        let ver = v.get("version").and_then(|x| x.as_str()).unwrap_or("");
        if !n.is_empty() {
            f.push(fact("App", format!("{n} {ver}").trim().to_string()));
        }
    }
}

fn rust_extra(p: &Probe, f: &mut Vec<Fact>, a: &mut Vec<Action>) {
    if let Some(t) = p.read("Cargo.toml").and_then(|t| t.parse::<toml::Table>().ok()) {
        if let Some(pk) = t.get("package").and_then(|x| x.as_table()) {
            let n = pk.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let v = pk.get("version").and_then(|x| x.as_str()).unwrap_or("");
            f.push(fact("Crate", format!("{n} {v}").trim().to_string()));
        }
        if let Some(ws) = t.get("workspace").and_then(|x| x.get("members")).and_then(|m| m.as_array()) {
            f.push(fact("Workspace", format!("{} members", ws.len())));
        }
    }
    a.push(act("cargo run", "terminal_cmd", "cargo run"));
    a.push(act("cargo test", "terminal_cmd", "cargo test"));
}

fn python_extra(p: &Probe, f: &mut Vec<Fact>, _a: &mut Vec<Action>) {
    if let Some(t) = p.read("pyproject.toml").and_then(|t| t.parse::<toml::Table>().ok()) {
        let proj = t.get("project").or_else(|| t.get("tool").and_then(|x| x.get("poetry")));
        if let Some(pr) = proj {
            let n = pr.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let v = pr.get("version").and_then(|x| x.as_str()).unwrap_or("");
            if !n.is_empty() {
                f.push(fact("Project", format!("{n} {v}").trim().to_string()));
            }
        }
    }
    if let Some(v) = p.read(".python-version") {
        f.push(fact("Python", v.trim()));
    }
    let venv = [".venv", "venv", "env"].iter().find(|d| p.has(&format!("{d}/pyvenv.cfg")));
    f.push(fact("Virtualenv", venv.map(|v| v.to_string()).unwrap_or_else(|| "none".into())));
}

fn dotnet_extra(p: &Probe, f: &mut Vec<Fact>, a: &mut Vec<Action>) {
    let projs = count_files(&p.root, 3, &|n| n.ends_with(".csproj") || n.ends_with(".fsproj"));
    f.push(fact("Projects", projs.to_string()));
    if let Some(sln) = p.ext("sln").or_else(|| p.ext("slnx")) {
        a.push(act("Open solution", "open", p.p(&sln)));
    }
}

fn go_extra(p: &Probe, f: &mut Vec<Fact>, a: &mut Vec<Action>) {
    if let Some(t) = p.read("go.mod") {
        for l in t.lines() {
            if let Some(m) = l.strip_prefix("module ") {
                f.push(fact("Module", m.trim()));
            }
            if let Some(v) = l.strip_prefix("go ") {
                f.push(fact("Go", v.trim()));
            }
        }
    }
    a.push(act("go run .", "terminal_cmd", "go run ."));
}

fn jvm_extra(p: &Probe, f: &mut Vec<Fact>, a: &mut Vec<Action>) {
    let build = if p.has("pom.xml") { "Maven" } else { "Gradle" };
    f.push(fact("Build", build));
    if p.has("app/src/main/AndroidManifest.xml") {
        f.push(fact("Platform", "Android"));
    }
    if p.has("gradlew") || p.has("gradlew.bat") {
        let cmd = if cfg!(windows) { "gradlew.bat build" } else { "./gradlew build" };
        a.push(act(cmd, "terminal_cmd", cmd));
    }
}

fn blender_extra(p: &Probe, f: &mut Vec<Fact>, a: &mut Vec<Action>) {
    f.push(fact(".blend files", count_files(&p.root, 2, &|n| n.ends_with(".blend")).to_string()));
    if let Some(newest) = newest_with_ext(&p.root, &["blend"]) {
        a.push(act("Open latest .blend", "open", newest));
    }
}

fn daw_extra(p: &Probe, f: &mut Vec<Fact>, a: &mut Vec<Action>) {
    let exts = ["als", "flp", "rpp", "ptx", "cpr", "song", "bwproject"];
    f.push(fact("Sessions", count_files(&p.root, 2, &|n| exts.iter().any(|e| n.ends_with(&format!(".{e}")))).to_string()));
    if let Some(newest) = newest_with_ext(&p.root, &exts) {
        a.push(act("Open latest session", "open", newest));
    }
}

fn obsidian_extra(p: &Probe, f: &mut Vec<Fact>, _a: &mut Vec<Action>) {
    f.push(fact("Notes", count_files(&p.root, 5, &|n| n.ends_with(".md")).to_string()));
    let plugins = std::fs::read_dir(p.root.join(".obsidian/plugins")).map(|r| r.flatten().count()).unwrap_or(0);
    f.push(fact("Plugins", plugins.to_string()));
}

fn docs_extra(p: &Probe, f: &mut Vec<Fact>, _a: &mut Vec<Action>) {
    let n = count_files(&p.root, 3, &|n| [".pdf", ".docx", ".doc", ".md", ".txt", ".pptx", ".xlsx"].iter().any(|e| n.ends_with(e)));
    f.push(fact("Documents", n.to_string()));
}

fn newest_with_ext(root: &Path, exts: &[&str]) -> Option<String> {
    fn visit(d: &Path, exts: &[&str], best: &mut Option<(std::time::SystemTime, PathBuf)>) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_ascii_lowercase();
            if exts.iter().any(|x| n.ends_with(&format!(".{x}"))) {
                if let Ok(m) = e.metadata().and_then(|m| m.modified()) {
                    if best.as_ref().map(|(t, _)| m > *t).unwrap_or(true) {
                        *best = Some((m, e.path()));
                    }
                }
            }
        }
    }
    let mut best = None;
    visit(root, exts, &mut best);
    if best.is_none() {
        if let Ok(rd) = std::fs::read_dir(root) {
            for e in rd.flatten().filter(|e| e.path().is_dir()) {
                visit(&e.path(), exts, &mut best);
            }
        }
    }
    best.map(|(_, p)| p.to_string_lossy().to_string())
}

// ───────────────────────── the template table ─────────────────────────

fn templates() -> Vec<Template> {
    vec![
        // game engines
        Template { kind: k!("unity", "Unity", "cyan", "unity"), priority: 90,
            matches: |p| p.has("ProjectSettings/ProjectVersion.txt") && p.dir("Assets"),
            pinned: &["Assets", "Assets/Scripts", "Assets/Scenes", "Assets/Prefabs", "Packages", "ProjectSettings"],
            noise: &["Library", "Temp", "Logs", "obj", "UserSettings", "Build", "Builds", ".vs"], extra: unity_extra },
        Template { kind: k!("unreal", "Unreal", "violet", "unreal"), priority: 90,
            matches: |p| p.ext("uproject").is_some(),
            pinned: &["Content", "Source", "Config", "Plugins"],
            noise: &["Binaries", "Intermediate", "Saved", "DerivedDataCache", ".vs"], extra: unreal_extra },
        Template { kind: k!("godot", "Godot", "blue", "godot"), priority: 90,
            matches: |p| p.has("project.godot"),
            pinned: &["scenes", "scripts", "assets", "addons"],
            noise: &[".godot", ".import"], extra: godot_extra },
        // AI
        Template { kind: k!("comfyui", "ComfyUI", "magenta", "comfy"), priority: 88,
            matches: |p| p.dir("custom_nodes") && (p.has("main.py") || p.dir("comfy")),
            pinned: &["custom_nodes", "models", "user/default/workflows", "input", "output"],
            noise: &["__pycache__", ".venv", "venv", "temp"], extra: comfy_extra },
        Template { kind: k!("ml", "ML / notebooks", "amber", "ml"), priority: 50,
            matches: |p| p.count_ext("ipynb") > 0 || p.dir("notebooks"),
            pinned: &["notebooks", "data", "models", "checkpoints", "src"],
            noise: &[".ipynb_checkpoints", "wandb", "mlruns", "__pycache__", ".venv"], extra: ml_extra },
        Template { kind: k!("ai", "AI workspace", "magenta", "ai"), priority: 30,
            matches: |p| ["CLAUDE.md", "AGENTS.md", "GEMINI.md", ".claude", ".cursor", ".codex", ".github/copilot-instructions.md"].iter().any(|m| p.has(m)),
            pinned: &[".claude", ".claude/skills", "docs"],
            noise: &[], extra: ai_extra },
        // code
        Template { kind: k!("tauri", "Tauri app", "amber", "tauri"), priority: 75,
            matches: |p| p.has("src-tauri/tauri.conf.json"),
            pinned: &["src", "src-tauri/src", "src-tauri"],
            noise: &["target", "node_modules", "dist"], extra: tauri_extra },
        Template { kind: k!("node", "Node / JS", "green", "node"), priority: 60,
            matches: |p| p.has("package.json"),
            pinned: &["src", "app", "pages", "components", "public", "lib"],
            noise: &["node_modules", "dist", "build", ".next", ".nuxt", ".svelte-kit", ".turbo", "coverage", ".parcel-cache"], extra: node_extra },
        Template { kind: k!("rust", "Rust", "amber", "rust"), priority: 60,
            matches: |p| p.has("Cargo.toml"),
            pinned: &["src", "tests", "examples", "benches", "crates"],
            noise: &["target"], extra: rust_extra },
        Template { kind: k!("python", "Python", "blue", "python"), priority: 58,
            matches: |p| ["pyproject.toml", "requirements.txt", "setup.py", "Pipfile", "environment.yml"].iter().any(|m| p.has(m)),
            pinned: &["src", "tests", "app", "scripts"],
            noise: &["__pycache__", ".venv", "venv", ".pytest_cache", ".mypy_cache", ".ruff_cache", ".tox", "dist", "build"], extra: python_extra },
        Template { kind: k!("dotnet", ".NET", "violet", "dotnet"), priority: 62,
            matches: |p| p.ext("sln").is_some() || p.ext("slnx").is_some() || p.ext("csproj").is_some(),
            pinned: &["src", "tests"],
            noise: &["bin", "obj", ".vs", "packages"], extra: dotnet_extra },
        Template { kind: k!("go", "Go", "cyan", "go"), priority: 60,
            matches: |p| p.has("go.mod"),
            pinned: &["cmd", "internal", "pkg"],
            noise: &["vendor", "bin"], extra: go_extra },
        Template { kind: k!("jvm", "Java / Android", "green", "jvm"), priority: 61,
            matches: |p| ["build.gradle", "build.gradle.kts", "settings.gradle", "settings.gradle.kts", "pom.xml"].iter().any(|m| p.has(m)),
            pinned: &["app/src/main", "src/main", "src/test"],
            noise: &["build", ".gradle", ".idea", "out", "target"], extra: jvm_extra },
        Template { kind: k!("xcode", "Xcode", "blue", "xcode"), priority: 62,
            matches: |p| p.ext("xcodeproj").is_some() || p.ext("xcworkspace").is_some(),
            pinned: &[], noise: &["DerivedData", "build", "Pods"], extra: none },
        Template { kind: k!("web", "Static web", "cyan", "web"), priority: 40,
            matches: |p| p.has("index.html") && !p.has("package.json"),
            pinned: &["css", "js", "assets", "images"], noise: &[], extra: none },
        // creative & notes
        Template { kind: k!("blender", "Blender", "amber", "blender"), priority: 70,
            matches: |p| p.count_ext("blend") > 0,
            pinned: &["textures", "renders", "assets", "references"], noise: &[], extra: blender_extra },
        Template { kind: k!("daw", "Music / DAW", "violet", "daw"), priority: 70,
            matches: |p| ["als", "flp", "rpp", "ptx", "cpr", "song", "bwproject"].iter().any(|e| p.ext(e).is_some()) || p.ext("logicx").is_some(),
            pinned: &["Samples", "Audio", "Bounces", "Exports", "Stems"], noise: &["Backup", "Ableton Project Info"], extra: daw_extra },
        Template { kind: k!("obsidian", "Obsidian vault", "violet", "notes"), priority: 70,
            matches: |p| p.dir(".obsidian"),
            pinned: &["Daily", "Inbox", "Projects", "Attachments"], noise: &[".obsidian", ".trash"], extra: obsidian_extra },
        // generic
        Template { kind: k!("git", "Git repo", "red", "git"), priority: 20,
            matches: |p| p.has(".git"),
            pinned: &[], noise: &[".git"], extra: none },
        Template { kind: k!("docs", "Documents", "grey", "docs"), priority: 10,
            matches: |p| ["pdf", "docx", "md", "txt", "pptx", "xlsx"].iter().map(|e| p.count_ext(e)).sum::<usize>() >= 3,
            pinned: &[], noise: &[], extra: docs_extra },
    ]
}

pub fn generic() -> Kind {
    k!("folder", "Folder", "grey", "folder")
}

/// All template kinds (for the UI legend / filter).
pub fn kinds() -> Vec<Kind> {
    let mut v: Vec<Kind> = templates().into_iter().map(|t| t.kind).collect();
    v.push(generic());
    v
}

pub fn detect(root: &Path) -> Detection {
    let p = Probe::new(root);
    let mut hits: Vec<Template> = templates().into_iter().filter(|t| (t.matches)(&p)).collect();
    // engines generate their own solution / project files: don't badge those separately
    if hits.iter().any(|t| matches!(t.kind.id, "unity" | "unreal" | "godot")) {
        hits.retain(|t| t.kind.id != "dotnet");
    }
    hits.sort_by(|a, b| b.priority.cmp(&a.priority));
    let mut pinned: Vec<String> = vec![];
    let mut noise: Vec<String> = vec![];
    let mut facts = vec![];
    let mut actions = vec![];
    for t in &hits {
        for pin in t.pinned {
            if p.dir(pin) && !pinned.iter().any(|x| x == pin) {
                pinned.push(pin.to_string());
            }
        }
        for n in t.noise {
            if !noise.iter().any(|x| x == n) {
                noise.push(n.to_string());
            }
        }
        (t.extra)(&p, &mut facts, &mut actions);
    }
    // always available
    actions.push(act("Open terminal here", "terminal", p.root.to_string_lossy().to_string()));
    actions.push(act("Open in VS Code", "vscode", p.root.to_string_lossy().to_string()));
    actions.push(act("Show in file manager", "reveal", p.root.to_string_lossy().to_string()));
    let mut kinds = hits.iter().map(|t| t.kind.clone());
    let primary = kinds.next().unwrap_or_else(generic);
    Detection { primary, badges: kinds.collect(), pinned, noise, facts, actions }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("neonws-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn touch(root: &Path, rel: &str, body: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    }

    #[test]
    fn unity_with_git_and_claude() {
        let d = tmp("unity");
        touch(&d, "ProjectSettings/ProjectVersion.txt", "m_EditorVersion: 6000.3.27f2\n");
        touch(&d, "Assets/Scenes/Main.unity", "");
        touch(&d, "Assets/Scripts/Player.cs", "");
        touch(&d, "Packages/manifest.json", r#"{"dependencies":{"a":"1","b":"2"}}"#);
        touch(&d, ".git/HEAD", "ref: refs/heads/main");
        touch(&d, "CLAUDE.md", "# rules");
        std::fs::create_dir_all(d.join("Library")).unwrap();
        let r = detect(&d);
        assert_eq!(r.primary.id, "unity");
        let b: Vec<&str> = r.badges.iter().map(|k| k.id).collect();
        assert!(b.contains(&"ai") && b.contains(&"git"), "{b:?}");
        assert!(r.pinned.contains(&"Assets/Scripts".to_string()));
        assert!(r.noise.contains(&"Library".to_string()));
        assert!(r.facts.iter().any(|f| f.label == "Unity" && f.value == "6000.3.27f2"));
        assert!(r.facts.iter().any(|f| f.label == "Packages" && f.value == "2"));
        assert!(r.facts.iter().any(|f| f.label == "Scenes" && f.value == "1"));
        assert!(r.actions.iter().any(|a| a.kind == "edit" && a.target.ends_with("CLAUDE.md")));
    }

    #[test]
    fn tauri_beats_node_and_rust() {
        let d = tmp("tauri");
        touch(&d, "package.json", r#"{"name":"app","version":"1.0.0","scripts":{"tauri":"tauri","dev":"vite"},"devDependencies":{"@tauri-apps/cli":"2"}}"#);
        touch(&d, "src-tauri/tauri.conf.json", r#"{"productName":"NEONX","version":"1.0.0"}"#);
        touch(&d, "src-tauri/Cargo.toml", "[package]\nname='x'\nversion='1.0.0'\n");
        std::fs::create_dir_all(d.join("src")).unwrap();
        let r = detect(&d);
        assert_eq!(r.primary.id, "tauri");
        assert!(r.badges.iter().any(|k| k.id == "node"));
        assert!(r.facts.iter().any(|f| f.label == "App" && f.value == "NEONX 1.0.0"));
        assert!(r.actions.iter().any(|a| a.target == "npm run tauri dev"));
    }

    #[test]
    fn rust_crate_facts() {
        let d = tmp("rust");
        touch(&d, "Cargo.toml", "[package]\nname = \"neon\"\nversion = \"0.3.1\"\n");
        let r = detect(&d);
        assert_eq!(r.primary.id, "rust");
        assert!(r.facts.iter().any(|f| f.value == "neon 0.3.1"));
        assert!(r.noise.contains(&"target".to_string()));
    }

    #[test]
    fn comfyui_and_generic() {
        let d = tmp("comfy");
        touch(&d, "main.py", "");
        std::fs::create_dir_all(d.join("custom_nodes/node-a")).unwrap();
        touch(&d, "models/checkpoints/x.safetensors", "");
        let r = detect(&d);
        assert_eq!(r.primary.id, "comfyui");
        assert!(r.facts.iter().any(|f| f.label == "Models" && f.value == "1"));
        let e = tmp("empty");
        assert_eq!(detect(&e).primary.id, "folder");
    }
}

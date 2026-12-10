//! Workspace registry: one JSON file shared by the app, the `neonws` CLI and the MCP server.
//! The app watches the file, so an agent adding a workspace shows up live.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub path: String,
    pub tags: Vec<String>,
    pub pinned: bool,
    pub added_at: i64,
    /// "app" | "cli" | "mcp"
    pub added_by: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub show_hidden: bool,
    pub dim_noise: bool,
    pub hide_noise: bool,
    pub editor_font: u32,
    pub autostart: bool,
    pub vscode_cmd: String,
}
impl Default for Settings {
    fn default() -> Self {
        Settings { show_hidden: false, dim_noise: true, hide_noise: false, editor_font: 13, autostart: false, vscode_cmd: "code".into() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Registry {
    pub version: u32,
    pub workspaces: Vec<Workspace>,
    pub settings: Settings,
}

pub fn dir() -> PathBuf {
    let d = std::env::var_os("NEONWS_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| dirs::data_dir().unwrap_or_else(std::env::temp_dir).join("NeonWorkspace"));
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn file() -> PathBuf {
    dir().join("registry.json")
}

pub fn load() -> Registry {
    let mut r: Registry = std::fs::read_to_string(file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    r.version = 1;
    r
}

/// Atomic write (temp + rename) so the app's watcher never reads a half-written file.
pub fn save(r: &Registry) -> Result<(), String> {
    let p = file();
    let tmp = p.with_extension("json.tmp");
    let t = serde_json::to_string_pretty(r).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, t).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
}

/// Normalised absolute path for comparisons.
pub fn norm(p: &str) -> String {
    let pb = PathBuf::from(p);
    let abs = std::fs::canonicalize(&pb).unwrap_or(pb);
    let s = abs.to_string_lossy().to_string();
    // strip Windows verbatim prefix from canonicalize
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s).to_string();
    s.trim_end_matches(['\\', '/']).to_string()
}

fn key(p: &str) -> String {
    let n = norm(p);
    if cfg!(windows) { n.to_ascii_lowercase() } else { n }
}

impl Registry {
    pub fn find(&self, id_or_path: &str) -> Option<usize> {
        let k = key(id_or_path);
        self.workspaces.iter().position(|w| w.id == id_or_path || key(&w.path) == k)
    }

    /// Add (or update the name/tags of) a workspace. Returns (workspace, was_new).
    pub fn add(&mut self, path: &str, name: Option<&str>, tags: &[String], by: &str) -> Result<(Workspace, bool), String> {
        let n = norm(path);
        if !Path::new(&n).is_dir() {
            return Err(format!("not a folder: {path}"));
        }
        if let Some(i) = self.find(&n) {
            let w = &mut self.workspaces[i];
            if let Some(nm) = name {
                w.name = nm.to_string();
            }
            for t in tags {
                if !w.tags.contains(t) {
                    w.tags.push(t.clone());
                }
            }
            return Ok((w.clone(), false));
        }
        let default_name = Path::new(&n).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| n.clone());
        let w = Workspace {
            id: format!("ws-{}", chrono::Utc::now().timestamp_millis()),
            name: name.map(|s| s.to_string()).unwrap_or(default_name),
            path: n,
            tags: tags.to_vec(),
            pinned: false,
            added_at: chrono::Utc::now().timestamp(),
            added_by: by.into(),
        };
        self.workspaces.push(w.clone());
        Ok((w, true))
    }

    pub fn remove(&mut self, id_or_path: &str) -> Option<Workspace> {
        self.find(id_or_path).map(|i| self.workspaces.remove(i))
    }
}

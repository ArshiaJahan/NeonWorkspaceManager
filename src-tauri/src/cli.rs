//! `neonws` command line + MCP server, so people and agents can manage workspaces.
//!
//! ```text
//! neonws add <path> [--name NAME] [--tag TAG]...
//! neonws list [--json]
//! neonws remove <path|id>
//! neonws info <path>            # template detection + git, as JSON
//! neonws open <path>            # ask the running app to show it
//! neonws mcp                    # MCP server on stdio (for Claude Code and other agents)
//! ```
//! Everything goes through the shared registry file, which the app watches.

use crate::{gitinfo, registry, templates};
use serde_json::{json, Value};
use std::io::{BufRead, Write};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Ask a running NeonWorkspace window to show `path` (it watches this file).
pub fn request_focus(path: &str) -> Result<(), String> {
    let f = registry::dir().join("focus.json");
    std::fs::write(f, json!({ "path": registry::norm(path), "at": chrono::Utc::now().timestamp_millis() }).to_string()).map_err(|e| e.to_string())
}

fn describe(path: &str) -> Value {
    let p = registry::norm(path);
    let d = templates::detect(std::path::Path::new(&p));
    json!({ "path": p, "type": d.primary, "badges": d.badges, "facts": d.facts, "pinned": d.pinned, "noise": d.noise, "git": gitinfo::info(&p) })
}

fn add(path: &str, name: Option<&str>, tags: &[String], by: &str) -> Result<Value, String> {
    let mut r = registry::load();
    let (w, new) = r.add(path, name, tags, by)?;
    registry::save(&r)?;
    let d = templates::detect(std::path::Path::new(&w.path));
    Ok(json!({ "added": new, "workspace": w, "type": d.primary.name, "badges": d.badges.iter().map(|b| b.name).collect::<Vec<_>>() }))
}

/// Returns Some(exit code) if the args were a CLI command, None to start the GUI.
pub fn run(args: &[String]) -> Option<i32> {
    let cmd = args.get(1)?.as_str();
    if cmd.starts_with("--") && cmd != "--help" {
        return None; // e.g. --autostart from the OS: start the GUI
    }
    let rest = &args[2..];
    let flag = |f: &str| rest.iter().position(|a| a == f).and_then(|i| rest.get(i + 1)).map(|s| s.as_str());
    let tags: Vec<String> = rest.windows(2).filter(|w| w[0] == "--tag").map(|w| w[1].clone()).collect();
    let positional = rest.iter().enumerate().find(|(i, a)| !a.starts_with("--") && (*i == 0 || !rest[i - 1].starts_with("--"))).map(|(_, a)| a.as_str());
    let out = |v: Value| println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
    let fail = |e: String| {
        eprintln!("neonws: {e}");
        Some(1)
    };
    match cmd {
        "add" => {
            let Some(p) = positional else { return fail("usage: neonws add <path> [--name NAME] [--tag TAG]".into()) };
            match add(p, flag("--name"), &tags, "cli") {
                Ok(v) => {
                    out(v);
                    Some(0)
                }
                Err(e) => fail(e),
            }
        }
        "list" | "ls" => {
            let r = registry::load();
            if rest.iter().any(|a| a == "--json") {
                out(json!(r.workspaces));
            } else {
                for w in &r.workspaces {
                    let d = templates::detect(std::path::Path::new(&w.path));
                    println!("{:<28} {:<16} {}", w.name, d.primary.name, w.path);
                }
            }
            Some(0)
        }
        "remove" | "rm" => {
            let Some(p) = positional else { return fail("usage: neonws remove <path|id>".into()) };
            let mut r = registry::load();
            match r.remove(p) {
                Some(w) => {
                    let _ = registry::save(&r);
                    out(json!({ "removed": w }));
                    Some(0)
                }
                None => fail(format!("not in the registry: {p}")),
            }
        }
        "info" => {
            let Some(p) = positional else { return fail("usage: neonws info <path>".into()) };
            out(describe(p));
            Some(0)
        }
        "open" => {
            let Some(p) = positional else { return fail("usage: neonws open <path>".into()) };
            match request_focus(p) {
                Ok(_) => Some(0),
                Err(e) => fail(e),
            }
        }
        "mcp" => {
            mcp_loop();
            Some(0)
        }
        "help" | "--help" | "-h" => {
            println!("NEONWORKSPACE {VERSION} - neon workspace manager (NeonTools)\n\n  neonws add <path> [--name NAME] [--tag TAG]\n  neonws list [--json]\n  neonws remove <path|id>\n  neonws info <path>\n  neonws open <path>\n  neonws mcp            MCP server on stdio\n\nWith no arguments the NEONWORKSPACE window opens.");
            Some(0)
        }
        _ => None,
    }
}

// ───────────────────────── MCP (JSON-RPC 2.0 over stdio, newline-delimited) ─────────────────────────

fn tools() -> Value {
    json!([
        { "name": "list_workspaces", "description": "List every workspace registered in NeonWorkspace (name, path, tags).",
          "inputSchema": { "type": "object", "properties": {} } },
        { "name": "add_workspace", "description": "Add a folder to NeonWorkspace. It is detected automatically (Unity, Unreal, Godot, Node, Rust, Python, ComfyUI, AI agent workspace, git, ...) and appears in the app immediately.",
          "inputSchema": { "type": "object", "properties": {
              "path": { "type": "string", "description": "Absolute folder path" },
              "name": { "type": "string", "description": "Optional display name" },
              "tags": { "type": "array", "items": { "type": "string" }, "description": "Optional tags" } },
            "required": ["path"] } },
        { "name": "remove_workspace", "description": "Remove a workspace from NeonWorkspace (the folder itself is untouched).",
          "inputSchema": { "type": "object", "properties": { "path_or_id": { "type": "string" } }, "required": ["path_or_id"] } },
        { "name": "describe_workspace", "description": "Detect a folder's workspace type and return its facts, key folders, build/cache folders and git status.",
          "inputSchema": { "type": "object", "properties": { "path": { "type": "string" } }, "required": ["path"] } },
        { "name": "open_in_app", "description": "Bring the NeonWorkspace window to the front showing this workspace (the app must be running).",
          "inputSchema": { "type": "object", "properties": { "path": { "type": "string" } }, "required": ["path"] } }
    ])
}

fn call_tool(name: &str, a: &Value) -> Result<Value, String> {
    let s = |k: &str| a.get(k).and_then(|v| v.as_str()).map(|s| s.to_string());
    match name {
        "list_workspaces" => Ok(json!(registry::load().workspaces)),
        "add_workspace" => {
            let path = s("path").ok_or("path is required")?;
            let tags: Vec<String> = a.get("tags").and_then(|t| t.as_array()).map(|v| v.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
            add(&path, s("name").as_deref(), &tags, "mcp")
        }
        "remove_workspace" => {
            let p = s("path_or_id").ok_or("path_or_id is required")?;
            let mut r = registry::load();
            let w = r.remove(&p).ok_or(format!("not in the registry: {p}"))?;
            registry::save(&r)?;
            Ok(json!({ "removed": w }))
        }
        "describe_workspace" => Ok(describe(&s("path").ok_or("path is required")?)),
        "open_in_app" => {
            let p = s("path").ok_or("path is required")?;
            request_focus(&p)?;
            Ok(json!({ "requested": p }))
        }
        _ => Err(format!("unknown tool {name}")),
    }
}

/// Handle one JSON-RPC message; returns the response (None for notifications).
pub fn handle(msg: &Value) -> Option<Value> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let id = id?; // notifications (no id) get no reply
    let result = match method {
        "initialize" => {
            let pv = msg.pointer("/params/protocolVersion").and_then(|v| v.as_str()).unwrap_or("2025-06-18");
            Ok(json!({ "protocolVersion": pv, "capabilities": { "tools": {} },
                       "serverInfo": { "name": "neonworkspace", "version": VERSION },
                       "instructions": "NeonWorkspace keeps the user's workspaces (projects, repos, engine projects, AI workspaces) in one neon window. Use add_workspace when the user asks to add/track/remember a project folder." }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools() })),
        "tools/call" => {
            let name = msg.pointer("/params/name").and_then(|v| v.as_str()).unwrap_or("");
            let args = msg.pointer("/params/arguments").cloned().unwrap_or(json!({}));
            Ok(match call_tool(name, &args) {
                Ok(v) => json!({ "content": [{ "type": "text", "text": serde_json::to_string_pretty(&v).unwrap_or_default() }] }),
                Err(e) => json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
            })
        }
        _ => Err(json!({ "code": -32601, "message": format!("method not found: {method}") })),
    };
    Some(match result {
        Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
        Err(e) => json!({ "jsonrpc": "2.0", "id": id, "error": e }),
    })
}

fn mcp_loop() {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    for line in stdin.lock().lines().map_while(Result::ok) {
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(msg) => handle(&msg),
            Err(e) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": e.to_string() } })),
        };
        if let Some(r) = reply {
            let _ = writeln!(out, "{r}");
            let _ = out.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_protocol() {
        let init = handle(&json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}})).unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "neonworkspace");
        assert!(handle(&json!({"jsonrpc":"2.0","method":"notifications/initialized"})).is_none());
        let list = handle(&json!({"jsonrpc":"2.0","id":2,"method":"tools/list"})).unwrap();
        assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 5);
        let bad = handle(&json!({"jsonrpc":"2.0","id":3,"method":"nope"})).unwrap();
        assert_eq!(bad["error"]["code"], -32601);
    }

    #[test]
    fn mcp_add_and_list_via_registry() {
        let data = std::env::temp_dir().join(format!("neonws-mcp-{}", std::process::id()));
        let ws = data.join("proj");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::write(ws.join("Cargo.toml"), "[package]\nname='p'\nversion='1.0.0'\n").unwrap();
        unsafe { std::env::set_var("NEONWS_DATA", &data) };
        let r = handle(&json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"add_workspace","arguments":{"path": ws.to_string_lossy(), "tags":["demo"]}}})).unwrap();
        let text = r["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("\"added\": true") && text.contains("Rust"), "{text}");
        let again = handle(&json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"add_workspace","arguments":{"path": ws.to_string_lossy()}}})).unwrap();
        assert!(again["result"]["content"][0]["text"].as_str().unwrap().contains("\"added\": false"));
        assert_eq!(registry::load().workspaces.len(), 1);
        let _ = std::fs::remove_dir_all(&data);
    }
}

//! Read-only git status via the `git` CLI (if installed).

use serde::Serialize;
use std::process::Command;

#[derive(Debug, Clone, Serialize, Default)]
pub struct GitInfo {
    pub branch: String,
    pub ahead: i64,
    pub behind: i64,
    pub changed: usize,
    pub untracked: usize,
    pub last_commit: String,
    pub last_when: String,
}

fn git(dir: &str, args: &[&str]) -> Option<String> {
    let mut c = Command::new("git");
    c.arg("-C").arg(dir).args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let o = c.output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).to_string())
}

pub fn info(dir: &str) -> Option<GitInfo> {
    if !std::path::Path::new(dir).join(".git").exists() {
        return None;
    }
    let st = git(dir, &["status", "--porcelain=v2", "--branch"])?;
    let mut g = GitInfo::default();
    for l in st.lines() {
        if let Some(b) = l.strip_prefix("# branch.head ") {
            g.branch = b.to_string();
        } else if let Some(ab) = l.strip_prefix("# branch.ab ") {
            let mut it = ab.split_whitespace();
            g.ahead = it.next().and_then(|x| x.trim_start_matches('+').parse().ok()).unwrap_or(0);
            g.behind = it.next().and_then(|x| x.trim_start_matches('-').parse().ok()).unwrap_or(0);
        } else if l.starts_with("1 ") || l.starts_with("2 ") || l.starts_with("u ") {
            g.changed += 1;
        } else if l.starts_with("? ") {
            g.untracked += 1;
        }
    }
    if let Some(log) = git(dir, &["log", "-1", "--format=%h %s%x1f%cr"]) {
        let mut it = log.trim().splitn(2, '\u{1f}');
        g.last_commit = it.next().unwrap_or("").to_string();
        g.last_when = it.next().unwrap_or("").to_string();
    }
    Some(g)
}

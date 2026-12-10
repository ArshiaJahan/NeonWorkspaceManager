//! File operations for the panes. Deletes go to the Recycle Bin / Trash, never permanent.

use rayon::prelude::*;
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: i64,
    pub ext: String,
    pub hidden: bool,
    /// build output / cache folder for this workspace's templates
    pub noise: bool,
    pub link: bool,
}

fn is_hidden(name: &str, md: &std::fs::Metadata) -> bool {
    if name.starts_with('.') {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if md.file_attributes() & 0x2 != 0 {
            return true;
        }
    }
    let _ = md;
    false
}

pub fn list(dir: &str, show_hidden: bool, noise: &[String]) -> Result<Vec<Entry>, String> {
    let rd = std::fs::read_dir(dir).map_err(|e| format!("{dir}: {e}"))?;
    let mut out = vec![];
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Ok(ft) = e.file_type() else { continue };
        let md = match e.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        let hidden = is_hidden(&name, &md);
        if hidden && !show_hidden {
            continue;
        }
        let is_dir = md.is_dir() || (ft.is_symlink() && e.path().is_dir());
        let modified = md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0);
        out.push(Entry {
            ext: if is_dir { String::new() } else { name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default() },
            noise: is_dir && noise.iter().any(|n| n.eq_ignore_ascii_case(&name)),
            name,
            path: e.path().to_string_lossy().to_string(),
            is_dir,
            size: if is_dir { 0 } else { md.len() },
            modified,
            hidden,
            link: ft.is_symlink(),
        });
    }
    out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(out)
}

/// "name.ext" → "name (2).ext" until free.
fn unique(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    if !p.exists() {
        return p;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.to_string(), String::new()),
    };
    (2..10_000).map(|i| dir.join(format!("{stem} ({i}){ext}"))).find(|p| !p.exists()).unwrap_or(p)
}

fn check_name(name: &str) -> Result<(), String> {
    if name.trim().is_empty() || name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) || name == "." || name == ".." {
        return Err(format!("invalid name: {name}"));
    }
    Ok(())
}

pub fn mkdir(parent: &str, name: &str) -> Result<String, String> {
    check_name(name)?;
    let p = unique(Path::new(parent), name);
    std::fs::create_dir(&p).map_err(|e| e.to_string())?;
    Ok(p.to_string_lossy().to_string())
}

pub fn mkfile(parent: &str, name: &str) -> Result<String, String> {
    check_name(name)?;
    let p = unique(Path::new(parent), name);
    std::fs::File::create(&p).map_err(|e| e.to_string())?;
    Ok(p.to_string_lossy().to_string())
}

pub fn rename(path: &str, new_name: &str) -> Result<String, String> {
    check_name(new_name)?;
    let src = Path::new(path);
    let dst = src.parent().ok_or("no parent")?.join(new_name);
    if dst.exists() && !dst.to_string_lossy().eq_ignore_ascii_case(path) {
        return Err(format!("{new_name} already exists"));
    }
    std::fs::rename(src, &dst).map_err(|e| e.to_string())?;
    Ok(dst.to_string_lossy().to_string())
}

fn copy_rec(src: &Path, dst: &Path) -> std::io::Result<()> {
    let md = std::fs::symlink_metadata(src)?;
    if md.is_dir() {
        std::fs::create_dir_all(dst)?;
        for e in std::fs::read_dir(src)? {
            let e = e?;
            copy_rec(&e.path(), &dst.join(e.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(src, dst).map(|_| ())
    }
}

fn inside(child: &Path, parent: &Path) -> bool {
    let c = std::fs::canonicalize(child).unwrap_or(child.to_path_buf());
    let p = std::fs::canonicalize(parent).unwrap_or(parent.to_path_buf());
    c.starts_with(&p)
}

/// Copy `src` into folder `dest_dir`. Returns the new path (auto-renamed on conflict).
pub fn copy_into(src: &str, dest_dir: &str) -> Result<String, String> {
    let s = Path::new(src);
    let d = Path::new(dest_dir);
    if s.is_dir() && inside(d, s) {
        return Err("can't copy a folder into itself".into());
    }
    let name = s.file_name().ok_or("bad path")?.to_string_lossy().to_string();
    let dst = unique(d, &name);
    copy_rec(s, &dst).map_err(|e| e.to_string())?;
    Ok(dst.to_string_lossy().to_string())
}

/// Move `src` into folder `dest_dir` (rename, or copy + remove across drives).
pub fn move_into(src: &str, dest_dir: &str) -> Result<String, String> {
    let s = Path::new(src);
    let d = Path::new(dest_dir);
    if s.parent().map(|p| p == d).unwrap_or(false) {
        return Ok(src.to_string()); // already there
    }
    if s.is_dir() && inside(d, s) {
        return Err("can't move a folder into itself".into());
    }
    let name = s.file_name().ok_or("bad path")?.to_string_lossy().to_string();
    let dst = unique(d, &name);
    if std::fs::rename(s, &dst).is_err() {
        copy_rec(s, &dst).map_err(|e| e.to_string())?;
        if s.is_dir() {
            std::fs::remove_dir_all(s).map_err(|e| e.to_string())?;
        } else {
            std::fs::remove_file(s).map_err(|e| e.to_string())?;
        }
    }
    Ok(dst.to_string_lossy().to_string())
}

/// Send to the Recycle Bin / Trash (recoverable).
pub fn to_trash(paths: &[String]) -> Result<(), String> {
    trash::delete_all(paths).map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
pub struct TextFile {
    pub text: String,
    pub size: u64,
    pub binary: bool,
    pub too_big: bool,
    pub crlf: bool,
}

pub const MAX_EDIT: u64 = 8 * 1024 * 1024;

pub fn read_text(path: &str) -> Result<TextFile, String> {
    let md = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if md.len() > MAX_EDIT {
        return Ok(TextFile { text: String::new(), size: md.len(), binary: false, too_big: true, crlf: false });
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let sniff = &bytes[..bytes.len().min(8000)];
    if sniff.contains(&0) {
        return Ok(TextFile { text: String::new(), size: md.len(), binary: true, too_big: false, crlf: false });
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes).to_vec();
    let text = String::from_utf8_lossy(&bytes).to_string();
    let crlf = text.contains("\r\n");
    Ok(TextFile { text: text.replace("\r\n", "\n"), size: md.len(), binary: false, too_big: false, crlf })
}

pub fn write_text(path: &str, text: &str, crlf: bool) -> Result<(), String> {
    let body = if crlf { text.replace('\n', "\r\n") } else { text.to_string() };
    let p = Path::new(path);
    let tmp = p.with_extension(format!("{}.neonws-tmp", p.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default()));
    std::fs::write(&tmp, body).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, p).map_err(|e| e.to_string())
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Size {
    pub total: u64,
    pub noise: u64,
    pub files: u64,
    /// newest modification time outside noise folders (unix seconds)
    pub last_modified: i64,
}

/// Parallel folder size, with bytes under noise folders (build output / caches) counted separately.
pub fn dir_size(root: &str, noise: &[String]) -> Size {
    fn go(p: &Path, in_noise: bool, noise: &[String]) -> Size {
        let Ok(rd) = std::fs::read_dir(p) else { return Size::default() };
        let mut s = Size::default();
        let mut dirs = vec![];
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                let name = e.file_name().to_string_lossy().to_string();
                let nz = in_noise || noise.iter().any(|n| n.eq_ignore_ascii_case(&name));
                dirs.push((e.path(), nz));
            } else if let Ok(md) = e.metadata() {
                s.total += md.len();
                s.files += 1;
                if in_noise {
                    s.noise += md.len();
                } else if let Some(t) = md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()) {
                    s.last_modified = s.last_modified.max(t.as_secs() as i64);
                }
            }
        }
        let subs: Vec<Size> = dirs.into_par_iter().map(|(d, nz)| go(&d, nz, noise)).collect();
        for x in subs {
            s.total += x.total;
            s.noise += x.noise;
            s.files += x.files;
            s.last_modified = s.last_modified.max(x.last_modified);
        }
        s
    }
    go(Path::new(root), false, noise)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ops_roundtrip() {
        let d = std::env::temp_dir().join(format!("neonws-fs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("a")).unwrap();
        std::fs::create_dir_all(d.join("b")).unwrap();
        let ds = d.to_string_lossy().to_string();
        let f = mkfile(&format!("{ds}/a"), "note.txt").unwrap();
        write_text(&f, "hello\nworld", true).unwrap();
        let t = read_text(&f).unwrap();
        assert_eq!(t.text, "hello\nworld");
        assert!(t.crlf);
        // copy twice -> unique names
        let c1 = copy_into(&f, &format!("{ds}/b")).unwrap();
        let c2 = copy_into(&f, &format!("{ds}/b")).unwrap();
        assert!(c1.ends_with("note.txt") && c2.ends_with("note (2).txt"), "{c1} {c2}");
        // move folder a into b
        let m = move_into(&format!("{ds}/a"), &format!("{ds}/b")).unwrap();
        assert!(Path::new(&m).join("note.txt").exists());
        assert!(move_into(&format!("{ds}/b"), &m).is_err(), "folder into its own child must fail");
        let r = rename(&c2, "renamed.txt").unwrap();
        assert!(r.ends_with("renamed.txt"));
        assert!(rename(&r, "bad/name").is_err());
        let l = list(&format!("{ds}/b"), false, &["a".into()]).unwrap();
        assert!(l[0].is_dir && l[0].noise);
        let sz = dir_size(&ds, &["a".into()]);
        assert_eq!(sz.files, 3);
        assert!(sz.noise > 0 && sz.noise < sz.total);
        let _ = std::fs::remove_dir_all(&d);
    }
}

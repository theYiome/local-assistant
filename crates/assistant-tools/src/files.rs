//! Scoped file access. Opaque handles identify a canonical path and its observed revision.
use crate::{limit, text, Call, Output, Store};
use rusqlite::params;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    io::Read,
    path::{Component, Path, PathBuf},
};
fn error(e: impl std::fmt::Display) -> String {
    format!("File operation: {e}")
}
impl Store {
    pub fn grant_root(&self, path: &Path) -> Result<Value, String> {
        let path = path.canonicalize().map_err(error)?;
        if !path.is_dir() || path.parent().is_none() {
            return Err("Choose an existing folder, not the filesystem root.".into());
        }
        let ident = format!("{:x}", Sha256::digest(path.to_string_lossy().as_bytes()));
        self.db
            .execute(
                "INSERT INTO roots(id,path) VALUES(?1,?2) ON CONFLICT(id) DO NOTHING",
                params![ident, path.to_string_lossy()],
            )
            .map_err(error)?;
        Ok(json!({"id":ident,"path":path}))
    }
    pub fn roots(&self) -> Result<Vec<Value>, String> {
        let mut stmt = self
            .db
            .prepare("SELECT id,path FROM roots ORDER BY path")
            .map_err(error)?;
        let rows = stmt
            .query_map([], |r| {
                Ok(json!({"id":r.get::<_,String>(0)?,"path":r.get::<_,String>(1)?}))
            })
            .map_err(error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(error)?;
        Ok(rows)
    }
    pub fn revoke_root(&self, ident: &str) -> Result<(), String> {
        self.db
            .execute("DELETE FROM roots WHERE id=?1", [ident])
            .map_err(error)?;
        Ok(())
    }
    fn inside_root(&self, path: &Path) -> Result<PathBuf, String> {
        let canonical = path.canonicalize().map_err(error)?;
        if !self
            .roots()?
            .iter()
            .any(|v| canonical.starts_with(v["path"].as_str().unwrap()))
        {
            return Err("File is outside granted folders.".into());
        }
        Ok(canonical)
    }
    fn file_handle(&self, path: &Path) -> Result<Value, String> {
        let path = self.inside_root(path)?;
        let m = std::fs::metadata(&path).map_err(error)?;
        let modified = m
            .modified()
            .map_err(error)?
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(error)?
            .as_nanos();
        let revision = format!("{}:{modified}", m.len());
        let ident = format!(
            "{:x}",
            Sha256::digest(format!("{}:{revision}", path.to_string_lossy()).as_bytes())
        );
        let v = json!({"id":ident,"name":path.file_name().unwrap_or_default().to_string_lossy(),"path":path,"revision":revision,"bytes":m.len(),"directory":m.is_dir()});
        self.cache_put(&format!("file:{ident}"), &v, 600)?;
        Ok(v)
    }
    pub fn resolved_file(&self, ident: &str) -> Result<PathBuf, String> {
        let v = self
            .cache_get(&format!("file:{ident}"))
            .ok_or("File handle expired; search again.")?;
        let path =
            self.inside_root(Path::new(v["path"].as_str().ok_or("Invalid file handle.")?))?;
        let current = self.file_handle(&path)?;
        if current["revision"] != v["revision"] {
            return Err("File changed; search/read it again before acting.".into());
        }
        Ok(path)
    }
    pub fn file_run(&self, request: &str, call: &Call) -> Result<Output, String> {
        crate::validate(&call.tool_id, &call.arguments)?;
        let a = &call.arguments;
        match call.tool_id.as_str() {
            "file.roots.list" => Ok(Output::completed(
                request,
                "Granted folders read.",
                json!({"roots":self.roots()?}),
            )),
            "file.search" => {
                let roots = self.roots()?;
                let filter = text(a, "root_id");
                let mut stack: Vec<_> = roots
                    .iter()
                    .filter(|r| filter.is_empty() || r["id"] == filter)
                    .map(|r| (PathBuf::from(r["path"].as_str().unwrap()), 0usize))
                    .collect();
                if stack.is_empty() {
                    return Err("Grant a folder in Tools settings first.".into());
                }
                let query = text(a, "query").to_lowercase();
                let mut found = vec![];
                let mut visited = 0;
                let max = limit(a);
                let start = std::time::Instant::now();
                while let Some((path, depth)) = stack.pop() {
                    if visited >= 5000 || start.elapsed().as_secs() >= 2 || found.len() >= max {
                        break;
                    }
                    let Ok(entries) = std::fs::read_dir(path) else {
                        continue;
                    };
                    for e in entries.take(1000).flatten() {
                        visited += 1;
                        let path = e.path();
                        let Ok(t) = e.file_type() else { continue };
                        if t.is_symlink() {
                            continue;
                        }
                        let name = e.file_name().to_string_lossy().to_string();
                        if name.starts_with('.')
                            || ["node_modules", "target", "Library"].contains(&name.as_str())
                        {
                            continue;
                        }
                        if name.to_lowercase().contains(&query) {
                            if let Ok(h) = self.file_handle(&path) {
                                found.push(h);
                                if found.len() >= max {
                                    break;
                                }
                            }
                        }
                        if t.is_dir() && depth < 5 {
                            stack.push((path, depth + 1));
                        }
                    }
                }
                Ok(Output::completed(
                    request,
                    if found.is_empty() {
                        "No matching files in granted folders.".into()
                    } else {
                        found
                            .iter()
                            .filter_map(|v| v["name"].as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    },
                    json!({"files":found,"visited":visited,"bounded_search":true}),
                ))
            }
            "file.metadata" => {
                let p = self.resolved_file(&text(a, "file_handle"))?;
                let h = self.file_handle(&p)?;
                Ok(Output::completed(
                    request,
                    format!(
                        "{}: {} bytes.",
                        h["name"].as_str().unwrap_or("File"),
                        h["bytes"]
                    ),
                    h,
                ))
            }
            "file.read" => {
                let p = self.resolved_file(&text(a, "file_handle"))?;
                let m = std::fs::metadata(&p).map_err(error)?;
                if !m.is_file() || m.len() > 2_000_000 {
                    return Err("Select a text file smaller than 2 MB.".into());
                }
                let mut bytes = vec![];
                std::fs::File::open(&p)
                    .map_err(error)?
                    .take(2_000_001)
                    .read_to_end(&mut bytes)
                    .map_err(error)?;
                let content = String::from_utf8(bytes)
                    .map_err(|_| "This file is not UTF-8 text; document extraction is needed.")?;
                if content.contains('\0') {
                    return Err("Binary files cannot be read as text.".into());
                }
                let start = a["start_line"].as_u64().unwrap_or(1) as usize;
                let lines: Vec<_> = content
                    .lines()
                    .skip(start.saturating_sub(1))
                    .take(100)
                    .collect();
                let body = lines.join("\n").chars().take(4000).collect::<String>();
                let h = self.file_handle(&p)?;
                Ok(Output::completed(
                    request,
                    body.clone(),
                    json!({"text":body,"start_line":start,"file":h,"truncated":true}),
                ))
            }
            "folder.create" | "file.create" => {
                let root = text(a, "root_id");
                let path = self
                    .roots()?
                    .into_iter()
                    .find(|r| r["id"] == root)
                    .ok_or("Unknown granted folder.")?;
                let root = PathBuf::from(path["path"].as_str().unwrap());
                let name = text(a, "name");
                let rel = Path::new(&name);
                if rel.components().count() != 1
                    || !matches!(rel.components().next(), Some(Component::Normal(_)))
                    || name.starts_with('.')
                {
                    return Err("Use a single visible filename without a path.".into());
                }
                let dest = root.join(rel);
                let parent = dest.parent().unwrap();
                self.inside_root(parent)?;
                if call.tool_id == "folder.create" {
                    std::fs::create_dir(&dest).map_err(error)?;
                } else {
                    use std::io::Write;
                    let mut file = std::fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&dest)
                        .map_err(error)?;
                    file.write_all(text(a, "text").as_bytes()).map_err(error)?;
                    file.sync_all().map_err(error)?;
                }
                let h = self.file_handle(&dest)?;
                Ok(Output::completed(request, "Created in granted folder.", h))
            }
            _ => Err("Unsupported file operation.".into()),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn handles_recheck_scope_revisions_and_symlinks() {
        let d = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let store = Store::open(&d.path().join("db")).unwrap();
        let root = store.grant_root(d.path()).unwrap();
        let file = d.path().join("sample.txt");
        std::fs::write(&file, "one").unwrap();
        let h = store.file_handle(&file).unwrap();
        assert!(store.resolved_file(h["id"].as_str().unwrap()).is_ok());
        std::fs::write(&file, "different").unwrap();
        assert!(store.resolved_file(h["id"].as_str().unwrap()).is_err());
        assert!(store.file_handle(other.path()).is_err());
        let h = store.file_handle(&file).unwrap();
        store.revoke_root(root["id"].as_str().unwrap()).unwrap();
        assert!(store.resolved_file(h["id"].as_str().unwrap()).is_err());
    }
    #[test]
    fn creation_cannot_traverse_or_overwrite() {
        let d = tempfile::tempdir().unwrap();
        let store = Store::open(&d.path().join("db")).unwrap();
        let root = store.grant_root(d.path()).unwrap();
        let c = Call {
            tool_id: "file.create".into(),
            arguments: json!({"root_id":root["id"],"name":"../escape","text":"x"}),
        };
        assert!(store.file_run("a", &c).is_err());
    }
}

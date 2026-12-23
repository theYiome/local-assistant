//! A file worker uses the signed host executable without initializing Tauri/UI.
//! Dropping a timed-out request kills the worker; filesystem stalls cannot hold
//! the host's Store mutex or block the async driver. Only the host journals effects.
use assistant_tools::{Call, Output, Store};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    io::{Read, Write},
    path::Path,
    process::Stdio,
};
use tokio::io::AsyncWriteExt;

#[derive(Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub enum Work {
    Run { id: String, call: Call },
    Grant { path: String },
    Revoke { id: String },
}
fn execute(db: &Path, work: Work) -> Result<Output, String> {
    let store = Store::open(db)?;
    match work {
        Work::Run { id, call } => {
            let spec = assistant_tools::find(&call.tool_id).ok_or("Unknown file tool.")?;
            if spec.adapter != "files" {
                return Err("File worker accepts only file tools.".into());
            }
            assistant_tools::validate(&call.tool_id, &call.arguments)?;
            if matches!(call.tool_id.as_str(), "file.open" | "file.reveal") {
                let path =
                    store.resolved_file(&assistant_tools::text(&call.arguments, "file_handle"))?;
                Ok(Output::completed(
                    &id,
                    "File handle resolved.",
                    json!({"path":path}),
                ))
            } else {
                store.file_run(&id, &call)
            }
        }
        Work::Grant { path } => {
            store.grant_root(Path::new(&path))?;
            Ok(Output::completed(
                "file-grant",
                "Folder access granted.",
                json!({"roots":store.roots()?}),
            ))
        }
        Work::Revoke { id } => {
            store.revoke_root(&id)?;
            Ok(Output::completed(
                "file-revoke",
                "Folder access revoked.",
                json!({"roots":store.roots()?}),
            ))
        }
    }
}
pub fn worker_main() -> i32 {
    let result = (|| {
        let path = std::env::args_os().nth(2).ok_or("Missing tool database.")?;
        let mut bytes = vec![];
        std::io::stdin()
            .take(32001)
            .read_to_end(&mut bytes)
            .map_err(|_| "File worker input interrupted.")?;
        if bytes.len() > 32000 {
            return Err("File worker input exceeded limit.".to_owned());
        }
        let work =
            serde_json::from_slice::<Work>(&bytes).map_err(|_| "Invalid file worker request.")?;
        execute(Path::new(&path), work)
    })();
    let output = result.unwrap_or_else(|e| Output::error("file-worker", e));
    match serde_json::to_vec(&output) {
        Ok(bytes) => {
            if std::io::stdout().write_all(&bytes).is_ok() {
                0
            } else {
                1
            }
        }
        Err(_) => 1,
    }
}
async fn result(child: tokio::process::Child) -> Result<Output, String> {
    let output = child
        .wait_with_output()
        .await
        .map_err(|_| "File worker stopped.")?;
    if !output.status.success() || output.stdout.len() > 256_000 {
        return Err("File worker failed or exceeded its response limit.".into());
    }
    serde_json::from_slice(&output.stdout)
        .map_err(|_| "File worker returned an invalid result.".into())
}
pub async fn run(db: &Path, work: Work) -> Result<Output, String> {
    let binary = std::env::current_exe().map_err(|_| "Cannot locate the file worker.")?;
    let body = serde_json::to_vec(&work).map_err(|_| "Invalid file request.")?;
    if body.len() > 32000 {
        return Err("File request exceeded size limit.".into());
    }
    let mut child = tokio::process::Command::new(binary)
        .arg("--file-worker")
        .arg(db)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| "Cannot start the file worker.")?;
    let mut stdin = child.stdin.take().ok_or("File worker input unavailable.")?;
    stdin
        .write_all(&body)
        .await
        .map_err(|_| "File worker input failed.")?;
    drop(stdin);
    result(child).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn worker_refuses_non_file_tools_before_dispatch() {
        let folder = std::env::temp_dir().join(format!("file-worker-{}", uuid::Uuid::new_v4()));
        let db = folder.join("tools.db");
        assert!(execute(
            &db,
            Work::Run {
                id: "x".into(),
                call: Call {
                    tool_id: "clipboard.read".into(),
                    arguments: json!({})
                }
            }
        )
        .is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }
    #[cfg(unix)]
    #[tokio::test]
    async fn deadline_kills_a_stalled_worker() {
        let child = tokio::process::Command::new("sleep")
            .arg("10")
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let pid = child.id().unwrap();
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(50), result(child))
                .await
                .is_err()
        );
        for _ in 0..40 {
            if unsafe { libc::kill(pid as libc::pid_t, 0) } != 0 {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        panic!("Timed-out worker remained alive");
    }
}

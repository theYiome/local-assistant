//! Native messaging host. Only the browser starts it through its registered manifest.
use assistant_tools::Store;
use rusqlite::params;
use serde_json::{json, Value};
use std::{
    io::{Read, Write},
    path::PathBuf,
    sync::{Arc, Mutex},
};
fn send(value: &Value) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(value)?;
    let mut out = std::io::stdout().lock();
    out.write_all(&(bytes.len() as u32).to_le_bytes())?;
    out.write_all(&bytes)?;
    out.flush()
}
fn main() {
    if let Err(error) = run() {
        eprintln!("Browser host: {error}");
        std::process::exit(1);
    }
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let path = if let Some(p) = std::env::var_os("LOCAL_ASSISTANT_TOOLS_DB") {
        PathBuf::from(p)
    } else {
        #[cfg(target_os = "macos")]
        let folder = PathBuf::from(std::env::var_os("HOME").ok_or("Missing HOME")?)
            .join("Library/Application Support/com.yiome.local-assistant");
        #[cfg(windows)]
        let folder = PathBuf::from(std::env::var_os("APPDATA").ok_or("Missing APPDATA")?)
            .join("com.yiome.local-assistant");
        #[cfg(all(unix, not(target_os = "macos")))]
        let folder = std::env::var_os("XDG_DATA_HOME")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share")
            })
            .join("com.yiome.local-assistant");
        folder.join("tools.sqlite3")
    };
    let store = Arc::new(Mutex::new(Store::open(&path)?));
    let incoming = store.clone();
    std::thread::spawn(move || {
        let mut input = std::io::stdin().lock();
        loop {
            let mut header = [0u8; 4];
            if input.read_exact(&mut header).is_err() {
                std::process::exit(0);
            }
            let len = u32::from_le_bytes(header) as usize;
            if len > 100_000 {
                std::process::exit(1);
            }
            let mut body = vec![0; len];
            if input.read_exact(&mut body).is_err() {
                std::process::exit(1);
            }
            let Ok(v) = serde_json::from_slice::<Value>(&body) else {
                continue;
            };
            let Ok(store) = incoming.lock() else { break };
            if v["type"] == "hello" {
                let _ = store.cache_put(
                    "browser:connected",
                    &json!({"browser":v["browser"],"connected":true}),
                    5,
                );
            } else if let Some(id) = v["id"].as_str() {
                let _ = store.db.execute(
                    "UPDATE browser_jobs SET result=?2,state='done' WHERE id=?1 AND state='sent'",
                    params![id, v.to_string()],
                );
            }
        }
    });
    send(&json!({"type":"ready"}))?;
    loop {
        let jobs = {
            let store = store.lock().map_err(|_| "Store poisoned")?;
            let now = chrono::Utc::now().timestamp_millis();
            store.db.execute_batch("BEGIN IMMEDIATE")?;
            let mut stmt=store.db.prepare("SELECT id,body,expires FROM browser_jobs WHERE state='pending' AND expires>?1 ORDER BY rowid LIMIT 5")?;
            let jobs = stmt
                .query_map([now], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            for (id, _, _) in &jobs {
                store.db.execute(
                    "UPDATE browser_jobs SET state='sent' WHERE id=?1 AND state='pending'",
                    [id],
                )?;
            }
            store.db.execute_batch("COMMIT")?;
            jobs
        };
        for (id, body, expires) in jobs {
            let call: Value = serde_json::from_str(&body)?;
            send(&json!({"id":id,"call":call,"expires":expires}))?;
        }
        std::thread::sleep(std::time::Duration::from_millis(75));
    }
}

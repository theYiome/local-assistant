use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use tauri::{Emitter, Manager};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, Command},
    sync::{oneshot, Mutex},
};

pub struct BridgeManager {
    slot: Mutex<Option<Arc<Bridge>>>,
    stopping: AtomicBool,
}
impl BridgeManager {
    pub fn new() -> Self {
        Self {
            slot: Mutex::new(None),
            stopping: AtomicBool::new(false),
        }
    }
    pub async fn call(
        &self,
        app: &tauri::AppHandle,
        method: &str,
        params: Value,
    ) -> Result<Value, String> {
        if self.stopping.load(Ordering::Relaxed) {
            return Err("Assistant is stopping.".into());
        }
        if !cfg!(target_os = "macos") {
            return Err(
                "This platform adapter is not implemented in the Mac-first prototype.".into(),
            );
        }
        let bridge = {
            let mut slot = self.slot.lock().await;
            if self.stopping.load(Ordering::Relaxed) {
                return Err("Assistant is stopping.".into());
            }
            if slot
                .as_ref()
                .is_none_or(|b| !b.alive.load(Ordering::Relaxed))
            {
                *slot = Some(Bridge::start(app)?);
            }
            slot.as_ref().unwrap().clone()
        };
        let result = bridge.call(method, params).await;
        #[cfg(debug_assertions)]
        if let Err(error) = &result {
            eprintln!("Adapter {method}: {error}");
        }
        result
    }
    pub async fn interrupt(&self) {
        if let Some(bridge) = self.slot.lock().await.take() {
            bridge.alive.store(false, Ordering::Relaxed);
            let mut child = bridge._child.lock().await;
            let _ = child.start_kill();
            crate::process_cleanup::wait_for_exit(&mut child, std::time::Duration::from_secs(1));
        }
    }
    pub async fn shutdown(&self) {
        self.stopping.store(true, Ordering::Relaxed);
        let owned = self.slot.lock().await.take();
        if let Some(bridge) = owned {
            bridge.alive.store(false, Ordering::Relaxed);
            let mut child = bridge._child.lock().await;
            let _ = child.start_kill();
            crate::process_cleanup::wait_for_exit(&mut child, std::time::Duration::from_secs(2));
        }
    }
}
type Pending = Arc<Mutex<HashMap<String, oneshot::Sender<Result<Value, String>>>>>;
struct Bridge {
    stdin: Mutex<ChildStdin>,
    _child: Mutex<Child>,
    pending: Pending,
    alive: Arc<AtomicBool>,
}
impl Bridge {
    fn start(app: &tauri::AppHandle) -> Result<Arc<Self>, String> {
        let packaged = app
            .path()
            .resource_dir()
            .map_err(|e| e.to_string())?
            .join("native/assistant-bridge");
        let dev = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../native/macos/bin/assistant-bridge");
        let path = if cfg!(debug_assertions) && dev.exists() {
            dev
        } else {
            packaged
        };
        let mut child = Command::new(path)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::inherit())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("Cannot launch Mac adapter: {e}"))?;
        let stdin = child.stdin.take().ok_or("Missing adapter input")?;
        let stdout = child.stdout.take().ok_or("Missing adapter output")?;
        let pending: Pending = Arc::new(Mutex::new(HashMap::new()));
        let alive = Arc::new(AtomicBool::new(true));
        let (p, a, handle) = (pending.clone(), alive.clone(), app.clone());
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Ok(v) = serde_json::from_str::<Value>(&line) {
                    if let Some(id) = v["id"].as_str() {
                        if let Some(tx) = p.lock().await.remove(id) {
                            let result = if v["ok"] == true {
                                Ok(v["result"].clone())
                            } else {
                                Err(v["error"].as_str().unwrap_or("Adapter failed").to_owned())
                            };
                            let _ = tx.send(result);
                        }
                    } else if v["event"].is_string() && a.load(Ordering::Relaxed) {
                        let _ = handle.emit("native-event", v.clone());
                        if v["event"] == "voice-state" {
                            if let Some(tray) = handle.tray_by_id("assistant") {
                                let phase = v["phase"].as_str().unwrap_or("off");
                                let _ =
                                    tray.set_tooltip(Some(format!("Local Assistant · {phase}")));
                            }
                        }
                        if matches!(
                            v["event"].as_str(),
                            Some("voice-command" | "voice-cancelled" | "voice-error")
                        ) {
                            let app = handle.clone();
                            tokio::spawn(async move {
                                app.state::<crate::service::AppState>()
                                    .native_voice_event(v)
                                    .await;
                            });
                        }
                    }
                }
            }
            a.store(false, Ordering::Relaxed);
            for (_, tx) in p.lock().await.drain() {
                let _=tx.send(Err("Mac adapter stopped. The next request will restart it; actions are never automatically retried.".into()));
            }
        });
        Ok(Arc::new(Self {
            stdin: Mutex::new(stdin),
            _child: Mutex::new(child),
            pending,
            alive,
        }))
    }
    async fn call(&self, method: &str, params: Value) -> Result<Value, String> {
        let timeout = std::time::Duration::from_secs(
            if method == "listen"
                || method == "voice_configure"
                || method == "request_calendar"
                || method == "request_media"
            {
                120
            } else {
                25
            },
        );
        self.call_with_timeout(method, params, timeout).await
    }
    async fn call_with_timeout(
        &self,
        method: &str,
        params: Value,
        timeout: std::time::Duration,
    ) -> Result<Value, String> {
        let id = uuid::Uuid::new_v4().to_string();
        let (tx, rx) = oneshot::channel();
        self.pending.lock().await.insert(id.clone(), tx);
        let bytes = format!("{}\n", json!({"id":id,"method":method,"params":params}));
        if let Err(e) = self.stdin.lock().await.write_all(bytes.as_bytes()).await {
            self.pending.lock().await.remove(&id);
            self.alive.store(false, Ordering::Relaxed);
            return Err(e.to_string());
        }
        match tokio::time::timeout(timeout, rx).await {
            Ok(Ok(result)) => result,
            _ => {
                self.pending.lock().await.remove(&id);
                self.alive.store(false, Ordering::Relaxed);
                // An authorization callback must never start capture after its caller timed out.
                let mut child = self._child.lock().await;
                let _ = child.start_kill();
                let _ = tokio::time::timeout(std::time::Duration::from_secs(2), child.wait()).await;
                Err("Adapter request timed out and was stopped. It was not retried.".into())
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    #[tokio::test]
    async fn interrupt_reaps_a_stalled_helper_without_disabling_future_requests() {
        let mut child = Command::new("sleep")
            .arg("10")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let bridge = Arc::new(Bridge {
            stdin: Mutex::new(stdin),
            _child: Mutex::new(child),
            pending: Arc::new(Mutex::new(HashMap::new())),
            alive: Arc::new(AtomicBool::new(true)),
        });
        let manager = BridgeManager {
            slot: Mutex::new(Some(bridge.clone())),
            stopping: AtomicBool::new(false),
        };
        manager.interrupt().await;
        assert!(manager.slot.lock().await.is_none());
        assert!(!manager.stopping.load(Ordering::Relaxed));
        assert!(!bridge.alive.load(Ordering::Relaxed));
        assert!(bridge._child.lock().await.try_wait().unwrap().is_some());
    }
    #[tokio::test]
    async fn timeout_stops_the_helper_before_a_late_permission_callback_can_capture() {
        let mut child = Command::new("sleep")
            .arg("10")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let bridge = Bridge {
            stdin: Mutex::new(stdin),
            _child: Mutex::new(child),
            pending: Arc::new(Mutex::new(HashMap::new())),
            alive: Arc::new(AtomicBool::new(true)),
        };
        let result = bridge
            .call_with_timeout(
                "voice_configure",
                json!({}),
                std::time::Duration::from_millis(25),
            )
            .await;
        assert!(result.unwrap_err().contains("was stopped"));
        assert!(!bridge.alive.load(Ordering::Relaxed));
        assert!(bridge._child.lock().await.try_wait().unwrap().is_some());
        assert!(bridge.pending.lock().await.is_empty());
    }
}

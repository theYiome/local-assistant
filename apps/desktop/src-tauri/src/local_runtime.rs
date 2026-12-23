use assistant_planner::{local_status, validate_local, DEFAULT_ENDPOINT};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{
    process::{Child, Command},
    sync::Mutex,
};

#[derive(Default)]
pub struct LocalRuntime(Mutex<Option<Child>>);

impl LocalRuntime {
    pub async fn shutdown(&self) {
        let Some(mut child) = self.0.lock().await.take() else {
            return;
        };
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        #[cfg(unix)]
        if let Some(pid) = child.id() {
            // Only signal the unreaped process owned by this app. SIGTERM lets
            // Ollama stop its model runner before the desktop process exits.
            unsafe {
                libc::kill(pid as libc::pid_t, libc::SIGTERM);
            }
        }
        #[cfg(not(unix))]
        let _ = child.start_kill();
        if !crate::process_cleanup::wait_for_exit(&mut child, Duration::from_secs(3)) {
            let _ = child.start_kill();
            crate::process_cleanup::wait_for_exit(&mut child, Duration::from_secs(1));
        }
    }

    /// Reuse an external service when present; otherwise own a loopback-only child.
    pub async fn ensure(
        &self,
        endpoint: &str,
        model: &str,
        directory: &Path,
    ) -> Result<(), String> {
        let endpoint = validate_local(endpoint, model)?;
        let mut child = self.0.lock().await;
        if local_status(&endpoint, model).await.is_ok() {
            return Ok(());
        }
        if endpoint != DEFAULT_ENDPOINT {
            return Err("Start Ollama at the configured address, or use http://127.0.0.1:11434 for automatic startup.".into());
        }
        if child
            .as_mut()
            .is_some_and(|p| matches!(p.try_wait(), Ok(None)))
        {
            return Err("Ollama is starting. Check the connection again shortly.".into());
        }
        std::fs::create_dir_all(directory)
            .map_err(|_| "Could not create the local runtime log directory.")?;
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(directory.join("ollama.log"))
            .map_err(|_| "Could not open the local runtime log.")?;
        let error_log = log
            .try_clone()
            .map_err(|_| "Could not open the local runtime log.")?;
        *child = Some(Command::new(binary())
            .arg("serve")
            .env("OLLAMA_HOST", "127.0.0.1:11434")
            .env("OLLAMA_NO_CLOUD", "1")
            .env("OLLAMA_CONTEXT_LENGTH", "4096")
            .env("OLLAMA_NUM_PARALLEL", "1")
            .env("OLLAMA_MAX_LOADED_MODELS", "1")
            .env("OLLAMA_KEEP_ALIVE", "-1")
            .stdin(Stdio::null()).stdout(log).stderr(error_log).kill_on_drop(true)
            .spawn().map_err(|_| "Ollama is not installed. Run pnpm models:setup in the project, then check the connection.".to_owned())?);
        for _ in 0..30 {
            tokio::time::sleep(Duration::from_millis(200)).await;
            if local_status(&endpoint, model).await.is_ok() {
                return Ok(());
            }
            if child
                .as_mut()
                .is_none_or(|p| !matches!(p.try_wait(), Ok(None)))
            {
                break;
            }
        }
        Err("Ollama did not start. See ollama.log in the app data folder.".into())
    }
}

fn binary() -> PathBuf {
    if let Some(path) = std::env::var_os("OLLAMA_BIN") {
        return path.into();
    }
    let mut paths = vec![];
    if let Some(home) = std::env::var_os("HOME") {
        paths.push(PathBuf::from(home).join(".local/bin/ollama"));
    }
    if cfg!(target_os = "macos") {
        paths.extend(
            [
                "/Applications/Ollama.app/Contents/Resources/ollama",
                "/opt/homebrew/bin/ollama",
                "/usr/local/bin/ollama",
            ]
            .map(PathBuf::from),
        );
    }
    paths
        .into_iter()
        .find(|p| p.is_file())
        .unwrap_or_else(|| "ollama".into())
}

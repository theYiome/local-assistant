use std::time::{Duration, Instant};
use tokio::process::Child;

// Native Quit can run while the UI thread is already exiting. Reap owned children
// directly: waiting on Tokio's SIGCHLD/timer driver here can stall final teardown.
pub fn wait_for_exit(child: &mut Child, limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(_)) | Err(_) => return true,
            Ok(None) if Instant::now() >= deadline => return false,
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[tokio::test(flavor = "current_thread")]
    async fn shutdown_reaps_a_child_without_advancing_the_async_driver() {
        let mut child = tokio::process::Command::new("sleep")
            .arg("10")
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        child.start_kill().unwrap();
        let start = Instant::now();
        assert!(wait_for_exit(&mut child, Duration::from_secs(1)));
        assert!(child.try_wait().unwrap().is_some());
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}

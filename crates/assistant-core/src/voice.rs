//! Portable voice turn admission and truthful outcome feedback.
use std::collections::VecDeque;

#[derive(Default)]
pub struct VoiceGate {
    pub enabled: bool,
    pub active: Option<(String, Option<String>)>,
    seen: VecDeque<String>,
}
impl VoiceGate {
    pub fn begin(&mut self, id: &str, text: &str, target: Option<String>) -> bool {
        if !self.enabled
            || self.active.is_some()
            || self.seen(id)
            || id.is_empty()
            || id.len() > 100
            || text.trim().is_empty()
            || text.len() > 1000
        {
            return false;
        }
        self.seen.push_back(id.into());
        while self.seen.len() > 128 {
            self.seen.pop_front();
        }
        self.active = Some((id.into(), target));
        true
    }
    pub fn seen(&self, id: &str) -> bool {
        self.seen.iter().any(|v| v == id)
    }
    pub fn current(&self, id: &str) -> bool {
        self.enabled && self.active.as_ref().is_some_and(|v| v.0 == id)
    }
    pub fn target(&self, id: &str) -> Option<String> {
        self.active
            .as_ref()
            .filter(|v| v.0 == id)
            .and_then(|v| v.1.clone())
    }
    pub fn finish(&mut self, id: &str) {
        if self.active.as_ref().is_some_and(|v| v.0 == id) {
            self.active = None;
        }
    }
    pub fn cancel(&mut self, id: &str) {
        if !id.is_empty() && id.len() <= 100 && !self.seen(id) {
            self.seen.push_back(id.into());
            while self.seen.len() > 128 {
                self.seen.pop_front();
            }
        }
        self.finish(id);
    }
    pub fn disable(&mut self) {
        self.enabled = false;
        self.active = None;
    }
}

pub fn result_status(completed: usize, last: &str, total: usize) -> &'static str {
    if completed == total && last == "completed" {
        "completed"
    } else if completed > 0 {
        "partial"
    } else if last == "pending" {
        "pending"
    } else if last == "blocked" || last == "unsupported" {
        "blocked"
    } else {
        "failed"
    }
}
pub fn cue_for_status(status: &str) -> &'static str {
    match status {
        "completed" => "success",
        "proposal" | "pending" | "partial" | "needs_planner" | "answer" => "attention",
        _ => "failure",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicate_or_overlapping_turns_never_run_twice() {
        let mut gate = VoiceGate {
            enabled: true,
            ..Default::default()
        };
        assert!(gate.begin("one", "system info", Some("original-window".into())));
        assert!(!gate.begin("one", "system info", None));
        assert!(!gate.begin("two", "system info", None));
        assert_eq!(gate.target("one").as_deref(), Some("original-window"));
        gate.finish("stale");
        assert!(gate.current("one"));
        gate.finish("one");
        assert!(!gate.begin("one", "system info", None));
        assert!(gate.begin("two", "system info", None));
    }
    #[test]
    fn mute_and_cancellation_reject_late_transcripts_and_results() {
        let mut gate = VoiceGate {
            enabled: true,
            ..Default::default()
        };
        assert!(gate.begin("one", "open Calculator", None));
        gate.disable();
        assert!(!gate.current("one"));
        assert!(!gate.begin("late", "open Calculator", None));
        gate.enabled = true;
        gate.cancel("late-cancelled");
        assert!(!gate.begin("late-cancelled", "system info", None));
        assert!(!gate.begin("one", "open Calculator", None));
        assert!(gate.begin("new", "system info", None));
        gate.finish("one");
        assert!(gate.current("new"));
    }
    #[test]
    fn pending_and_partial_execution_never_sound_successful() {
        assert_eq!(result_status(0, "pending", 1), "pending");
        assert_eq!(result_status(1, "pending", 2), "partial");
        assert_eq!(result_status(1, "failed", 2), "partial");
        assert_eq!(result_status(0, "unsupported", 1), "blocked");
        assert_eq!(result_status(0, "failed", 1), "failed");
        assert_eq!(result_status(2, "completed", 2), "completed");
        for status in [
            "pending",
            "partial",
            "proposal",
            "needs_planner",
            "blocked",
            "failed",
            "cancelled",
            "answer",
        ] {
            assert_ne!(cue_for_status(status), "success");
        }
    }
    #[test]
    fn disabled_or_invalid_input_cannot_start_a_turn() {
        let mut gate = VoiceGate::default();
        assert!(!gate.begin("one", "system info", None));
        gate.enabled = true;
        assert!(!gate.begin("", "system info", None));
        assert!(!gate.begin("one", "  ", None));
        assert!(!gate.begin("one", &"x".repeat(1001), None));
    }
}

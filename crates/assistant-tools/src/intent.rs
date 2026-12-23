//! Deliberately narrow grammar. Compound/negated controls go to the planner.
use crate::Call;
use regex::Regex;
use serde_json::{json, Value};
fn call(id: &str, arguments: Value) -> Call {
    Call {
        tool_id: id.into(),
        arguments,
    }
}
/// Narrow live-state questions go straight to an observation.
pub fn live_read(input: &str) -> Option<Call> {
    let q = input.to_lowercase();
    let q = q.trim().trim_end_matches(['?', '!', '.']);
    if q.split(|c: char| !c.is_alphanumeric())
        .any(|w| ["no", "not", "don", "dont", "never", "unless", "except"].contains(&w))
        || ["how to", "how can i", "how do i"]
            .iter()
            .any(|s| q.contains(s))
    {
        return None;
    }
    if let Some(body) = q
        .strip_prefix("how much is ")
        .or_else(|| q.strip_prefix("what is "))
    {
        let expression = body
            .replace("multiplied by", "*")
            .replace("divided by", "/")
            .replace("times", "*")
            .replace("plus", "+")
            .replace("minus", "-")
            .replace('×', "*")
            .replace('÷', "/")
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>();
        if expression.len() <= 300
            && expression.chars().any(|c| c.is_ascii_digit())
            && expression
                .chars()
                .all(|c| c.is_ascii_digit() || "()+-*/.^".contains(c))
        {
            return Some(call("calculate", json!({"expression":expression})));
        }
    }
    if q.contains("network")
        && ["address", "interface", "status"]
            .iter()
            .any(|s| q.contains(s))
        && (["show ", "list ", "get ", "check "]
            .iter()
            .any(|s| q.starts_with(s))
            || ["my ", "current ", "active "].iter().any(|s| q.contains(s)))
        && ![" and ", " then ", " after ", " before ", ";", "&", "\n"]
            .iter()
            .any(|s| q.contains(s))
    {
        return Some(call("network.status.get", json!({})));
    }
    None
}
pub fn parse(input: &str) -> Option<Call> {
    let original = input.trim().trim_end_matches(['.', '?', '!']);
    let lower = original.to_lowercase();
    let q = lower
        .strip_prefix("please ")
        .unwrap_or(&lower)
        .trim_end_matches(" please");
    // These payloads are user-authored data; preserve their original case and punctuation.
    for (prefix, id, key) in [
        ("remember that ", "memory.remember", "text"),
        ("remember ", "memory.remember", "text"),
        ("take a note ", "note.create", "text"),
        ("note ", "note.create", "text"),
        ("search the web for ", "web.research", "question"),
        ("search for ", "web.research", "question"),
        ("look up ", "web.research", "question"),
        ("calculate ", "calculate", "expression"),
        ("copy to clipboard ", "clipboard.write", "text"),
    ] {
        if lower.starts_with(prefix) {
            let value = original.get(prefix.len()..)?.trim();
            return (!value.is_empty()).then(|| call(id, json!({key:value})));
        }
    }
    let timed =
        Regex::new(r"(?i)^remind me to (.{1,500}) in (\d+) (second|minute|hour|day)s?$").unwrap();
    let before =
        Regex::new(r"(?i)^remind me in (\d+) (second|minute|hour|day)s? to (.{1,500})$").unwrap();
    let reminder = timed
        .captures(original)
        .map(|c| (c[1].to_owned(), c[2].to_owned(), c[3].to_lowercase()))
        .or_else(|| {
            before
                .captures(original)
                .map(|c| (c[3].to_owned(), c[1].to_owned(), c[2].to_lowercase()))
        });
    if let Some((text, number, unit)) = reminder {
        let factor = match unit.as_str() {
            "day" => 86400,
            "hour" => 3600,
            "minute" => 60,
            _ => 1,
        };
        let seconds = number.parse::<u64>().ok()?.checked_mul(factor)?;
        if !(1..=604800).contains(&seconds) {
            return None;
        }
        let due = (chrono::Utc::now() + chrono::Duration::seconds(seconds as i64)).to_rfc3339();
        return Some(call("reminder.create", json!({"text":text,"due":due})));
    }
    if let Some(text) = lower.strip_prefix("remind me to ") {
        if text.trim().is_empty() {
            return None;
        }
        if [
            " in ", " at ", " on ", "today", "tomorrow", "next ", " and ", " then ",
        ]
        .iter()
        .any(|w| text.contains(w))
        {
            return None;
        }
        return Some(call(
            "reminder.create",
            json!({"text":original.get("remind me to ".len()..)?.trim()}),
        ));
    }
    for (prefix, id) in [
        ("find notes about ", "note.search"),
        ("search notes for ", "note.search"),
        ("what do you remember about ", "memory.search"),
    ] {
        if let Some(value) = q.strip_prefix(prefix) {
            return Some(call(id, json!({"query":value})));
        }
    }
    let mappings: [(&[&str], &str, Value); 25] = [
        (
            &[
                "keep this computer awake",
                "keep the computer awake",
                "keep awake",
            ],
            "system.keep_awake.set",
            json!({"enabled":true}),
        ),
        (
            &["allow idle sleep", "stop keeping awake"],
            "system.keep_awake.set",
            json!({"enabled":false}),
        ),
        (
            &["network status", "what is my ip address"],
            "network.status.get",
            json!({}),
        ),
        (
            &[
                "what apps are running",
                "which apps are running",
                "what apps are open",
                "which applications are open",
                "list running apps",
                "list open apps",
                "what is running",
            ],
            "app.running.list",
            json!({}),
        ),
        (
            &["what app is active", "which app is active", "current app"],
            "app.active.get",
            json!({}),
        ),
        (
            &[
                "what is the volume",
                "what's the volume",
                "current volume",
                "volume level",
            ],
            "audio.volume.get",
            json!({}),
        ),
        (
            &[
                "make it quieter",
                "quieter",
                "volume down",
                "turn the volume down",
            ],
            "audio.volume.adjust",
            json!({"delta_points":-10}),
        ),
        (
            &[
                "make it louder",
                "louder",
                "volume up",
                "turn the volume up",
            ],
            "audio.volume.adjust",
            json!({"delta_points":10}),
        ),
        (
            &["mute", "mute sound", "mute audio"],
            "audio.mute.set",
            json!({"muted":true}),
        ),
        (
            &["unmute", "unmute sound", "unmute audio"],
            "audio.mute.set",
            json!({"muted":false}),
        ),
        (
            &["pause", "pause music", "pause playback"],
            "media.pause",
            json!({}),
        ),
        (
            &["play", "resume", "resume music", "resume playback"],
            "media.play",
            json!({}),
        ),
        (
            &["next", "next track", "next song", "skip song"],
            "media.next",
            json!({}),
        ),
        (
            &["previous track", "previous song"],
            "media.previous",
            json!({}),
        ),
        (
            &[
                "what is playing",
                "what's playing",
                "what song is this",
                "what is this song",
            ],
            "media.state.get",
            json!({}),
        ),
        (
            &["list players", "media players"],
            "media.players.list",
            json!({}),
        ),
        (
            &[
                "what time is it",
                "what is the time",
                "what is the date",
                "what day is it",
                "time now",
            ],
            "time.get",
            json!({}),
        ),
        (
            &[
                "list timers",
                "show timers",
                "how much time is left",
                "timer status",
            ],
            "timer.list",
            json!({}),
        ),
        (
            &["cancel timer", "cancel the timer"],
            "timer.control",
            json!({"operation":"cancel"}),
        ),
        (
            &["pause timer", "pause the timer"],
            "timer.control",
            json!({"operation":"pause"}),
        ),
        (
            &["resume timer", "resume the timer"],
            "timer.control",
            json!({"operation":"resume"}),
        ),
        (
            &["list reminders", "show reminders"],
            "reminder.list",
            json!({}),
        ),
        (
            &["what is on my clipboard", "read clipboard"],
            "clipboard.read",
            json!({}),
        ),
        (
            &["stop", "stop speaking", "cancel command", "be quiet"],
            "assistant.stop",
            json!({}),
        ),
        (
            &["show capabilities", "what can you do", "list tools"],
            "capabilities.list",
            json!({}),
        ),
    ];
    for (phrases, id, args) in mappings {
        if phrases.contains(&q) {
            return Some(call(id, args));
        }
    }
    if ["don't ", "do not ", "never "]
        .iter()
        .any(|p| q.starts_with(p))
    {
        return None;
    }
    let re=Regex::new(r"^(?:set |start )?(?:a |an )?(\d+)\s*(second|minute|hour)s? timer(?: (?:called|for) (.{1,80}))?$").unwrap();
    let other=Regex::new(r"^(?:set |start )?(?:a )?timer (?:for )?(\d+) (second|minute|hour)s?(?: called (.{1,80}))?$").unwrap();
    if let Some(c) = re.captures(q).or_else(|| other.captures(q)) {
        let n: u64 = c[1].parse().ok()?;
        let factor = match &c[2] {
            "hour" => 3600,
            "minute" => 60,
            _ => 1,
        };
        let seconds = n.checked_mul(factor)?;
        if !(1..=604800).contains(&seconds) {
            return None;
        }
        let mut a = json!({"seconds":seconds});
        if let Some(label) = c.get(3) {
            a["label"] = json!(label.as_str());
        }
        return Some(call("timer.create", a));
    }
    if let Some(place) = q
        .strip_prefix("weather in ")
        .or_else(|| q.strip_prefix("what is the weather in "))
        .or_else(|| q.strip_prefix("what's the weather in "))
        .or_else(|| q.strip_prefix("is it raining in "))
        .or_else(|| q.strip_prefix("is it snowing in "))
    {
        return Some(call("weather.forecast", json!({"place":place})));
    }
    if let Some(v) = q.strip_prefix("add ").and_then(|s| {
        s.strip_suffix(" to my shopping list")
            .or_else(|| s.strip_suffix(" to shopping list"))
    }) {
        return Some(call("task.add", json!({"text":v,"list":"shopping"})));
    }
    if matches!(
        q,
        "shopping list" | "read my shopping list" | "show shopping list"
    ) {
        return Some(call("task.list", json!({"list":"shopping"})));
    }
    live_read(original)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn relative_reminders_schedule_alerts_without_losing_payload_case() {
        for phrase in [
            "remind me to Call Alex in 10 minutes",
            "remind me in 10 minutes to Call Alex",
        ] {
            let call = parse(phrase).unwrap();
            assert_eq!(call.tool_id, "reminder.create");
            assert_eq!(call.arguments["text"], "Call Alex");
            let due = chrono::DateTime::parse_from_rfc3339(call.arguments["due"].as_str().unwrap())
                .unwrap()
                .timestamp();
            assert!((599..=601).contains(&(due - chrono::Utc::now().timestamp())));
        }
        assert!(parse("remind me to Call Alex tomorrow at 3 PM").is_none());
        assert!(parse("remind me to Call Alex in 999999999 days").is_none());
    }
    #[test]
    fn routes_only_complete_controls_and_preserves_payload() {
        assert_eq!(
            live_read("Show the current network addresses")
                .unwrap()
                .tool_id,
            "network.status.get"
        );
        assert_eq!(
            live_read("How much is 15 times 4?").unwrap().arguments["expression"],
            "15*4"
        );
        assert!(live_read("What is 15 times 4 and then pause music").is_none());
        for q in [
            "What is network address translation?",
            "Don't show my network addresses",
            "Show network addresses and pause music",
        ] {
            assert!(live_read(q).is_none());
        }
        assert_eq!(parse("MUTE").unwrap().arguments["muted"], true);
        assert_eq!(
            parse("set a timer for 5 minutes").unwrap().arguments["seconds"],
            300
        );
        assert_eq!(
            parse("Is it raining in Malmö, Sweden?").unwrap().tool_id,
            "weather.forecast"
        );
        assert_eq!(
            parse("note Do not forget my COFFEE").unwrap().arguments["text"],
            "Do not forget my COFFEE"
        );
        for p in [
            "don't pause",
            "pause and next",
            "make it quieter tomorrow",
            "set a timer for 999999 hours",
            "not now",
        ] {
            assert!(parse(p).is_none(), "{p}");
        }
    }
}

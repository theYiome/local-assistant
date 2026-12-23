use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::OnceLock;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    Read,
    LocalWrite,
    SystemWrite,
    ExternalWrite,
}
#[derive(Clone, Debug, Serialize)]
pub struct ToolSpec {
    pub id: String,
    pub description: String,
    pub input_schema: Value,
    pub effect: Effect,
    pub adapter: String,
    pub retry_safe: bool,
    pub learnable: bool,
    pub timeout_ms: u64,
}
fn field(kind: &str) -> Value {
    match kind {
        "percent" => json!({"type":"integer","minimum":0,"maximum":100}),
        "delta" => json!({"type":"integer","minimum":-100,"maximum":100}),
        "seconds" => json!({"type":"integer","minimum":1,"maximum":604800}),
        "limit" => json!({"type":"integer","minimum":1,"maximum":50}),
        "bool" => json!({"type":"boolean"}),
        "text" => json!({"type":"string","minLength":1,"maxLength":4000}),
        "query" => json!({"type":"string","minLength":1,"maxLength":500}),
        "number" => json!({"type":"number","minimum":-1e12,"maximum":1e12}),
        "position" => json!({"type":"number","minimum":0,"maximum":86400}),
        "string" => json!({"type":"string","minLength":1,"maxLength":2048}),
        _ if kind.contains('/') => {
            json!({"type":"string","enum":kind.split('/').collect::<Vec<_>>()})
        }
        _ => panic!("Unknown schema field {kind}"),
    }
}
fn build() -> Vec<ToolSpec> {
    use Effect::*;
    let rows: &[(&str, &str, &str, Effect, &str, bool, bool)] = &[
        (
            "capabilities.list",
            "List live tool availability",
            "",
            Read,
            "runtime",
            true,
            false,
        ),
        (
            "tool.find",
            "Find relevant supported tools",
            "query:query",
            Read,
            "runtime",
            true,
            false,
        ),
        ("tool.describe", "Read the exact contract for a named tool", "tool_id:string", Read, "runtime", true, false),
        ("connections.status", "Read browser, media, calendar and search connection state without requesting permissions", "", Read, "runtime", true, false),
        ("discovery.refresh", "Rescan installed applications and tool availability", "", Read, "runtime", true, false),
        ("system.keep_awake.set", "Prevent idle system sleep while the assistant runs; display sleep is allowed; does not override lid closure", "enabled:bool", SystemWrite, "native", true, true),
        ("network.status.get", "Read active network interfaces and addresses; does not prove Internet connectivity", "", Read, "native", true, false),
        (
            "permissions.status",
            "Read existing OS permissions",
            "",
            Read,
            "native",
            true,
            false,
        ),
        (
            "app.running.list",
            "List running apps, never installed apps",
            "limit?:limit",
            Read,
            "native",
            true,
            false,
        ),
        (
            "app.active.get",
            "Read captured foreground app",
            "",
            Read,
            "native",
            true,
            false,
        ),
        (
            "app.focus",
            "Focus a running app by discovered ID",
            "app_id:string",
            SystemWrite,
            "native",
            true,
            true,
        ),
        (
            "audio.volume.get",
            "Read output volume and mute",
            "",
            Read,
            "native",
            true,
            false,
        ),
        (
            "audio.volume.adjust",
            "Read/clamp/change output volume by percentage points",
            "delta_points:delta",
            SystemWrite,
            "native",
            false,
            true,
        ),
        (
            "audio.mute.set",
            "Set explicit system mute",
            "muted:bool",
            SystemWrite,
            "native",
            true,
            true,
        ),
        (
            "audio.devices.list",
            "List available audio outputs",
            "",
            Read,
            "native",
            true,
            false,
        ),
        (
            "audio.output.select",
            "Select a discovered output device",
            "device_id:string",
            SystemWrite,
            "native",
            true,
            true,
        ),
        (
            "media.players.list",
            "List running supported players",
            "",
            Read,
            "native",
            true,
            false,
        ),
        (
            "media.state.get",
            "Read track and state from a running player",
            "player_id?:string",
            Read,
            "native",
            true,
            false,
        ),
        (
            "media.play",
            "Resume a running player; does not launch apps",
            "player_id?:string",
            SystemWrite,
            "native",
            true,
            true,
        ),
        (
            "media.pause",
            "Pause a running player",
            "player_id?:string",
            SystemWrite,
            "native",
            true,
            true,
        ),
        (
            "media.next",
            "Advance exactly once; no automatic retries",
            "player_id?:string",
            SystemWrite,
            "native",
            false,
            true,
        ),
        (
            "media.previous",
            "Previous track or beginning depending on player",
            "player_id?:string",
            SystemWrite,
            "native",
            false,
            true,
        ),
        (
            "media.stop",
            "Stop a supported player",
            "player_id?:string",
            SystemWrite,
            "native",
            true,
            true,
        ),
        (
            "media.seek",
            "Seek to an absolute position in seconds",
            "player_id?:string,position:position",
            SystemWrite,
            "native",
            true,
            true,
        ),
        (
            "display.list",
            "List connected displays",
            "",
            Read,
            "native",
            true,
            false,
        ),
        (
            "display.brightness.get",
            "Read built-in display brightness",
            "",
            Read,
            "native",
            true,
            false,
        ),
        (
            "display.brightness.adjust",
            "Adjust built-in brightness by points",
            "delta_points:delta",
            SystemWrite,
            "native",
            false,
            true,
        ),
        (
            "system.health.get",
            "Read memory, uptime and home-volume storage",
            "",
            Read,
            "native",
            true,
            false,
        ),
        (
            "clipboard.read",
            "Read clipboard only on request",
            "",
            Read,
            "native",
            true,
            false,
        ),
        (
            "clipboard.write",
            "Write requested plain text to clipboard",
            "text:text",
            SystemWrite,
            "native",
            true,
            false,
        ),
        (
            "selection.get",
            "Read selected text from captured accessible app",
            "",
            Read,
            "native",
            true,
            false,
        ),
        (
            "shortcut.list",
            "List installed macOS Shortcuts without running",
            "",
            Read,
            "native",
            true,
            false,
        ),
        (
            "assistant.stop",
            "Stop speech and cancel active tool work",
            "",
            LocalWrite,
            "runtime",
            true,
            false,
        ),
        (
            "assistant.status.get",
            "Read assistant state",
            "",
            Read,
            "runtime",
            true,
            false,
        ),
        (
            "assistant.listening.set",
            "Enable or mute wake listening",
            "enabled:bool",
            LocalWrite,
            "runtime",
            true,
            false,
        ),
        (
            "file.roots.list",
            "List folders explicitly granted by the user",
            "",
            Read,
            "files",
            true,
            false,
        ),
        (
            "file.search",
            "Search filenames only within granted folders",
            "query:query,root_id?:string,limit?:limit",
            Read,
            "files",
            true,
            false,
        ),
        (
            "file.metadata",
            "Read metadata from a non-expired file handle",
            "file_handle:string",
            Read,
            "files",
            true,
            false,
        ),
        (
            "file.read",
            "Read bounded UTF-8 text with line anchors",
            "file_handle:string,start_line?:seconds",
            Read,
            "files",
            true,
            false,
        ),
        (
            "file.create",
            "Create a new text file without overwrite in a granted folder",
            "root_id:string,name:string,text:text",
            LocalWrite,
            "files",
            false,
            false,
        ),
        (
            "folder.create",
            "Create a new folder without overwrite",
            "root_id:string,name:string",
            LocalWrite,
            "files",
            false,
            false,
        ),
        (
            "file.open",
            "Open a resolved file using its default app",
            "file_handle:string",
            SystemWrite,
            "files",
            true,
            false,
        ),
        (
            "file.reveal",
            "Reveal a resolved file in Finder",
            "file_handle:string",
            SystemWrite,
            "files",
            true,
            false,
        ),
        (
            "browser.tabs.list",
            "List tabs from the explicitly connected browser",
            "",
            Read,
            "browser",
            true,
            false,
        ),
        (
            "browser.tab.current",
            "Read current tab metadata",
            "",
            Read,
            "browser",
            true,
            false,
        ),
        (
            "browser.page.read",
            "Read selected/visible page text from an authorized tab",
            "tab_handle?:string,query?:query",
            Read,
            "browser",
            true,
            false,
        ),
        (
            "browser.page.find",
            "Find passages in an authorized page",
            "tab_handle:string,query:query",
            Read,
            "browser",
            true,
            false,
        ),
        (
            "browser.tab.open",
            "Open a user-requested HTTP(S) URL",
            "url:query",
            SystemWrite,
            "browser",
            false,
            false,
        ),
        (
            "browser.tab.focus",
            "Focus a tab whose URL still matches its handle",
            "tab_handle:string",
            SystemWrite,
            "browser",
            true,
            false,
        ),
        (
            "browser.tab.close",
            "Close exactly the resolved tab",
            "tab_handle:string",
            SystemWrite,
            "browser",
            false,
            false,
        ),
        (
            "browser.media.control",
            "Play/pause a single media element on an authorized page",
            "tab_handle:string,operation:play/pause",
            SystemWrite,
            "browser",
            true,
            false,
        ),
        (
            "time.get",
            "Read date and time in an IANA timezone",
            "timezone?:string",
            Read,
            "local",
            true,
            false,
        ),
        (
            "calculate",
            "Evaluate bounded arithmetic; no code or shell",
            "expression:query",
            Read,
            "local",
            true,
            false,
        ),
        (
            "units.convert",
            "Convert common compatible units",
            "value:number,from_unit:string,to_unit:string",
            Read,
            "local",
            true,
            false,
        ),
        (
            "timer.create",
            "Create a durable countdown; alerts on resume if asleep",
            "seconds:seconds,label?:string",
            LocalWrite,
            "local",
            false,
            false,
        ),
        (
            "timer.list",
            "List countdowns and remaining time",
            "",
            Read,
            "local",
            true,
            false,
        ),
        (
            "timer.control",
            "Pause/resume/cancel a timer; omit ID only when unambiguous",
            "timer_id?:string,operation:pause/resume/cancel",
            LocalWrite,
            "local",
            false,
            false,
        ),
        (
            "alarm.schedule",
            "Schedule one alarm with explicit RFC3339 time",
            "when:string,label?:string",
            LocalWrite,
            "local",
            false,
            false,
        ),
        (
            "alarm.cancel",
            "Cancel a resolved alarm",
            "alarm_id:string",
            LocalWrite,
            "local",
            true,
            false,
        ),
        (
            "reminder.create",
            "Save an app-owned reminder; optional RFC3339 due time",
            "text:text,due?:string",
            LocalWrite,
            "local",
            false,
            false,
        ),
        (
            "reminder.list",
            "List incomplete reminders",
            "limit?:limit",
            Read,
            "local",
            true,
            false,
        ),
        (
            "reminder.complete",
            "Complete a reminder by ID",
            "reminder_id:string",
            LocalWrite,
            "local",
            true,
            false,
        ),
        (
            "note.create",
            "Save a local note",
            "text:text,title?:string",
            LocalWrite,
            "local",
            false,
            false,
        ),
        (
            "note.search",
            "Find notes using local full-text retrieval",
            "query:query,limit?:limit",
            Read,
            "local",
            true,
            false,
        ),
        (
            "note.read",
            "Read a bounded saved note",
            "note_id:string",
            Read,
            "local",
            true,
            false,
        ),
        (
            "note.append",
            "Append with revision conflict protection",
            "note_id:string,text:text,revision:seconds",
            LocalWrite,
            "local",
            false,
            false,
        ),
        (
            "task.add",
            "Add an app-owned task or shopping item",
            "text:text,list?:string",
            LocalWrite,
            "local",
            false,
            false,
        ),
        (
            "task.list",
            "Read unfinished tasks",
            "list?:string,limit?:limit",
            Read,
            "local",
            true,
            false,
        ),
        (
            "task.complete",
            "Complete a task by ID",
            "task_id:string",
            LocalWrite,
            "local",
            true,
            false,
        ),
        (
            "memory.remember",
            "Save an explicitly requested fact/preference",
            "text:text",
            LocalWrite,
            "local",
            false,
            false,
        ),
        (
            "memory.search",
            "Retrieve relevant user-saved facts",
            "query:query,limit?:limit",
            Read,
            "local",
            true,
            false,
        ),
        (
            "memory.forget",
            "Delete a saved fact by ID",
            "memory_id:string",
            LocalWrite,
            "local",
            true,
            false,
        ),
        (
            "history.inspect",
            "Inspect recent tool outcomes without arguments/secrets",
            "limit?:limit",
            Read,
            "local",
            true,
            false,
        ),
        (
            "web.research",
            "Retrieve compact current evidence with source IDs; no private context",
            "question:query,depth?:quick/research,language?:en/pl,freshness?:any/day/week/month/year",
            Read,
            "web",
            true,
            false,
        ),
        (
            "web.source.read",
            "Read relevant passages from a previously returned public source",
            "source_id:string,query?:query",
            Read,
            "web",
            true,
            false,
        ),
        (
            "weather.forecast",
            "Read weather for a named city",
            "place:query",
            Read,
            "web",
            true,
            false,
        ),
        (
            "currency.reference",
            "Read NBP reference exchange rate against PLN",
            "currency:string",
            Read,
            "web",
            true,
            false,
        ),
        (
            "calendar.list",
            "List calendars after an explicit Calendar connection",
            "",
            Read,
            "native",
            true,
            false,
        ),
        (
            "calendar.agenda",
            "Read a bounded agenda with explicit RFC3339 start/end",
            "start:string,end:string,calendar_id?:string",
            Read,
            "native",
            true,
            false,
        ),
        (
            "calendar.freebusy",
            "Read busy intervals without event titles",
            "start:string,end:string,calendar_id?:string",
            Read,
            "native",
            true,
            false,
        ),
        (
            "calendar.event.prepare",
            "Prepare a personal event draft without saving it",
            "title:string,start:string,end:string,calendar_id:string",
            LocalWrite,
            "native",
            false,
            false,
        ),
        (
            "calendar.event.commit",
            "Save the exact reviewed draft once; no invitations",
            "draft_id:string",
            ExternalWrite,
            "native",
            false,
            false,
        ),
    ];
    rows.iter().map(|(id,desc,params,effect,adapter,retry,learn)| {
        let mut props=json!({});let mut required=vec![];
        for item in params.split(',').filter(|x|!x.is_empty()) {
            let (name,kind)=item.split_once(':').unwrap();let optional=name.ends_with('?');let name=name.trim_end_matches('?');
            props[name]=field(kind);if !optional { required.push(name); }
        }
        ToolSpec{id:(*id).into(),description:(*desc).into(),input_schema:json!({"type":"object","properties":props,"required":required,"additionalProperties":false}),effect:*effect,adapter:(*adapter).into(),retry_safe:*retry,learnable:*learn,timeout_ms:if *adapter=="web"{25000}else{10000}}
    }).collect()
}
pub fn specs() -> &'static [ToolSpec] {
    static SPECS: OnceLock<Vec<ToolSpec>> = OnceLock::new();
    SPECS.get_or_init(build)
}
pub fn find(id: &str) -> Option<&'static ToolSpec> {
    specs().iter().find(|s| s.id == id)
}
pub fn validate(id: &str, args: &Value) -> Result<(), String> {
    let spec = find(id).ok_or("Unknown tool; nothing was executed.")?;
    let obj = args
        .as_object()
        .ok_or("Tool arguments must be an object.")?;
    let props = spec.input_schema["properties"].as_object().unwrap();
    for r in spec.input_schema["required"].as_array().unwrap() {
        if !obj.contains_key(r.as_str().unwrap()) {
            return Err(format!("Missing {} for {id}.", r.as_str().unwrap()));
        }
    }
    for (k, v) in obj {
        let f = props
            .get(k)
            .ok_or_else(|| format!("Unexpected argument {k}."))?;
        let valid = match f["type"].as_str().unwrap() {
            "string" => v.as_str().is_some_and(|s| {
                s.chars().count() >= f["minLength"].as_u64().unwrap_or(0) as usize
                    && s.chars().count() <= f["maxLength"].as_u64().unwrap_or(1000) as usize
            }),
            "boolean" => v.is_boolean(),
            "integer" => v.as_i64().is_some_and(|n| {
                n >= f["minimum"].as_i64().unwrap() && n <= f["maximum"].as_i64().unwrap()
            }),
            "number" => v.as_f64().is_some_and(|n| {
                n.is_finite()
                    && n >= f["minimum"].as_f64().unwrap()
                    && n <= f["maximum"].as_f64().unwrap()
            }),
            _ => false,
        };
        if !valid
            || f.get("enum")
                .is_some_and(|e| !e.as_array().unwrap().contains(v))
        {
            return Err(format!("Invalid argument {k} for {id}."));
        }
    }
    Ok(())
}
pub fn relevant(query: &str) -> Vec<&'static ToolSpec> {
    let lower = query.to_lowercase();
    let domains: Vec<_> = [
        (
            "calculate",
            &[
                "times",
                "plus",
                "minus",
                "divided",
                "multiply",
                "calculate",
                "arithmetic",
            ][..],
        ),
        (
            "calendar.",
            &["calendar", "agenda", "event", "meeting", "free time"][..],
        ),
        ("browser.", &["browser", "tab", "page", "website"][..]),
        ("file.", &["file", "document", "folder"][..]),
        (
            "audio.",
            &["quiet", "loud", "sound", "volume", "mute", "lower"][..],
        ),
        (
            "media.",
            &[
                "music", "song", "track", "play", "pause", "resume", "skip", "podcast",
            ][..],
        ),
        (
            "app.",
            &["apps", "applications", "running", "active", "focus"][..],
        ),
        ("timer.", &["timer", "countdown"][..]),
        (
            "weather.",
            &[
                "weather",
                "raining",
                "rain",
                "snow",
                "forecast",
                "temperature",
            ][..],
        ),
        ("system.keep_awake.", &["awake", "sleep"][..]),
        (
            "network.",
            &["network", "connection", "wifi", "wi-fi", "internet"][..],
        ),
        ("note.", &["note", "notes"][..]),
        (
            "web.",
            &["search", "research", "latest", "look up", "online"][..],
        ),
    ]
    .into_iter()
    .filter(|(_, words)| words.iter().any(|w| lower.contains(w)))
    .map(|(d, _)| d)
    .collect();
    let words: Vec<_> = query
        .to_lowercase()
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    let mut ranked: Vec<_> = specs()
        .iter()
        .map(|s| {
            let text = format!("{} {}", s.id, s.description).to_lowercase();
            (
                words
                    .iter()
                    .filter(|w| w.len() > 2 && text.contains(w.as_str()))
                    .count()
                    + if domains.iter().any(|d| s.id.starts_with(d)) {
                        20
                    } else {
                        0
                    },
                s,
            )
        })
        .filter(|(score, _)| *score > 0)
        .collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.id.cmp(&b.1.id)));
    ranked.into_iter().take(8).map(|(_, s)| s).collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arguments_are_closed_bounded_and_typed() {
        assert!(validate("audio.volume.adjust", &json!({"delta_points":-10})).is_ok());
        for v in [
            json!({"delta_points":101}),
            json!({"delta_points":10,"shell":"bad"}),
            json!({"delta_points":1.5}),
            json!({}),
        ] {
            assert!(validate("audio.volume.adjust", &v).is_err());
        }
        assert!(validate("media.seek", &json!({"position":-2})).is_err());
        assert!(validate("unknown", &json!({})).is_err());
    }
}

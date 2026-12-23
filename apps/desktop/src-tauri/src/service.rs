#[path = "daily.rs"]
pub mod daily;
use crate::{bridge::BridgeManager, local_runtime::LocalRuntime};
use assistant_core::voice::{cue_for_status, result_status, VoiceGate};
use assistant_core::*;
use assistant_planner::{self as planner, Backend, Input, Planned, Provider};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Mutex,
    },
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{Emitter, Manager, State};

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn uid() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceSettings {
    pub enabled: bool,
    #[serde(deserialize_with = "deserialize_wake_phrase")]
    pub wake_phrase: String,
    pub sensitivity: f64,
    pub audio_feedback: bool,
    pub feedback_volume: f64,
    pub input_device: String,
}
fn deserialize_wake_phrase<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<String, D::Error> {
    let phrase = String::deserialize(deserializer)?;
    Ok(match phrase.as_str() {
        "Hey Computer" | "Hey Jarvis" => "Mimi or Lulu".into(),
        _ => phrase,
    })
}
impl Default for VoiceSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            wake_phrase: "Mimi or Lulu".into(),
            sensitivity: 0.5,
            audio_feedback: true,
            feedback_volume: 0.45,
            input_device: String::new(),
        }
    }
}
impl VoiceSettings {
    fn validate(&self) -> Result<(), String> {
        if !["Mimi or Lulu", "Mimi", "Lulu"].contains(&self.wake_phrase.as_str())
            || !self.sensitivity.is_finite()
            || !(0.0..=1.0).contains(&self.sensitivity)
            || !self.feedback_volume.is_finite()
            || !(0.0..=1.0).contains(&self.feedback_volume)
            || self.input_device.len() >= 256
        {
            return Err("Invalid voice settings.".into());
        }
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SpeechSettings {
    pub voice_id: String,
    pub rate: f64,
}
impl Default for SpeechSettings {
    fn default() -> Self {
        Self {
            voice_id: String::new(),
            rate: 1.0,
        }
    }
}
impl SpeechSettings {
    fn validate(&self) -> Result<(), String> {
        if self.voice_id.len() >= 256
            || !self.rate.is_finite()
            || !(0.75..=1.5).contains(&self.rate)
        {
            return Err("Invalid speech voice or speed.".into());
        }
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub model: String,
    pub speak_replies: bool,
    pub planner_provider: Provider,
    pub local_model: String,
    pub local_endpoint: String,
    pub voice: VoiceSettings,
    pub speech: SpeechSettings,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            model: "claude-haiku-5-5".into(),
            speak_replies: false,
            planner_provider: Provider::Local,
            local_model: planner::DEFAULT_LOCAL_MODEL.into(),
            local_endpoint: planner::DEFAULT_ENDPOINT.into(),
            voice: VoiceSettings::default(),
            speech: SpeechSettings::default(),
        }
    }
}
#[derive(Clone, Serialize)]
pub struct Proposal {
    pub id: String,
    pub phrase: String,
    pub plan: Plan,
    pub source: String,
    pub learnable: bool,
    pub voice_target: Option<String>,
}
#[derive(Clone, Serialize)]
pub struct CommandResult {
    pub id: String,
    pub route: String,
    pub status: String,
    pub detail: String,
    pub proposal: Option<Proposal>,
    pub elapsed_ms: u64,
    pub outputs: Vec<assistant_tools::Output>,
}
#[derive(Default)]
struct ExecutionOptions {
    learn: Option<String>,
    recipe_id: Option<String>,
    voice_target: Option<String>,
}
struct Data {
    apps: Vec<Application>,
    caps: Vec<Capability>,
    connections: Value,
    memory: Memory,
    memory_error: Option<String>,
    settings: Settings,
    proposals: HashMap<String, Proposal>,
    results: HashMap<String, CommandResult>,
}
pub struct AppState {
    data: Mutex<Data>,
    path: PathBuf,
    app: tauri::AppHandle,
    bridge: BridgeManager,
    execution: tokio::sync::Mutex<()>,
    planning: tokio::sync::Mutex<()>,
    local_runtime: LocalRuntime,
    shutting_down: AtomicBool,
    voice: Mutex<VoiceGate>,
    feedback_sent: Mutex<HashSet<(String, String)>>,
    tools: Mutex<Result<assistant_tools::Store, String>>,
    tool_execution: tokio::sync::Mutex<()>,
    tool_cancel: tokio::sync::Notify,
    tool_epoch: AtomicU64,
}
impl AppState {
    pub fn new(path: PathBuf, app: tauri::AppHandle) -> Self {
        let (memory, memory_error) = match Memory::load(&path) {
            Ok(m) => (m, None),
            Err(e) => (Memory::default(), Some(e)),
        };
        let settings = std::fs::read(path.with_file_name("settings.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            data: Mutex::new(Data {
                apps: vec![],
                caps: vec![],
                connections: json!({}),
                memory,
                memory_error,
                settings,
                proposals: HashMap::new(),
                results: HashMap::new(),
            }),
            tools: Mutex::new(assistant_tools::Store::open(
                &path.with_file_name("tools.sqlite3"),
            )),
            tool_execution: tokio::sync::Mutex::new(()),
            tool_cancel: tokio::sync::Notify::new(),
            tool_epoch: AtomicU64::new(0),
            path,
            app,
            bridge: BridgeManager::new(),
            execution: tokio::sync::Mutex::new(()),
            planning: tokio::sync::Mutex::new(()),
            local_runtime: LocalRuntime::default(),
            shutting_down: AtomicBool::new(false),
            voice: Mutex::new(VoiceGate::default()),
            feedback_sent: Mutex::new(HashSet::new()),
        }
    }
    pub fn begin_shutdown(&self) -> bool {
        !self.shutting_down.swap(true, Ordering::Relaxed)
    }
    pub async fn shutdown(&self) {
        self.voice.lock().unwrap().disable();
        self.bridge.shutdown().await;
        self.local_runtime.shutdown().await;
    }
    async fn native(&self, method: &str, params: Value) -> Result<Value, String> {
        self.bridge.call(&self.app, method, params).await
    }
    async fn refresh(&self) -> Result<(), String> {
        // Portable tools must not depend on a native adapter existing for the OS.
        let value = if cfg!(target_os = "macos") {
            self.native("catalog", json!({})).await?
        } else {
            json!({"apps":[],"capabilities":[]})
        };
        let apps: Vec<Application> =
            serde_json::from_value(value["apps"].clone()).map_err(|e| e.to_string())?;
        let mut caps: Vec<Capability> =
            serde_json::from_value(value["capabilities"].clone()).map_err(|e| e.to_string())?;
        let browser_connected = self.store(|s| Ok(s.browser_connected())).unwrap_or(false);
        let files_granted = self.store(|s| Ok(!s.roots()?.is_empty())).unwrap_or(false);
        for spec in assistant_tools::specs() {
            if !caps.iter().any(|c| c.id == spec.id) {
                let requires_mac = spec.adapter == "native"
                    || matches!(
                        spec.id.as_str(),
                        "assistant.listening.set"
                            | "assistant.status.get"
                            | "web.research"
                            | "file.open"
                            | "file.reveal"
                    );
                caps.push(Capability {
                    id: spec.id.clone(),
                    availability: if (requires_mac && !cfg!(target_os = "macos"))
                        || (spec.adapter == "native" && spec.id != "permissions.status")
                    {
                        "unsupported".into()
                    } else if (spec.adapter == "browser" && !browser_connected)
                        || (spec.id == "web.research"
                            && value["connections"]["brave_key_configured"] != true)
                    {
                        "connection_required".into()
                    } else if spec.adapter == "files"
                        && spec.id != "file.roots.list"
                        && !files_granted
                    {
                        "permission_required".into()
                    } else {
                        "available".into()
                    },
                    reason: if requires_mac && !cfg!(target_os = "macos") {
                        "This operation needs an OS adapter that is not implemented here.".into()
                    } else if spec.adapter == "files"
                        && spec.id != "file.roots.list"
                        && !files_granted
                    {
                        "Grant a folder in Tools before accessing files.".into()
                    } else if spec.adapter == "browser" && !browser_connected {
                        "Connect the browser extension from its toolbar button.".into()
                    } else if spec.adapter == "web" {
                        "Network required; search needs a configured API key.".into()
                    } else {
                        "Portable tool runtime".into()
                    },
                });
            }
        }
        let mut data = self.data.lock().unwrap();
        if data.apps != apps {
            std::fs::create_dir_all(self.path.parent().unwrap()).map_err(|e| e.to_string())?;
            std::fs::write(
                self.path.with_file_name("catalog.json"),
                serde_json::to_vec_pretty(
                    &json!({"platform":std::env::consts::OS,"discovered_at":now(),"apps":apps}),
                )
                .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        }
        data.apps = apps;
        data.caps = caps;
        data.connections = json!({"browser_connected":browser_connected,"native":value["connections"],"files_granted":files_granted});
        Ok(())
    }
    fn commit(&self, memory: Memory) -> Result<(), String> {
        let mut d = self.data.lock().unwrap();
        if let Some(error) = &d.memory_error {
            return Err(error.clone());
        }
        memory.save(&self.path)?;
        d.memory = memory;
        Ok(())
    }
    async fn propose(
        &self,
        phrase: String,
        plan: Plan,
        source: &str,
    ) -> Result<CommandResult, String> {
        self.refresh().await?;
        let mut d = self.data.lock().unwrap();
        plan.validate(&d.apps, &d.caps)?;
        // Built-in phrases retain their meaning; never promise to override one.
        let candidate = Recipe {
            id: uid(),
            phrase: phrase.clone(),
            plan: plan.clone(),
            platform: std::env::consts::OS.into(),
            source: source.into(),
            created_at: now(),
            uses: 0,
            enabled: true,
        };
        let learnable = !matches!(
            route(&phrase, &Memory::default(), &d.apps, std::env::consts::OS),
            Route::Builtin { .. }
        ) && d.memory.clone().remember(candidate).is_ok();
        if d.proposals.len() > 30 {
            d.proposals.clear();
        }
        let p = Proposal {
            id: uid(),
            phrase,
            learnable,
            voice_target: None,
            plan,
            source: source.into(),
        };
        d.proposals.insert(p.id.clone(), p.clone());
        Ok(CommandResult{id:uid(),route:source.into(),status:"proposal".into(),detail:"Review the actions before running. A successful recipe can become an exact local command.".into(),proposal:Some(p),elapsed_ms:0,outputs:vec![]})
    }
    async fn execute(
        &self,
        id: String,
        phrase: String,
        route_name: String,
        plan: Plan,
        options: ExecutionOptions,
    ) -> Result<CommandResult, String> {
        let ExecutionOptions {
            learn,
            recipe_id,
            voice_target,
        } = options;
        let epoch = self.tool_epoch.load(Ordering::SeqCst);
        let _guard = self.execution.lock().await;
        if let Some(result) = self.data.lock().unwrap().results.get(&id).cloned() {
            return Ok(result);
        }
        self.refresh().await?;
        {
            let d = self.data.lock().unwrap();
            plan.validate(&d.apps, &d.caps)?;
        }
        let start = Instant::now();
        let mut messages = vec![];
        let mut success = true;
        let mut outputs = vec![];
        let mut outcomes = vec![];
        let mut last_status = "completed".to_owned();
        for action in &plan.steps {
            if epoch != self.tool_epoch.load(Ordering::SeqCst) {
                last_status = "failed".into();
                success = false;
                messages.push("Remaining actions cancelled.".into());
                break;
            }
            {
                let voice = self.voice.lock().unwrap();
                if voice.seen(&id) && !voice.current(&id) {
                    last_status = "failed".into();
                    messages
                        .push("Voice turn was cancelled; remaining actions were not run.".into());
                    success = false;
                    break;
                }
            }
            // Refresh and validate before every step: an application can disappear mid-plan.
            if let Err(e) = self.refresh().await {
                messages.push(e);
                last_status = "blocked".into();
                success = false;
                break;
            }
            let validation = {
                let d = self.data.lock().unwrap();
                action.validate(&d.apps, &d.caps)
            };
            if let Err(e) = validation {
                messages.push(e);
                last_status = "blocked".into();
                success = false;
                break;
            }
            if let Action::Tool { tool_id, arguments } = action {
                let step_id = format!("{}:{}", id, outcomes.len());
                let out = self
                    .run_tool(
                        &step_id,
                        assistant_tools::Call {
                            tool_id: tool_id.clone(),
                            arguments: arguments.clone(),
                        },
                        voice_target.as_deref(),
                    )
                    .await?;
                last_status = out.status.clone();
                let completed = out.status == "completed";
                messages.push(out.detail.clone());
                outcomes.push(completed);
                outputs.push(out);
                if !completed {
                    success = false;
                    break;
                }
                continue;
            }
            match self
                .native("execute", {
                    let mut value = serde_json::to_value(action).map_err(|e| e.to_string())?;
                    if let Some(target) = &voice_target {
                        value["voice_target"] = json!(target);
                    }
                    if self.voice.lock().unwrap().seen(&id) {
                        value["voice_turn"] = json!(&id);
                    }
                    value
                })
                .await
            {
                Ok(v) => {
                    last_status = v["status"].as_str().unwrap_or("failed").to_owned();
                    let completed = last_status == "completed";
                    outcomes.push(completed);
                    messages.push(
                        v["detail"]
                            .as_str()
                            .unwrap_or("Action returned no detail")
                            .to_owned(),
                    );
                    if !completed {
                        success = false;
                        break;
                    }
                }
                Err(e) => {
                    last_status = "failed".into();
                    messages.push(e);
                    success = false;
                    break;
                }
            }
        }
        let mut m = self.data.lock().unwrap().memory.clone();
        let mut learned = false;
        if success {
            if let Some(source) = learn {
                let r = Recipe {
                    id: uid(),
                    phrase: phrase.clone(),
                    plan: plan.clone(),
                    platform: std::env::consts::OS.into(),
                    source,
                    created_at: now(),
                    uses: 0,
                    enabled: true,
                };
                if let Err(e) = m.learn_completed(r, &outcomes) {
                    messages.push(format!("Actions completed; recipe was not learned: {e}"));
                } else {
                    learned = true;
                }
            }
            if let Some(recipe_id) = recipe_id {
                if let Some(r) = m.recipes.iter_mut().find(|r| r.id == recipe_id) {
                    r.uses += 1;
                }
            }
        }
        let mut result = CommandResult {
            id: id.clone(),
            route: route_name,
            status: result_status(
                outcomes.iter().filter(|v| **v).count(),
                &last_status,
                plan.steps.len(),
            )
            .into(),
            detail: messages.join(" "),
            proposal: None,
            elapsed_ms: start.elapsed().as_millis() as u64,
            outputs,
        };
        m.record(Run {
            id: id.clone(),
            phrase,
            route: result.route.clone(),
            success,
            detail: result.detail.clone(),
            elapsed_ms: result.elapsed_ms,
            at: now(),
        });
        match self.commit(m) {
            Err(e) => result
                .detail
                .push_str(&format!(" Local memory was not saved: {e}")),
            Ok(()) if learned => result
                .detail
                .push_str(" Learned locally. Repeat the exact phrase to skip the planner."),
            _ => {}
        }
        {
            let mut d = self.data.lock().unwrap();
            if d.results.len() > 100 {
                d.results.clear();
            }
            d.results.insert(id, result.clone());
        }
        Ok(result)
    }
}

#[tauri::command]
pub async fn snapshot(state: State<'_, AppState>) -> Result<Value, String> {
    let discovery_error = state.refresh().await.err();
    let permissions = state
        .native("permissions", json!({}))
        .await
        .unwrap_or(json!({}));
    let has_key = state
        .native("has_key", json!({}))
        .await
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let voice_status = state
        .native("voice_status", json!({}))
        .await
        .unwrap_or(json!({"phase":"unavailable"}));
    let speech_status = state
        .native("speech_status", json!({}))
        .await
        .unwrap_or(json!({"speaking":false}));
    let d = state.data.lock().unwrap();
    Ok(
        json!({"speech_status":speech_status,"voice_status":voice_status,"platform":std::env::consts::OS,"apps":d.apps,"capabilities":d.caps,"permissions":permissions,"memory":d.memory,"memory_error":d.memory_error,"discovery_error":discovery_error,"settings":d.settings,"has_key":has_key,"memory_path":state.path}),
    )
}
#[tauri::command]
pub async fn refresh_catalog(state: State<'_, AppState>) -> Result<(), String> {
    if cfg!(target_os = "macos") {
        state.native("catalog", json!({"rescan":true})).await?;
    }
    state.refresh().await
}
impl AppState {
    async fn submit_command(
        &self,
        request_id: String,
        phrase: String,
        target: Option<String>,
    ) -> Result<CommandResult, String> {
        if request_id.len() > 100 || phrase.len() > 1000 || phrase.trim().is_empty() {
            return Err("Enter a short command.".into());
        }
        let epoch = self.tool_epoch.load(Ordering::SeqCst);
        if let Some(call) = assistant_tools::intent::parse(&phrase) {
            if call.tool_id == "assistant.stop" {
                return self.tool_command(request_id, call, None).await;
            }
        }
        self.refresh().await?;
        if epoch != self.tool_epoch.load(Ordering::SeqCst) {
            return Err("Command cancelled before dispatch.".into());
        }
        if let Some(call) = assistant_tools::intent::parse(&phrase) {
            let captured = if target.is_none()
                && matches!(call.tool_id.as_str(), "app.active.get" | "selection.get")
            {
                self.native("capture_target", json!({}))
                    .await
                    .ok()
                    .and_then(|v| v["token"].as_str().map(str::to_owned))
            } else {
                None
            };
            if epoch != self.tool_epoch.load(Ordering::SeqCst) {
                return Err("Command cancelled before dispatch.".into());
            }
            return self
                .tool_command(request_id, call, target.as_deref().or(captured.as_deref()))
                .await;
        }
        let decision = {
            let d = self.data.lock().unwrap();
            route(&phrase, &d.memory, &d.apps, std::env::consts::OS)
        };
        match decision {
            Route::Builtin { plan } => {
                self.execute(
                    request_id,
                    phrase,
                    "builtin".into(),
                    plan,
                    ExecutionOptions {
                        voice_target: target,
                        ..Default::default()
                    },
                )
                .await
            }
            Route::Learned { recipe_id, plan } => {
                self.execute(
                    request_id,
                    phrase,
                    "learned".into(),
                    plan,
                    ExecutionOptions {
                        recipe_id: Some(recipe_id),
                        voice_target: target,
                        ..Default::default()
                    },
                )
                .await
            }
            Route::NeedsPlanner { reason } => Ok(CommandResult {
                id: request_id,
                route: "unresolved".into(),
                status: "needs_planner".into(),
                detail: reason,
                proposal: None,
                elapsed_ms: 0,
                outputs: vec![],
            }),
        }
    }
    async fn plan_command(
        &self,
        phrase: String,
        provider: Option<Provider>,
    ) -> Result<CommandResult, String> {
        if phrase.trim().is_empty() || phrase.len() > 1000 {
            return Err("Enter a short instruction.".into());
        }
        let _guard = self
            .planning
            .try_lock()
            .map_err(|_| "A planner request is already running.")?;
        // Cover startup and discovery too: Stop during model loading must not
        // become a fresh request once loading finishes.
        let epoch = self.tool_epoch.load(Ordering::SeqCst);
        self.refresh().await?;
        let (settings, apps, caps, related) = {
            let d = self.data.lock().unwrap();
            (
                d.settings.clone(),
                d.apps.clone(),
                d.caps.clone(),
                d.memory.recall(&phrase, std::env::consts::OS),
            )
        };
        let provider = provider.unwrap_or(settings.planner_provider);
        let key;
        let backend = match provider {
            Provider::Local => {
                self.local_runtime
                    .ensure(
                        &settings.local_endpoint,
                        &settings.local_model,
                        self.path.parent().unwrap(),
                    )
                    .await?;
                Backend::Ollama {
                    endpoint: &settings.local_endpoint,
                    model: &settings.local_model,
                }
            }
            Provider::Cloud => {
                key = self
                    .native("get_key", json!({}))
                    .await?
                    .as_str()
                    .ok_or("Add a cloud API key in Settings, or use the local planner.")?
                    .to_owned();
                Backend::Anthropic {
                    key: &key,
                    model: &settings.model,
                }
            }
            Provider::Off => {
                return Err(
                    "Planner is off. Select Local in Settings, or use Teach command.".into(),
                )
            }
        };
        let source = if provider == Provider::Local {
            "local_model"
        } else {
            "cloud"
        };
        let started = Instant::now();
        if epoch != self.tool_epoch.load(Ordering::SeqCst) {
            return Err("Planning cancelled; no proposal was executed.".into());
        }
        let captured = self
            .voice
            .lock()
            .unwrap()
            .active
            .as_ref()
            .and_then(|(_, t)| t.clone());
        let captured = if captured.is_some() {
            captured
        } else {
            self.native("capture_target", json!({}))
                .await
                .ok()
                .and_then(|v| v["token"].as_str().map(str::to_owned))
        };
        let mut observations = vec![];
        let mut outputs = vec![];
        let mut seen = HashSet::new();
        for round in 0..3 {
            if epoch != self.tool_epoch.load(Ordering::SeqCst) {
                return Err("Planning cancelled; no proposal was executed.".into());
            }
            let planning = planner::plan_observed(
                backend,
                Input {
                    phrase: &phrase,
                    apps: &apps,
                    capabilities: &caps,
                    related: &related,
                },
                &observations,
            );
            let outcome = tokio::select! {biased;_=self.tool_cancel.notified()=>return Err("Planning cancelled; no proposal was executed.".into()),result=planning=>result?};
            if epoch != self.tool_epoch.load(Ordering::SeqCst) {
                return Err("Command cancelled.".into());
            }
            match outcome.planned {
                Planned::Actions { plan } => {
                    let readonly=plan.steps.iter().all(|a|matches!(a,Action::Tool{tool_id,..} if assistant_tools::find(tool_id).is_some_and(|s|s.effect==assistant_tools::Effect::Read || s.id=="calendar.event.prepare")));
                    if readonly {
                        for action in plan.steps.iter().take(3) {
                            let Action::Tool { tool_id, arguments } = action else {
                                unreachable!()
                            };
                            let call = assistant_tools::Call {
                                tool_id: tool_id.clone(),
                                arguments: arguments.clone(),
                            };
                            let signature =
                                serde_json::to_string(&call).map_err(|e| e.to_string())?;
                            if seen.len() >= 3 || !seen.insert(signature) || round == 2 {
                                let detail = outputs
                                    .last()
                                    .map(|o: &assistant_tools::Output| o.detail.clone())
                                    .unwrap_or_else(|| {
                                        "No further observation was made.".to_owned()
                                    });
                                return Ok(CommandResult {
                                    id: uid(),
                                    route: source.into(),
                                    status: "answer".into(),
                                    detail,
                                    proposal: None,
                                    elapsed_ms: started.elapsed().as_millis() as u64,
                                    outputs,
                                });
                            }
                            if matches!(tool_id.as_str(), "web.research" | "web.source.read") {
                                return self.tool_command(uid(), call, captured.as_deref()).await;
                            }
                            // Do not infer authorization for arbitrary private-data reads from a model's choice.
                            let q = phrase.to_lowercase();
                            if (tool_id == "clipboard.read" && !q.contains("clipboard"))
                                || (tool_id == "selection.get" && !q.contains("select"))
                            {
                                return Err("Specify clipboard or selected text explicitly to read that source.".into());
                            }
                            let out = self.run_tool(&uid(), call, captured.as_deref()).await?;
                            if out.status != "completed" {
                                let status = out.status.clone();
                                let detail = out.detail.clone();
                                outputs.push(out);
                                return Ok(CommandResult {
                                    id: uid(),
                                    route: "tools".into(),
                                    status,
                                    detail,
                                    proposal: None,
                                    elapsed_ms: started.elapsed().as_millis() as u64,
                                    outputs,
                                });
                            }
                            let data =
                                serde_json::to_string(&out.data).map_err(|e| e.to_string())?;
                            if provider == Provider::Cloud
                                && [
                                    "note.",
                                    "memory.",
                                    "task.",
                                    "reminder.",
                                    "calendar.",
                                    "file.",
                                    "browser.",
                                    "clipboard.",
                                    "selection.",
                                    "network.",
                                ]
                                .iter()
                                .any(|prefix| tool_id.starts_with(prefix))
                            {
                                let detail = out.detail.clone();
                                outputs.push(out);
                                return Ok(CommandResult {
                                    id: uid(),
                                    route: "tools".into(),
                                    status: "completed".into(),
                                    detail,
                                    proposal: None,
                                    elapsed_ms: started.elapsed().as_millis() as u64,
                                    outputs,
                                });
                            }
                            observations.push(json!({"tool":tool_id,"status":out.status,"detail":out.detail.chars().take(400).collect::<String>(),"data_excerpt":data.chars().take(1200).collect::<String>(),"observed_at":out.observed_at}));
                            outputs.push(out);
                        }
                        continue;
                    }
                    let mut result = self.propose(phrase.clone(), plan, source).await?;
                    result.elapsed_ms = started.elapsed().as_millis() as u64;
                    result.outputs = outputs;
                    if let Some(p) = &mut result.proposal {
                        p.voice_target = captured.clone();
                        self.data
                            .lock()
                            .unwrap()
                            .proposals
                            .insert(p.id.clone(), p.clone());
                    }
                    return Ok(result);
                }
                Planned::Answer { text: detail } => {
                    return Ok(CommandResult {
                        id: uid(),
                        route: source.into(),
                        status: "answer".into(),
                        detail,
                        proposal: None,
                        elapsed_ms: started.elapsed().as_millis() as u64,
                        outputs,
                    })
                }
            }
        }
        Err("Observation budget exhausted; no unreviewed action was executed.".into())
    }
}

#[tauri::command]
pub async fn submit(
    request_id: String,
    phrase: String,
    state: State<'_, AppState>,
) -> Result<CommandResult, String> {
    state.feedback(&request_id, "accepted").await;
    let result = state.submit_command(request_id.clone(), phrase, None).await;
    state.result_feedback(&request_id, &result).await;
    result
}
#[tauri::command]
pub async fn plan_request(
    phrase: String,
    provider: Option<Provider>,
    state: State<'_, AppState>,
) -> Result<CommandResult, String> {
    let id = uid();
    let result = state.plan_command(phrase, provider).await;
    state.result_feedback(&id, &result).await;
    result
}

#[tauri::command]
pub async fn teach(
    phrase: String,
    plan: Plan,
    state: State<'_, AppState>,
) -> Result<CommandResult, String> {
    if phrase.trim().is_empty() || phrase.len() > 300 {
        return Err("Choose a short phrase.".into());
    }
    state.propose(phrase, plan, "manual").await
}
#[tauri::command]
pub async fn run_proposal(
    proposal_id: String,
    learn: bool,
    state: State<'_, AppState>,
) -> Result<CommandResult, String> {
    let p = state
        .data
        .lock()
        .unwrap()
        .proposals
        .remove(&proposal_id)
        .ok_or("This proposal has expired or was already run. Request a fresh proposal.")?;
    if learn && !p.learnable {
        return Err(
            "This proposal can be run once, but cannot be learned under that phrase.".into(),
        );
    }
    state.feedback(&p.id, "accepted").await;
    let feedback_id = p.id.clone();
    let result = state
        .execute(
            p.id,
            p.phrase,
            p.source.clone(),
            p.plan,
            ExecutionOptions {
                learn: if learn { Some(p.source) } else { None },
                voice_target: p.voice_target,
                ..Default::default()
            },
        )
        .await;
    state.result_feedback(&feedback_id, &result).await;
    result
}
#[tauri::command]
pub async fn remove_recipe(id: String, state: State<'_, AppState>) -> Result<(), String> {
    let _g = state.execution.lock().await;
    let mut m = state.data.lock().unwrap().memory.clone();
    m.recipes.retain(|r| r.id != id);
    state.commit(m)
}
#[tauri::command]
pub async fn set_recipe_enabled(
    id: String,
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let _g = state.execution.lock().await;
    let mut m = state.data.lock().unwrap().memory.clone();
    let r = m
        .recipes
        .iter_mut()
        .find(|r| r.id == id)
        .ok_or("Recipe not found")?;
    r.enabled = enabled;
    state.commit(m)
}
#[tauri::command]
pub async fn save_settings(
    model: String,
    api_key: Option<String>,
    speak_replies: bool,
    planner_provider: Provider,
    local_model: String,
    local_endpoint: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if model.trim().is_empty() || model.len() > 100 {
        return Err("Enter a model ID.".into());
    }
    let local_endpoint = planner::validate_local(local_endpoint.trim(), local_model.trim())?;
    if let Some(key) = api_key {
        state.native("set_key", json!({"key":key})).await?;
    }
    let current = state.data.lock().unwrap().settings.clone();
    let s = Settings {
        model: model.trim().into(),
        speak_replies,
        planner_provider,
        local_model: local_model.trim().into(),
        local_endpoint,
        voice: current.voice,
        speech: current.speech,
    };
    std::fs::create_dir_all(state.path.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(
        state.path.with_file_name("settings.json"),
        serde_json::to_vec_pretty(&s).unwrap(),
    )
    .map_err(|e| e.to_string())?;
    state.data.lock().unwrap().settings = s;
    Ok(())
}
#[tauri::command]
pub async fn preview_speech(
    settings: SpeechSettings,
    state: State<'_, AppState>,
) -> Result<(), String> {
    settings.validate()?;
    state
        .native("speech_configure", serde_json::to_value(settings).unwrap())
        .await?;
    state
        .native("speak", json!({"text":"Hello. I’m ready when you are."}))
        .await?;
    Ok(())
}
#[tauri::command]
pub async fn speech_voices(state: State<'_, AppState>) -> Result<Value, String> {
    state.native("speech_voices", json!({})).await
}
#[tauri::command]
pub async fn save_speech_settings(
    settings: SpeechSettings,
    speak_replies: bool,
    state: State<'_, AppState>,
) -> Result<Value, String> {
    settings.validate()?;
    let status = state
        .native("speech_configure", serde_json::to_value(&settings).unwrap())
        .await?;
    let mut next = state.data.lock().unwrap().settings.clone();
    next.speech = settings;
    next.speak_replies = speak_replies;
    std::fs::create_dir_all(state.path.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(
        state.path.with_file_name("settings.json"),
        serde_json::to_vec_pretty(&next).unwrap(),
    )
    .map_err(|e| e.to_string())?;
    state.data.lock().unwrap().settings = next;
    Ok(status)
}
#[tauri::command]
pub async fn check_local_planner(
    state: State<'_, AppState>,
) -> Result<planner::LocalStatus, String> {
    let settings = state.data.lock().unwrap().settings.clone();
    state
        .local_runtime
        .ensure(
            &settings.local_endpoint,
            &settings.local_model,
            state.path.parent().unwrap(),
        )
        .await?;
    planner::local_status(&settings.local_endpoint, &settings.local_model).await
}
#[tauri::command]
pub async fn listen(state: State<'_, AppState>) -> Result<String, String> {
    state
        .native("listen", json!({}))
        .await?
        .as_str()
        .map(str::to_owned)
        .ok_or("No transcript returned".into())
}
#[tauri::command]
pub async fn stop_listening(state: State<'_, AppState>) -> Result<(), String> {
    state.native("stop_listening", json!({})).await?;
    Ok(())
}
#[tauri::command]
pub async fn speak(text: String, state: State<'_, AppState>) -> Result<(), String> {
    if text.len() > 3000 {
        return Err("Reply too long".into());
    }
    state.speak_text(&text).await?;
    Ok(())
}
#[tauri::command]
pub async fn request_accessibility(state: State<'_, AppState>) -> Result<(), String> {
    state.native("request_accessibility", json!({})).await?;
    Ok(())
}
#[tauri::command]
pub async fn stop_speaking(state: State<'_, AppState>) -> Result<(), String> {
    state.native("stop_speaking", json!({})).await?;
    Ok(())
}
#[tauri::command]
pub async fn open_privacy_settings(
    target: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if !["microphone", "speech", "accessibility"].contains(&target.as_str()) {
        return Err("Unknown permission.".into());
    }
    if state
        .native("open_privacy_settings", json!({"target":target}))
        .await?
        != true
    {
        return Err("Could not open System Settings.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn existing_settings_gain_local_defaults_without_losing_cloud_model_or_speech() {
        let settings: Settings =
            serde_json::from_value(json!({"model":"existing-cloud-model","speak_replies":true}))
                .unwrap();
        assert_eq!(settings.model, "existing-cloud-model");
        assert!(settings.speak_replies);
        assert_eq!(settings.planner_provider, Provider::Local);
        assert_eq!(settings.local_model, planner::DEFAULT_LOCAL_MODEL);
        assert_eq!(settings.local_endpoint, planner::DEFAULT_ENDPOINT);
    }
    #[test]
    fn voice_settings_validate_and_existing_installs_remain_muted() {
        let settings: Settings = serde_json::from_value(json!({"speak_replies":true})).unwrap();
        assert!(!settings.voice.enabled);
        assert!(settings.voice.audio_feedback);
        assert!(settings.voice.validate().is_ok());
        let mut voice = settings.voice;
        voice.sensitivity = f64::NAN;
        assert!(voice.validate().is_err());
        voice.sensitivity = 0.5;
        voice.feedback_volume = 1.1;
        assert!(voice.validate().is_err());
        voice.feedback_volume = 0.45;
        voice.wake_phrase = "unsupported".into();
        assert!(voice.validate().is_err());
    }
    #[test]
    fn old_wake_settings_migrate_to_both_names_and_preserve_preferences() {
        for old in ["Hey Computer", "Hey Jarvis"] {
            let voice: VoiceSettings = serde_json::from_value(json!({
                "wake_phrase": old, "enabled": true, "sensitivity": 0.7,
                "audio_feedback": false, "feedback_volume": 0.3, "input_device": "device-id"
            }))
            .unwrap();
            assert_eq!(voice.wake_phrase, "Mimi or Lulu");
            assert!(voice.enabled);
            assert_eq!(voice.sensitivity, 0.7);
            assert!(!voice.audio_feedback);
            assert_eq!(voice.feedback_volume, 0.3);
            assert_eq!(voice.input_device, "device-id");
            assert!(voice.validate().is_ok());
        }
        for name in ["Mimi or Lulu", "Mimi", "Lulu"] {
            let voice: VoiceSettings = serde_json::from_value(json!({"wake_phrase":name})).unwrap();
            assert_eq!(voice.wake_phrase, name);
            assert!(voice.validate().is_ok());
        }
    }
    #[test]
    fn speech_preferences_migrate_and_reject_invalid_rates() {
        let old: Settings = serde_json::from_value(json!({"speak_replies":true})).unwrap();
        assert!(old.speak_replies);
        assert!(old.speech.voice_id.is_empty());
        assert_eq!(old.speech.rate, 1.0);
        for rate in [0.0, 0.74, 1.51, f64::NAN] {
            assert!(SpeechSettings {
                voice_id: String::new(),
                rate
            }
            .validate()
            .is_err());
        }
        assert!(SpeechSettings {
            voice_id: "installed-voice".into(),
            rate: 1.1
        }
        .validate()
        .is_ok());
    }
    #[test]
    fn disabled_planner_survives_settings_round_trip() {
        let settings = Settings {
            planner_provider: Provider::Off,
            ..Settings::default()
        };
        let loaded: Settings =
            serde_json::from_value(serde_json::to_value(settings).unwrap()).unwrap();
        assert_eq!(loaded.planner_provider, Provider::Off);
    }
}

impl AppState {
    pub async fn initialize_voice(&self) {
        let handle = self.app.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                let state = handle.state::<AppState>();
                if state.shutting_down.load(Ordering::Relaxed) {
                    break;
                }
                state.poll_tool_alerts().await;
            }
        });
        let speech = self.data.lock().unwrap().settings.speech.clone();
        let _ = self
            .native("speech_configure", serde_json::to_value(speech).unwrap())
            .await;
        let settings = self.data.lock().unwrap().settings.voice.clone();
        let _ = self.configure_voice(settings).await;
    }
    pub async fn toggle_voice_listening(&self) -> Result<(), String> {
        let mut settings = self.data.lock().unwrap().settings.voice.clone();
        settings.enabled = !self.voice.lock().unwrap().enabled;
        self.configure_voice(settings.clone()).await?;
        let mut next = self.data.lock().unwrap().settings.clone();
        next.voice = settings;
        std::fs::create_dir_all(self.path.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(
            self.path.with_file_name("settings.json"),
            serde_json::to_vec_pretty(&next).unwrap(),
        )
        .map_err(|e| e.to_string())?;
        self.data.lock().unwrap().settings = next;
        Ok(())
    }
    async fn configure_voice(&self, settings: VoiceSettings) -> Result<Value, String> {
        settings.validate()?;
        {
            let mut gate = self.voice.lock().unwrap();
            if settings.enabled {
                gate.enabled = true;
            } else {
                gate.disable();
            }
        }
        match self
            .native(
                "voice_configure",
                serde_json::to_value(&settings).map_err(|e| e.to_string())?,
            )
            .await
        {
            Ok(status) => Ok(status),
            Err(error) => {
                self.voice.lock().unwrap().disable();
                Err(error)
            }
        }
    }
    async fn feedback(&self, id: &str, cue: &str) {
        if !self.data.lock().unwrap().settings.voice.audio_feedback {
            return;
        }
        {
            let mut sent = self.feedback_sent.lock().unwrap();
            if sent.len() > 256 {
                sent.clear();
            }
            if !sent.insert((id.into(), cue.into())) {
                return;
            }
        }
        let _ = self.native("feedback", json!({"cue":cue})).await;
    }
    async fn result_feedback(&self, id: &str, result: &Result<CommandResult, String>) {
        let cue = match result {
            Ok(value) if value.status == "needs_planner" => return,
            Ok(value) => cue_for_status(&value.status),
            Err(_) => "failure",
        };
        self.feedback(id, cue).await;
        if let Ok(value) = result {
            self.speak_result(value).await;
        }
    }
    async fn speak_text(&self, text: &str) -> Result<(), String> {
        let speech = self.data.lock().unwrap().settings.speech.clone();
        let text = assistant_core::speech::plain_text(text);
        if text.is_empty() {
            return Ok(());
        }
        if text.chars().count() > 3000 {
            return Err("Reply too long to read aloud.".into());
        }
        self.native("speech_configure", serde_json::to_value(speech).unwrap())
            .await?;
        self.native("speak", json!({"text":text})).await?;
        Ok(())
    }
    async fn speak_result(&self, result: &CommandResult) {
        if result.status == "cancelled" {
            return;
        }
        if !self.data.lock().unwrap().settings.speak_replies {
            return;
        }
        let text = if let Some(proposal) = &result.proposal {
            format!("Review {} in the app.", proposal.plan.title)
        } else if result.status == "completed" {
            result
                .detail
                .split(" Learned locally.")
                .next()
                .unwrap_or(&result.detail)
                .to_owned()
        } else {
            result.detail.clone()
        };
        if let Err(error) = self.speak_text(&text).await {
            if error != "Speech cancelled." {
                let _ = self.app.emit("speech-error", error);
            }
        }
    }
    pub async fn native_voice_event(&self, event: Value) {
        let id = event["turn_id"].as_str().unwrap_or("").to_owned();
        if event["event"] == "voice-cancelled" {
            self.voice.lock().unwrap().cancel(&id);
            return;
        }
        if event["event"] == "voice-error" {
            let _ = self.app.emit("voice-result",json!({"request_phrase":"", "id":id,"route":"voice","status":"failed","detail":event["error"],"elapsed_ms":0,"proposal":null}));
            return;
        }
        if event["event"] != "voice-command" || self.shutting_down.load(Ordering::Relaxed) {
            return;
        }
        let text = event["text"].as_str().unwrap_or("").to_owned();
        let target = event["target"]["token"]
            .as_str()
            .filter(|t| t.len() <= 100)
            .unwrap_or("unavailable")
            .to_owned();
        if !self
            .voice
            .lock()
            .unwrap()
            .begin(&id, &text, Some(target.clone()))
        {
            return;
        }
        self.feedback(&id, "accepted").await;
        let mut result = self
            .submit_command(id.clone(), text.clone(), Some(target.clone()))
            .await;
        if result.as_ref().is_ok_and(|r| r.status == "needs_planner") {
            let provider = self.data.lock().unwrap().settings.planner_provider;
            if provider != Provider::Off {
                result = self.plan_command(text.clone(), None).await;
            }
        }
        let still_current = self.voice.lock().unwrap().current(&id);
        if still_current {
            if let Ok(value) = &mut result {
                if let Some(proposal) = &mut value.proposal {
                    proposal.voice_target = Some(target);
                    self.data
                        .lock()
                        .unwrap()
                        .proposals
                        .insert(proposal.id.clone(), proposal.clone());
                    if let Some(window) = self.app.get_webview_window("main") {
                        let _ = window.show();
                    }
                }
            }
            let result = result.unwrap_or_else(|detail| CommandResult {
                id: id.clone(),
                route: "voice".into(),
                status: "failed".into(),
                detail,
                proposal: None,
                elapsed_ms: 0,
                outputs: vec![],
            });
            self.feedback(&id, cue_for_status(&result.status)).await;
            self.speak_result(&result).await;
            let mut event = serde_json::to_value(&result).unwrap();
            event["request_phrase"] = json!(text);
            let _ = self.app.emit("voice-result", event);
            self.voice.lock().unwrap().finish(&id);
            let _ = self
                .native("voice_result", json!({"turn_id":id,"status":result.status}))
                .await;
        }
    }
}
#[tauri::command]
pub async fn save_voice_settings(
    settings: VoiceSettings,
    state: State<'_, AppState>,
) -> Result<Value, String> {
    let status = state.configure_voice(settings.clone()).await?;
    let mut next = state.data.lock().unwrap().settings.clone();
    next.voice = settings;
    std::fs::create_dir_all(state.path.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(
        state.path.with_file_name("settings.json"),
        serde_json::to_vec_pretty(&next).unwrap(),
    )
    .map_err(|e| e.to_string())?;
    state.data.lock().unwrap().settings = next;
    Ok(status)
}
#[tauri::command]
pub async fn preview_feedback(cue: String, state: State<'_, AppState>) -> Result<(), String> {
    if !["wake", "accepted", "success", "failure", "attention"].contains(&cue.as_str()) {
        return Err("Unknown confirmation sound.".into());
    }
    state
        .native("feedback", json!({"cue":cue,"preview":true}))
        .await?;
    Ok(())
}
#[tauri::command]
pub async fn voice_devices(state: State<'_, AppState>) -> Result<Value, String> {
    state.native("voice_devices", json!({})).await
}

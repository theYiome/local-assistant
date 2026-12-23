use super::*;
use assistant_tools::{Call, Effect, Output};

impl AppState {
    async fn recover_stalled_native(&self) {
        self.bridge.interrupt().await;
        let handle = self.app.clone();
        tauri::async_runtime::spawn(async move {
            let state = handle.state::<AppState>();
            if state.shutting_down.load(Ordering::Relaxed) {
                return;
            }
            if state
                .native("permissions", json!({}))
                .await
                .is_ok_and(|v| v["microphone"] == "authorized" && v["speech"] == "authorized")
                && !state.shutting_down.load(Ordering::Relaxed)
            {
                let settings = state.data.lock().unwrap().settings.voice.clone();
                let _ = state.configure_voice(settings).await;
            }
        });
    }
    pub(super) fn store<T>(
        &self,
        f: impl FnOnce(&assistant_tools::Store) -> Result<T, String>,
    ) -> Result<T, String> {
        let guard = self.tools.lock().map_err(|_| "Tool store unavailable.")?;
        f(guard.as_ref().map_err(Clone::clone)?)
    }
    pub(super) async fn run_tool(
        &self,
        id: &str,
        call: Call,
        target: Option<&str>,
    ) -> Result<Output, String> {
        assistant_tools::validate(&call.tool_id, &call.arguments)?;
        if id.is_empty() || id.len() > 160 {
            return Err("Invalid tool request ID.".into());
        }
        let spec = assistant_tools::find(&call.tool_id).unwrap();
        if call.tool_id == "assistant.stop" {
            self.tool_epoch.fetch_add(1, Ordering::SeqCst);
            self.tool_cancel.notify_waiters();
            {
                let mut v = self.voice.lock().unwrap();
                if let Some((active, _)) = v.active.clone() {
                    v.cancel(&active);
                }
            }
            let stopped = tokio::time::timeout(
                std::time::Duration::from_millis(250),
                self.native("cancel_work", json!({})),
            )
            .await;
            if cfg!(target_os = "macos") && !matches!(stopped, Ok(Ok(_))) {
                self.recover_stalled_native().await;
            }
            return Ok(Output::completed(id, "Stopped.", json!({})));
        }
        let epoch = self.tool_epoch.load(Ordering::SeqCst);
        let _guard = self.tool_execution.lock().await;
        if epoch != self.tool_epoch.load(Ordering::SeqCst) {
            return Err("Command cancelled before dispatch.".into());
        }
        if spec.adapter == "native"
            && !self
                .data
                .lock()
                .unwrap()
                .caps
                .iter()
                .any(|c| c.id == call.tool_id && c.availability == "available")
        {
            return Err("Tool is unavailable on this platform or needs permission.".into());
        }
        let mutating = spec.effect != Effect::Read;
        if mutating {
            if let Some(previous) = self.store(|s| s.reserve(id, &call))? {
                return Ok(previous);
            }
        }
        let start = Instant::now();
        let task = async {
            match spec.adapter.as_str() {
                "local" => self.store(|s| s.run(id, &call)),
                "browser" => {
                    self.store(|s| s.browser_enqueue(id, &call))?;
                    loop {
                        if let Some(out) = self.store(|s| s.browser_result(id))? {
                            break Ok(out);
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(75)).await;
                    }
                }
                "files" => {
                    let mut out = crate::file_worker::run(
                        &self.path.with_file_name("tools.sqlite3"),
                        crate::file_worker::Work::Run {
                            id: id.into(),
                            call: call.clone(),
                        },
                    )
                    .await?;
                    out.request_id = id.into();
                    if out.status != "completed" {
                        return Ok(out);
                    }
                    if matches!(call.tool_id.as_str(), "file.open" | "file.reveal") {
                        let path = out.data["path"]
                            .as_str()
                            .ok_or("File worker returned no path.")?;
                        let v = self
                            .native(
                                "open_file",
                                json!({"path":path,"reveal":call.tool_id=="file.reveal"}),
                            )
                            .await?;
                        let mut out = Output::completed(id, "File open/reveal requested.", v);
                        out.status = "pending".into();
                        out.verification = "request_accepted".into();
                        Ok(out)
                    } else {
                        Ok(out)
                    }
                }
                "native" => {
                    let mut p =
                        json!({"tool_id":call.tool_id,"arguments":call.arguments,"request_id":id});
                    if let Some(target) = target {
                        p["voice_target"] = json!(target);
                    }
                    let base_id = id.split(':').next().unwrap_or(id);
                    if self.voice.lock().unwrap().seen(base_id) {
                        p["voice_turn"] = json!(base_id);
                    }
                    let v = if call.tool_id == "permissions.status" {
                        json!({"status":"completed","detail":"Permission state read.","data":self.native("permissions",json!({})).await?,"verification":"os_permission_read"})
                    } else {
                        self.native("tool_execute", p).await?
                    };
                    let mut out = Output::completed(
                        id,
                        v["detail"]
                            .as_str()
                            .unwrap_or("Adapter returned no detail."),
                        v["data"].clone(),
                    );
                    out.status = v["status"].as_str().unwrap_or("failed").into();
                    out.verification = v["verification"]
                        .as_str()
                        .unwrap_or("adapter_result")
                        .into();
                    Ok(out)
                }
                "runtime" => match call.tool_id.as_str() {
                    "capabilities.list" => {
                        let d = self.data.lock().unwrap();
                        Ok(Output::completed(
                            id,
                            format!(
                                "{} available capabilities.",
                                d.caps
                                    .iter()
                                    .filter(|c| c.availability == "available")
                                    .count()
                            ),
                            json!({"capabilities":d.caps}),
                        ))
                    }
                    "tool.find" => Ok(Output::completed(
                        id,
                        "Relevant tools found.",
                        json!({"tools":assistant_tools::registry::relevant(&assistant_tools::text(&call.arguments,"query"))}),
                    )),
                    "tool.describe" => {
                        let name = assistant_tools::text(&call.arguments, "tool_id");
                        let tool = assistant_tools::find(&name).ok_or("Unknown tool.")?;
                        let availability = self
                            .data
                            .lock()
                            .unwrap()
                            .caps
                            .iter()
                            .find(|c| c.id == name)
                            .cloned();
                        Ok(Output::completed(
                            id,
                            tool.description.clone(),
                            json!({"tool":tool,"availability":availability}),
                        ))
                    }
                    "connections.status" => {
                        let browser = self.store(|s| Ok(s.browser_connected()))?;
                        let native = if cfg!(target_os = "macos") {
                            self.native("connections_status", json!({})).await?
                        } else {
                            json!({"status":"os_adapter_unavailable"})
                        };
                        Ok(Output::completed(
                            id,
                            "Connection state read; no permissions requested.",
                            json!({"browser_connected":browser,"native":native}),
                        ))
                    }
                    "discovery.refresh" => {
                        if cfg!(target_os = "macos") {
                            self.native("catalog", json!({"rescan":true})).await?;
                        }
                        self.refresh().await?;
                        let d = self.data.lock().unwrap();
                        Ok(Output::completed(
                            id,
                            format!(
                                "{} installed apps; {} capabilities refreshed.",
                                d.apps.len(),
                                d.caps.len()
                            ),
                            json!({"app_count":d.apps.len(),"capabilities":d.caps}),
                        ))
                    }
                    "assistant.status.get" => Ok(Output::completed(
                        id,
                        "Assistant status read.",
                        self.native("voice_status", json!({})).await?,
                    )),
                    "assistant.listening.set" => {
                        let mut next = self.data.lock().unwrap().settings.voice.clone();
                        next.enabled = call.arguments["enabled"].as_bool().unwrap();
                        let value = self.configure_voice(next).await?;
                        Ok(Output::completed(id, "Listening state changed.", value))
                    }
                    _ => Err("Unknown runtime tool.".into()),
                },
                "web" => {
                    let cache_key = format!("{}:{}", call.tool_id, call.arguments);
                    if let Some(mut out) = self
                        .store(|s| Ok(s.cache_get(&cache_key)))?
                        .and_then(|v| serde_json::from_value::<Output>(v).ok())
                    {
                        out.request_id = id.into();
                        out.data["cache_hit"] = json!(true);
                        return Ok(out);
                    }
                    let key = if call.tool_id == "web.research" {
                        Some(
                            self.native("tool_get_key", json!({"name":"brave"}))
                                .await?
                                .as_str()
                                .unwrap_or("")
                                .to_owned(),
                        )
                    } else {
                        None
                    };
                    let source = if call.tool_id == "web.source.read" {
                        self.store(|s| {
                            Ok(s.cache_get(&format!(
                                "source:{}",
                                assistant_tools::text(&call.arguments, "source_id")
                            )))
                        })?
                    } else {
                        None
                    };
                    let out = assistant_tools::web::run(id, &call, key.as_deref(), source).await?;
                    for source in &out.sources {
                        if let Some(ident) = source["id"].as_str() {
                            self.store(|s| s.cache_put(&format!("source:{ident}"), source, 3600))?;
                        }
                    }
                    let ttl = if call.tool_id == "weather.forecast" {
                        600
                    } else if call.tool_id == "currency.reference" {
                        3600
                    } else {
                        300
                    };
                    self.store(|s| {
                        s.cache_put(
                            &cache_key,
                            &serde_json::to_value(&out).map_err(|e| e.to_string())?,
                            ttl,
                        )
                    })?;
                    Ok(out)
                }
                _ => Err("Unknown adapter.".into()),
            }
        };
        let result = tokio::select! {
            biased;
            _=self.tool_cancel.notified()=>{let mut out=Output::error(id,"Cancelled. Dispatched effects were not undone or retried.");out.status=if mutating{"unknown"}else{"cancelled"}.into();Ok(out)},
            out=tokio::time::timeout(std::time::Duration::from_millis(spec.timeout_ms),task)=>out.unwrap_or_else(|_|Err("Tool deadline expired. Dispatched effects are not retried.".into())),
        };
        let mut out = result.unwrap_or_else(|e| Output::error(id, e));
        if spec.adapter == "native"
            && out.status == "failed"
            && start.elapsed().as_millis() >= spec.timeout_ms as u128
        {
            // The outer deadline drops the RPC future before its own timeout.
            // Reap a potentially blocked helper now so idle listening can recover.
            self.recover_stalled_native().await;
        }
        if spec.adapter == "browser" {
            let _ = self.store(|s| {
                s.browser_cancel(id);
                Ok(())
            });
        }
        if mutating
            && out.status == "failed"
            && start.elapsed().as_millis() >= spec.timeout_ms as u128
        {
            out.status = "unknown".into();
        }
        if mutating {
            self.store(|s| s.finish(&out))?;
        }
        Ok(out)
    }
    pub(super) async fn tool_command(
        &self,
        id: String,
        call: Call,
        target: Option<&str>,
    ) -> Result<CommandResult, String> {
        let epoch = self.tool_epoch.load(Ordering::SeqCst);
        let start = Instant::now();
        let mut out = self.run_tool(&id, call.clone(), target).await?;
        if call.tool_id != "assistant.stop"
            && epoch != self.tool_epoch.load(Ordering::SeqCst)
            && out.status != "unknown"
        {
            let mutating =
                assistant_tools::find(&call.tool_id).is_some_and(|s| s.effect != Effect::Read);
            out.status = if mutating { "unknown" } else { "cancelled" }.into();
            out.detail = if mutating {
                "Cancelled after dispatch; the effect may have occurred. Check before retrying."
            } else {
                "Cancelled."
            }
            .into();
        }
        if out.status == "completed"
            && matches!(call.tool_id.as_str(), "web.research" | "web.source.read")
        {
            let settings = self.data.lock().unwrap().settings.clone();
            let key;
            let backend = match settings.planner_provider {
                Provider::Local => {
                    self.local_runtime
                        .ensure(
                            &settings.local_endpoint,
                            &settings.local_model,
                            self.path.parent().unwrap(),
                        )
                        .await?;
                    Some(Backend::Ollama {
                        endpoint: &settings.local_endpoint,
                        model: &settings.local_model,
                    })
                }
                Provider::Cloud => {
                    key = self
                        .native("get_key", json!({}))
                        .await?
                        .as_str()
                        .unwrap_or("")
                        .to_owned();
                    Some(Backend::Anthropic {
                        key: &key,
                        model: &settings.model,
                    })
                }
                Provider::Off => None,
            };
            let evidence = if call.tool_id == "web.source.read" {
                json!({"sources":out.sources,"passages":out.data["passages"]})
            } else {
                json!({"sources":out.sources})
            };
            let question = call.arguments["question"]
                .as_str()
                .or(call.arguments["query"].as_str())
                .unwrap_or("Summarize these passages briefly.");
            if let Some(backend) = backend {
                let answer = tokio::select! {biased;_=self.tool_cancel.notified()=>Err("Answer cancelled.".into()),result=planner::grounded_answer(backend,question,&evidence)=>result};
                match answer {
                    Ok(answer) => out.detail = answer,
                    Err(_) => {
                        out.detail =
                            "Answer generation unavailable. Retrieved evidence is shown in Details."
                                .into()
                    }
                }
            } else {
                out.detail = out
                    .sources
                    .iter()
                    .filter_map(|s| s["excerpts"].as_array())
                    .flatten()
                    .filter_map(Value::as_str)
                    .next()
                    .unwrap_or("Retrieved passages are shown in Details.")
                    .chars()
                    .take(1200)
                    .collect();
            }
        }
        if call.tool_id != "assistant.stop"
            && epoch != self.tool_epoch.load(Ordering::SeqCst)
            && out.status != "unknown"
        {
            out.status = "cancelled".into();
            out.detail = "Cancelled.".into();
        }
        Ok(CommandResult {
            id,
            route: "tools".into(),
            status: out.status.clone(),
            detail: out.detail.clone(),
            proposal: None,
            elapsed_ms: start.elapsed().as_millis() as u64,
            outputs: vec![out],
        })
    }
    pub(super) async fn poll_tool_alerts(&self) {
        let _ = self.store(|s| s.maintain());
        let alerts = self.store(|s| s.due()).unwrap_or_default();
        for mut value in alerts {
            if self.shutting_down.load(Ordering::Relaxed) {
                return;
            }
            let label = assistant_tools::text(&value, "text");
            let kind = assistant_tools::text(&value, "kind");
            value["text"] = json!(if kind == "reminder" {
                format!("Reminder: {label}")
            } else if label == "timer" {
                "Timer finished.".into()
            } else {
                format!(
                    "{}: {label}",
                    if kind == "alarm" {
                        "Alarm"
                    } else {
                        "Timer finished"
                    }
                )
            });
            if self.native("tool_alert", value.clone()).await.is_ok() {
                let _ = self.store(|s| s.delivered(&value));
                let _ = self.app.emit("tool-alert", value);
            }
        }
    }
}
#[tauri::command]
pub async fn tools_snapshot(state: State<'_, AppState>) -> Result<Value, String> {
    state.refresh().await?;
    let d = state.data.lock().unwrap();
    let tools = assistant_tools::specs()
        .iter()
        .map(|spec| {
            let mut v = serde_json::to_value(spec).unwrap();
            v["availability"] = json!(d
                .caps
                .iter()
                .find(|c| c.id == spec.id)
                .map(|c| c.availability.as_str())
                .unwrap_or("unsupported"));
            v
        })
        .collect::<Vec<_>>();
    Ok(
        json!({"tools":tools,"connections":d.connections,"database_error":state.store(|_|Ok(())).err()}),
    )
}
#[tauri::command]
pub async fn run_tool(
    request_id: String,
    call: Call,
    state: State<'_, AppState>,
) -> Result<CommandResult, String> {
    if call.tool_id == "assistant.stop" {
        return state.tool_command(request_id, call, None).await;
    }
    let epoch = state.tool_epoch.load(Ordering::SeqCst);
    let target = if matches!(call.tool_id.as_str(), "app.active.get" | "selection.get") {
        state
            .native("capture_target", json!({}))
            .await
            .ok()
            .and_then(|v| v["token"].as_str().map(str::to_owned))
    } else {
        None
    };
    if epoch != state.tool_epoch.load(Ordering::SeqCst) {
        return Err("Command cancelled before dispatch.".into());
    }
    state
        .tool_command(request_id, call, target.as_deref())
        .await
}
#[tauri::command]
pub async fn save_search_key(key: String, state: State<'_, AppState>) -> Result<(), String> {
    state
        .native("tool_set_key", json!({"name":"brave","key":key}))
        .await?;
    Ok(())
}
#[tauri::command]
pub async fn open_tool_source(source_id: String, state: State<'_, AppState>) -> Result<(), String> {
    if source_id.len() > 100 {
        return Err("Invalid source ID.".into());
    }
    let source = state
        .store(|s| Ok(s.cache_get(&format!("source:{source_id}"))))?
        .ok_or("Source expired. Search again.")?;
    let url =
        assistant_tools::web::public_url(source["url"].as_str().ok_or("Source has no URL.")?)?;
    state
        .native("open_source", json!({"url":url.as_str()}))
        .await?;
    Ok(())
}
#[tauri::command]
pub async fn file_roots(
    path: Option<String>,
    revoke: Option<String>,
    state: State<'_, AppState>,
) -> Result<Value, String> {
    if path.is_some() && revoke.is_some() {
        return Err("Choose grant or revoke, not both.".into());
    }
    let work = path
        .map(|path| crate::file_worker::Work::Grant { path })
        .or_else(|| revoke.map(|id| crate::file_worker::Work::Revoke { id }));
    if let Some(work) = work {
        let out = tokio::time::timeout(
            std::time::Duration::from_secs(8),
            crate::file_worker::run(&state.path.with_file_name("tools.sqlite3"), work),
        )
        .await
        .map_err(|_| {
            "File permission request timed out; check existing grants before retrying."
        })??;
        if out.status != "completed" {
            return Err(out.detail);
        }
        return Ok(out.data);
    }
    Ok(json!({"roots":state.store(|s|s.roots())?}))
}
#[tauri::command]
pub async fn connect_calendar(state: State<'_, AppState>) -> Result<bool, String> {
    let v = state.native("request_calendar", json!({})).await?;
    state.refresh().await?;
    Ok(v.as_bool().unwrap_or(false))
}

#[tauri::command]
pub async fn connect_media(player_id: String, state: State<'_, AppState>) -> Result<bool, String> {
    let value = state
        .native("request_media", json!({"player_id":player_id}))
        .await?;
    Ok(value.as_bool().unwrap_or(false))
}

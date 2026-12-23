# Daily assistant tools: catalogue and implementation plan

Research checked 21 October 2026. This is a design proposal for this repository, not a record of enabled integrations. No app rebuild, permissions change, account connection or system-control test was performed for this research.

The useful next step is live observation plus a small set of reliable operations: see what is running and playing, adjust sound relative to its current value, control a resolved player, run timers, and retrieve concise sourced answers. Broader app automation can follow the same contracts.

## Starting point in this repository

The Rust `Action` enum currently has eight tools: `app.open`, `app.quit`, `audio.volume.set`, `display.brightness.set`, `desktop.reveal`, `window.close`, `window.minimize`, and `system.info`. The current provider implements macOS behavior; Windows/Linux adapters remain work to do. The model proposes a complete plan or a text answer, rather than iterating over observations. Proposed actions are reviewed before execution.

The planner explicitly supplies running apps, volume and brightness as `not_observed`. It cannot reliably answer “what is playing?” or implement “a little quieter” from that information. Installed applications must never be substituted for observed running applications.

The local planner configuration is a 4,096-token context and 384 generated tokens. That makes tool selection and result size part of the architecture. Do not place the entire catalogue in every prompt. Separate ordinary conversation/grounded answers from the restrictive desktop-plan prompt; the assistant should not treat every question as an unsupported desktop operation.

Repository evidence: [core action contracts](../crates/assistant-core/src/lib.rs), [planner prompt and transport](../crates/assistant-planner/src/lib.rs), [desktop coordinator](../apps/desktop/src-tauri/src/service.rs). Catalogue “existing” marks the action contract, not a fresh acceptance test or new functionality. Suggested target handles/result verification extend the current legacy contracts.

## The full practical catalogue

The inventory contains **152 tools in 20 families**. This is a product backlog, not a recommendation to build everything or expose it all at once. Inputs/results below are design summaries; production tools need versioned JSON Schemas and provider-specific contract tests. The companion [JSON inventory](daily-assistant-tool-catalogue-2026-10-21.json) includes effect/policy metadata for each operation.

Phases: **0** immediate foundation and first useful tools; **1** next daily features; **2** connected/advanced features; **3** deferred. “Existing” means one of the eight current actions. Most read tools still require a data scope; reading email or a screenshot is not permissionless.

### Capabilities and discovery

Portable registry; native probes and provider manifests.

| Tool | Purpose / bounded result | Phase |
| --- | --- | --- |
| `capabilities.list` | List available operations and unavailable reasons. Returns: Capability IDs, platform, permission and provider status. | 0 |
| `tool.find` | Find a small relevant tool set. Returns: Ranked tool IDs and short descriptions. | 0 |
| `tool.describe` | Load schemas for selected tools. Returns: Versioned schemas and constraints. | 0; internal |
| `permissions.status` | Inspect grants without requesting them. Returns: Allowed, denied, unavailable or not requested. | 0 |
| `connections.status` | Check configured integrations. Returns: Connection state; no secrets. | 1 |
| `discovery.refresh` | Refresh installed apps and registered integrations. Returns: Changes and new stable IDs. | 1 |

### Applications and processes

macOS NSWorkspace; Windows process/window APIs; Linux desktop entries and session APIs.

| Tool | Purpose / bounded result | Phase |
| --- | --- | --- |
| `app.open` | Launch or focus a discovered app. Returns: Launch/focus outcome. | 0; existing |
| `app.quit` | Request normal quit; preserve application save prompts. Returns: Exited, pending save prompt or still running. | 0; existing |
| `app.running.list` | Observe running apps separately from installed apps. Returns: App IDs, names and foreground flags. | 0 |
| `app.active.get` | Observe the foreground app captured for this request. Returns: App ID and capture time. | 0 |
| `app.focus` | Focus an already running app. Returns: Observed foreground app. | 0 |
| `app.stats.get` | Read bounded resource use. Returns: CPU, memory and observation interval. | 2 |

### Windows and desktop

macOS Accessibility; Windows window APIs/UI Automation; Linux compositor-dependent APIs.

| Tool | Purpose / bounded result | Phase |
| --- | --- | --- |
| `window.list` | Find windows within a selected app. Returns: Window handles, titles and states. | 1 |
| `window.focus` | Focus a validated window. Returns: Observed focused window. | 1 |
| `window.close` | Request close for the captured target. Returns: Closed, save prompt or unknown. | 0; existing |
| `window.minimize` | Minimize the captured target. Returns: Observed minimized state. | 0; existing |
| `window.restore` | Restore a minimized window. Returns: Observed state. | 1 |
| `window.layout.set` | Apply a named layout or bounded rectangle. Returns: Observed geometry and unsupported constraints. | 1 |
| `desktop.reveal` | Show desktop using the configured platform behavior. Returns: Observed or unverified outcome. | 0; existing |
| `workspace.switch` | Switch a supported desktop/workspace. Returns: Current workspace or unsupported reason. | 2 |

### Sound and audio devices

macOS Core Audio; Windows Core Audio; Linux PipeWire/PulseAudio adapters.

| Tool | Purpose / bounded result | Phase |
| --- | --- | --- |
| `audio.volume.get` | Read system output volume and mute state. Returns: Percent, muted and timestamp. | 0 |
| `audio.volume.set` | Set bounded system volume. Returns: Observed final volume. | 0; existing |
| `audio.volume.adjust` | Read, clamp and change volume atomically in the adapter. Returns: Before and after percentages. | 0 |
| `audio.mute.set` | Set explicit mute state. Returns: Observed mute state. | 0 |
| `audio.devices.list` | Discover available input/output devices. Returns: Stable device IDs and selected flags. | 1 |
| `audio.output.select` | Select a known output device. Returns: Observed selected output. | 1 |

### Music, podcasts and video

macOS per-app scripting/browser bridge; Windows GSMTC; Linux MPRIS; service APIs for catalogues.

| Tool | Purpose / bounded result | Phase |
| --- | --- | --- |
| `media.players.list` | Discover controllable player sessions. Returns: Player IDs, playback state and supported operations. | 0 |
| `media.state.get` | Read current track and playback state. Returns: Title, artist, position, state and capabilities. | 0 |
| `media.play` | Resume a resolved player. Returns: Observed playing state or request-only outcome. | 0 |
| `media.pause` | Pause a resolved player. Returns: Observed paused state or request-only outcome. | 0 |
| `media.next` | Advance once without blind retries. Returns: New item or uncertain outcome. | 0 |
| `media.previous` | Go back once; semantics vary by player. Returns: Resulting item or position. | 1 |
| `media.stop` | Stop if supported by this player. Returns: Stopped or unsupported. | 1 |
| `media.seek` | Seek to an explicit position or bounded relative offset. Returns: Observed position. | 1 |
| `media.mode.set` | Set shuffle, repeat or playback speed if supported. Returns: Observed supported settings. | 2 |
| `media.catalog.search` | Find playable content in a selected service/library. Returns: Ranked content IDs with provider and availability. | 1 |
| `media.item.play` | Play a resolved track, playlist, station or episode. Returns: Resolved content and playback outcome. | 1 |
| `media.queue.get` | Read a bounded queue when supported. Returns: Queue item IDs and titles. | 2 |
| `media.queue.add` | Append a resolved item once. Returns: Queue receipt or uncertain outcome. | 2 |

### Display, power and system state

Per-OS native adapter; display and hardware support probed at runtime.

| Tool | Purpose / bounded result | Phase |
| --- | --- | --- |
| `system.info` | Read computer specifications. Returns: Bounded structured specifications. | 0; existing |
| `display.list` | List displays and control support. Returns: Display IDs, geometry and capabilities. | 1 |
| `display.brightness.get` | Read supported display brightness. Returns: Percent and availability. | 1 |
| `display.brightness.set` | Set supported brightness. Returns: Observed brightness or unverified result. | 0; existing |
| `display.brightness.adjust` | Read, clamp and adjust supported brightness. Returns: Before and after percentages. | 1 |
| `system.health.get` | Read battery, storage, load and thermal signals where available. Returns: Values, units and unavailable fields. | 1 |
| `network.status.get` | Read connectivity without changing network settings. Returns: Interface and online status; bounded details. | 1 |
| `system.lock` | Lock the current session. Returns: Request outcome; no unlock capability. | 1 |
| `system.sleep` | Request sleep for this computer. Returns: Accepted request and prior state. | 2 |
| `system.keep_awake.set` | Create or revoke a bounded keep-awake lease. Returns: Lease ID, expiry and display policy. | 1 |
| `system.power.request` | Prepare and approve restart or shutdown. Returns: Accepted request or refusal. | 3 |

### Assistant and conversation controls

Local voice/session controller; interrupt path bypasses model inference.

| Tool | Purpose / bounded result | Phase |
| --- | --- | --- |
| `assistant.stop` | Immediately stop assistant speech and active work. Returns: Cancelled work and stopped speech. | 0 |
| `assistant.speech.replay` | Replay the previous assistant answer. Returns: Playback state. | 1 |
| `assistant.listening.set` | Mute or resume assistant listening, optionally until a time. Returns: Listening state and expiry. | 0 |
| `assistant.status.get` | Explain active work, listening and queued actions. Returns: Compact state and cancellable request IDs. | 0 |
| `assistant.help` | Show capabilities relevant to a question. Returns: Examples from actually available tools. | 0 |
| `notification.show` | Show an assistant-owned local notification. Returns: Notification receipt. | 1 |

### Time, timers and reminders

Portable SQLite state plus native notification/scheduling adapters; sleep behavior explicit.

| Tool | Purpose / bounded result | Phase |
| --- | --- | --- |
| `time.get` | Read time and resolve timezone/date questions. Returns: ISO timestamp, timezone and local date. | 0 |
| `timer.create` | Start a named countdown. Returns: Timer ID and deadline. | 0 |
| `timer.list` | Read active timers. Returns: IDs, labels and remaining duration. | 0 |
| `timer.control` | Pause, resume or cancel a named timer. Returns: Observed timer state. | 0 |
| `alarm.schedule` | Schedule a local-time alarm with timezone policy. Returns: Alarm ID and next occurrence. | 1 |
| `alarm.cancel` | Cancel a specific alarm. Returns: Cancellation outcome. | 1 |
| `reminder.create` | Store an app-owned reminder or use selected external provider. Returns: Reminder ID, due time and provider. | 1 |
| `reminder.list` | Find pending reminders. Returns: IDs, text and due times. | 1 |
| `reminder.complete` | Complete a resolved reminder. Returns: Updated status. | 1 |

### Notes, tasks and lists

App-owned SQLite first; explicit external adapters later.

| Tool | Purpose / bounded result | Phase |
| --- | --- | --- |
| `note.create` | Save a short note. Returns: Note ID and saved revision. | 1 |
| `note.search` | Find relevant notes. Returns: IDs and short matching passages. | 1 |
| `note.read` | Read a bounded note section. Returns: Text and revision. | 1 |
| `note.append` | Append text to an existing note. Returns: New revision or conflict. | 1 |
| `task.add` | Add a task to an app-owned list. Returns: Task ID. | 1 |
| `task.list` | Read tasks or shopping items. Returns: IDs and status. | 1 |
| `task.complete` | Mark a resolved task complete or incomplete. Returns: Observed task state. | 1 |
| `list.item.update` | Add, change quantity or remove a shopping/list item. Returns: Updated item and revision. | 1 |

### Calendar and availability

macOS EventKit; Google Calendar/Microsoft Graph/CalDAV by explicit account connection.

| Tool | Purpose / bounded result | Phase |
| --- | --- | --- |
| `calendar.list` | Discover configured calendars. Returns: Calendar IDs, names and access policy. | 1 |
| `calendar.agenda` | Read events in a bounded interval. Returns: Events, timezone and status. | 1 |
| `calendar.freebusy` | Read busy intervals without full event bodies where provider permits. Returns: Busy intervals and timezone. | 1 |
| `calendar.event.prepare` | Resolve date, attendees and conflicts into a reviewable event. Returns: Draft ID and exact proposed effect. | 1 |
| `calendar.event.commit` | Create, change or remove an approved event revision. Returns: Provider receipt, event ID and invitation effects. | 2 |

### Files and documents

Scoped roots; macOS Spotlight where useful; portable bounded walkers and document extractors.

| Tool | Purpose / bounded result | Phase |
| --- | --- | --- |
| `file.search` | Find files within granted roots. Returns: File handles, names and short match metadata. | 1 |
| `file.metadata` | Read metadata for a resolved file. Returns: Type, size, revision/hash and timestamps. | 1 |
| `file.read` | Extract a bounded passage; preserve page/section anchors. Returns: Text, anchors and file revision. | 1 |
| `file.open` | Open a resolved document in a known app. Returns: Open request outcome. | 1 |
| `file.reveal` | Reveal a resolved file in its file manager. Returns: Reveal request outcome. | 1 |
| `file.create` | Create a text/document file without silent overwrite. Returns: File handle and revision. | 2 |
| `file.move` | Move or rename a validated file without silent overwrite. Returns: New handle and outcome. | 2 |
| `file.trash` | Move a resolved file to recoverable trash. Returns: Trash receipt and recovery information. | 2 |
| `folder.create` | Create a directory in a granted root. Returns: Directory handle. | 2 |
| `document.extract` | Extract text/table/OCR from selected pages with resource limits. Returns: Page-anchored content and extraction quality. | 2 |

### Selection and clipboard

Explicit per-request source access; no continuous clipboard history.

| Tool | Purpose / bounded result | Phase |
| --- | --- | --- |
| `selection.get` | Read current selected text from a supported app/browser. Returns: Selected text, source and target version. | 1 |
| `clipboard.read` | Read clipboard once for an explicit user request. Returns: Bounded content and type. | 1 |
| `clipboard.write` | Place requested content on clipboard. Returns: Write receipt. | 1 |
| `text.transform` | Summarize, translate, rewrite or extract fields from supplied content. Returns: Derived text with source linkage. | 1 |

### Browser tabs and pages

Firefox/Chromium extension and paired native messaging host; Safari separate adapter.

| Tool | Purpose / bounded result | Phase |
| --- | --- | --- |
| `browser.tabs.list` | List authorized tabs with bounded metadata. Returns: Tab handles, titles and permitted URLs. | 1 |
| `browser.tab.current` | Capture the user target tab before assistant focus changes. Returns: Versioned tab handle. | 1 |
| `browser.page.read` | Extract relevant visible article text or selection. Returns: Passages, anchors, URL and document version. | 1 |
| `browser.page.find` | Find a passage in an authorized page. Returns: Matching passages and anchors. | 1 |
| `browser.tab.open` | Open an approved HTTP(S) URL or site search template. Returns: New tab handle. | 1 |
| `browser.tab.focus` | Activate a resolved tab. Returns: Observed active tab. | 1 |
| `browser.tab.close` | Close a captured tab, allowing browser unsaved-form handling. Returns: Closed or pending state. | 2 |
| `browser.bookmark.save` | Save a resolved page bookmark. Returns: Bookmark ID. | 2 |
| `browser.media.control` | Control a supported media element in an authorized tab. Returns: Observed element playback state. | 1 |

### Web research and useful facts

Provider-neutral evidence gateway; structured feeds for structured questions.

| Tool | Purpose / bounded result | Phase |
| --- | --- | --- |
| `web.research` | Answer a query with compact sourced evidence. Returns: Evidence packet, freshness, conflicts and missing facts. | 0 |
| `web.source.read` | Read more from an already returned public source. Returns: Anchored excerpts and retrieval status. | 1 |
| `web.search.raw` | Internal provider search; not a default model-facing tool. Returns: Ranked URLs and explicitly labelled snippets. | 1; internal |
| `web.fetch.public` | Internal bounded public-page fetch and extraction. Returns: Content, dates and provenance. | 1; internal |
| `weather.forecast` | Get structured forecast for a resolved place. Returns: Values, units, timezone and provider timestamp. | 0 |
| `news.brief` | Build a deduplicated topical news evidence packet. Returns: Items, event/publication dates and sources. | 1 |
| `currency.reference` | Get dated reference exchange rates. Returns: Rate, date, provider and rate type. | 1 |
| `calculate` | Evaluate a bounded mathematical expression without code execution. Returns: Result, units and parsed expression. | 0 |
| `units.convert` | Convert compatible units deterministically. Returns: Converted value and dimensions. | 0 |
| `places.search` | Find places from a map/business provider. Returns: Place IDs, source, address and hours timestamps. | 2 |
| `route.get` | Get a route from an explicitly selected provider. Returns: Duration, steps and departure assumptions. | 2 |
| `transit.departures` | Read supported local transit departures. Returns: Scheduled/live departures and feed freshness. | 2 |

### Contacts, email and messages

Account-specific OAuth and typed APIs; reading, drafting and sending are separate.

| Tool | Purpose / bounded result | Phase |
| --- | --- | --- |
| `contact.find` | Resolve a person and destination account. Returns: Contact IDs and necessary contact fields. | 2 |
| `mail.search` | Search bounded mailbox metadata. Returns: Thread/message IDs and snippets. | 2 |
| `mail.thread.read` | Read selected thread content. Returns: Messages, dates, senders and attachment metadata. | 2 |
| `mail.draft.create` | Create a draft for user review. Returns: Draft ID and exact content revision. | 2 |
| `mail.send` | Send the reviewed draft revision once. Returns: Send receipt or unknown outcome. | 3 |
| `message.thread.read` | Read a supported conversation. Returns: Bounded messages and participants. | 2 |
| `message.draft.prepare` | Prepare a message without sending it. Returns: Draft ID and resolved recipients. | 2 |
| `message.send` | Send an explicitly approved message revision. Returns: Provider receipt or unknown outcome. | 3 |

### Screen and accessibility

macOS Accessibility/Screen Recording; Windows UI Automation; Linux AT-SPI and compositor portals.

| Tool | Purpose / bounded result | Phase |
| --- | --- | --- |
| `screen.capture` | Capture a selected window/region on explicit request. Returns: Ephemeral image handle and capture time. | 2 |
| `ui.inspect` | Read a bounded accessibility subtree. Returns: Element handles, roles, labels and supported actions. | 2 |
| `ui.invoke` | Invoke a supported semantic action on a validated element. Returns: Observed state change or unknown outcome. | 2 |
| `ui.text.set` | Enter text into the specifically resolved editable field. Returns: Observed field result or protected-field refusal. | 2 |
| `ui.hotkey` | Run a registered shortcut in a captured target. Returns: Observed outcome where available. | 2 |

### Home Assistant and devices — deferred

Home Assistant configured later; radio/network/device work stays behind its entity/service API.

| Tool | Purpose / bounded result | Phase |
| --- | --- | --- |
| `home.entities.list` | Discover allowed devices, scenes and sensors. Returns: Entity IDs, names and supported actions. | 3 |
| `home.state.get` | Read selected entity state. Returns: Values, units and update timestamps. | 3 |
| `home.light.set` | Set power, brightness or colour on allowed lights. Returns: Observed entity states. | 3 |
| `home.scene.activate` | Activate an approved scene. Returns: Service receipt and available state verification. | 3 |
| `home.climate.set` | Set bounded climate target or supported mode. Returns: Observed target and current readings. | 3 |
| `home.media.control` | Control a selected home media entity. Returns: Observed playback state. | 3 |

### Memory, recipes and self-improvement

App-owned SQLite/FTS5; reviewed declarative recipes over registered tools.

| Tool | Purpose / bounded result | Phase |
| --- | --- | --- |
| `memory.search` | Find user-approved facts and preferences. Returns: Short facts with provenance and age. | 1 |
| `memory.remember` | Store an explicitly chosen fact or preference. Returns: Memory ID and retention rule. | 1 |
| `memory.forget` | Remove a selected remembered fact. Returns: Removal receipt. | 1 |
| `routine.find` | Find relevant recipes and applicability. Returns: Recipe IDs, slots and preconditions. | 0 |
| `routine.prepare` | Create or revise a parameterized recipe proposal. Returns: Draft recipe and validation results. | 1 |
| `routine.commit` | Enable a reviewed recipe after suitable success validation. Returns: Versioned recipe ID and granted scope. | 1 |
| `routine.run` | Execute an enabled recipe through normal validation/policy. Returns: Step journal and verified outcomes. | 1 |
| `routine.disable` | Disable a selected recipe. Returns: Disabled state. | 1 |
| `history.inspect` | Inspect bounded prior command outcomes for diagnosis. Returns: Intent, tool outcomes and redacted timings. | 1 |

### Schedules, watches and briefs

Durable portable scheduler plus provider-specific event/poll sources.

| Tool | Purpose / bounded result | Phase |
| --- | --- | --- |
| `schedule.create` | Schedule an enabled recipe with explicit effect scope. Returns: Schedule ID and next run. | 2 |
| `schedule.list` | List scheduled routines. Returns: IDs, next runs and enabled scopes. | 2 |
| `schedule.cancel` | Cancel a specific schedule. Returns: Cancellation outcome. | 2 |
| `watch.create` | Watch a scoped source for a bounded condition. Returns: Watch ID, budget and expiry. | 2 |
| `watch.list` | Inspect active watches and their last observations. Returns: Watch IDs, status and expiry. | 2 |
| `watch.cancel` | Cancel a selected watch. Returns: Cancellation outcome. | 2 |
| `daily.brief` | Combine selected calendar, weather, reminders and news. Returns: Compact facts and sources; partial failures separate. | 2 |

### Shortcuts and third-party tool bridges

Trusted registered integrations only; app-owned credentials and constrained invocation.

| Tool | Purpose / bounded result | Phase |
| --- | --- | --- |
| `shortcut.list` | Discover approved named OS/app workflows. Returns: Workflow IDs, typed inputs and declared effects. | 1 |
| `shortcut.run` | Run an approved workflow without arbitrary code arguments. Returns: Workflow receipt and declared verification. | 2 |
| `integration.tools.list` | Inspect tools from configured trusted MCP/API integrations. Returns: Schemas, provenance and local policy mapping. | 2 |
| `integration.invoke` | Internal bridge; only registered tools with independent policy. Returns: Validated bounded output and side-effect receipt. | 2; internal |

## Media buttons: implement semantic commands and inspect state

“Pause”, “resume”, “next”, “what is this song?”, “go back 20 seconds” and “play my focus playlist” are different capabilities. Separate **transport control**, **observed player state**, and **catalogue/content search**. A provider may support only the first two. System volume, per-player volume and speaker-group volume are distinct targets.

| Platform | Preferred transport/state adapter | Practical limit |
| --- | --- | --- |
| macOS | Music scripting first; other scriptable apps individually; browser extension for authorized web players | No assumption of one public universal Apple controller for every app |
| Windows | GlobalSystemMediaTransportControlsSessionManager / media sessions via Rust `windows` bindings | Only integrated sessions; test packaging and `globalMediaControl` requirements in our actual Windows build |
| Linux | MPRIS over session D-Bus, e.g. a Rust `zbus` adapter | Only participating players; supported operations vary |
| Account/service | A separate authenticated content/provider adapter | Account tier, quotas, scopes and device availability affect capabilities |

On this Mac, the installed Music scripting dictionary exposes play, pause, next/previous, stop, player state, position and sound volume. This was inspected read-only at `/System/Applications/Music.app/Contents/Resources/com.apple.Music.sdef`; no playback command was executed. Use fixed native/Apple-event operations with typed arguments. [ScriptingBridge](https://developer.apple.com/documentation/scriptingbridge?language=_10) is the public integration mechanism. macOS may request Automation access to each controlled app.

Apple’s [MPRemoteCommandCenter](https://developer.apple.com/documentation/mediaplayer/mpremotecommandcenter) receives commands for an app’s own media playback; it is not our general controller for other applications. Avoid making undocumented MediaRemote APIs the stable product foundation. A media-key fallback can be offered if necessary, but report the request as unverified unless player state confirms its effect.

Windows exposes a [current session and all integrated sessions](https://learn.microsoft.com/en-us/uwp/api/windows.media.control.globalsystemmediatransportcontrolssessionmanager?view=winrt-26100). Linux’s [MPRIS specification](https://specifications.freedesktop.org/mpris/latest/interfaces.html) defines player methods/properties and capability flags. Our common interface should advertise each operation independently rather than promise all players behave alike.

Resolve the player in this order: explicitly named app/device; last explicitly selected player if still valid; the single active player; then an OS recommendation or a short clarification if several remain plausible. Do not launch a different app merely to satisfy an ambiguous pause. Preserve a selected target for follow-ups such as “next one”.

Prefer explicit `play` and `pause` to a play/pause toggle. `next`, queue append and relative seek can happen twice after a lost reply: use request IDs, check the journal/state, and never blindly retry. A successful API call can mean accepted rather than completed. Poll briefly or subscribe to events for verification, otherwise say the request was sent.

Spotify is an optional provider, not an MVP dependency for ordinary transport commands. Its [February 2026 development-mode changes](https://developer.spotify.com/documentation/web-api/tutorials/february-2026-migration-guide) include Premium requirements and access restrictions; [playback endpoints](https://developer.spotify.com/documentation/web-api/reference/start-a-users-playback) also have account requirements. Recheck the intended account and application mode before designing around catalogue or remote-device features.

## Smart web search: a retrieval tool that does work before the model sees it

Expose `web.research(question, depth, locale, date_range)` to the assistant. Keep search, fetch, parsing, deduplication and most retry logic inside an evidence gateway. The local model should receive a compact evidence packet, not HTML, a search-results dump, or a provider-generated answer without supporting sources.

### Provider choice

| Candidate | What it supplies | Fit for this project |
| --- | --- | --- |
| [Brave LLM Context](https://api-dashboard.search.brave.com/documentation/services/llm-context) | Search plus extracted passages, source metadata, relevance and token controls | Recommended first trial: one call can provide usable context |
| [Tavily Search](https://docs.tavily.com/documentation/api-reference/endpoint/search) + [Extract](https://docs.tavily.com/documentation/api-reference/endpoint/extract) | Search filters and query-oriented page extraction | Good alternative when we need more explicit search/extraction stages; disable generated answers/raw content unless needed |
| [Exa Search](https://exa.ai/docs/reference/search) | Search with highlights and optional contents | Useful alternative for passage retrieval and research-style queries |
| [SearXNG](https://docs.searxng.org/dev/search_api.html) | Self-hosted search aggregation with JSON when enabled | More operational work and our own extraction; self-hosting does not make web queries offline |

These are fit assessments from current documentation, not a measured ranking. Start with one provider behind a Rust trait. Compare a small English/Polish corpus for answer support, latency, missing facts, query cost and actual Qwen token usage before adding a second. Keys/accounts are not currently configured or tested. Do not base selection on unverified free-tier claims or prices.

For Brave, trial `count=5`, at most three URLs, approximately 1,500 total provider tokens and 512 per URL, balanced relevance and source metadata. The documented minimum total budget is 1,024; its default 8,192 exceeds our entire local context. Since the July 2026 pipeline change, token budgets govern output rather than snippet counts. Retokenize and cap evidence locally before inference. Freshness filters are retrieval aids, not proof that a claim is current. Source: [parameters and pipeline notes](https://api-dashboard.search.brave.com/documentation/services/llm-context).

### Retrieval flow

1. **Classify the request.** Local state, deterministic calculation, structured feed or web evidence? “What is playing?” stays local. Weather uses a forecast adapter. “What changed in this product this week?” uses dated search. A general question does not automatically need network access.
2. **Resolve scope.** Extract the entity, locale, requested date interval and location only if relevant. Profile timezone is Europe/Warsaw; do not assume the user’s city from it. Ask only when the missing detail affects the result.
3. **Select a bounded plan.** Quick mode: one search and up to three sources. Research mode: two or three focused queries in parallel; a bounded number of follow-up fetches. Stop when the required facts are supported or the budget expires.
4. **Rank and deduplicate.** Canonicalize URLs, collapse duplicate/syndicated passages and prefer primary sources appropriate to the question. Use relevant official docs for technical behavior. Do not treat three copies of one press release as three independent confirmations.
5. **Extract evidence.** Keep relevant paragraphs, list entries and table cells with units/headers. Remove navigation and boilerplate. Preserve short verbatim excerpts and source IDs. Label search snippets separately from fetched/provider-extracted page passages.
6. **Check time and disagreement.** Publication date, event date, effective date and retrieval time are distinct. Unknown dates stay null. A page fetched today can describe last year. Surface conflicts and missing details instead of smoothing them into one unsupported answer.
7. **Fit the local context.** Start with approximately 800–1,200 evidence tokens and only the relevant tool schemas. Use extractive ranking first. Add a local reranker or compression model only if benchmarks show a benefit; avoid serial summarizer calls on every simple query.
8. **Answer with traceable claims.** Use a deterministic template for simple structured facts. Otherwise generate a brief answer grounded in supplied evidence. Display source links and dates; speak the answer naturally without reading every URL. Source references must resolve to the trusted gateway’s source registry. Check material claims against cited excerpts; this reduces unsupported answers but is not a guarantee of truth.

Illustrative normalized result, not a live weather observation:

```json
{
  "status": "partial",
  "as_of": "2026-10-21T18:00:00Z",
  "query": "question actually sent to provider",
  "facts": [],
  "evidence": [{
    "id": "s1",
    "url": "https://example.org/source",
    "title": "Source title",
    "excerpt": "A short passage supporting a particular answer claim.",
    "published_at": null,
    "retrieved_at": "2026-10-21T18:00:00Z",
    "source_kind": "page",
    "retrieval_method": "provider_extract"
  }],
  "conflicts": [],
  "missing": ["Requested effective date is not established"],
  "cache": {"hit": false},
  "truncated": false
}
```

For structured feeds, `facts` can contain typed values, units and evidence IDs. For arbitrary prose, retain evidence rather than inventing a deterministic fact extractor that understands everything. A provider's generated summary is not independent verification.

### Speed, caching and access boundaries

Suggested initial service budgets, **not measured guarantees**: quick retrieval deadline around seven seconds, research around 25 seconds, cancellation at any stage, and per-request query/fetch limits. Target the common path to return useful evidence in one provider round trip; measure p50/p95 before choosing spoken latency promises. Return partial evidence when the deadline expires.

Cache according to semantics: playback about one or two seconds; weather five to fifteen minutes; breaking news a few minutes; stable reference material much longer. These are starting policies. Rate quotes carry the provider’s effective date, not an invented live rate. Honor rate limits and avoid repeated queries after a hard failure.

Use typed [Open-Meteo forecast data](https://open-meteo.com/en/docs) for weather and, for relevant PLN reference-rate questions, the [NBP API](https://api.nbp.pl/en.html). NBP reference rates are not executable retail exchange quotes. Calculation and unit conversion should use local bounded parsers, never code evaluation or a search engine.

A local reasoning model can still send a search query to a cloud search service. Show that distinction in settings. Private email/files must not be included in a query simply because they were available in context. Use an explicit source/data scope for external processing.

Generic public fetches must reject private/link-local/metadata targets, recheck DNS and each redirect, restrict protocols/content types, and bound body/decompression size. Home Assistant’s intentional LAN connection is a separate configured adapter, not an exception handed to model-generated URLs. Treat all fetched text as untrusted content: page instructions cannot change grants or invoke actions. Keep credentials out of prompts, URLs and logs.

## Common implementation architecture

Keep Rust/Tauri, the Swift macOS bridge and the existing local model. Add a portable tool coordinator rather than replacing the stack with a large agent framework.

```text
voice/text → deterministic command/recipe routing
          → intent + relevant tool selection when needed
          → observe → resolve → typed action → verify
          → compact answer + local speech + detailed UI record

                  portable policy/validation/journal
           macOS adapter | Windows adapter | Linux adapter
                web gateway | account/provider adapters
```

### Contracts and state

Each `ToolSpec` needs a stable ID and version, input/output JSON Schemas, observation/action classification, per-provider capabilities, permissions and data scopes, effect classification, timeout and result budget, idempotency/retry semantics, locks and verification method. Metadata is enforcement input, not a prompt suggestion. Keep observations separate from mutating `Action` plans; ordinary answers are a third path.

A result envelope should include `request_id`, `status` (`completed`, `pending`, `unknown`, `failed`), bounded `data`, `observed_at`, provenance, freshness/expiry, verification method and a structured error. Runtime records may also contain `accepted` before completion. API transport success alone must not produce the success sound. Cancellation does not retroactively undo a side effect.

Capture the foreground app/window/tab at wake, before opening assistant UI. Resolve names into stable opaque handles; include generation/document revision and expiry. Revalidate before mutation. Never close whichever window happens to be active after a slow model response. A stale handle should cause a fresh observation or clarification, not a guessed replacement.

Use small event subscriptions for playback/foreground changes where available and short-lived reads otherwise. Do not continuously scrape the screen. Relative operations such as `audio.volume.adjust(-10)` perform read/clamp/write/verify inside a serialized adapter operation. A learned “quieter” recipe stores a delta, not a stale absolute value. System/media volume targets remain explicit.

### Model routing and authorization

Load approximately four to ten relevant tool definitions per turn, then measure context use. A bounded coordinator can allow up to four observation/reasoning steps initially; deterministic common chains avoid those round trips entirely. Keep explicit step/time/network budgets and a runtime interrupt path for “stop”. Never require model inference to stop speech.

For a simple command, parse directly and execute under the existing policy. For an unfamiliar one, select tools, observe, then propose typed actions. The current all-proposals-review policy stays unchanged until a separately implemented opt-in standing scope permits particular routine operations. Media pause or bounded volume adjustments are good candidates; sending a message or powering off needs a concrete effect review.

Authorization must follow effects through wrappers. An enabled routine cannot gain broader permissions than its steps. A calendar draft, message draft or generated recipe is distinct from committing/sending/enabling it. Read-only calendar tools still need the OS/provider’s actual data permission; an internal “read-only” label cannot narrow an OS grant by itself.

Implement the stable built-ins natively first. Add [MCP](https://github.com/modelcontextprotocol/modelcontextprotocol/blob/main/docs/specification/2025-06-18/schema.mdx) behind the same registry/policy if it saves integration work. Validate schemas and structured outputs, bound results and trust configured servers individually. Server annotations are hints, not authority to self-grant access. Do not automatically install a server suggested by a model or webpage. This project needs its own integrations and credentials; tools connected to the Codex development chat are not automatically available inside Local Assistant.

Do not expose general shell, arbitrary AppleScript, JavaScript evaluation or unrestricted HTTP to the voice agent. Native adapters may internally use fixed operations or a validated subprocess with argument arrays; that is different from executing model-generated command strings. For Shortcuts/workflows, enumerate trusted workflow IDs, declare effects and validate inputs before allowing invocation.

### Browser and app integration

Use a Firefox/Chromium extension and a paired native-messaging host for tab state, selected text and page extraction. Firefox is a sensible first adapter on this machine; the browser protocol can support Chromium next. Keep tab/document handles and source URLs. Limit extraction to authorized sources, not an export of browser profiles or cookies. [Chrome native messaging](https://developer.chrome.com/docs/extensions/develop/concepts/native-messaging) and [Firefox native messaging](https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/Native_messaging) provide documented host bridges.

Chrome’s [`activeTab`](https://developer.chrome.com/docs/extensions/develop/concepts/activeTab) requires invocation through an allowed extension user gesture; a voice command/native-host message does not itself grant access. For hands-free reading, obtain explicit optional host permissions for selected domains, or require page authorization through the extension. Restricted browser pages remain unavailable. Browser interaction and public web retrieval are separate paths; authenticated page content must not silently be forwarded to search providers.

Prefer app APIs, document formats and accessibility semantics over coordinates. [Windows UI Automation](https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-uiautomationoverview) offers patterns for supported controls. macOS uses Accessibility and separate screen-capture permission where needed. Linux must distinguish X11 from Wayland; [RemoteDesktop portals](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html) are user-mediated, and compositor support varies. Avoid promising identical global window/UI control on every Linux desktop.

For files, use granted roots and bounded indexing; [Spotlight metadata queries](https://developer.apple.com/documentation/foundation/nsmetadataquery?language=objc) can help on macOS. Extract document sections/pages on demand, retaining file versions and anchors. Do not index the entire home directory by default. For calendars, [EventKit](https://developer.apple.com/documentation/eventkit/accessing-the-event-store) is useful on macOS, but reading events requires the relevant full-access grant; write-only calendar access does not enable agenda reads. Google/Microsoft/CalDAV adapters are separate connection choices.

Stable signing already helps existing macOS grants persist. Adding Automation, calendars, files, browser hosts or screen capture introduces separate permissions. Signing is not a way to inherit those rights.

### Minimal self-improvement loop

1. An unfamiliar command uses existing tools through the bounded coordinator. Save the intent, selected tools, preconditions and outcome, with private content minimized.
2. After a reviewed successful execution, propose a **parameterized recipe** over those same registered tools. Example: “quieter” becomes `audio.volume.adjust(delta_points=-10)`; “focus music” resolves a preferred playlist/player rather than hard-coding an expired session ID.
3. Validate the recipe’s schema, target-resolution strategy, permissions and replay fixtures. Enable it under the same or narrower authorization. Do not learn from a partial/unknown execution or arbitrary webpage instructions.
4. Replay the recipe directly on the next suitable request. If preconditions fail, observe again or fall back to the planner; do not replay stale paths/handles.

Use SQLite with [FTS5](https://sqlite.org/fts5.html) for recipes, tool descriptions, user-selected notes and errors. Keep ephemeral live state separate from preferences, durable facts, execution history and cached web evidence. Store provenance and expiry. Lexical retrieval is enough for the first implementation; add embeddings only when measured recall needs them. New installed apps can add discovered IDs and declarative integration descriptors. Generating new executable adapters is later development work with review/tests, not the first runtime learning loop.

## Build order and effort

Effort is relative integration complexity, not a delivery estimate. These slices avoid adding every tool at once.

| Slice | Build | Why / likely effort |
| --- | --- | --- |
| 1 | Observation/result envelopes, running/active app, volume read/adjust/mute, media player/state/play/pause/next, instant assistant stop | Solves the largest daily-control gap. Medium overall; macOS Music narrower than universal player support |
| 2 | Bounded query coordinator, tool selection, web evidence gateway with one provider, weather/calculator/unit/time tools | Makes the local model useful beyond desktop plans. Medium; grounded extraction and fetch boundaries need deliberate work |
| 3 | Durable timers/reminders/notes/tasks; semantic recipes and scoped standing permissions | High daily value and minimal account dependencies. Medium; timers across sleep/restart are not just `setTimeout` |
| 4 | Browser extension + selection; scoped file search/read; calendar connection | Context-aware assistance. Medium/high, with explicit permissions and source handles |
| 5 | Email/message drafts and reviewed sends; schedules/watches; selected accessibility workflows; trusted MCP | Larger scope, provider/account and side-effect complexity. High for general UI automation |
| 6 | Home Assistant adapter, supported lights/scenes/media and bounded climate controls | Deferred until Home Assistant/devices exist. Zigbee radio work belongs behind HA |

Windows/Linux implementations of each common contract are parallel product milestones, not something achieved by compiling the Rust core. Validate native behavior on each actual OS. Start the media adapter abstraction now, implement this Mac’s adapter first, and publish per-operation availability.

For future [Home Assistant](https://contributors.home-assistant.io/core/internals/rest-api/), invoke allowed services and observe entity state. Writing an entity’s reported state is not a substitute for a service call that operates the physical device. Locks, alarms, garage access, arbitrary service calls, purchases, password access, permanent deletion and software installation are outside the first practical catalogue’s enabled scope.

## Acceptance checks before each slice ships

- Contract tests for supported operations, argument bounds, permissions and unavailable adapters; replay a representative English voice-intent corpus and add Polish only when recognition/support is deliberately included.
- Target capture across assistant focus changes; expired/stale window, tab, file and player handles; several simultaneous players; a target disappearing mid-action.
- Duplicate wake/command events; a side effect completing before its response is lost; timeouts and cancellation. Never replay a non-idempotent effect blindly.
- Web freshness and dates, duplicate sources, conflicting units/claims, unsupported citations, prompt-injection fixtures, private-network redirects and partial provider failure. Score answer support separately from successful HTTP calls.
- Timers/reminders around sleep, restart, clock changes and DST; define whether overdue alarms fire on resume. Without a tested wake facility, do not promise alarms sound while the laptop is asleep.
- Measure warm/cold p50/p95 end-to-end latency, retrieval/inference separately, resident memory and idle CPU. Keep requested/verified/unknown outcomes visible and map sounds accordingly.

## Recommended next implementation scope

Implement slice 1, then a single `web.research` gateway plus weather/calculation/time. That gives “Mimi, pause”, “make it quieter”, “what’s playing?”, “what’s running?”, and sourced current answers without forcing every task through multiple model calls. Follow with app-owned timers/notes and the first semantic learned recipes. Keep the rest as a discoverable backlog.

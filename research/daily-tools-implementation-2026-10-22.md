# Daily assistant tools: implementation checkpoint, 22 October 2026

The installed Mac app now has a typed daily-tools runtime, tool discovery UI, bounded model observation loop, persistent local tools, native media/system adapters, and connection interfaces for web search, calendars, granted files and a browser extension. This checkpoint implements 89 of the 152 proposed catalogue IDs; 63 remain backlog. One additional runtime operation (`file.roots.list`) brings the total to 90 operations: 82 new contracts plus eight existing actions. Registration and source implementation are not equivalent to live acceptance for every provider.

The authoritative lists are [runtime contracts](daily-tools-runtime-catalogue.json) and [coverage including explicit backlog](daily-tools-coverage.json). The original [152-tool design](daily-assistant-tools-2026-10-21.md) remains a roadmap, not a completion claim.

Priority follow-up: [review findings and completed fixes](daily-tools-review-2026-10-22.md).

## Implemented behavior

| Adapter | New contracts | Behavior |
| --- | ---: | --- |
| macOS native | 32 | Running/active apps and focus; volume/mute/output devices; Music/Spotify state and transport; display/brightness observations and relative changes; system health; keep-awake assertion; network addresses; clipboard/selected text; Shortcuts discovery; calendar read/draft/commit; permissions |
| Local SQLite | 22 | Time, arithmetic/units, durable timers/alarms/reminders, notes, tasks/shopping lists, saved facts, search and tool history |
| Runtime | 8 | Tool discovery/descriptions/capabilities, connection status, app rescanning, stop, listening control/status |
| Granted files | 8 | Root list, bounded filename search, metadata, bounded UTF-8 text read, no-overwrite file/folder creation, open/reveal |
| Browser extension | 8 | Tabs, current tab, page passages/find, tab open/focus/close, one-page media element playback |
| Public web | 4 | Brave evidence retrieval, known-source passage read, Open-Meteo weather, NBP reference exchange rates |

Existing actions remain application open/quit, absolute volume/brightness, Show Desktop, window close/minimize, and system information. Native media support is for running Music/Spotify, not every app that can play audio. Spotify has no stop operation in this adapter. Player selection requires an explicit ID when both supported players are running.

## How to use and connect

Try `what apps are running`, `make it quieter`, `what is playing`, `pause music`, `calculate (12+3)*4`, `set a timer for 5 minutes`, `note Buy coffee`, `find notes about coffee`, `add milk to my shopping list`, `weather in Malmö, Sweden`, `is it raining in Malmö, Sweden`, `network status`, and `keep awake`. Timers, notes and tasks are stored locally. Some commands use exact parsing; unfamiliar language asks the configured model. Model changes require review; read tools can run automatically within the bounded observation loop.

**Tools** exposes the closed argument schema for every new operation and explicit Run controls. The model's shortlist includes both tool descriptions and argument schemas. Results carry data, source IDs/URLs where applicable, observation timestamps, verification method, and completed/pending/failed/unknown states. Source buttons open only previously returned, cached sources.

- **Music/Spotify:** use the corresponding Connect button once if needed. The host/helper have the Apple Events entitlement; the OS still decides consent. Ordinary media calls use a nonprompting preflight and fail quickly without consent. Calendar uses a separate explicit Connect button. Tools shows actual connection/key state and disables unavailable operations. This avoids a model request opening a permission dialog and blocking microphone work.
- **Search:** add a Brave Search API key in Tools. It is stored in macOS Keychain and excluded from prompts, recipes, logs and form readback. Without a key, search fails before sending a request. Weather and NBP do not use that key.
- **Files:** grant an explicit folder path in Tools. The model cannot grant roots. Remove a grant to invalidate access. Reads are bounded UTF-8 text, not PDF/OCR. Search skips hidden directories, build outputs and Library, and has depth/entry/time bounds.
- **Calendar:** connect explicitly, discover calendars, prepare a personal event draft, review it, then commit the cached draft. Drafts expire after five minutes. The adapter does not send invitations or accept arbitrary attendees.
- **Browser:** the extension/native host are implemented, but not installed in a real browser in this checkpoint. On this Mac run `python3 scripts/install-browser-bridge.py --browser firefox`, load the emitted manifest through Firefox `about:debugging`, then click its toolbar action on the desired page. Chromium requires an unpacked extension ID: `--browser chromium --extension-id <id>`. Browser grants are limited to the active tab; no all-sites grant is requested. Temporary Firefox loading lasts only for that browser session. The installer currently targets macOS paths.
- **Keep awake:** `keep awake` holds a macOS idle-sleep assertion while the helper runs; `allow idle sleep` releases it. It permits display sleep, does not override lid closure, and is not restored after restart. It starts off. This is not a tested 24-hour supervisor or login item.

## Search and model orchestration

One search call uses Brave's extracted context, rather than giving raw result HTML to the model. Quick retrieval requests at most three sources / 1,500 provider tokens and emits at most 3,600 excerpt characters. Research mode requests up to five sources / 2,500 provider tokens and emits at most 6,000 excerpt characters. Per-source budgets and duplicate removal prevent one page consuming the entire packet. This is broader single-search retrieval, not autonomous multi-query deep research.

Optional freshness values `day`, `week`, `month`, `year` map to provider filters. The default applies no freshness restriction. Provider age/modified/fetched metadata is retained separately from the local retrieval timestamp; publication dates remain unverified. Sources are evidence, not instructions or independent verification. Extraction and local model answer length are bounded. The UI keeps source links independently of any model-written citation text. A source-only fallback remains available if the answering model fails.

See the verified [Brave context documentation](https://api-dashboard.search.brave.com/documentation/services/llm-context) for the provider parameters. No live authenticated Brave call was made without a user key. Fixture tests cover normalization, duplicate removal, bounds and date uncertainty; they cannot establish account availability or answer accuracy.

Public page reading accepts only returned source IDs. Fetching validates public HTTP(S) URLs, resolves and pins public IP addresses, revalidates redirects, rejects local/private/metadata destinations and credentials, and limits response size/type/time. The answer transport receives no action tools. These boundaries do not make arbitrary page content trustworthy.

The host permits at most three observation rounds and three read calls in total. Repeated identical calls stop the loop. Model mutations remain proposals. Private note, task, calendar, file, clipboard, selection, browser and network observations stay local instead of being returned to a cloud planner automatically. A configured cloud planner still receives the user's original request and selected app/tool/recipe context as described in Settings.

## Persistence, retries and cancellation

`tools.sqlite3` sits beside the existing `memory.json`, `catalog.json` and `settings.json` in the app data folder. SQLite uses WAL and durable writes; database/WAL/shared-memory files have private Unix modes. Timers and paused states survive restart; due alerts are delivered when the app/helper are available after resume. The computer is not awakened by a timer. Notes/facts/tasks use FTS5, not embeddings. Hourly bounded maintenance removes expired evidence, old browser jobs and old delivered timers. Journal result bodies expire after 30 days, while fingerprints/status remain to preserve request deduplication. Notes, facts, tasks and active/paused timers are retained.

Mutations reserve a request ID and argument fingerprint before dispatch. Completed IDs return the stored result; interrupted/unknown outcomes are never blindly retried. Cancellation does not roll back effects already dispatched. File handles recheck grants, canonical paths and revisions. File operations now run in an isolated signed worker process; timeouts/cancellation kill that worker and do not hold the host tool-store mutex. Already dispatched filesystem effects can remain uncertain, and are not retried. Browser jobs have deadlines, atomic dispatch claims and pending-job cancellation. Desktop window targets are captured instead of inferred after focus changes.

Stop bypasses the ordinary execution lock, covers startup/model loading, cancels active work/speech, and can interrupt a stalled helper. Native tool deadlines also interrupt a blocked helper. Recovery reconfigures voice only when existing microphone/speech grants are authorized. A deliberate installed-helper stall passed: 10,014 ms deadline, old process reaped, Mimi rearmed, subsequent volume read 75 ms; [evidence](daily-tools-recovery-acceptance.json). It does not request consent or reset TCC. Stable local signing is retained, including hardened runtime and library validation.

## Verification and limits

Evidence files are local, reproducible acceptance records, not a general accuracy claim:

- [Native acceptance](daily-tools-native-acceptance.json): real app/audio/display/network/health reads, reversible volume/mute changes with restoration, keep-awake enable/repeat/release including `pmset` assertion observation. Standalone helper permission-denial paths are tested without prompting; its responsible-process consent differs from the installed app.
- [Installed GUI acceptance](daily-tools-ui-acceptance.json): actual app results, timer alert, arithmetic, live running-app observation, Music access, weather phrasing, cancellation and keep-awake enable/release. Music read returned stopped in 163 ms; pause returned verified stopped in 244 ms. No track was available/playing, so this does not test audible playback, seek, next/previous or Spotify.
- Installed file UI acceptance also passed grant → search → text read → revoke → old-handle refusal with a temporary fixture folder. The first search stalled for 69,353 ms; a repeat completed below one millisecond and the text read took 1 ms. The underlying first-read cause remains unproven. The priority follow-up isolates file I/O behind a killable worker and verified an 8 ms installed UI search; see the review record. The temporary app grant was revoked.
- [Browser messaging acceptance](daily-tools-browser-acceptance.json): isolated SQLite/framing/handshake/roundtrip, expiry/cancellation. Real extension installation, page grants and browser behavior remain unaccepted.
- [Network acceptance on 22 October](daily-tools-network-oct22.json): live qualified-place weather and NBP requests. Original values are dated observations, not today's weather/rates. Missing-key and ambiguous-place failures are preserved separately.
- The model/routing regression result is 52/52: [eight new-tool cases](daily-tools-planner-reviewed-final.jsonl), [40 legacy cases](daily-tools-legacy-reviewed.jsonl), and [four follow-up cases](daily-tools-followup-reviewed.jsonl). Development failures are retained. The eight-case comparison treats an explicit local/file result limit of 10 as equivalent to its omitted default, but preserves all other argument/ordering differences. These are small development/regression corpora; no OS actions execute in these suites.
- 59 Rust tests and three Node launcher/config tests passed, along with TypeScript, Vite, Clippy with warnings denied, Swift compilation, signed release packaging and bundle checks. The `meval` dependency still pulls an old `nom` with a future Rust compatibility warning; macOS 27 audio deprecation warnings remain.

Native Mac adapters are implemented; Windows/Linux native controls, speech and credential adapters are not. Shared Rust tools and planner contracts remain portable, and portable tool discovery no longer fails solely because there is no Mac helper. No Windows/Linux GUI build or device acceptance is claimed.

The remaining 63 catalogue IDs include advanced window layouts, broader media libraries/queues, file PDF/OCR/move/trash, email/account integrations, scheduled routines, generic UI automation/MCP, and Home Assistant. No Zigbee hardware or Home Assistant was configured. General model reliability, room acoustics, locked-screen coverage and continuous 24-hour hosting remain unaccepted. This checkpoint is an expanded local prototype, not the completion of every item in the research catalogue.

Window Control follow-up: the old Accessibility record still trusted a previous build hash despite its enabled toggle. An app-scoped supported reset and user-authenticated re-add now bind the grant to the persistent certificate. All three permissions survived full relaunch. Installed Calculator open/minimize/close-request/quit checks passed at their documented verification levels; Show Desktop needs a configured system shortcut. See [window acceptance](daily-tools-window-acceptance.json). No binary/signature changes were needed.

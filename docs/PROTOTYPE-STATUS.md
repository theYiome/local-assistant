# Prototype status — 20 October 2026

Latest checkpoint: [daily tools implementation and acceptance, 22 October 2026](../research/daily-tools-implementation-2026-10-22.md). The sections below retain historical results; the latest checkpoint supersedes earlier outstanding-feature lists.

Earlier checkpoint: concise model replies and local Ava Premium read-aloud are implemented. Idle Mimi uses speech-gated Apple on-device recognition; strict positive/negative speaker-to-microphone checks passed, with human/room accuracy still outstanding. Earlier local wake/audio trials passed as recorded below. A discovered TTS rearm bug is fixed, regression tested and verified in the installed app; restart listening recovery passed. See [the implementation record](../research/wake-word-implementation.md). Earlier permission/latency notes below describe their dated checkpoints.

## Implemented

| Area          | First checkpoint                                                                                                                                                    |
| ------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Host          | Tauri 2, single-instance guard, menu bar, hide on window close, Dock reopen                                                                                         |
| UI            | Command entry, transcript, result/proposal review, offline recipe builder, memory management, application discovery, capabilities, settings                         |
| Portable core | Typed actions, exact local parsing, capability/argument validation, recipe matching, lexical retrieval, durable memory, bounded history                             |
| Mac adapter   | Persistent JSON-lines helper; application open/normal quit, system info, volume, built-in brightness, Accessibility window controls, configured Show Desktop toggle |
| Voice code    | Local Sherpa wake detection, Silero VAD, English on-device STT, local TTS, native confirmation cues, push-to-talk and hands-free routing                            |
| Cloud         | Configurable Anthropic Messages planner, structured tool proposals, plain answers, timeout, Keychain key storage                                                    |
| Local model   | Portable Ollama planner, Qwen3.5-4B, constrained proposals, model connection check, loopback-only runtime startup and explicit cloud escalation                     |
| Learning      | Review → successful execution → durable recipe → exact local replay, with enable/delete and reuse counts                                                            |

The prototype uses SFSpeechRecognizer for the shortest local English path; the plan's newer SpeechAnalyzer provider and portable ASR evaluation remain later work. Volume currently uses fixed, bounded Standard Additions AppleScript inside the native adapter. It does not expose an arbitrary script runner.

## Verification

- 18 Rust tests passed: routing, normalization, ambiguous/negated/compound requests, capability and app validation, argument bounds, unknown/generated code rejection, complete-success-only promotion, durable replay, disabled/cross-platform behavior, corruption preservation, bounded history, and planner response parsing.
- TypeScript checking, production Vite build, native Swift build, and packaged Mac release build passed.
- Clippy passed with warnings denied.
- Read-only native integration: 91 applications found, paths exist and IDs are unique; persistent RPC and system info worked; invalid action/percentage/app/method were refused. Measurements are in `research/prototype-native-check.json`.
- Native UI: `system info` completed in 1 ms; an offline recipe `check my computer` was reviewed, executed, saved, then replayed via LOCAL MEMORY in under 1 ms as reported by the executor.
- Native UI: Calculator launched in 163 ms and normal quit was observed after 538 ms. Calculator was not running before this test.
- Local speech synthesis was requested from the actual Settings screen without an error. Audible output still requires a user acceptance check. Live microphone transcription passed in the follow-up below.

- Restart acceptance passed: quit the debug app, started the standalone release bundle, and replayed `check my computer` via LOCAL MEMORY in 1 ms. The recipe and prior history survived; the usage counter advanced to two.
- The release app launched its helper from `Contents/Resources/native/assistant-bridge`, independently of the development helper path.
- Closing the window kept the same app/helper processes alive; reopening restored the existing session and window.
- Ad-hoc bundle signing was configured explicitly and `codesign --verify --deep --strict` passed. This is a local development build, without Developer ID notarization.

Latencies above are individual warm executor/helper measurements, not statistically established end-to-end voice benchmarks. The app retains the harmless `check my computer` demonstration recipe.

## Not yet accepted or implemented

Live cloud calls require an API key; parser tests do not establish account/model availability. Microphone, Speech Recognition, and Window Control are now allowed; one live phrase was transcribed and a Calculator window was minimized through the assistant. Window close/minimize, Show Desktop, volume/brightness changes, speech accuracy, and offline audio have not all passed the real-device corpus. Brightness is reported available from native read/symbol checks, not a complete display compatibility guarantee.

Wake word, automatic spoken-command submission, a small local LLM, embeddings/vector RAG, autonomous creation of executable tools, music playback control, configured Shortcuts, reminders, Siri publication, login supervision, cloud streaming/cancellation/budgets, portable speech, Windows/Linux runtime adapters, locked-screen coverage, and 24-hour reliability are outstanding. No Home Assistant or Zigbee integration was installed.

This checkpoint demonstrates the requested minimal learning idea; it does not mark milestones 1–5 of the full MVP as complete.

## Follow-up: microphone fix and dark interface

The first packaged build missed the hardened-runtime audio-input entitlement. macOS TCC logs confirmed that this blocked microphone access even after speech recognition approval. The rebuilt host and helper include the entitlement, and the packaged-signature regression check passes. Settings now reports each permission separately and links to its macOS settings page. After the user allowed both macOS prompts, live capture transcribed “Hello how are you doing”. The running app reports Microphone Allowed and Speech recognition Allowed. Window Control remains Denied.

The app is dark-only, including its native title bar. Promotional copy, the greeting, overview cards and the learning explainer were removed. Command entry, action review, saved commands, history and system status remain. See [the fix record](../research/microphone-signing-fix.md).

## Follow-up: window-control authorization

The macOS grant pointed to the legacy debug build and retained its old code-signature requirement. Reset only this app's Accessibility record and re-added the running release bundle after user authentication. Window Control now reports Allowed, and minimizing Calculator completed in 8 ms. Microphone and speech remain allowed. Development builds now use Local Assistant Dev with a separate identity; two launcher regression tests and an actual debug-bundle build verify the separation. See [the repair record](../research/window-control-permission.md).

## Follow-up: local Qwen planner

Installed Ollama 0.40.6 and compared Qwen3.5-4B MLX/NVFP4 with GGUF Q4_K_M on the actual 16 GB M5 Air. The default is the explicit `qwen3.5:4b-q4_K_M` tag: about 3.15 GB reported loaded memory versus MLX's approximately 12.6 GB including its allocator cache. Both use a 4K context and thinking off.

The 150-case development comparison matched 144/150 for MLX and 146/150 for GGUF. GGUF planning latency was median 1.62 s / p95 2.31 s. A separate initial held-out run matched 39/40; after app-target and English negation guards, the 40-case regression passed 40/40 at median 1.24 s / p95 1.71 s. Benchmarks generated proposals only, without executing OS actions. These figures do not establish arbitrary command reliability or unattended operation.

The portable planner crate, local connection controls, app-owned runtime startup/shutdown, explicit cloud escalation, review/learning flow and settings migration are implemented. Exact commands and learned recipes remain first. Rust tests (24), launcher tests (2), TypeScript, Vite, Clippy, release packaging and signature/audio-entitlement checks passed. See [implementation and benchmark details](../research/local-planner-implementation.md).

The updated ad-hoc signature needs macOS permission reapproval: the rebuilt app reported Microphone/Speech Not requested and Window Control Denied. Typed commands work. No TCC reset or database modification was performed in this follow-up.

Native release UI acceptance: the local model proposed system info in 1,910 ms; Run & learn completed in 8 ms, replay in 10 ms, and replay after restart in 3 ms. A natural-language Calculator request proposed the correct app in 1,291 ms; reviewed launch completed in 98 ms and cleanup quit in 522 ms. Explicit native Quit stopped the app-owned Ollama service and model runner. The final app is open. A useful `Tell me about this computer` recipe was retained; the existing recipe was preserved.

## Follow-up: wake listening and result sounds

Implemented local wake detection, bounded native capture/worker buffers, final-transcript-only hands-free submission, truthful completed/pending/partial feedback, cue previews, microphone/sensitivity/volume controls, mute, and cancellation/recovery code. New model proposals still require review. Static linking preserves hardened-runtime library validation. Fixed a Quit/reopen hang and added a test that a timed-out helper cannot capture after a late permission callback.

30 Rust tests, 2 launcher tests, UI checking/build, Clippy and signed packaging passed. The synthesized acoustic development corpus passed 34/34; the threaded worker detected one wake with no dropped frames; 900 seconds of accelerated DSP input passed at about 64.3 MB peak RSS. All five cue playback requests started in order. The installed UI completed system info in 5 ms and correctly blocked an unauthorized window request.

Installed at `~/Applications/Local Assistant.app`. After consent, live acoustic system info (7 ms action time), Calculator open (92 ms) and quit (525 ms) passed and returned to armed. Muting prevented execution. TTS exposed a callback-state bug; utterance identity now controls suppression, with finish/replacement/stop regression tests passing. After fresh consent, the installed fix rearmed after TTS and reported a spoken permission failure correctly. Restart restored listening without new prompts; a subsequent acoustic system-info command completed in 6 ms action time. These action timings exclude detection/transcription; several wake misses and two imperfect immediate transcripts occurred, and the small synthesized speaker-to-microphone trial is not a room-accuracy benchmark. No ambient recording or 24-hour acceptance result is claimed. See [full scope, evidence and remaining checks](../research/wake-word-implementation.md).

## Follow-up: Mimi / Lulu wake names

Both names are enabled together by the default “Mimi or Lulu” selection; either can also be selected individually. Previous wake settings migrate without changing listening or sound preferences. Old phrases are removed from detection. Validation: 31 Rust tests, two launcher tests, TypeScript/Clippy, seven native transcript cases, 74/74 required acoustic cases and a worker run without drops. Overall acoustic result is 76/78: one noisy Mimi fixture missed in both configurations. Noise stress cases remain diagnostic; human/room accuracy is not established. The rebuilt app is installed and armed for both names; microphone/speech grants carried over. Speaker-loopback trials did not reliably activate; human-voice acceptance is pending. See [acceptance record](../research/wake-name-acceptance.json).

## Follow-up: Mimi idle recognition investigation

The user reported that idle Mimi activation failed while push-to-talk transcribed Mimi reliably. Those paths used different engines: Sherpa keyword spotting versus Apple's on-device recognizer. A separate isolated-keyword experiment reproduced two misses in 12 synthesized tests, despite the earlier keyword-plus-command corpus passing its clean checks.

Mimi now uses voice-activity-gated Apple on-device recognition. Silence starts no recognition session; speech checks are bounded to eight seconds plus a two-second finalization wait. Only a finalized utterance starting with Mimi (or Hey Mimi) can activate. Partial transcripts and names inside background conversation do not activate. Combined wake+command phrases reuse the final transcript directly. Whole-word matching, cancellation and stale-session guards prevent partial-prefix or late-callback activation. Speech checks stop on mute, TTS, capture stop/device changes, sleep and shutdown. Input level and wake-check/match counters are available in Settings diagnostics. Lulu-only selection retains Sherpa. No microphone audio or non-wake transcripts are saved.

31 Rust tests, two launcher tests, TypeScript, native lifecycle/14 boundary checks and combined-command dispatch checks, native RPC, DSP, both threaded worker modes and signed release packaging passed. Existing Sherpa accuracy reports are reference-only and do not measure this new path. The strict detector passed two negative speaker-to-microphone checks, isolated Mimi → system info (11 ms action time), combined Mimi, system info (3 ms action time), mute and re-enable. Action timings exclude recognition. Human/room and sustained acceptance remain outstanding. See [investigation](../research/mimi-idle-investigation.md).

The initial speech-gated live trial executed Mimi → system info (6 ms action time), but a negative minimum/mimic phrase caused a false wake. This was reproduced and fixed by requiring a finalized wake-prefix utterance. The stricter installed build passed the limited live checks above; combined commands now also update the displayed transcript. This does not establish a human accuracy or resource benchmark. Later ad-hoc rebuilds can require renewed macOS consent.


## Follow-up: concise replies and local read-aloud

Installed release adds a separate Speech settings card with voice/rate, automatic replies, preview, per-result read-aloud and Stop. This Mac now has Ava Premium downloaded; the app uses it explicitly at 1.0×, read-aloud is enabled, and the global system voice remains unchanged. Voices warm silently. Shared text preparation skips Markdown/code/URLs. Spoken proposals request review instead of claiming execution. Wake suppression remains half-duplex.

34 Rust tests, two launcher tests, TypeScript, strict Clippy, native RPC and audible lifecycle/events passed. Signed release packaging passed with hardened runtime/library validation retained. Five local planner cases produced the expected response kinds/actions; manually inspected answers were 5–15 words. Installed UI testing produced a 13-word help answer, automatic playback, natural completion, manual replay and working Stop. An event ID collision discovered in that UI test was corrected and regression tested.

Ava generated first non-silent PCM in 907 ms on first process use and 16 ms warm; synthesis-start callbacks measured 74–90 ms in native lifecycle trials. These are not speaker/end-to-end latency measurements or a human naturalness rating. Installed model help took 2.63 s including model load. New ad-hoc builds may require fresh macOS grants; typed requests and TTS work without microphone consent. See [speech research](../research/fast-natural-speech-2026-10-20.md).


## Follow-up: fast continuous Mimi commands and signing — verified 21 October 2026

User preference favors early activation over false-wake rejection. Mimi acknowledges partial transcripts, accepts me me / mi mi spellings, and keeps the same on-device decoder open for the command. Silence detection is 350 ms with a cancellable 120 ms finalization grace. Wake-only endpoints allow a following command. If Apple's first result finalizes only the name, recent buffered audio is replayed into command capture too; full-buffer VAD seeding preserves prompt endpointing. Partial commands never dispatch. This supersedes the strict final-only activation checkpoint above.

Persistent local signing is configured in login Keychain. Both the app and helper now have certificate-bound designated requirements. Changed host and helper builds retained Microphone and Speech Recognition permission and returned to armed without prompts. Window Control remains denied and was not part of the grant-retention test. This is local signing, not notarized distribution.

35 Rust tests, two launcher tests, TypeScript, strict Clippy, native lifecycle/streaming handoff, DSP, worker and acoustic reference checks passed. Native fixtures cover one recognizer through partial wake/command, cancellable endpoint grace, final-only dispatch, timeout/stale final rejection, duplicate and mute isolation. Two changed-binary signing probes pass. Deep release signing/runtime/audio entitlement checks pass.

Continuous Samantha speaker-to-microphone commands passed at 230 and 270 wpm. A 230 wpm partial-path trial acknowledged wake 394 ms after VAD request start, finalized 26 ms after input closure, and executed system info in 6 ms. The initial 270 wpm failures were investigated with cue-off and push-to-talk comparisons; the final buffered fallback completed that same 0.974 s file. These small samples do not establish human accuracy, a false-wake rate, or acoustic/end-to-end latency. First-result-final wake acknowledgement can be later than partial activation.

A previous long-running app stalled during native Quit. Owned-child cleanup now uses bounded reaping during final teardown; a current-thread regression and installed Quit with loaded owned Ollama passed. Host, microphone helper and owned model server all exited. The final app is installed and armed with Ava Premium read-aloud and the user's confirmation-sound settings preserved. See [research](../research/fast-mimi-and-stable-signing-2026-10-20.md) and [live acceptance](../research/fast-mimi-live-acceptance.json).


## Follow-up: daily tools — 22 October 2026

Added the shared `assistant-tools` crate, 82 closed tool contracts and their adapters, persistent SQLite/FTS5 tools, granted file access, browser native messaging, compact sourced web retrieval, EventKit event drafts and native media/audio/system controls. Together with the eight existing actions, the runtime has 90 operations. Coverage is 89/152 proposed catalogue IDs, with 63 explicitly retained as backlog; this is not completion of the entire research catalogue.

The local model receives relevant tool schemas and can make bounded observations before answering. Changes remain reviewed; only eligible successful routines can be learned. Private tool observations stay local when cloud planning is selected. Mutation journaling, deadlines, unknown outcomes, cancellation and stale-target/file-handle checks apply to the new runtime. Stop can recover a stalled native helper without requesting new permissions.

Native acceptance includes reversible volume/mute changes with restoration, real app/device/display/health/network reads, and keep-awake enable/idempotent repeat/release checked against macOS assertions. The installed app read Music state in 163 ms and verified pause in 244 ms while the player was already stopped. This is not audible track/seek/skip or Spotify acceptance. Earlier standalone-helper permission-denial records remain valid for their responsible-process identity.

Live qualified-place weather and NBP calls passed; no authenticated Brave key, real browser extension grants or Calendar event commit has been accepted. Browser messaging/expiry/cancellation and web extraction/filtering/bounds have fixture acceptance. New weather phrasing and negative-percentage parsing were corrected. Portable tool discovery no longer depends on a Mac adapter, but Windows/Linux native adapters and full app/device acceptance remain outstanding.

See the [implementation record](../research/daily-tools-implementation-2026-10-22.md), [coverage](../research/daily-tools-coverage.json) and [installed GUI acceptance](../research/daily-tools-ui-acceptance.json) for exact evidence and limits.

The real file UI passed grant/search/read/revoke/old-handle refusal, but the first search took 69 seconds before a sub-millisecond repeat and 1 ms read. This first-read stall remains unresolved; synchronous filesystem work does not have a hard interruptible deadline. The test grant was revoked.


## Priority review completed — 22 October 2026

See the [review record](../research/daily-tools-review-2026-10-22.md). Follow-up fixes isolate file operations in a killable signed worker (installed UI search 8 ms), preserve startup cancellation and uncertain effects, recover the native helper on deadlines, reject guessed weather locations/unsupported messaging partials, schedule relative reminders, supply current local/UTC time, show actual connection readiness, repair portable dependency/packaging boundaries and prune expired cache/output bodies while preserving deduplication fingerprints. The two-second reminder actually alerted and was marked complete; test folder grants were revoked. 59 Rust tests, three launcher/config tests, TypeScript, Vite, strict Clippy, Swift and signed packaging passed. This supersedes the synchronous-file-deadline limitation recorded immediately above; the original first-read cause is still unproven.

Final installed failure injection passed: the owned helper was deliberately suspended, the native read reached its 10,014 ms deadline, the old process was reaped, and Mimi rearmed without new consent. A subsequent read completed in 75 ms. Microphone/Speech remain Allowed; Window Control remains Denied. See [recovery acceptance](../research/daily-tools-recovery-acceptance.json).

## Window Control grant repaired — 22 October 2026

The enabled Accessibility entry still trusted an obsolete build hash. Replaced only that app-specific grant through the supported reset and user-authenticated System Settings flow; its requirement now matches the persistent signing certificate. Microphone, Speech Recognition and Window Control report Allowed after a full relaunch, with Mimi armed and four recipes preserved. Installed Calculator open (105 ms), minimize (39 ms AX success), close request (38 ms, pending) and quit (541 ms, process exit confirmed) were exercised. Close disappearance was not independently verified. Show Desktop remains unsupported until a macOS keyboard shortcut is configured. See [acceptance](../research/daily-tools-window-acceptance.json). No rebuild, re-signing or other permission resets were needed.

# MVP plan: cross-platform system assistant, Mac first

Created 20 October 2026. Current scope: milestones 1–5 on this Mac, with a shared core/UI and OS adapters for later Windows/Linux releases. Status: first working prototype implemented, including a minimal local learning loop; full MVP acceptance remains open. See [README.md](../README.md) and [PROTOTYPE-STATUS.md](PROTOTYPE-STATUS.md). Current stack decision: [CROSS-PLATFORM-STACK.md](CROSS-PLATFORM-STACK.md).

## Outcome

A cross-platform desktop application, initially delivered on macOS, listens for a wake phrase, recognizes a short command locally, controls the computer, and replies using local TTS. The Mac MVP opens/quits apps, closes windows, changes brightness and volume, reveals the desktop, and controls playback. Routine tasks work without internet. Hard questions go to one configured cloud model. Siri is a Mac-only entry point to the shared actions.

Deliver the software MVP using this Mac alone. Home Assistant, its VM, Zigbee, and home-device simulation are deferred; none is a dependency or acceptance gate. Completion requires the Mac command set and a 24-hour reliability run.

Design and compile portable components for Windows/Linux now; their runtime releases come later. Do not claim those platforms are supported until their native adapters, audio, packaging and target desktop sessions are tested. Features can differ by OS and runtime capability.

## Assumptions and scope

| Decision | MVP choice |
| --- | --- |
| Host | Existing M5 Air, macOS 27.2, 16 GB RAM, lid open and connected to mains |
| Language | English first; Polish is a separate evaluation and can become a release requirement if requested |
| Microphone/output | Built-in microphone and speakers; one room and one active speaker at a time |
| Main app | Tauri 2 host, portable Rust core, shared TypeScript/React interface |
| Distribution | Per-OS application bundles; Mac build outside the App Store without App Sandbox, with stable bundle/signing identities |
| Recognition | Provider interface; Apple SpeechAnalyzer on Mac first, plus one evaluated portable ASR path such as sherpa-onnx or whisper.cpp |
| TTS | Local provider interface; AVSpeechSynthesizer on Mac, OS/local-engine providers on other platforms |
| Local commands | Shared typed intent/parameter parsing first; optional model providers, including Apple Foundation Models on Mac |
| Cloud | One text-model provider; default proposal is Anthropic API, with the exact model configurable at setup |
| Music | Control one Mac playback app and a known local audio track/playlist; streaming catalogue search is a later extension |
| System control | Shared action/capability registry; Mac AppKit/Core Audio/Accessibility adapter first; separate Windows/Linux implementations later |
| Home control | Deferred entirely until hardware is available and requested |
| Siri | Mac-specific App Intents/packaging bridge calling the shared Rust action executor |

This first release excludes general autonomous computer use, arbitrary shell execution, multiroom audio, speaker identification, voice cloning, broad email/message access, mobile clients, and a plugin marketplace. It does not promise unattended recovery after a cold reboot with FileVault locked.

## User-visible behavior

| Request | Route | Expected result |
| --- | --- | --- |
| “Open Safari” | Local action | Opens or activates the configured application |
| “Quit Safari” | Local action | Requests normal quit and observes the result; preserves any unsaved-work prompt |
| “Close this window” | Local Accessibility action | Closes the intended app's window, rather than quitting the app |
| “Set brightness to 50 percent” | Local brightness adapter | Changes the built-in display brightness using a backend verified on this M5 |
| “Show desktop” | Configured system keyboard action | Invokes the configured Show Desktop toggle; does not confuse this with hiding or minimizing apps |
| “Set volume to 30 percent” | Local action | Changes system output volume and shows the result |
| “Play my test playlist” / “pause music” | Local playback action | Controls the selected player; initial fixture is available offline |
| “Start focus mode” | Configured Shortcut | Runs a predefined workflow and reports its actual result |
| “Remind me tomorrow at nine to water the plants” | Local parsing + EventKit | Creates one reminder with a resolved date/time; asks when ambiguous |
| “Explain the difference between RAM and storage” | Cloud text request | Receives a streamed explanation, spoken using local TTS |
| Siri: “Start focus mode in Local Assistant” | App Shortcut → shared executor | Runs the same action as our own frontend; exact phrase is verified during integration |

Recognizing a phrase must not be reported as successfully completing its action. Missing apps, blocked UI actions, and missing permissions produce a brief, accurate result. An unclear target or date produces a clarification rather than a guessed action. Remember the target app/window before showing our overlay, so “close this window” does not target the assistant itself. Normal quit, window close, hide, and minimize are separate intents. Show Desktop is a toggle unless its current state can be established reliably.

Actions are portable intents with platform-specific implementations. The UI/router read a runtime capability registry: available, permission required, unsupported, or temporarily unavailable. Do not expose unusable tools or silently substitute a different feature. Resolve logical app names per OS; do not hard-code Safari into the shared router.

## Architecture

```mermaid
flowchart TD
    UI[Shared TypeScript / React UI] --> Core[Portable Rust runtime]
    Core --> Audio[Single audio service / provider interfaces]
    Audio --> Wake[Local wake detector and speech activity detection]
    Wake --> STT[Local transcription]
    STT --> Router[Command router]
    Router --> Direct[Known intents and parameters]
    Router --> Model[Optional local structured interpretation]
    Router --> Cloud[Cloud question answering]
    Siri[Siri / App Shortcuts] --> Intents[App Intents]
    Direct --> Actions[Shared action executor]
    Model --> Actions
    Intents --> Actions
    Actions --> Capabilities[Runtime capabilities / OS adapters]
    Capabilities --> Native[Mac APIs / EventKit / playback]
    Capabilities --> Shortcuts[Registered Mac Shortcuts]
    Capabilities --> Future[Windows / Linux adapters later]
    Actions --> Reply[Result text]
    Cloud --> Reply
    Reply --> TTS[Local speech synthesis]
```

The Tauri core owns a portable Rust library; the WebView owns interface presentation. Voice operation continues when windows close. Native providers can use a persistent helper where needed; do not restart it per request or move raw PCM through the WebView. Avoid adding a web server, Node/Python service, Pipecat, LiveKit, or a separate model runtime until a measured requirement justifies it. Keep brightness and desktop-control compatibility code isolated. Hammerspoon is an optional Mac-only backend, not the shared command engine.

The voice lifecycle is explicit: **idle → listening → transcribing → routing → executing/responding → idle**. Muted and error states are visible. Only one component owns microphone capture. A request ID follows a turn through routing, action execution, and response so retries do not duplicate a reminder or scene action.

Core interfaces:

- `SpeechRecognizer`: local audio to transcript, language, and timing information.
- `SpeechOutput`: speak, stop, selected voice, and completion callbacks.
- `IntentRouter`: transcript to typed local action, clarification, or cloud question.
- `LocalInterpreter`: optional structured interpretation; must respect a deadline and unavailable-model fallback.
- `ActionExecutor`: validated typed arguments to a structured success/failure result.
- `CloudReasoner`: streamed text answer with timeout, cancellation, and usage reporting.
- `SystemControl`: application/window operations, audio, brightness, and desktop actions, with capability reporting per operation.
- `CapabilityRegistry`: current feature availability, constraints, reasons, and permission state, independent of Tauri's IPC permission configuration.
- `SecretStore`: OS credential storage behind one interface.

Keep App Intents thin: they call these same actions and do not contain a second implementation. Route common commands directly even when a model is available. Cloud answering does not receive an unrestricted action executor in this MVP.

## Milestones

### 1. Establish the portable core and Mac adapter

Create the Tauri/React host and portable Rust core, typed commands/results, capability contract, Mac adapter, configuration and diagnostics page. Keep OS imports out of the portable core. Establish native-runner compile checks for portable Windows/Linux components early, with unsupported adapters clearly identified.

Verify Rust/Tauri prerequisites and the Mac native signing/toolchain. Swift remains an adapter language. The Siri bridge needs a separate App Intents metadata/packaging spike; embedding a Swift executable alone does not publish Siri actions. Earlier inspection found the command-line Swift toolchain but no rustc in PATH or Xcode.app at its usual location.

Before integrating voice, run a small typed-command control spike for normal app quit, brightness, and Show Desktop. Resolve their platform constraints early, then reuse the resulting adapters in milestone 3.

Recheck Apple model readiness and English speech assets. The model previously returned `modelNotReady`; do not make resolution a prerequisite for direct commands. The `fm` CLI's machine-wide terms require the user to review/accept them before CLI inference tests; direct native API availability checks have already worked.

**Exit:** Packaged Mac app launches as the intended identity; permissions and unavailable capabilities are understandable; shared core tests and portable compile checks are defined; no background microphone capture starts before onboarding. Mock adapters do not count as real Windows/Linux support.

### 2. Deliver a complete push-to-talk voice loop

Implement the audio-provider interfaces, local transcription/TTS, hold-to-talk, and a transcript/result panel. Start with Apple providers on this Mac; validate one portable ASR backend against the same fixture before treating speech portability as established. Evaluate CPAL for shared capture and keep one capture owner. Measure transcription and first-audio latency using short recorded fixtures and live speech.

**Exit:** A spoken command reaches the Rust router and receives a locally generated spoken response. Disconnecting internet does not break recognition or TTS once required assets are installed. Capture/playback release their resources correctly. The core remains independent of Apple's concrete speech types.

### 3. Add useful Mac actions and Apple reuse

Implement application launch/normal quit, close-window, brightness, Show Desktop, volume, playback, one configured Shortcut, and reminder creation through the Mac adapter. Use NSWorkspace/NSRunningApplication, Core Audio, Accessibility, and EventKit where appropriate. Declare platform-specific workflows/reminders as such. Provide a small setup recipe for “Assistant - Focus Mode”; `shortcuts list` previously returned none.

Treat built-in display brightness and the Show Desktop toggle as early compatibility spikes. First check whether a suitable Shortcuts action is actually available and works on this Mac. For desktop reveal, prefer a configured keyboard shortcut over undocumented Dock notifications. For exact brightness, evaluate a narrow DisplayServices/Hammerspoon adapter if necessary and record that it relies on undocumented APIs. An unsupported control must not silently become a successful no-op.

Define typed action inputs, parameter bounds, execution deadlines, and structured results. For Shortcuts use `Process` with separate arguments and per-request temporary input/output files. Restrict it to configured workflows. Confirm whether an action can run while the screen is locked and report that capability accurately.

Expose “start focus mode” and one additional action through the packaged Mac App Shortcuts bridge. Send them to the existing Rust executor; do not duplicate routing in Swift. Verify Siri invocation separately from calling an intent's implementation in a test.

**Exit — first useful software checkpoint:** The full listed Mac action set works through the shared executor, at least two actions are reachable through Siri/App Shortcuts, and direct commands remain usable without Apple model inference. Unsaved-work prompts and unsupported/locked UI operations are reported accurately.

### 4. Add the local/cloud decision and conversation behavior

Route registered commands locally in the shared Rust core. Allow hard questions to go directly to the configured provider after local transcription; send the selected text/context and synthesize the answer locally. Store the API key through SecretStore (Keychain on Mac), expose a configurable usage budget, and support cancellation. Check actual capability readiness before routing to any action/provider.

If Apple's local model is ready, evaluate structured intent extraction with a fixed command corpus. Keep it only if it improves wording coverage without unacceptable latency or errors. Retain direct parsing and clarification when the model is unavailable or unsupported. A separately installed small model is a fallback decision, not mandatory infrastructure.

**Exit:** Local command tests generate no cloud request. A hard question works through the cloud route. Losing internet leaves local actions available and gives a clear cloud-unavailable result. “Stop” cancels speech playback and prevents any queued response from resuming it.

### 5. Make it hands-free and supervise the app

Evaluate a local wake detector: Apple's on-device speech path versus a dedicated wake model if needed. Select one implementation from missed/false-wake behavior and idle resource measurements. Recover cleanly from audio device changes, interruptions, model errors, and repeated triggers.

Use music ducking and test speaker-to-microphone feedback. Begin with a fixed wake phrase; a tap/hotkey remains available. If full interruption while TTS is playing is unreliable, ship an explicit half-duplex behavior with a reliable physical stop control rather than claiming conversational barge-in.

Install one per-user supervision/login mechanism with a stable app identity and bounded restart backoff. Verify the Tauri core stays alive when UI windows close. Configure display-off/system-awake behavior on AC during implementation. Document restart/FileVault recovery; do not disable FileVault to satisfy a startup test. Commands requiring an interactive desktop may require an unlocked login session. Other OSes will need their own session/startup mechanisms and tests; a system service is not a substitute for an interactive desktop adapter.

**Exit — software MVP:** Hands-free Mac commands, cloud answers, and local TTS work with the display off. Screen-locked support is recorded per action. Process-crash recovery works without duplicate instances or duplicate actions. Complete the final 24-hour acceptance run.

## Acceptance checks

These are proposed targets to validate on the M5, not measured results or guarantees.

| Area | Release criterion |
| --- | --- |
| Command correctness | At least 95% correct outcomes across 40 representative English commands/paraphrases in quiet near-field conditions, including ambiguous/unsupported requests; repeatability checked across three runs |
| Local-action latency | Warm p95 from end of speech to action dispatch or first audible response at most 1.5 seconds for simple commands; report action completion separately |
| Offline behavior | App launch/quit, close-window, built-in brightness, Show Desktop, volume, local-track playback, supported local reminder operation, and TTS pass with internet unavailable |
| Cloud routing | No cloud calls for the local command corpus; explicit timeout/failure and cancellation for cloud questions |
| Wake detection | At least 95% detection on 40 deliberate wake attempts in the intended desk position; at most one false activation during a documented 24-hour ambient run |
| Playback interference | Test deliberate commands during ordinary music playback; document distance, volume, wake success rate, ducking, and any half-duplex limitation |
| Truthful results | Failures, quit blocked by unsaved work, locked-screen restrictions, and unsupported display controls are never acknowledged as completed |
| Duplicate prevention | Repeated wake events, retry, or interrupted responses do not create duplicate reminders or repeat a single accepted action |
| Recovery | App restarts after a process crash, reconnects after a network/audio interruption, and leaves the microphone usable |
| Resource use | Record idle CPU, peak memory pressure, disk/log growth, and wall power if a meter is available; investigate persistent idle load and sustained swapping before acceptance |
| 24-hour operation | No unrecovered crash, listening stall, self-trigger loop, duplicate instance, or stuck speech playback during the final run |
| Siri integration | At least two published actions invoked successfully through Siri on the configured Mac; no assumption that a unit test of `perform()` proves Siri integration |
| Portability boundary | Shared core has no Apple framework dependency; contract tests cover unavailable/unsupported providers and capability changes; portable components build on native Windows/Linux runners |
| Background ownership | Closing/reopening the interface does not interrupt capture, duplicate the runtime, or lose pending-action state |

Use shared Rust unit/contract tests for routing, capability validation and deduplication, UI tests for the TypeScript interface, integration tests for Shortcuts/system-control errors, then real end-to-end voice checks on this Mac. Use disposable test apps/documents for quit/close behavior. Compile checks and fixtures cannot replace native Windows/Linux runtime acceptance. Collect timing metrics and local diagnostic events; microphone audio is not retained by default.

## Project structure

```text
apps/desktop/                 TypeScript/React UI and Tauri host
crates/assistant-core/        portable lifecycle, routing, action registry
crates/platform/              adapter and capability contracts
crates/platform-macos/        Mac facade and helper integration
crates/platform-windows/      Windows adapter later
crates/platform-linux/        Linux desktop/session adapters later
crates/speech/                shared provider orchestration
native/macos/                 Swift Apple-framework/App Intents bridge
tests/contracts/              portable fixtures and adapter conformance
scripts/                      existing read-only probes
docs/                         setup, command corpus, acceptance results
```

This is a responsibility map; create only the crates needed for the first working command. No dynamic plugin marketplace or generic remote service is needed. Existing investigation documents and capability probes remain reference material.

## Dependencies and delivery order

Milestones 1–5 need this Mac, Rust/Tauri/Node and Mac native build prerequisites, setup permissions/assets, and an actual cloud API credential for cloud acceptance. Build and validate local behavior while cloud credentials are unavailable; label the cloud gate incomplete. No coordinator, Home Assistant installation, or VM is needed. Windows/Linux runners support early portable compile checks; full runtime claims require those OSes and a defined Linux desktop/session.

The priority order is **portable core and Mac control spike → working voice providers → useful shared actions → cloud route → reliable hands-free operation**. Resolve brightness, desktop compatibility and Siri packaging early. Windows/Linux adapters are planned extensions of the same product, with different capability sets allowed. Home Assistant/Zigbee, additional personal-data integrations, larger local models, catalogue music search, and multiroom clients remain future features.

Reference findings: [initial investigation](INVESTIGATION.md), [Apple/Siri integration](APPLE-INTEGRATION.md), [read-only capability probe](../scripts/apple-capabilities.swift).

Current stack decision: [CROSS-PLATFORM-STACK.md](CROSS-PLATFORM-STACK.md). Historical Mac-specific research and measurements: [TECH-STACK.md](TECH-STACK.md).

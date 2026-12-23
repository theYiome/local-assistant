# Second research pass: Mac assistant technology stack

**Superseded product-stack decision:** Windows/Linux are now future targets. Use [CROSS-PLATFORM-STACK.md](CROSS-PLATFORM-STACK.md) for the current architecture: Tauri/Rust/TypeScript with OS adapters. The rest of this document preserves the earlier Mac-only comparison, control research and measurements.

20 October 2026. Scope: MVP milestones 1–5 only. Home Assistant, VMs, Zigbee, and device simulation are deferred. Priority is fast voice commands for this Mac, local speech output, optional cloud reasoning, and straightforward development.

## Decision

Build a **native Swift application using SwiftUI for its interface and AppKit/system frameworks for control**. Start with Apple's SpeechAnalyzer/SpeechTranscriber and AVSpeechSynthesizer. Use direct command parsing for ordinary actions; make a local language model optional. Use one text-cloud provider through URLSession. Add App Intents as a second entry point to the same actions.

Keep **Hammerspoon as an optional system-control backend**, chiefly for controls whose native implementation is awkward. Keep **FluidAudio/Parakeet as the first recognition alternative**, and WhisperKit as another candidate if accuracy/language requirements justify it. Choose the wake backend in a bounded implementation spike rather than assuming a Python package or iOS Swift SDK will integrate into macOS unchanged.

This is an engineering recommendation based on the reviewed APIs and the project's current lack of a reusable web UI. No head-to-head full-assistant benchmark has been run. Language choice alone does not determine recognition speed: Python can drive the same native inference kernels efficiently.

## Stack comparison: speed and development effort

| Stack | Development advantages | Costs for this MVP | Assessment |
| --- | --- | --- | --- |
| **Swift + SwiftUI/AppKit** | Direct audio, native system APIs, App Intents, one application identity and debugger; small settings/status interface | Requires macOS API knowledge, signing/permissions setup, and a few compatibility adapters | **Recommended product stack**; simplest ownership of this Mac-specific feature set |
| **Swift + Hammerspoon/Lua** | Existing wrappers for applications, windows, brightness, keyboard events, and Spaces | Two apps/runtimes to configure and supervise; helper availability and permissions; some wrappers use undocumented APIs | **Fastest way to expand control coverage** if the native adapters become a bottleneck |
| **Python + PyObjC, with a native app wrapper** | Fast speech experiments, broad model ecosystem, access to Objective-C frameworks | Environment/binary dependencies, packaging, permission identity, and native Swift-specific APIs/App Intents still need care | Good research harness; credible runtime option, but more packaging work than a single Swift app |
| **Tauri + web UI + native helper/plugin** | Familiar web tooling and system WebView; useful for a substantial existing frontend | Rust/JS plus Swift/native bridge, message contracts, helper signing and audio ownership | Good for a later rich UI or cross-platform requirement; extra integration work for this small Mac-only app |
| **Electron + TypeScript + native helper** | Rapid web UI iteration and Node ecosystem | Chromium process architecture plus native audio/control integration; more runtime components | Reasonable with an existing Electron product; limited benefit for a menu-bar assistant starting from an empty codebase |

These effort assessments are relative, not measured developer-hour estimates. A web UI may be faster for a web specialist, but it does not remove the Mac-specific work. Avoid adding Rust, Python, or a browser runtime solely to implement a few settings screens.

Primary references: [Tauri process model](https://tauri.app/concept/process-model/), [Tauri external binaries](https://tauri.app/develop/sidecar/), [Electron process model](https://www.electronjs.org/docs/latest/tutorial/process-model), [PyObjC introduction](https://pyobjc.readthedocs.io/en/latest/core/intro.html), [Hammerspoon API](https://www.hammerspoon.org/docs/index.html).

## Recommended components

| Layer | Initial implementation | Why / replacement boundary |
| --- | --- | --- |
| App UI | SwiftUI `MenuBarExtra`, settings window, non-activating AppKit overlay | Appropriate for a small native interface; preserve the target app's focus |
| Core | Swift concurrency/actors, typed command/result structures | Keep audio and UI responsive; serialize actions and suppress duplicate requests |
| Capture | One AVAudioEngine owner; bounded pre-roll buffer | Wake recognition and command capture share PCM, not competing microphone taps |
| Push-to-talk | Configurable global hotkey; optional KeyboardShortcuts package | A maintained shortcut recorder saves implementation work; use a normal key combination first |
| Recognition | SpeechAnalyzer + SpeechTranscriber | Available here, with English assets installed; no separate speech package needed initially |
| Endpointing | Explicit speech activity/end-of-turn handling, measured with actual commands | Silence waiting can dominate perceived latency; add Silero/another detector only if needed |
| Wake word | Apple local phrase listener versus sherpa-onnx KWS spike | Select by false wakes, idle cost, integration effort, and recovery; keep a manual trigger |
| TTS | AVSpeechSynthesizer, installed system voice | Already available; avoids another model/runtime; test short acknowledgement latency |
| Command understanding | Typed intent registry, aliases and parameter parsing | No LLM latency for “brightness 50,” “quit Safari,” or “show desktop” |
| Optional local model | Foundation Models when ready | Flexible phrasing/structured extraction; direct commands remain available when it fails |
| Cloud | One provider adapter using URLSession and streamed text | Local STT/TTS remain in use; a general voice-agent orchestration framework is unnecessary |
| Secrets/config | Keychain plus Codable/UserDefaults | No database or server needed for initial settings |
| Apple integration | App Intents, Shortcuts, EventKit | Reuse the action implementations and available workflows |
| Login/recovery | One registered per-user login/supervision route; evaluate SMAppService with bundled LaunchAgent | Stable installation and permission identity; login startup and crash restart are separate checks |
| Build/tests | SwiftPM core tests plus a thin native app target in Xcode | Quick iteration on parsing/actions while retaining proper app metadata and signing |

Apple references: [MenuBarExtra](https://developer.apple.com/documentation/swiftui/menubarextra), [SpeechAnalyzer](https://developer.apple.com/documentation/speech/speechanalyzer), [speech synthesis](https://developer.apple.com/documentation/avfaudio/avspeechsynthesizer), [Foundation Models](https://developer.apple.com/foundation-models-framework/), [SMAppService](https://developer.apple.com/documentation/servicemanagement/smappservice). Optional package: [KeyboardShortcuts](https://github.com/sindresorhus/KeyboardShortcuts).

## Recognition: what is actually fast?

### Apple SpeechAnalyzer

Apple designed this API for live and long-form transcription. The `progressiveTranscription` preset enables tentative results and `fastResults`; Apple describes the latter as a responsiveness/accuracy tradeoff. Display provisional text, but do not execute commands from an unfinished fragment: “close Safari … actually don't” must not dispatch prematurely.

The live read-only probe on this Mac reports **SpeechTranscriber available**, English locales installed, and **no Polish locale in the current supported list**. This is stronger evidence than the older SFSpeechRecognizer check, but it is still not an accuracy or latency benchmark. It favors Apple for an English-first MVP; Polish would favor a separately evaluated model backend.

Sources: [Apple's SpeechAnalyzer presentation](https://developer.apple.com/videos/play/wwdc2025/277/), [preset configuration](https://developer.apple.com/documentation/speech/speechtranscriber/preset), [fastResults](https://developer.apple.com/documentation/speech/speechtranscriber/reportingoption/fastresults).

### FluidAudio / Parakeet

FluidAudio offers Swift/Core ML recognition and audio components. Its published FLEURS run on an M4 Pro reports roughly 207× audio-duration throughput for English, 190× for Polish, and word error rates of 5.4%/8.6% respectively. A separate M2 streaming test shows why configuration matters: 320 ms chunks gave 4.88% average WER, while 160 ms gave 8.23%.

Those are the project's measurements on its stated hardware/corpora, not this M5 Air. Throughput is not first-result latency; a 207× figure must not be converted into a promised voice-command response time. Use FluidAudio as the first alternative if Apple loses on actual command completion or language support.

Sources: [FluidAudio](https://github.com/FluidInference/FluidAudio), [published benchmark methodology/results](https://github.com/FluidInference/FluidAudio/blob/main/Documentation/Benchmarks.md).

### WhisperKit

WhisperKit is a native Apple-silicon implementation with Swift package integration and selectable models. It is a useful accuracy/language alternative, but model size, warmup, decoding, and streaming strategy must be benchmarked. Do not load multiple recognition engines by default or select the largest model without a measured reason. [Argmax open-source Swift SDK](https://github.com/argmaxinc/argmax-oss-swift)

### Wake detection

An always-running full transcription engine may be easy to prototype but needs idle-resource and recovery testing. A dedicated keyword detector is a better candidate when it materially reduces idle cost.

- **Apple local phrase recognition:** smallest integration footprint for the initial English prototype; verify long-running behavior and music interference.
- **sherpa-onnx KWS:** local keyword spotting with native C/C++ and Swift bindings and macOS support. It requires model/binary integration and actual wake-quality tests. [Project](https://github.com/k2-fsa/sherpa-onnx), [keyword spotting](https://k2-fsa.github.io/sherpa/onnx/kws/index.html).
- **openWakeWord:** useful open-source engine, especially in a Python/ONNX experiment. Upstream does not ship a complete official Swift implementation; selecting ONNX files is not the same as integrating preprocessing, feature buffering, and inference. [Upstream implementation](https://github.com/dscripka/openWakeWord).
- **Porcupine:** established local wake technology, but requires an AccessKey. The reviewed Swift package manifest targets iOS, so a native macOS integration must be verified rather than assumed. [Docs](https://picovoice.ai/docs/porcupine/), [package manifest](https://github.com/Picovoice/porcupine/blob/master/Package.swift).

Do not train a custom wake phrase or port an iOS-only package in the first milestone. Select one supported fixed phrase during the wake spike. A small community assistant such as [Jarvis](https://github.com/BatmanOnTop/jarvis) can supply architecture ideas, but its current single-commit repository and self-reported timing are insufficient grounds for adopting its complete runtime.

## Mac control: implementation and difficulty

| Requested action | Proposed implementation | Important behavior | Effort |
| --- | --- | --- | --- |
| Open / activate an app | NSWorkspace and NSRunningApplication | Resolve bundle ID once; observe launch/activation rather than guessing by process name | Low |
| Quit an app | `NSRunningApplication.terminate()` | Normal quit; observe termination; app may retain an unsaved-work prompt | Low–medium |
| Close a window | Accessibility close button / supported app action | Capture the intended app/window before our UI appears; distinct from quitting | Medium |
| Hide / minimize | AppKit application hide; Accessibility window minimize | Define separate intents; do not substitute them for Show Desktop | Low–medium |
| Volume / mute | Core Audio for the current output device | Some digital/external outputs have no writable system-volume control; report capability | Low–medium |
| Built-in display brightness | Verify a suitable Shortcuts action; otherwise isolated DisplayServices adapter or Hammerspoon | Exact M5 getter/setter behavior needs a reversible hardware test; external monitors are out of MVP scope | Medium / early spike |
| Show Desktop | Send the configured system Show Desktop keyboard shortcut | Toggle semantics; requires the right session/permission and actual shortcut mapping | Medium |
| Playback | Selected player's API/AppleScript/Shortcut | Support one player first; no generic catalogue search assumption | Low–medium |
| Configured workflows | `shortcuts run` via argument-safe Process | Timeout, prompts, and actual output handling; no shell string built from a transcript | Low |

Apple explicitly states that **sandboxed apps cannot use normal terminate to quit other apps**. Therefore this personal MVP should be a locally installed app outside the App Store with App Sandbox disabled, keeping normal macOS permission controls and a stable identity. Disabling App Sandbox is distinct from disabling SIP or obtaining root, neither of which this design requires. [Apple terminate API](https://developer.apple.com/documentation/appkit/nsrunningapplication/terminate())

Brightness is the main compatibility exception. Hammerspoon's source uses `DisplayServicesSetBrightness`/`DisplayServicesGetBrightness`, with IOKit fallbacks. These are not proof of a universally supported public brightness API. Encapsulate that dependency and test it on this M5. A “Set Brightness” Shortcut is only a candidate until its presence and behavior on Mac are verified. [Hammerspoon brightness documentation](https://www.hammerspoon.org/docs/hs.brightness.html), [implementation](https://github.com/Hammerspoon/hammerspoon/blob/master/extensions/brightness/libbrightness.m).

For Show Desktop, Hammerspoon exposes a convenient toggle, but its implementation posts an undocumented Dock notification. Prefer the configured system keyboard shortcut when it works; retain the Hammerspoon route as an explicit compatibility option. Pressing the shortcut again may restore windows, so don't promise an idempotent “ensure desktop visible” operation without reliable state detection. [Hammerspoon implementation](https://github.com/Hammerspoon/hammerspoon/blob/master/extensions/spaces/spaces.lua), [Apple desktop/shortcut settings](https://support.apple.com/en-ie/guide/mac-help/mchlp1119/27/mac/27).

Microphone, speech, Accessibility, and per-app Automation permissions are separate. These commands do not inherently need Screen Recording or Full Disk Access. A display-off session and a locked session are different test cases; interactive desktop actions may require unlocking.

## Measurements on this Mac

The [read-only optimized Swift probe](../scripts/stack-probe.swift) compiled successfully with the existing command-line toolchain. It performed no recording, model inference, app launch/quit, brightness adjustment, or keyboard injection. Its [raw result](../research/stack-probe-2026-10-20.json) records the exact OS, sample counts, and time.

| Warm operation | Median | p95 | What this measures |
| --- | ---: | ---: | --- |
| NSWorkspace Safari bundle-ID lookup | 0.0019 ms | 0.0029 ms | Cached app metadata lookup, not launch or action completion |
| Spawn `/usr/bin/true` and wait | 0.70 ms | 0.79 ms | Minimal process startup on this machine |
| Spawn `osascript` for `return 1` | 28.94 ms | 29.92 ms | AppleScript interpreter baseline; no app Apple Event or UI work |

These are different operations, not an apples-to-apples language-speed ranking. They support a practical decision: keep frequent operations in process, but occasional scripting is affordable. A warm no-op script taking ~29 ms does not imply an actual app script, Shortcut, or cold launch completes in 29 ms.

The probe also reports that its own process lacks Accessibility authorization; a future installed app needs its own setup. Full Xcode was absent at `/Applications/Xcode.app`, and `xcrun` selects CommandLineTools; other possible Xcode installation locations were not searched. Swift 6.4 is available. Node 26 and Python 3.14 are installed, but no Python/native-model wheel compatibility test was performed and no package environments were created.

## Speed budget and engineering priorities

Target a **warm p95 ≤1.5 seconds from the end of speech to dispatch/first acknowledgement** for simple commands, as in the MVP plan. Track completion separately because app launches, quit prompts, and desktop animations have their own duration.

For tuning, begin with an end-of-turn wait around 300–500 ms and measure false endings, recognition finalization, parsing, dispatch, and first TTS audio. That interval is an experiment setting, not measured performance. Keep a bounded pre-roll so wake-to-command transitions do not clip the first word.

The high-value changes are: reuse the capture session; warm the selected speech backend; execute known commands without a generative model; don't wait for cloud on a local action; don't act on provisional text; cache app identifiers; keep status/log UI off the audio callback. Do not spend the first week optimizing microseconds of parsing or replacing occasional scripts solely for speed.

Keep model inference and UI updates off the real-time audio callback. Copy PCM into a bounded queue and process it elsewhere. The lifecycle must handle mute, cancellation, device changes, and speech playback without concurrent mic owners or self-trigger loops.

## Development sequence after this research

1. **Control spike:** with a typed command harness, validate open/quit, window close, volume, brightness, and Show Desktop on this M5. Use disposable app/document fixtures. This exposes the hardest platform cases before voice work hides them.
2. **Native voice loop:** Apple recognition plus Apple TTS and push-to-talk. Benchmark the actual command corpus. Keep the same typed actions from step 1.
3. **One recognition comparison:** FluidAudio only if Apple misses the latency/accuracy/language target. Record release-build warm/cold timings and don't keep multiple engines resident without need.
4. **Siri and cloud:** thin App Intents wrappers and one cloud text adapter. Keep normal commands local and share action results across entry points.
5. **Wake and reliability:** pick one wake implementation from the bounded spike, test music/locking/device interruption, then supervise the app and run 24 hours.

Revisit the stack only if a measured issue changes the tradeoff: a poor Apple recognizer, too much native control work, or a real requirement for cross-platform UI. The current recommendation is **Swift native core, Apple speech/TTS first, optional FluidAudio and Hammerspoon adapters, minimal local command parsing, cloud only for difficult requests**.

Updated delivery scope: [MVP-PLAN.md](MVP-PLAN.md). Earlier Siri findings: [APPLE-INTEGRATION.md](APPLE-INTEGRATION.md).

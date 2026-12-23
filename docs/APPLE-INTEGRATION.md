# Apple and Siri integration

Current architecture note: these Apple integrations now belong to the macOS adapter/provider layer of the [cross-platform application](CROSS-PLATFORM-STACK.md). The shared core and UI are no longer proposed as Swift/SwiftUI-only components.

Investigated on 20 October 2026 against this Mac's macOS 27.2 SDK/runtime and current Apple documentation. This is an integration design with a read-only capability probe, not a functioning assistant implementation.

## Answer

We can launch the Siri interface, expose our application's actions to Siri, run Apple Shortcuts programmatically, and directly reuse Apple speech and language-model frameworks. Those are distinct integration paths.

I found no documented public API that accepts an arbitrary Siri request and returns Siri's complete response/action result to our process. SiriKit and App Intents primarily expose our functionality to the system; they do not give our assistant Siri's general command executor or its private user context.

For the project, build a shared action layer with two entry points: our voice frontend and Siri/App Shortcuts. Run existing Shortcuts for supported third-party and Apple app actions. Access specific Apple data through its framework and normal authorization, rather than trying to get it indirectly through Siri.

## Reusable Apple capabilities

| Need | Integration | What it saves / boundary |
| --- | --- | --- |
| Siri triggers our actions | App Intents and App Shortcuts | Reuses Siri's user-facing request handling for our declared actions. Parameters, supported schemas/phrases, and Siri availability still matter. |
| Our assistant triggers existing workflows | `/usr/bin/shortcuts run` | Reuses available Apple/third-party app actions. Supports file-based input/output. Interactive actions may pause execution. |
| Local text classification, extraction, response generation | Foundation Models `SystemLanguageModel` | Reuses Apple's installed on-device model. Availability, languages, quality, and latency must be checked. Our app supplies its context and tools. |
| Prototype model integration without building an app | `/usr/bin/fm` on macOS 27 | Supports prompts, structured output, model checks, and an HTTP Chat Completions server. CLI terms are not yet accepted on this Mac. |
| Speech recognition | Speech framework; evaluate SpeechAnalyzer/SpeechTranscriber | Reuses Apple's speech models. Exact language/device/asset support must be checked; the older recognizer probe is not a complete SpeechAnalyzer assessment. |
| Local speech output | AVSpeechSynthesizer; `/usr/bin/say` for prototypes | Reuses installed system voices. Use the voices actually exposed by the API; do not promise every Siri voice or Siri's exact speaking style. |
| Calendar and Reminders | EventKit | Uses local/synced Apple event stores with the required authorization. |
| Contacts | Contacts framework | Uses authorized contacts directly; independent of Siri. |
| Apple Music | MusicKit and supported Music app automation/Shortcuts | Uses app-specific APIs/actions; catalogue playback can require an account/subscription. Validate the desired Mac playback route. |
| Open applications | NSWorkspace / Launch Services | Direct native app launch without language-model reasoning. |
| Scriptable Mac applications | Shortcuts, Apple Events / AppleScript | Reuses each application's exposed interface, with Automation authorization where required. |
| Apple Home | Home Assistant HomeKit Bridge; optionally a Catalyst component | Home Assistant can expose selected entities to Apple Home/Siri. HomeKit is supported on Mac through Mac Catalyst, not as a universal native AppKit backend. |

Sources: [App Intents](https://developer.apple.com/documentation/appintents/appintent), [App Shortcuts](https://developer.apple.com/documentation/appintents/app-shortcuts), [command-line Shortcuts](https://support.apple.com/en-nz/guide/shortcuts-mac/apd455c82f02/mac), [Foundation Models](https://developer.apple.com/foundation-models-framework/), [fm CLI and Python SDK](https://developer.apple.com/videos/play/wwdc2026/334/), [SpeechAnalyzer](https://developer.apple.com/videos/play/wwdc2025/277/), [speech synthesis](https://developer.apple.com/documentation/avfaudio/avspeechsynthesizer), [EventKit authorization](https://developer.apple.com/documentation/eventkit/accessing-the-event-store), [Contacts](https://developer.apple.com/documentation/contacts), [MusicKit](https://developer.apple.com/documentation/musickit), [HomeKit platform clarification](https://developer.apple.com/forums/thread/822517), [Home Assistant HomeKit Bridge](https://www.home-assistant.io/integrations/homekit/).

## Architecture

```mermaid
flowchart TD
    Siri[Siri / App Shortcuts] --> Intents[Our App Intents]
    Voice[Our microphone and wake frontend] --> Speech[Apple Speech or alternative STT]
    Speech --> Router[Direct command router]
    Router --> Local[Apple on-device model or alternative]
    Router --> Cloud[Selected cloud reasoning]
    Router --> Actions[Shared action executor]
    Local --> Actions
    Cloud --> Actions
    Intents --> Actions
    Actions --> Shortcuts[Existing Shortcuts]
    Actions --> Apple[Native Apple app and data APIs]
    Actions --> HA[Home Assistant]
    Actions --> Result[Verified action result]
    Result --> TTS[Apple local TTS]
```

Define actions once: `launch_app`, `set_volume`, `pause_music`, `run_scene`, `create_reminder`, and `next_calendar_event`. Each action has validated input, an authorization boundary, and a result. Both our local model's tools and our App Intents call that same implementation. Common commands can call it directly.

Example: “start focus mode” selects one configured action that opens chosen apps, sets volume, and asks HA to activate a scene. Siri can trigger the same action through an App Shortcut. This avoids maintaining separate Siri and custom-assistant workflows.

App Intents are an inbound system integration. They do not establish a public catalogue that our process can freely enumerate and invoke across all installed apps. For third-party actions, use the application's supported API or a configured Shortcut, and verify availability on Mac.

## Shortcuts bridge

The installed CLI supports input/output files:

```sh
shortcuts run "Assistant - Focus Mode" \
  --input-path /path/to/request.json \
  --output-path /path/to/result.json
```

This is a proposed shortcut name, not an existing workflow. `shortcuts list` returned no shortcuts during inspection. A shortcut must explicitly parse its input and return the intended output; the CLI does not automatically make arbitrary actions return JSON.

In the native app, use `Process` with `/usr/bin/shortcuts` and separate arguments, not interpolated shell commands. Allow only registered shortcut identifiers, set a timeout, and handle failure or an authorization prompt. Approve each workflow's required access during setup and test it in the actual screen-lock/background configuration. A successful CLI exit does not replace checking the underlying device/app state when that matters.

## Foundation Models and cloud access

The installed SDK includes `SystemLanguageModel`, tool calling, guided generation, and the newer language-model provider interfaces. Apple's macOS 27 `fm` man page documents `respond`, `models`, `schema`, and `serve`; it defaults to the on-device `system` model. That makes it a candidate for the local-agent role and may reduce the need for a separately installed model runtime.

Apple also now documents `PrivateCloudComputeLanguageModel`, but native app access requires eligibility and a managed entitlement. Do not assume a personal prototype can obtain it, or that owning an Apple Intelligence Mac makes access unrestricted. Use a regular supported cloud provider until eligibility and runtime availability are established. Apple's [PCC integration documentation](https://developer.apple.com/documentation/foundationmodels/adding-server-side-intelligence-with-private-cloud-compute) and [access requirements](https://developer.apple.com/private-cloud-compute/) describe that separate path. Shortcuts also has Apple Intelligence model actions, whose availability and user limits are separate from native app entitlement eligibility.

Neither calling an Apple model nor launching Siri grants our process Siri's private personal-context index, access to arbitrary messages, or an exemption from Calendar, Contacts, microphone, Automation, or Accessibility permissions. Build explicit tools for each supported data source.

## Verified capability results

The included [probe](../scripts/apple-capabilities.swift) compiled and ran with Swift 6.4. It checks availability and voice metadata only: no recording, model inference, permissions requests, personal-data queries, or cloud calls.

| Check | Result |
| --- | --- |
| Apple on-device language model | `unavailable(...modelNotReady)` |
| Foundation Model locale check: English `en-US` | Supported |
| Foundation Model locale check: Polish `pl-PL` | Not supported in the current runtime report |
| Older `SFSpeechRecognizer` local English recognition | `supportsOnDeviceRecognition == true` |
| Older `SFSpeechRecognizer` local Polish recognition | `supportsOnDeviceRecognition == false` |
| TTS voices | English voices including Samantha; Polish Zosia |
| Speech recognition authorization | Not determined; no permission requested |
| `fm` CLI | Installed at `/usr/bin/fm`; machine-wide legal notice/terms not agreed |
| Existing shortcuts | None returned by the CLI |

These are capability checks, not recognition accuracy, speech quality, or latency measurements. `modelNotReady` does not identify the underlying asset/download/setup cause. The Polish result for the older recognizer must not be generalized to every Apple speech API or all future asset configurations. For a bilingual offline assistant, keep Parakeet/Whisper as fallback candidates and test SpeechAnalyzer separately.

Re-run the probe:

```sh
xcrun swift scripts/apple-capabilities.swift
```

The `fm` CLI refused even help/model checks until its machine-wide terms are accepted. The documented review/acceptance command is `sudo fm license`; it was not run. Once accepted by the user and the local model is ready, an initial on-device smoke test would be:

```sh
fm models
fm respond --model system 'Classify this command: turn the desk lights off.'
```

## What to include first

1. A native action executor with a Shortcuts adapter and direct Mac APIs.
2. Apple TTS as the initial local voice backend.
3. An interchangeable local-model interface: test Apple's model when ready, retain a fallback for unavailable languages or insufficient quality.
4. Apple Speech/SpeechAnalyzer compared with Parakeet/Whisper for the chosen languages.
5. App Intents/App Shortcuts exposing a few useful actions back to Siri.
6. EventKit and Contacts only for the specific features wanted, with their own normal setup authorization.

Launching Siri's UI (`open -a Siri`) is a possible interactive handoff, not a verified request/response integration. UI typing or private Assistant services would be fragile foundations for this 24/7 system. Siri's wake detection is also not a general audio stream we can attach to our assistant; using Siri as an entry point and owning our own always-listening frontend are separate options.

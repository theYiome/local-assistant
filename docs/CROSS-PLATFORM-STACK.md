# Cross-platform stack decision

20 October 2026. Current direction: implement MVP milestones 1–5 on macOS first, while sharing the application core and UI with later Windows/Linux builds. Home Assistant and Zigbee remain deferred. This supersedes the Mac-only product-stack recommendation in TECH-STACK.md; its platform findings and local measurements remain useful.

## Recommendation

Use **Tauri 2 + Rust + TypeScript/React**:

- **Rust:** background runtime, voice-turn lifecycle, command routing, action validation/results, cloud integration, and platform/provider interfaces.
- **TypeScript/React with Vite:** one shared settings, onboarding, command history, and status interface.
- **OS adapters:** Swift for Apple-only frameworks where required; Rust Windows bindings for Win32/COM; Linux D-Bus/X11/portal/compositor implementations.
- **Speech providers:** interchangeable local backends, including a portable engine. Apple recognition/TTS/Foundation Models are optional macOS providers, not core dependencies.

Tauri's architecture uses a Rust core and system WebViews on the three desktop platforms. Its core can remain alive when our windows are closed. We must implement that tray/background lifecycle explicitly; closing a window must not end voice listening. [Tauri process model](https://tauri.app/concept/process-model/)

This recommendation favors a small always-running native backend and reuse across operating systems. **Electron + TypeScript is the strongest alternative if fastest JS/TS implementation is the overriding priority.** It can also be responsive and use native speech inference, but brings Chromium and a Node main process. No comparative idle-power, memory, or full-voice benchmark has been run for this project. [Electron architecture](https://www.electronjs.org/docs/latest/tutorial/process-model)

## How the changed requirement affects the comparison

| Option | Reuse across OSes | Development tradeoff | Decision |
| --- | --- | --- | --- |
| Tauri + Rust core + TS UI | Shared runtime/domain/UI; native adapters for system actions | Rust and native-library packaging take initial work; good control of the background runtime | **Recommended balance** |
| Electron + TypeScript core/UI + native adapters | Shared domain/UI; mature web development workflow | Usually faster to iterate in JS/TS; native voice/OS integrations still needed, with additional runtime footprint | Best alternative when delivery speed outweighs footprint |
| Python + PySide/Qt + native adapters | Shared orchestration/UI and broad model ecosystem | Quick model experiments; environments, native wheels, application identity and packaging need work | Viable research-first approach, less attractive for this packaged assistant |
| C# + Avalonia + native adapters | Shared desktop UI/domain, good Windows integration | Another viable desktop stack, but Apple-only frameworks still need bridging and speech dependencies need evaluation | Reasonable if the team prefers C#; no established code here justifies it yet |
| Swift application with later rewrites | Strong Mac integration; some non-UI logic could be extracted | SwiftUI/app lifecycle and Apple speech assumptions do not carry over as a complete Windows/Linux app | Keep Swift in the macOS adapter, not the shared product core |

The effort rankings are engineering judgments, not measured coding-time estimates. [Qt for Python](https://doc.qt.io/qtforpython-6/), [Avalonia platforms](https://docs.avaloniaui.net/docs/supported-platforms), [Tauri native sidecars](https://tauri.app/develop/sidecar/), [Electron native integration](https://www.electronjs.org/docs/latest/tutorial/native-code-and-electron).

## Architecture and ownership

```mermaid
flowchart TD
    UI[Shared TypeScript / React interface] <-->|Typed IPC and events| Host[Tauri host]
    Host --> Core[Portable Rust assistant core]
    Core --> Audio[Audio / wake / STT / TTS provider interfaces]
    Core --> Models[Local model and cloud provider interfaces]
    Core --> Registry[Capability-aware action registry]
    Registry --> Mac[macOS adapter / Swift helper]
    Registry --> Win[Windows adapter / Win32 and COM]
    Registry --> Linux[Linux adapters / D-Bus, X11, portals]
    Siri[Mac Siri / App Intents bridge] --> Core
```

Keep the command/voice state machine outside the WebView. The frontend must not own microphone capture, model residency, API secrets, or pending actions. It sends requests and displays events. Avoid a Node or Python runtime in the production build unless a selected speech backend actually requires one.

The portable Rust core is a regular library without Tauri, AppKit, Win32, or Linux UI imports. Tauri is one host. A CLI test harness uses the same core; an optional future headless host can reuse it, but desktop control still requires an interactive user session.

One audio service owns capture and feeds bounded PCM buffers to wake/VAD/STT providers. Use native bindings or persistent workers for speech. Do not send every audio frame through the WebView or start a new helper process per frame/utterance. For a Swift provider, use a persistent local worker with structured control messages and a framed PCM channel, or an in-process C-ABI bridge after measuring the tradeoff. Do not implement both transports initially.

## Components

| Responsibility | Proposed implementation |
| --- | --- |
| Desktop shell / UI | Tauri 2, Vite, React, TypeScript; tray and lightweight overlay |
| Shared runtime | Rust workspace, Tokio for asynchronous orchestration; audio callbacks avoid async/blocking work |
| Typed messages / configuration | serde; one authoritative schema with checked/generated frontend types |
| Native audio I/O | Evaluate CPAL; use its device/host abstraction and verify the installed OS audio backend |
| Portable speech path | Evaluate sherpa-onnx for keyword spotting/VAD/ASR; whisper.cpp is the ASR alternative |
| Mac-optimized providers | SpeechAnalyzer, AVSpeechSynthesizer, optional Foundation Models/FluidAudio through the macOS bridge |
| Windows TTS | Native installed voices behind a provider; portable model backend if selected |
| Linux TTS | Available local speech service/voice backend or bundled portable engine; advertise readiness rather than assuming voices are installed |
| Local command interpretation | Typed intents, aliases and parameter parsing first; optional language-model provider |
| Cloud | One Rust provider adapter with streamed text, cancellation and usage tracking |
| Secret storage | OS credential store behind a common interface; verify Linux service availability |
| Settings / diagnostics | Versioned JSON configuration, bounded local diagnostic events; no database required initially |
| Platform integrations | Separate platform crates/modules, with compile-time selection confined to those adapters |

[CPAL](https://github.com/RustAudio/cpal) provides cross-platform audio I/O. [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) supports desktop platforms and Rust/C APIs; validate the pinned API/model/binary combination, not an assumed package name. [whisper.cpp](https://github.com/ggml-org/whisper.cpp) is a portable native ASR alternative. [keyring](https://docs.rs/keyring/latest/keyring/) is a candidate credential-store abstraction. Hardware acceleration and model format remain provider-specific; CPU fallback and Apple/NVIDIA/etc. paths need separate measurements.

For the Mac MVP, Apple recognition and TTS can still be the first providers because the earlier probes found English speech assets. Add one portable recognition provider before claiming the architecture's speech path works independently of Apple. Do not bundle every model/backend just to populate the provider list.

## Actions describe intent, not platform implementation

Portable action identifiers include:

```text
app.open
app.quit
window.close
window.minimize
desktop.reveal
audio.volume.set
audio.mute.set
display.brightness.set
media.play / media.pause
workflow.run
reminder.create
```

Use normalized input types such as integer percentages, an opaque application reference, and a captured window reference. Resolve “my browser” to a configured logical app, not a hard-coded Safari executable. Remember the pre-overlay foreground target; validate it before acting. Do not serialize raw OS pointers across the bridge.

Normal quit, window close, minimize, and hiding are different operations. Do not implement a missing normal-quit action with unconditional process termination. Desktop reveal may be a toggle on one backend and a settable state on another; declare that semantic difference and do not blindly retry non-idempotent actions.

## Capabilities are runtime data

Every adapter reports what is available on the actual machine, session, desktop and hardware. A capability record can look like:

```json
{
  "id": "display.brightness.set",
  "availability": "available",
  "provider": "macos.displayservices",
  "constraints": {
    "displayKind": "builtin",
    "minimum": 0,
    "maximum": 100
  }
}
```

Possible availability values: `available`, `permission_required`, `unsupported`, and `temporarily_unavailable`, with a reason and remediation where applicable. Platform name alone is insufficient: a Windows desktop may lack a controllable backlight, and two Linux Wayland sessions can expose different controls.

The router checks capabilities before offering or executing a tool. The UI derives its settings/actions from the same registry. A model configured with tools receives only currently usable tools; the MVP cloud route remains text question-answering without action execution. A missing Apple Reminders adapter on Windows is an unsupported feature, not a reason to fabricate a reminder or silently switch providers.

Command results distinguish completed, accepted/pending, blocked, failed, and unsupported. Include a request ID, deadline, cancellation handling, and structured error; an OS API accepting a quit request does not prove the app has exited. The shared registry validates requests again at execution time.

These product capability records are distinct from Tauri's IPC permission/capability configuration. Both are needed: Tauri controls which frontend code may invoke backend commands; our registry describes what the platform can actually do.

## Proposed OS adapter matrix

All entries below are implementation candidates, not claims of tested application support.

| Feature | macOS | Windows | Linux |
| --- | --- | --- | --- |
| Launch/activate app | AppKit/Launch Services | Win32/Shell APIs | Desktop application launch/D-Bus; desktop-specific activation |
| Normal app quit | NSRunningApplication, observed termination | App-specific command or graceful window-close requests, observed outcome | App D-Bus actions where provided; window-manager request where applicable |
| Close/minimize window | Accessibility | Win32/UI Automation | X11/EWMH or supported compositor/desktop integration; limited on generic Wayland |
| System volume | Core Audio | Endpoint-volume COM interfaces | Available PipeWire/PulseAudio control interface |
| Laptop brightness | Verified Shortcuts/private adapter | WMI monitor-brightness support when hardware exposes it | logind/backlight integration when supported and authorized |
| Show Desktop | Configured shortcut/compatibility adapter | Configured desktop action or supported shell integration | X11/EWMH; compositor/desktop-specific Wayland path |
| Media control | Selected app API/AppleScript | Selected app/media-session integration | MPRIS where implemented |
| Global hotkey | Native shortcut registration | Native hotkey registration | X11 registration or GlobalShortcuts portal where available |
| Siri / Apple Reminders | Mac-specific bridge | Unsupported unless a different explicitly selected feature provider is added | Same |
| Autostart | User-session login mechanism | User-session startup mechanism | Desktop autostart or systemd user service |

Microsoft documents [UI Automation](https://learn.microsoft.com/en-us/windows/win32/winauto/entry-uiauto-win32), [endpoint volume](https://learn.microsoft.com/en-us/windows/win32/coreaudio/endpoint-volume-controls), and [WMI brightness](https://learn.microsoft.com/en-us/windows/win32/wmicoreprov/wmisetbrightness-method-in-class-wmimonitorbrightnessmethods). Linux references include [EWMH](https://specifications.freedesktop.org/wm/latest-single/), [logind SetBrightness](https://www.freedesktop.org/software/systemd/man/latest/org.freedesktop.login1.html), and [MPRIS](https://specifications.freedesktop.org/mpris/latest/). These APIs don't imply every app/display/session exposes each feature.

### Linux needs more than one backend

Start later Linux validation with a named distro/desktop/session, not an undefined “Linux” target. Maintain distinct X11 and Wayland/desktop capability detection. The Tauri ecosystem's global-hotkey library currently documents **Linux X11 only**; a Linux-support badge must not be taken as proof of GNOME/KDE Wayland hotkeys. The GlobalShortcuts portal is a separate integration whose desktop backend must be checked. [global-hotkey support](https://github.com/tauri-apps/global-hotkey), [GlobalShortcuts portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.GlobalShortcuts.html)

Wayland does not provide one universal unrestricted replacement for X11 window management and injected input. Do not make xdotool or an undocumented GNOME call the generic Linux adapter. Where the session exposes no supported implementation, return unsupported and retain the rest of the assistant.

## Retaining the Apple work

Keep SpeechAnalyzer, AVSpeechSynthesizer, Foundation Models, EventKit, Shortcuts, Accessibility and the brightness adapter within the Mac provider/adapter boundary. Hammerspoon can be an optional Mac-only compatibility backend; it must not become the shared command engine.

Siri remains an optional Mac entry point calling the shared core. App Intents metadata, packaging and app identity require an explicit Tauri/macOS bridge spike: embedding a Swift executable does not automatically publish Siri actions. Use the narrowest workable native bridge, with request/reply/cancellation and no second copy of the command router. Retain the Siri acceptance check for the Mac MVP.

Mac helper permissions and signing need verification in the packaged app; do not assume child processes inherit all privacy permissions. Windows adapters should respect session/integrity boundaries; Linux adapters use the active user's bus/session. An always-on desktop assistant is initially a user-session application, not a privileged system service.

## Performance and development implications

The earlier Mac probe measured ~0.7 ms minimal process startup and ~29 ms no-op AppleScript, not actual voice or action latency. These figures do not measure Tauri IPC, Swift/Rust bridging, Windows, or Linux. Keep workers warm and measure the complete path before choosing in-process FFI solely for speed.

The portable runtime should preserve the existing warm p95 ≤1.5-second target for simple commands on the M5. Do not copy that target as a verified guarantee for arbitrary Windows/Linux hardware. Test wake/endpointing, recognition, action dispatch/completion and first TTS audio separately. Rust does not make an unsuitable speech model fast, and Electron does not inherently make native inference slow.

Tauri adds a Rust toolchain and platform dependencies; the previous inspection found no `rustc` in PATH. A web interface adds value now because it will be reused. Keep the React UI small, avoid heavy animations in the always-running tray state, and do not leave the renderer responsible for voice operation. No model downloads or toolchain installations were performed for this research.

## Repository shape

```text
apps/desktop/                 React/Vite UI and Tauri host
crates/assistant-core/        lifecycle, router, registry, typed results
crates/platform/              adapter/provider contracts
crates/platform-macos/        Rust facade for Mac services/Swift bridge
crates/platform-windows/      Win32/COM implementations
crates/platform-linux/        D-Bus, X11 and portal/compositor implementations
crates/speech/                shared audio/provider orchestration
native/macos/                 Swift speech/system/App Intents bridge
tests/contracts/              shared action/provider conformance fixtures
scripts/                      existing read-only probes and build helpers
```

This is a proposed separation of responsibilities, not a requirement to create all crates before the first command works. Begin with assistant-core, one platform interface, the Mac adapter, and the desktop host. Keep missing Windows/Linux implementations honestly unsupported while compiling the portable pieces on those targets.

## Revised milestones and portability gates

1. **Portable foundation:** Tauri shell, Rust core, capability contract, Mac adapter, typed command harness. Compile shared code on all three desktop targets early.
2. **Voice providers:** Mac speech/TTS first, one portable ASR path and common audio fixtures. Keep the actual state machine in Rust.
3. **Mac controls and Apple reuse:** validate app/window/audio/brightness/desktop actions; Shortcuts/EventKit and the packaged Siri bridge remain Mac-only features.
4. **Hybrid routing:** shared local intent matching and one cloud text provider; unavailable features never reach execution. Keep Apple local-model acceleration optional.
5. **Hands-free reliability:** selected local wake engine, tray/background lifecycle, per-user recovery, and 24-hour Mac acceptance run.

Windows/Linux runtime releases follow with their adapters and hardware/desktop tests. Early CI should separate portable unit/contract tests, OS-native compilation, packaged app smoke checks, and real runtime acceptance. A mocked Linux adapter on the Mac is not proof of Linux desktop support.

For UI tests, Tauri's current documentation supports WebdriverIO's embedded driver across desktop platforms; the standalone tauri-driver route has different platform support. Test tooling therefore needs its own pinned setup. [Tauri WebDriver guidance](https://tauri.app/develop/tests/webdriver/)

Before calling Windows supported: run microphone/wake/TTS, launch/normal close, volume, hotkey, credential storage and restart tests on Windows. Before calling Linux supported: do the same on an explicitly named desktop/session and record unsupported window/brightness/shortcut features. Build installers on suitable runners, with per-platform native assets/signing and dependency checks. [Tauri distribution](https://tauri.app/distribute/)

Decision: **shared Rust core + shared TypeScript UI + explicit OS/speech adapters; ship Mac first, design and compile for portability now.**

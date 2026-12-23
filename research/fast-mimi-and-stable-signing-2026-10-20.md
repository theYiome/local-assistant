# Fast continuous Mimi commands and stable local signing

Research date: 20 October 2026. User preference: respond quickly to Mimi, accept more false activations, and allow “Mimi, system info” without a deliberate pause.

## Finding and implementation

The previous detector deliberately waited for Apple's final transcript before playing the wake cue. That reduced false activations but made feedback depend on endpointing and finalization. A final combined phrase already worked, but acknowledgement arrived after the whole command.

The new path acknowledges the first partial transcript starting with Mimi/Hey Mimi. It keeps that same on-device request and the same audio stream through the rest of the command, including during the wake sound. No second decoder starts at normal partial activation. Only a finalized command is dispatched. Partial corrections can cause a false wake; this is the requested tradeoff. Names inside ordinary conversation still do not activate. “Me me” and “mi mi” are accepted spelling variants and stripped from commands.

Silero still gates recognition so silence starts no recognition request. Initial lookback is 500 ms; a bounded three-second rolling buffer covers the fallback if Apple independently finalizes a wake-only utterance. A wake-only VAD endpoint keeps the existing decoder open for the following command. Silence detection is reduced from 600 to 350 ms, with a cancellable 120 ms grace period before closing audio so resumed speech can cancel an older endpoint. Recognition context matches push-to-talk. If Apple's first callback finalizes only the wake name, the rolling audio is replayed into command capture too; the normal partial path keeps its decoder. The fallback seeds VAD from the whole bounded buffer so an already-spoken command can finalize promptly. Active sessions, finalization, no-command waits, stale callbacks, overflow, mute and shutdown remain bounded. No ambient recordings are persisted. Wake recognition remains half-duplex during spoken replies.

## Engine choices

| Option | Latency / integration implications | Decision |
|---|---|---|
| Existing Apple on-device recognizer with partial activation | Already recognizes Mimi; same decoder can process name and command without a handoff | Implement now; partial latency still depends on Apple's recognizer |
| Apple SpeechAnalyzer + SpeechTranscriber | Newer on-device model; volatile results support early feedback; requires different session/asset integration | Next native engine to compare if measured partial latency remains too high; not benchmarked here |
| Sherpa open-vocabulary KWS | Custom phrase without training; threshold/boost trade detection against false alarms; portable | Retain existing implementation as an option; previous isolated Mimi misses argue against making it the only detector again |
| openWakeWord custom Mimi | Streaming 80 ms frames; lower thresholds favor activation; custom model training required | Good portable experiment, but no ready Mimi model has been integrated |
| Porcupine | Custom phrase generation and native cross-platform SDK; requires an AccessKey/account | An alternative if its account/licensing setup is desired; no account created |

The 80 ms openWakeWord frame is a processing unit, not a promised end-to-end wake latency. A lower threshold does not eliminate the need to preserve command audio. For the current prototype, removing the final-transcript gate and decoder handoff addresses a concrete delay with fewer new dependencies.

## Why grants were lost

There were zero installed code-signing identities. The build signed the host and helper ad hoc. Apple explains that an ad-hoc designated requirement is tied to that particular code revision; macOS uses the saved requirement when deciding whether a rebuilt app is still authorized for microphone access.

`pnpm signing:setup` creates a persistent local certificate and imports its private key non-extractably into the login Keychain, restricted to `/usr/bin/codesign`. Temporary key material is removed. Only the public fingerprint/configuration is stored under `~/.local/share/local-assistant/signing.json`. Native and Tauri build scripts reuse it and retain the host/helper identifiers. No TCC edits, automatic permission grants, global certificate trust changes, or relaxed runtime entitlements are used.

The first transition from ad-hoc signing to this identity can require one fresh grant per protected service. The intended improvement is retention on subsequent builds signed by that same identity. Developer ID/Apple Development signing remains the appropriate route for distribution. The local identity does not notarize the app. Packaged release and debug builds use this setup; the raw `pnpm dev` process is a separate development identity and is not the installed release app.

## Validation records

- `voice-speech-wake-regression.json`: injected recognizer lifecycle; early cue, same decoder, no partial execution, duplicate/stale/mute isolation, wake-only endpoint handling and spelling boundaries. This does not measure acoustic recognition latency or human accuracy.
- `voice-vad-worker-regression.json`: actual VAD worker audio delivery.
- `stable-signing-regression.json`: two changed executable probes must have different code hashes, equal certificate-bound designated requirements, and both satisfy the original requirement. This proves signature continuity, not a live privacy grant.
- Installed live recognition and granted-app rebuild results are recorded separately when performed.

## Primary sources

- [Apple recognition request partial results and context](https://developer.apple.com/documentation/speech/sfspeechrecognitionrequest)
- [Apple SpeechAnalyzer session and volatile results](https://developer.apple.com/videos/play/wwdc2025/277/)
- [Sherpa KWS threshold and keyword boosting](https://k2-fsa.github.io/sherpa/onnx/kws/index.html)
- [openWakeWord frame size, thresholds and training](https://github.com/dscripka/openWakeWord)
- [Porcupine supported platforms and AccessKey](https://picovoice.ai/docs/porcupine/)
- [Apple TN3127: designated requirements and microphone grants](https://developer.apple.com/documentation/technotes/tn3127-inside-code-signing-requirements)
- [Apple self-signed development identities](https://developer.apple.com/library/archive/documentation/Security/Conceptual/CodeSigningGuide/Procedures/Procedures.html)


## Installed verification — 21 October 2026

Persistent certificate setup completed after the original Keychain prompt expired and was restarted. Signing and two changed-binary probes passed without further signing prompts. The installed app retained Microphone and Speech Recognition grants across both host and helper changes and automatically returned to armed. Window Control remains denied; retention of an allowed Window Control grant was not tested.

A single-phrase Samantha 230 wpm speaker-to-microphone system-info command passed (7 ms action time). After endpoint/context alignment, another 230 wpm trial passed (394 ms from VAD request onset to wake; 26 ms from explicit end-of-input to final callback; 6 ms action time). These timings are different stages, not a combined speaker-to-result measure.

The initial 270 wpm sample woke as early as 307 ms but missed/clipped the command. Disabling cues did not resolve it; a properly scheduled push-to-talk comparison transcribed the same file fully. Diagnostics exposed a first-callback-final/wake-only path which omitted rolling audio. That path now replays its buffer. The final buffered fallback completed the same 0.974 s 270 wpm phrase successfully. Final acceptance outcomes are in `fast-mimi-live-acceptance.json`; the earlier 270 wpm wake-only timing is not presented as a successful command benchmark.

Native Quit was also checked with an app-owned loaded Ollama service: host, microphone helper and owned server all exited. Cleanup now reaps owned child processes with bounded synchronous polling during final teardown, avoiding dependence on async signal/timer progress while the UI exits. Its current-thread regression passes.

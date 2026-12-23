# Wake word and audio feedback

Research date: 20 October 2026. Target: the existing Tauri/Rust/Swift Local Assistant on the M5 MacBook Air, with Windows/Linux adapters later.

## Recommendation

Evaluate **sherpa-onnx keyword spotting first**, with **Silero VAD**, the existing local Apple speech recognizer, and native playback of short bundled confirmation sounds. Keep the wake detector and audio providers replaceable. Use an English wake phrase initially; language support for the wake phrase and for the following command are separate decisions.

This is an engineering recommendation based on current interfaces and packaging, not a measured accuracy ranking. No microphone was opened, no wake engine installed, and no app behavior changed during this research. The official English model archive was downloaded into memory solely to inspect its README; it was not installed or executed.

Only capture, wake detection and a bounded audio buffer should run continuously. Speech recognition runs during an activated turn; the planner runs only when the existing deterministic routes cannot handle the command. The local Qwen model does not need to hear the room or detect wake words.

## Available engines

| Engine | Integration and customization | Tradeoffs for this project | Decision |
| --- | --- | --- | --- |
| sherpa-onnx KWS | Native runtime, official Rust API; custom phrases through keyword tokens, without retraining | Requires native library/model packaging and real acoustic testing; model language matters | First candidate |
| openWakeWord | Convenient Python reference implementation, ONNX models, custom-model training | Native integration requires matching its feature pipeline; bundled models have noncommercial terms | Useful comparison for our private prototype |
| Porcupine | Native SDKs, Apple Silicon/Windows/Linux; hosted custom wake-model generation | AccessKey and proprietary licensing; current personal-use availability is poor | Optional commercial alternative |
| microWakeWord | Small streaming models designed for low-power devices; Home Assistant ecosystem | Desktop native integration and feature extraction still need work; custom phrases normally require training | Strong future satellite option |
| Continuous ASR with phrase matching | Reuses a speech recognizer | Keeps the larger recognizer active; matching arbitrary conversation needs additional gating | Avoid for the first always-on implementation |

**sherpa-onnx:** open-vocabulary KWS constrains a small recognizer to configured phrases. Its current documentation includes an English 3.3M-parameter model and a newer Chinese/English 3M model. English support does not establish Polish wake-phrase quality. The project now provides an official Rust crate and keyword-spotting example, so a third-party Rust wrapper is no longer necessary. [KWS design](https://k2-fsa.github.io/sherpa/onnx/kws/index.html), [official Rust API](https://k2-fsa.github.io/sherpa/onnx/rust-api/index.html), [Rust KWS example](https://github.com/k2-fsa/sherpa-onnx/blob/master/rust-api-examples/examples/keyword_spotter.rs).

Start with `sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01`, testing its int8 and fp32 variants rather than assuming newer means better. Documentation lists the English int8 encoder at about 4.6 MB, plus decoder/joiner and vocabulary files. These are model-file sizes, not total runtime RAM. The official archive's README declares Apache License 2.0. The newer bilingual model has a separate license discussion; its author reports updating the ModelScope license to Apache 2.0. Preserve the selected model's own notice and pin its artifacts. [Model downloads and sizes](https://k2-fsa.github.io/sherpa/onnx/kws/pretrained_models/index.html), [author's license update](https://github.com/k2-fsa/sherpa-onnx/issues/3802#issuecomment-6052663364).

**openWakeWord:** its documented input is 16-bit, 16 kHz PCM, preferably in multiples of 80 ms. It offers optional VAD gating and Linux Speex noise suppression. The README documents English support, Apache-2.0 source code, and CC BY-NC-SA 4.0 bundled pretrained models. A native implementation must reproduce the preprocessing/embedding stages, not just load the final classifier. It is a sensible private comparison, but the Python packaging and model terms make it a weaker default for a distributable Rust app. macOS packaging needs validation rather than assuming the Linux setup works unchanged. [Upstream implementation and licenses](https://github.com/dscripka/openWakeWord).

**Porcupine:** current docs support macOS arm64, Windows and Linux, with custom `.ppn` models generated for a target platform. An AccessKey is required. Importantly, the current general FAQ says there are no dedicated free or paid personal/noncommercial plans; an enterprise trial is time-limited. Do not choose it on the basis of old free-tier tutorials. Local inference also does not establish that account activation works indefinitely without networking. Its published custom-model language list currently omits Polish. [SDK](https://picovoice.ai/docs/porcupine/), [model API and languages](https://picovoice.ai/docs/model-api/porcupine/), [current account terms](https://picovoice.ai/docs/faq/general/).

**microWakeWord:** OHF maintains the training framework and a Python desktop runner using a precompiled TensorFlow Lite library. The latter consumes 10 ms frames of 16 kHz mono PCM. This proves desktop inference is possible, not that we have a packaged native Mac/Rust provider. ESPHome exposes probability and averaging-window controls: increasing selectivity trades fewer false activations for more missed wakes. Its model/feature pipeline differs from openWakeWord. [Training framework](https://github.com/OHF-Voice/micro-wake-word), [desktop runner](https://github.com/OHF-Voice/pymicro-wakeword), [ESPHome integration](https://esphome.io/components/micro_wake_word/).

Home Assistant uses both server-side openWakeWord and device-side microWakeWord arrangements. We can keep wake detection entirely on the Mac and integrate Home Assistant later; running Home Assistant is not a prerequisite. [Home Assistant architecture](https://www.home-assistant.io/voice_control/about_wake_word/).

## What is new in current research

An October 2026 preprint studies deriving wake detection from pretrained Parakeet/Moonshine backbones without fine-tuning, including encoder pruning. It is an interesting future route to sharing speech components, but does not establish a ready-made, lower-power replacement for a packaged KWS engine in our app. [Paper, submitted 1 October 2026](https://arxiv.org/abs/2610.01182).

Moonshine Voice now includes transcription-driven semantic command matching. That concerns interpretation after speech recognition; it should not be treated as an equivalent tiny wake detector. Approximate semantic matching also needs our existing action validation and negation handling. [Moonshine toolkit](https://github.com/moonshine-ai/moonshine).

For the Mac speech provider, Apple's newer SpeechAnalyzer/SpeechTranscriber is worth evaluating separately. Apple describes on-device streaming and long-form recognition, with downloadable language assets. Changing ASR is not necessary to compare wake engines, and support must be checked for the actual locale/device. System-hosted model memory still consumes machine resources even when it is outside our process. [Apple's SpeechAnalyzer introduction](https://developer.apple.com/videos/play/wwdc2025/277/).

## Audio architecture

```mermaid
flowchart LR
    Mic[Native microphone capture] --> Buffer[Bounded PCM buffer]
    Buffer --> Wake[Local wake detector]
    Wake --> Turn[Voice turn controller in Rust]
    Buffer --> Speech[Active-turn VAD and local STT]
    Turn --> Speech
    Speech --> Route[Existing command router]
    Route --> Known[Builtins and learned commands]
    Route --> Plan[Model proposal and review]
    Known --> Result[Native action outcomes]
    Plan --> Result
    Turn --> Sound[Native confirmation playback]
    Route --> Sound
    Result --> Sound
```

One provider owns the microphone. On macOS, retain AVAudioEngine capture inside the existing persistent Swift helper. For the first experiment, hosting sherpa through its C API in that helper avoids adding a PCM transport merely to use its Rust API. Rust owns turn IDs, routing and sound policy; the helper owns audio processing/playback and sends structured events. A later CPAL provider can host the same wake engine directly in Rust on Windows/Linux. CPAL offers native capture/output backends for all three systems. [CPAL](https://github.com/RustAudio/cpal).

Normalize the device's actual sample rate/channels into the engine's required format using a stateful resampler. Do not assume the Mac input produces 16 kHz mono. Use a bounded queue to move work out of the audio callback. Avoid inference, filesystem/network access, unbounded allocation, or blocking locks in that callback. Never send every PCM frame through React or JSON lines. Apple explicitly documents real-time callback constraints. [AVAudioEngine guidance](https://developer.apple.com/videos/play/wwdc2019/510/).

Proposed initial buffer: retain the latest 1–1.5 seconds in RAM while armed. When wake fires, retain the handoff audio immediately, even if STT startup takes time. Use available detection timestamps to choose the command segment; otherwise trim only the configured leading wake phrase from the transcript. A retained buffer prevents startup clipping but does not itself identify where the wake phrase ends. Bound active-turn audio separately and release it after the turn. No ambient audio files or cloud streaming by default.

Capture the external application/window target at activation, before showing or focusing our UI. Check that target again before execution. A delayed planner must not turn “close this window” into closing whichever app happens to be frontmost later.

The existing push-to-talk path must use this same audio service. Starting a second capture session for manual input would create ownership and cleanup races.

## Ending a command quickly and correctly

Use audio VAD for speech boundaries. **Silero VAD through ONNX** is the first candidate: MIT licensed, no API key, with 8/16 kHz support. Upstream reports less than 1 ms processing for a 30+ ms chunk on a CPU thread; that is an upstream result, not an M5 measurement. VAD detects speech presence, not whether a sentence is semantically complete. [Silero implementation](https://github.com/snakers4/silero-vad).

Initial tuning proposals, not verified performance:

- 500–700 ms trailing silence, adjustable for slower speech.
- About 4 seconds to start speaking after wake, then a quiet timeout cue.
- Maximum command duration of 12 seconds initially.
- Continue buffering during wake feedback so immediate commands are not clipped.
- Flush remaining audio into STT and wait for finalization with a bounded deadline before routing once.

The current Swift code resets a one-second timer when recognition text arrives, then calls `endAudio()` and immediately cancels recognition. Recognition callback timing is not the same as acoustic silence, and cancellation may prevent a final revision. Separate capture-end, transcription-finalization and cancellation. Never execute partial transcripts or submit twice when a timer and final callback race.

## Confirmation sounds

Use short, original bundled WAV sounds, played by the native service even when the window is hidden. No TTS or model call is needed to make these sounds.

| Event | Meaning | Proposed sound |
| --- | --- | --- |
| Wake accepted | Command capture is ready | Soft rising chirp, 80–120 ms |
| Command accepted | Final transcript passed validation and was submitted once | Quiet tick, 40–70 ms |
| Completed | Every requested step returned completed | Two rising notes, 120–180 ms |
| Failed | Recognition failed, request was rejected, or an action failed | Two descending notes, 180–250 ms |
| Attention needed | Proposal needs review, action is pending, or execution was partial | Distinct neutral pair, with concise text or local speech |

These timings and motifs are proposed UI defaults, not researched acoustic standards. Provide per-event previews, volume and mute controls, plus a matching visual state. Do not rely only on pitch to distinguish outcomes. Schedule cues so a fast built-in does not overlap the accepted tick and completion sound; feedback scheduling must not delay execution. A later reduced-feedback option can combine them, while the initial mode preserves the requested separate confirmations.

The accepted tick means that the system has accepted a command for processing; it cannot prove the transcript matches the user's intent. Show the transcript, and use concise local speech when an ambiguity needs resolution. Never play success merely because a model generated a proposal or an OS accepted a request.

Attach `turn_id` and event sequence numbers to feedback. Dedupe terminal events and discard late callbacks from cancelled turns. Failure to play a sound is a feedback error, not a reason to execute an action again.

Existing builtins and learned phrases can use hands-free submission when that mode is enabled. Novel model plans retain their existing review requirement; hearing a wake word does not approve a new plan. Learning still requires reviewed, complete success.

## Music, TTS and self-triggering

This is the main integration risk. The microphone can hear our own output and other apps' music. VAD will correctly identify a recorded human voice as speech; it cannot distinguish a user from a podcast.

For the first version, use **half-duplex assistant speech**: suspend new wake acceptance while our TTS speaks and for a short measured tail afterward. This deliberately postpones interrupting spoken replies by voice; the existing stop control remains available. Keep wake acceptance suspended during the active command and its feedback, while continuing command capture through the wake chirp. Do not mute command capture during that chirp: users often start speaking immediately.

A chirp can still contaminate the command recording. Test native echo cancellation early. AVAudioEngine exposes voice processing for echo cancellation, requires both I/O nodes in that mode, and must be stopped when changing the mode. Check resulting sample formats, gain, music quality and actual cancellation on the selected devices. Do not promise clean overlap merely because the API is enabled. [Apple voice processing](https://developer.apple.com/documentation/avfaudio/avaudioionode/setvoiceprocessingenabled(_:)), [Apple's processing explanation](https://developer.apple.com/videos/play/wwdc2019/510/).

For a later portable full-duplex path, evaluate WebRTC Audio Processing with a correctly timed playback reference, including the reverse/render stream. A noise suppressor alone is not acoustic echo cancellation. Audio played by unrelated apps needs separate validation and possibly OS-specific capture/reference support. [WebRTC audio processing interface](https://webrtc.googlesource.com/src/+/refs/heads/main/api/audio/audio_processing.h).

Temporarily lowering supported music playback after wake can help STT, but cannot improve the detection that already happened. Prefer a supported player/OS adapter and restore only changes owned by this turn. Do not silently adjust global volume, overwrite a user's intervening change, or assume every OS permits per-app ducking. Begin with the built-in microphone and speakers; extra hardware should follow measured far-field shortcomings.

## Changes needed in this codebase

1. Add a shared voice-turn controller: off, armed, listening, finalizing, processing, awaiting review, executing, and terminal outcomes. Muting must release capture; suspension during TTS can retain it.
2. Refactor `native/macos/AssistantBridge.swift` into persistent capture plus active-turn STT; add a bounded audio buffer, wake provider, VAD and native feedback playback.
3. Preserve detailed native results in `apps/desktop/src-tauri/src/service.rs`. It currently maps all non-completed outcomes to `blocked`, losing pending/partial distinctions needed for truthful feedback. For example, Show Desktop reports a sent shortcut as pending, and closing a window may await a save dialog. Neither should receive the completed cue.
4. Emit recognized/accepted/terminal events from backend transitions, not `App.tsx` rendering or partial-transcript events. Keep exactly one automatic submission per turn.
5. Add an explicit always-listening switch, visible armed/muted/blocked state, selected microphone, sensitivity, cue previews and push-to-talk fallback. Closing the window must preserve the backend; explicit Quit releases audio and models.

The last packaged-build record reports microphone/speech grants needing reapproval after an ad-hoc rebuild. Resolve that for the actual running bundle before a listening trial; this research did not recheck or change TCC state. Stable signing identity matters for repeated testing. Wake detection itself only needs microphone access, while the current Apple STT provider also needs its speech authorization/assets.

## Acceptance and implementation order

First implement event-driven sounds and correct outcome propagation against typed/push-to-talk commands. Then add one wake engine and persistent capture. Then improve endpointing/finalization and evaluate echo handling. This makes each layer testable without simultaneously changing recognition, routing and feedback.

| Measurement | Initial acceptance objective |
| --- | --- |
| Wake acknowledgement | p95 under 150 ms from detector event to audible onset; report wake-phrase-end-to-detection separately |
| Known-command response | Warm p95 at or below the existing 1.5-second end-of-speech-to-completion target |
| Wake recall | At least 95 of 100 intended wakes in defined quiet desk conditions; report distance/accent/music results separately |
| False activation | Target fewer than one per 24 hours of representative use; report actual exposure hours and counts |
| Continuous reliability | 24-hour soak, bounded memory, device reconnect, sleep/wake, hidden-window and offline trials |
| Feedback correctness | Zero success cues on pending, partial, failed, rejected or review-required outcomes |

These are proposed acceptance criteria, not achieved results. A 24-hour run with zero false activations does not statistically prove a rate below one per day. Report raw counts and repeat longer mixed-noise trials before claiming that reliability.

Use the user's actual voice with immediate “wake phrase + command” and paused variants, similar-sounding negatives, TV/podcasts, music, our TTS and chimes. Measure idle-versus-armed CPU, memory and energy with Qwen both resident and unloaded. Separate wake misses, clipped words, transcription errors, routing errors and action failures.

Wake/VAD should use CPU initially to avoid competing with the planner on the GPU; verify power rather than assuming CPU placement is automatically efficient. Record cold and warm STT startup and the cost of retaining any speech resources. The laptop must be awake for the service to listen; sleep recovery is different from listening during sleep. Startup supervision and long-term host power policy remain separate work.

## Artifact evidence

Inspected official archive:

- URL: [English KWS model release](https://github.com/k2-fsa/sherpa-onnx/releases/download/kws-models/sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01.tar.bz2)
- Downloaded bytes: `17626723`.
- SHA-256: `f170013b4716e41b62b9bfd809687c207cef798ef9bc6534d524e17af9b6561a`.
- Embedded README front matter: `license: Apache License 2.0`.
- Inspection only: no extraction to the application, model execution, microphone capture, acoustic benchmark or audible acceptance test.

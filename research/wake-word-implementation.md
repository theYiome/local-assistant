# Wake listening implementation — 20 October 2026

Current Mimi follow-up: idle detection now uses speech-gated Apple on-device recognition instead of the Sherpa keyword path described in the original checkpoint below. See [idle-detection investigation](mimi-idle-investigation.md) for the implementation and live acceptance state.

Implemented in the Mac prototype and installed at `~/Applications/Local Assistant.app`. **The first live microphone trials passed after fresh macOS consent.** Synthesized speech played through the laptop speakers activated microphone recognition and automatically executed system info (7 ms action time), opened Calculator (92 ms), and quit Calculator (525 ms). After the TTS fix, system info also completed after restart (6 ms). These timings exclude wake detection and transcription. Offline wake detection, threaded audio processing, sound playback requests, typed execution and shutdown were also tested. This checkpoint does not establish unattended 24-hour reliability.

## Behavior

- Settings → Voice now enables “Mimi or Lulu” (both names), “Mimi,” or “Lulu,” microphone selection, sensitivity, confirmation sounds and sound volume. The Assistant page and menu-bar menu toggle listening.
- Native microphone capture feeds a bounded SPSC buffer. The real-time tap copies/downmixes samples; a separate worker performs resampling and Sherpa-ONNX keyword spotting on CPU. Silero VAD supplies speech ending during an activated command.
- A 1.5-second RAM pre-roll preserves audio during wake-to-recognizer handoff. Active recognition uses Apple's English on-device SFSpeechRecognizer. There is a four-second no-speech wait, twelve-second capture cap, and three-second finalization deadline. A partial transcript never executes on deadline.
- Finalized hands-free commands route in the Rust backend independently of the WebView. Builtins and learned exact phrases execute directly; new model actions remain proposals requiring review. No automatic cloud fallback was added. The selected cloud planner may receive command text, never microphone audio from this pipeline.
- A portable Rust admission gate prevents duplicate/overlapping turns and rejects late cancelled transcripts. Native dispatch also checks the active turn. Window actions retain the window captured at activation and reject unavailable/expired targets rather than using a later foreground window.
- Native playback queues original WAV cues: wake (120 ms), recognized/accepted (55 ms), completed (170 ms), failed (220 ms), and attention (150 ms). The queue preserves order for fast actions. Settings offers previews.
- The completed sound requires complete action success. Pending requests, partial plans, proposals and model answers/clarifications receive attention; blocked/failed actions receive failure. Pending/partial status is preserved in command results; history's existing boolean success remains conservative.
- New wake acceptance pauses during our TTS and feedback output. Command audio continues through the wake chirp. This is half-duplex assistant speech, without voice interruption of TTS or acoustic echo cancellation for unrelated music/TV.
- Muting stops capture. Device/configuration changes and sleep cancel the current turn; wake/reconnect recovery is implemented. These hardware transitions still need live acceptance. Helper crashes/timeouts require retrying listening; actions are never automatically retried.
- Explicit Quit stops the owned helper and local model service. Helper request timeout kills the helper, preventing a delayed authorization callback from starting an unobserved capture session.

## Packaging and code

`native/macos/VoiceDSP.c` is a platform-neutral C boundary around pinned Sherpa-ONNX 1.13.8 and a bounded audio ring. `VoiceController.swift` owns Mac audio/STT/playback. Rust turn admission and outcome-to-cue policy live in `crates/assistant-core/src/voice.rs`; backend routing and UI events live in the Tauri service and bridge. Detailed Mac audio phases remain within the native provider; Windows/Linux providers must implement the corresponding event contract.

The native build fetches checksum-pinned runtime/model artifacts using `scripts/setup-voice.py`. Sherpa and ONNX Runtime are linked statically into the helper. An initial shared-library attempt was rejected by hardened-runtime library validation under ad-hoc signing; static linking resolved this without disabling library validation. Required models and license notices are bundled in `voice-assets`. The resulting app bundle is approximately 39 MiB.

The English KWS model's embedded README declares Apache 2.0. Its two built-in phrases were encoded with that model's SentencePiece vocabulary. Python/SentencePiece are not production app dependencies; Python 3.12+ is used for build-time setup/tests. The delivered audio provider currently targets Apple Silicon macOS. Windows/Linux native audio and system adapters remain unimplemented.

## Verification

| Check                  | Result and scope                                                                                                                           |
| ---------------------- | ------------------------------------------------------------------------------------------------------------------------------------------ |
| Rust                   | 30 tests passed, including turn deduplication, cancellation, outcome classification, old-settings migration, and timeout child termination |
| Launcher/UI            | 2 launcher tests, TypeScript checking and production UI build passed                                                                       |
| Static analysis        | Clippy passed with warnings denied                                                                                                         |
| Package                | Release app built; deep/strict signatures and audio-input entitlements passed; library validation remains enabled                          |
| Offline acoustic cases | 34/34: 14 intended wakes and 20 negative phrase/configuration cases                                                                        |
| Threaded worker        | One wake, 54,614 delivered normalized frames, zero dropped frames; file input, no microphone                                               |
| DSP                    | Ring wrapping/downmix/overflow, missing assets, 48→16 kHz resampling, silence and reset passed over 900 seconds of accelerated input       |
| DSP resource sample    | About 10.29 CPU seconds and 64.3 MB peak RSS for that offline process; excludes host, Apple STT and Qwen                                   |
| Sound playback         | AVAudioPlayer started all five cues in order; generated files are nonempty and do not clip                                                 |
| Native RPC             | Discovery, system info, voice-off state, input enumeration, invalid settings/cues, stale result and cancelled dispatch rejection passed    |
| Installed app UI       | Typed system info completed in 5 ms; a permission-blocked minimize request reported an error without changing a window                     |
| Live microphone        | Speaker-to-microphone system info, Calculator open/quit and automatic rearm passed; several wake misses and two imperfect immediate transcripts occurred; see limitations below |
| TTS lifecycle          | Fixed completion-callback suppression bug; finish/replacement/stop regression passed; installed UI returned suspended → armed after TTS |
| Restart                | Same installed build quit with helper termination, relaunched, restored armed without prompts, then executed acoustic system info |
| Failure/mute           | Muted acoustic command did not run; spoken minimize reported missing permission, then rearmed |
| Quit                   | App/helper termination verified, including while authorization was pending; fixed an earlier Quit/reopen hang                              |

The acoustic cases use synthesized Samantha/Daniel speech at 150/190/230 words per minute, plus two noise-mixed positives. The initial threshold missed one fast British example; default threshold 0.25 detected it without triggering the tested negatives. This is a development/tuning corpus, not a held-out accuracy result or a real-room false-activation estimate.

Sound playback start is software-level evidence. Human audibility, comfort and distinguishability still require user acceptance. No microphone recording was saved during these tests; fixtures under `target/voice-fixtures` are synthesized audio.

Evidence: [acoustic cases](voice-acoustic-regression.json), [DSP](voice-dsp-regression.json), [threaded worker](voice-worker-regression.json), [native RPC](voice-native-regression.json), [cue playback](voice-cue-regression.json), [TTS lifecycle](voice-speech-regression.json), [live trial](voice-live-acceptance.json). CLI-helper permission readings belong to its calling host; they must not be substituted for the installed app's permission state.

## Live acceptance and permission behavior

The development bundle uses ad-hoc signing. Rebuilds change the signature, and existing Settings toggles continued to show Allowed while the running app reported Not requested. TCC logs showed previous code-signature requirements being rejected. Refreshing toggles and installing the identical verified build under `~/Applications` did not immediately resolve the live readings.

Only this app's SpeechRecognition and Microphone entries were reset with macOS `tccutil` to request fresh consent. No TCC database was edited, no broad permission reset was performed, and no system security protection was disabled. The computer-control tool cannot inspect/operate the UserNotificationCenter permission-alert app. The user handled the macOS consent prompts, after which the installed app reported both Allowed and reached armed. No microphone audio was recorded to disk.

The live trial also verified that mute ignored an acoustic system-info command. Own TTS entered suspended but exposed a completion bug: AVSpeechSynthesizer.isSpeaking was still true inside didFinish on this OS. The fix tracks the current utterance identity, clears suppression on finish/cancel/explicit stop, and ignores stale callbacks after replacement. `scripts/test-speech.py` verifies these three paths without microphone capture. The fixed bundle was rebuilt and installed; its changed ad-hoc signature requested consent again. The user allowed both again. Final installed-bundle TTS completed and rearmed, a spoken minimize request failed truthfully on permission, and restart restored listening without new prompts. A post-restart spoken system-info command completed in 6 ms action time. Window-control authorization is separate and remains denied in the app.

The small live speaker-to-microphone trial also had several missed wakes. Two immediate wake-plus-command transcripts became “Hey system info”; the local model produced system-info proposals (2,854 ms and 2,323 ms), which remained unexecuted. A one-second pause between synthesized wake and command then completed directly. For now, say the wake phrase, wait for its cue, then speak the command. This is a known transcription/handoff limitation, not evidence of reliable far-field recognition.

Remaining acceptance: human audibility and cue preference, immediate command clipping across speakers, human voices/accents and distance, music/TV false activations, physical microphone changes, sleep/wake, idle power and a real 24-hour soak. Startup supervision, login launch and an always-awake policy were not installed.

## Repeat tests

```sh
pnpm test
pnpm test:voice                     # offline; no microphone or action dispatch
python3 scripts/test-cues.py         # explicitly plays five short sounds
python3 scripts/test-speech.py       # audible TTS finish/replacement/stop regression
python3 scripts/check-macos-bundle.py '~/Applications/Local Assistant.app'
~/.cargo/bin/cargo clippy --workspace -- -D warnings
```

The app's previous pre-wake release was archived at `target/release/bundle/macos/Local Assistant-before-wake.zip` before replacement.

## Follow-up: Mimi and Lulu

The default selection is now **Mimi or Lulu**, listening for either name concurrently. Settings can select Mimi or Lulu individually. Both old selections migrate to the combined setting without changing enabled/muted state, microphone, sensitivity, or feedback preferences. Old wake phrases are no longer keyword entries. Transcript cleanup removes either active name, case-insensitively and at word boundaries; manual transcription preserves spoken names.

The same English transducer uses `▁ME ▁ME` and `▁MI M I` pronunciation paths for Mimi, and `▁ LU LU` for Lulu. A trial with keyword boost 3.0 falsely activated on “Lou”; the delivered boost remains 1.5 with default threshold 0.25.

Validation: 31 Rust tests, two launcher tests, TypeScript and Clippy passed. Seven native transcript cases passed. The updated acoustic corpus passed 74/74 required checks: 24 clean positive configuration checks, 48 negatives (including both old wake phrases and near-sounding speech), and two disabled-name checks. The noisy Lulu fixture passed both modes; one noisy Mimi recording was missed in individual and combined modes, giving 76/78 overall. Noise cases are diagnostic rather than promised accuracy gates; `python3 scripts/test-voice.py --strict` also fails on these stress misses. This change does not establish human or far-field accuracy. The threaded worker detected a wake with zero drops. The rebuilt app is installed, with “Mimi or Lulu” saved and armed; existing Microphone/Speech grants carried over. Speaker-to-microphone new-name trials did not reliably activate. Human-voice acceptance is pending; no successful new-name live command is claimed. See [wake-name acceptance](wake-name-acceptance.json).

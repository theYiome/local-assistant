# Mimi idle detection — 20 October 2026

The installed app was armed for Mimi, while the user found push-to-talk recognized the name consistently and idle wake did not. Source inspection confirmed separate engines: the idle path used the 3.3M Sherpa English keyword model with manually encoded Mimi paths; push-to-talk used Apple's on-device SFSpeechRecognizer. The latter was never involved in idle activation.

Earlier clean acoustic cases combined the keyword with a following command. Isolated Mimi tests after 0.5 and 10 seconds of silence reproduced two misses in 12 synthesized cases. This is a small development sample, not human/room accuracy. The real user's failure report remains the stronger acceptance signal. See [isolated baseline](mimi-isolated-baseline.json).

## Change

`native/macos/SpeechWakeDetector.swift` uses the same Apple engine already successful in push-to-talk. Silero VAD starts a recognition request only when speech is detected. `requiresOnDeviceRecognition` is true, on-device availability is required, and there is no network transcription fallback. Non-wake audio/text are transient memory only. The selected planner still receives only a finalized activated command under the existing routing policy.

A finalized utterance must begin with the whole word Mimi (optionally preceded by Hey). Partial results never activate. A name in the middle of conversation and possessives such as Mimi’s do not activate. This supersedes the initial partial-result boundary heuristic, which falsely activated on an acoustic minimum/mimic sentence during live testing. This is not a trained wake classifier and does not establish a false-activation rate in conversation or music.

Each check is bounded to eight seconds of capture plus two seconds to finalize, with cancellation/backoff and fresh session IDs. Silence does not create requests. Mute, app speech, device/capture shutdown and sleep cancel checks. A wake check receives a half-second audio lookback at VAD onset. If the finalized phrase contains only Mimi, a new command capture starts after the cue. If it includes a command, the existing final transcript is submitted directly; it is not retranscribed from clipped pre-roll. Wake audio remains half-duplex; interruption of app speech is not supported.

Mimi and the combined selection use this path; Lulu-only keeps Sherpa. The Sherpa sensitivity slider is hidden when it does not apply. Settings → Voice → Microphone diagnostics reports detector, microphone level, checks, matches and latest recognition error without exposing transcripts.

## Validation

- 31 Rust tests, two launcher tests and TypeScript passed; release packaging and deep signatures passed.
- Native lifecycle tests inject recognizer results to cover silence, required on-device requests, final/partial boundaries, duplicates, cancellation, stale callbacks, session limits and endpointing. These tests do not assess Apple's acoustic accuracy. Fourteen word-boundary cases pass, plus direct combined-command dispatch, duplicate/disabled activation rejection and the negative minimum/mimic handoff case. See [lifecycle](voice-speech-wake-regression.json).
- Actual threaded VAD mode delivered 49,163 frames, detected 51 speech chunks and dropped zero frames. See [worker](voice-vad-worker-regression.json). The existing Sherpa worker also passed.
- Native RPC and 900 seconds of accelerated DSP silence/reset input passed. The 76/78 Sherpa corpus is retained as a reference and is not evidence for the replacement detector.
- The first speech-gated build completed a speaker-to-microphone Mimi → system info trial in 6 ms action time, but falsely woke on a minimum/mimic sentence (wake-match counter rose from 3 to 4). This finding led to the final-only, prefix-only rule and direct transcript handoff described above. The stricter build subsequently ignored a minimum/mimic sentence and isolated mimic (two checks, no match increase). Isolated Mimi followed by system info completed in 11 ms action time; a combined Mimi, system info completed in 3 ms. A second synthesized voice produced a reviewed proposal, preserving the execution boundary. Mute ignored an acoustic command and re-enabling returned to armed. Combined phrases now also update the visible transcript. These action timings exclude recognition latency. Human accuracy, sustained resource use and a complete TTS/restart retest for this detector remain unaccepted. Later ad-hoc rebuilds can require fresh consent.

The previous bundle is archived at `target/Local Assistant-before-speech-wake.zip` for rollback.

Primary API references: [Apple live audio requests](https://developer.apple.com/documentation/speech/sfspeechaudiobufferrecognitionrequest), [Apple recognizer](https://developer.apple.com/documentation/speech/sfspeechrecognizer), [Sherpa custom keyword spotting](https://github.com/k2-fsa/sherpa/blob/master/docs/source/onnx/kws/index.rst).

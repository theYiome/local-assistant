# Concise replies and fast local speech — 20 October 2026

The current Mac implementation uses Apple's public AVSpeechSynthesizer with **Ava (Premium)**. The 323 MB installed voice asset was downloaded through System Settings; the global system voice remains Samantha. The app's shared Rust layer prepares readable text and routes results, while native synthesis stays in the macOS adapter. No additional ML runtime or cloud speech service is needed.

## Implemented

- Model answers default to one direct sentence, usually under 25 words, with no preamble or repeated request. Explicit detail requests allow three short sentences. Answer JSON is limited to 320 characters; action validation and review remain unchanged.
- The model catalogue is explicitly installed applications, with live state marked unobserved. Common running-app questions return an honest deterministic unsupported answer after the model hallucinated that state during evaluation.
- Settings → Speech controls automatic read-aloud, installed voice, speed, preview and Stop. Results also have a manual read-aloud button. Model proposals say to review them in the app; they never sound like completed execution.
- Voices warm silently in advance. Speech waits for queued confirmation sounds, with cancellation guards while waiting. Replacement/finish/cancel callbacks cannot clear a newer utterance. Wake recognition is suppressed throughout playback and resumes afterward; voice interruption is not implemented.
- Shared text preparation removes Markdown formatting, raw URLs and code blocks; link labels remain. Whole validated replies are spoken. Token streaming is not implemented: the planner must finish and validate its JSON first.
- Speech-state events use `voice_id`; the protocol reserves top-level `id` for RPC responses. Installed UI testing caught and corrected this routing collision.

## Measurements on this Mac

MacBook Air M5, 16 GB, macOS 27.2. These are small development samples, not distribution or long-run guarantees.

| Measurement | Result | What it measures |
|---|---:|---|
| Ava first use in benchmark process | 907 ms | First non-silent PCM buffer; not a cold OS guarantee |
| Ava next utterance | 16 ms | First non-silent PCM buffer once warm |
| Warm render of a 2.97 s sample | 53 ms | Complete PCM generation |
| Native helper speech start, lifecycle test | 74–90 ms | Request to Apple synthesis-start callback; excludes model time, not acoustic latency |
| Three short model answers in suite | 1.01–1.34 s | Local Qwen generation, 5–15 words |
| Running-app unsupported reply | 0 ms model time | Deterministic capability guard, no inference |

PCM timing uses `scripts/benchmark-native-tts.swift`; the report is `native-tts-benchmark-premium.json` (audio is not published). Native lifecycle/event results are in `voice-speech-regression.json`. The five-case proposal-only model suite is in `concise-replies-eval.jsonl`; all expected response kinds/actions matched and answers were manually inspected. No OS actions run during that suite. Installed-app help answers took 2.59–2.63 s including model load and were 13 words. Automatic playback, natural completion, manual replay, Stop and persisted settings passed; system-info completion also triggered speech. See `voice-read-aloud-acceptance.json`. Actual speaker latency and human naturalness have not been measured.

The standalone Apple-signed Swift interpreter could enumerate and render Siri voices, but the packaged ad-hoc helper could not access them. Those exploratory timings in `native-tts-benchmark.json` do not describe a production-available voice. Ava Premium was separately verified in the packaged helper.

## Alternatives and portability

| Option | Fit | Decision |
|---|---|---|
| Apple premium voices | Public native API, downloaded local assets, minimal runtime cost | Use now on macOS; subjective voice preference needs listening |
| Kokoro 82M | Small open model; ONNX offers a route to Windows/Linux, MLX also available on Apple Silicon | Best next portable engine to benchmark; not yet installed or timed here |
| Qwen3-TTS 0.6B/1.7B | More expressive options with larger model/runtime footprint | Later quality comparison; advertised 97 ms first packet is a vendor result, not this M5 |
| Supertonic | ONNX implementation, but repository now archived and support ended | Avoid as the new default dependency |

Keep voice enumeration, configuration, cancellation and speech-state semantics behind OS/provider adapters. Reuse the Rust text preparation and result policy across platforms. Sentence streaming becomes useful if longer answers are introduced, but should use a separate validated answer channel rather than reading partial action JSON.

Primary sources: [Apple speech synthesis](https://developer.apple.com/documentation/avfoundation/speech-synthesis), [Apple voice quality](https://developer.apple.com/documentation/avfaudio/avspeechsynthesisvoice/quality), [Kokoro](https://github.com/hexgrad/kokoro), [MLX Audio](https://github.com/Blaizzy/mlx-audio), [Qwen3-TTS](https://github.com/QwenLM/Qwen3-TTS), [Qwen paper](https://arxiv.org/abs/2601.15621), [archived Supertonic](https://github.com/supertone-oss-archive/supertonic).

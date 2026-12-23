# Local planner implementation — 20 October 2026

The app now routes unmatched requests to a local Ollama model. Exact commands and exact learned recipes still run before inference. A model response is a reviewed proposal or a text answer; no model-facing execution, shell or generated-code tool was introduced.

## Components

- `crates/assistant-planner`: portable local/cloud transports, constrained output schema, bounded app retrieval, strict decoding, capability/argument checks, app-target grounding and English negation guard. It does not depend on Tauri, Swift or any OS action API.
- `service.rs`: provider selection, one in-flight planning request, existing proposal review/execution/promotion boundary and settings migration. Cloud keys remain in Keychain.
- `local_runtime.rs`: reuses an existing loopback Ollama server or starts an app-owned one. Owned servers use `OLLAMA_NO_CLOUD=1`, one loaded model, one inference slot and a 4K default context. Hiding the window leaves the app/server available. Explicit Quit gracefully stops an app-owned server; an external server is left alone.
- Settings: local model/endpoint, default provider (Local / Cloud / manual teaching), connection check, explicit optional cloud escalation. Local errors do not trigger an automatic cloud request.
- `scripts/local-model.mjs`: reproducible official-runtime setup, model pull, status/start commands. No shell profile changes, login item or system-wide service.
- `planner-bench`: calls the production planner crate and records proposals/metrics. It has no OS action adapter and cannot execute its proposed actions.

Default: **`qwen3.5:4b-q4_K_M`**, Ollama **0.40.6**, loopback port 11434. On this Mac the CLI is installed at `~/.local/share/local-assistant/ollama/0.40.6`, linked from `~/.local/bin/ollama`. The downloaded release archive's SHA-256 matched GitHub's published digest:

`b2b55434865a668decb494110d7fd970eed3ecc8837be2872f672ccbb95df974`

Installed model digests:

- GGUF Q4_K_M: `d8b0f5e9760cd1682034f292d7ef72ec46f432149be0df7574bf2d6e92e38c04`; package 3,324,173,934 bytes.
- MLX NVFP4 comparison (`qwen3.5:4b`): `7f3251fa6878a78a606bcb3c074283306e5ad2ea411a7774a9dd98a4bc7f2d13`; package 3,973,305,013 bytes.

The generic `4b` tag currently resolves to MLX/NVFP4. An explicit GGUF tag avoids silently changing engines when installing the default. Model artifacts are in `~/.ollama/models`; comparison weights were retained for reproducibility.

## On-machine comparison

Hardware: M5 Air, 10 CPU / 8 GPU cores, 16 GB shared memory, macOS 27.2. Thinking disabled, 4K context, 384 output-token cap, temperature 0, seed 42, one sequential request. Both runs used the same 150-case English fixture and production schema. App actions and percentages were checked exactly; titles were ignored, and answer cases checked answer-versus-action classification rather than answer quality.

| Build | Matched cases | Median planning latency | p95 | Median decode |
|---|---:|---:|---:|---:|
| MLX / NVFP4 | 144 / 150 | 953 ms | 1,380 ms | 31.6 tok/s |
| GGUF / Q4_K_M | 146 / 150 | 1,616.5 ms | 2,313 ms | 35.0 tok/s |

These runs preceded the final app-target and negation guards. Different quantizations, packaging, output lengths, templates and engines are involved; this is a comparison of deployable configurations, not an isolated engine speed experiment. Some development compilation ran concurrently. The 150-case development corpus was used while investigating prompt/schema behavior, so it is not an unseen test set. p95 is nearest-rank over the recorded request latencies; first requests were retained. A separate minimal cold MLX probe took 4.44 seconds; the first GGUF corpus request took 3.746 seconds. Those are different requests, not a cold-start comparison.

Ollama's `/api/ps` reported about **12.56–12.62 GB** for MLX (49 samples) versus **3.15 GB** for GGUF (71 samples). MLX reports active allocations plus its allocator cache; these numbers are not directly comparable peak RSS measurements. System swap already existed and build activity prevents attributing its total to inference. The lower reported footprint and fewer model errors justify the conservative GGUF default on this 16 GB machine. Neither run is a 24-hour acceptance test.

Raw results: `local-planner-eval-2026-10-20.jsonl`, `local-planner-gguf-eval-2026-10-20.jsonl`, `local-planner-benchmark-summary.json`, and corresponding memory-sample files.

## Findings and fixes

The first overcautious prompt produced mostly clarifications, including for clear launch commands. A concrete app example and more direct task wording improved action selection. A second failure came from JSON object ordering: the default map sorted `app_id` before `tool`, while the constrained decoder followed schema order and the examples used `tool` first. Argument-bearing actions were disadvantaged. `serde_json/preserve_order` now keeps schema and examples aligned; the transport test asserts this ordering.

The 150-case GGUF run missed a Dock/minimize synonym and guessed an app for three unspecified-target requests. The MLX run additionally proposed extra app launches on some requests. A shared deterministic check now requires each proposed app to be evidenced by a catalogue name/unique ID component in the request, or a named saved routine. It returns clarification for an entire ungrounded plan instead of executing a partial sequence.

A separate 40-case set was written before its first inference run, after prompt/schema stabilization. The initial run matched **39/40**; a request to leave a window open produced a minimize proposal. A final shared English negation/conditional check now prevents such action proposals regardless of model output. It is conservative: negated or conditional multi-part instructions require clarification rather than partial interpretation. The initial held-out result is preserved in `local-planner-holdout-2026-10-20.jsonl`; the final regression run is recorded separately in `local-planner-acceptance-2026-10-20.jsonl`: **40/40 matched**, median **1,235 ms**, p95 **1,707 ms**. The same 40 cases were rerun after the guard fix, so this final number is a regression result, not a second independent held-out evaluation.

These guards do not prove arbitrary natural-language correctness. Proposals still require human review; exact repeat commands bypass the model only after reviewed successful execution and saving a recipe. System/app exploration, larger local teachers, embeddings, new executable adapters, wake-word listening and unattended operation remain separate work.

## Verification boundaries

Rust tests cover local wire settings, loopback-only endpoint validation, cloud-tag rejection, size bounds, malformed/truncated responses, invalid tools/apps/percentages, unknown fields (including Serde unit variants), capability checks, schema ordering, app grounding, negation and preservation of the cloud proposal boundary. Existing routing/memory tests remain. Settings tests verify old cloud-model/speech preferences survive migration and disabled planning survives a round trip.

`pnpm test`, UI production build, Clippy with warnings denied, release packaging, strict signed-bundle/audio-entitlement checks and read-only native adapter integration were run. Live Anthropic integration remains untested without an API credential.

The previous signed app was preserved at `target/release/bundle/macos/Local Assistant-before-local-models.zip`. This release is ad-hoc signed. macOS reported the rebuilt app's microphone/speech permissions as Not requested and Window Control as Denied; the previous grants remain associated with the earlier signature. No TCC reset, database edit or new permission grant was performed during this implementation. Stable signing is needed to avoid repeating this during future updates.


## Native UI acceptance

The actual release app selected the GGUF default and successfully started its own loopback Ollama server; the server log confirmed cloud access disabled. `Tell me about this computer` produced a system-information proposal in **1,910 ms**. After reviewing it, **Run & learn** completed in **8 ms**; the exact phrase then replayed through **LOCAL MEMORY** in **10 ms** without inference. The useful sample recipe was retained alongside the user's existing recipe.

`Could you open Calculator for me?` produced the correct app proposal in **1,291 ms**. **Run once** opened Calculator in **98 ms**, and a built-in quit restored the initial app state in **522 ms**. No brightness, volume, files or external communications were changed by these live tests.


The learned phrase survived restart and replayed in **3 ms** before starting a model server. Native macOS Quit initially bypassed Tauri's `ExitRequested` event; cleanup now also handles the final `Exit` event. A subsequent native Quit test confirmed that both app-owned Ollama and its model runner stopped, with no listener remaining on port 11434. The final app was reopened and left running. Existing external Ollama services are not owned or stopped by this code.

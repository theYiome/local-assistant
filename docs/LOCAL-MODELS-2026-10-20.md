# Local models for Local Assistant — 20 October 2026

Recommendation: start with **Qwen3.5-4B**, quantized, with thinking disabled for command interpretation. Keep the existing deterministic commands and learned recipes first. Use a stronger planner only when needed. Benchmark **Liquid d1-3B** and **vLLM-SR d3** separately for choosing from known actions; test **Bonsai 2 9B/27B** as experimental local teachers. Cloud remains useful for writing unfamiliar integrations.

This is a source-based assessment, not an inference benchmark on this machine. No model weights were downloaded, no inference runtime was installed, and the running app was not rebuilt.

## Machine and practical limits

Read locally on 20 October: Apple M5, **10 CPU cores / 8 GPU cores / 16 GB unified memory**, approximately 98 GB free disk, macOS 27.2. No Ollama, llama-server, mlx_lm.server or lms executable was found on PATH; their usual model cache directories were absent. This does not rule out models stored elsewhere. Apple's Foundation Models availability probe returned **modelNotReady**.

Apple specifies **153 GB/s memory bandwidth** for this Air. CPU, GPU, the OS, applications and model caches share the same memory. [Apple specifications](https://support.apple.com/en-us/126320)

Proposed operating budget, to validate under real use: leave roughly **5–7 GB** for macOS, apps and voice components; start with one model, one request at a time and **4K context**, expanding to 8K only when useful. Budget model memory as weights + KV/recurrent state + compute buffers + runtime overhead. File size is not peak RAM. A 128K/256K advertised context is not an appropriate default here. Keep the small model loaded while idle; unload or swap it before loading a large teacher. Being available 24/7 does not require continuous inference.

## Generative models: decisions, arguments and teaching

Sizes below are verified repository file sizes in decimal GB, excluding optional vision projectors and other files. They are not total model-process memory. The 4–12B models are plausible at these quantizations with short context; the larger entries need an actual memory-pressure test.

| Model and format | Weight file(s) | Proposed role | Assessment |
|---|---:|---|---|
| Qwen3.5-4B Q4_K_M / MLX 4-bit | 2.74 / 3.03 GB | Default local planner | Best first integration candidate |
| Qwen3.5-9B Q4_K_M / MLX 4-bit | 5.68 / 5.95 GB | More capable teacher | Load on demand |
| LFM2.5-2.6B Q8_0 / Q4_K_M | 2.87 / 1.67 GB | Compact agent challenger | Benchmark reasoning latency |
| LFM2.5-8B-A1B Q4_K_M | 5.16 GB | Fast sparse agent challenger | Whole weight footprint still matters |
| Gemma 4 E4B Q4_K_M | 4.98 GB | Multimodal/tool-use alternative | E4B is about 8B total parameters |
| Gemma 4 12B Q4_K_M | 7.12 GB | Occasional teacher | Tight with other apps open |
| Ternary Bonsai 2 9B PTQ1_0 / PQ2_0 | 2.00 / 2.42 GB | Experimental compact teacher | Check exact engine and packing |
| Ternary Bonsai 2 27B PTQ1_0 / PQ2_0 | 5.95 / 7.21 GB | Experimental stronger teacher | Possible footprint; speed/quality unmeasured here |
| NVIDIA Dory 1.0 4B Q5_K_M | 3.67 GB | Experimental reasoning teacher | New architecture; additional compute per token |

File sources: [Qwen 4B GGUF](https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/tree/main), [4B MLX](https://huggingface.co/mlx-community/Qwen3.5-4B-4bit/tree/main), [9B GGUF](https://huggingface.co/unsloth/Qwen3.5-9B-GGUF/tree/main), [9B MLX](https://huggingface.co/mlx-community/Qwen3.5-9B-MLX-4bit/tree/main), [Liquid 2.6B](https://huggingface.co/LiquidAI/LFM2.5-2.6B-GGUF/tree/main), [Liquid 8B](https://huggingface.co/LiquidAI/LFM2.5-8B-A1B-GGUF/tree/main), [Gemma E4B](https://huggingface.co/unsloth/gemma-4-E4B-it-GGUF/tree/main), [Gemma 12B](https://huggingface.co/unsloth/gemma-4-12B-it-GGUF/tree/main), [Bonsai 9B](https://huggingface.co/prism-ml/Ternary-Bonsai-2-9B-gguf), [Bonsai 27B](https://huggingface.co/prism-ml/Ternary-Bonsai-2-27B-gguf), [Dory](https://huggingface.co/nvidia/NVIDIA-Nemotron-Labs-Dory1.0-4B-GGUF/tree/main). Unsloth and mlx-community packages are third-party conversions; distinguish them from original publisher checkpoints.

**Qwen3.5-4B and 9B.** Both support tools, multimodal input and configurable thinking under Apache-2.0. The 4B is the initial choice for paraphrases, argument extraction and short recipes; 9B is a useful quality comparison for multi-step planning. Qwen's own BFCL-V4 scores are **50.3 / 66.1** for 4B/9B. These are publisher results, not quantized local-command accuracy. The official small models inspected remain Qwen3.5; newer official Qwen3.8 releases include 27B and much larger models. A community “3.8 9B” label does not establish an official release. [4B card](https://huggingface.co/Qwen/Qwen3.5-4B), [9B card](https://huggingface.co/Qwen/Qwen3.5-9B), [official catalogue](https://huggingface.co/Qwen/models)

**LFM2.5-2.6B.** An August release aimed at tool use, retrieval and agent loops. Its card explicitly says it **always thinks** and discourages agentic coding and knowledge-heavy work. It reports BFCLv4 **56.88** and strong ToolSandbox results, making it worth testing against Qwen. Liquid's **220 tokens/s** figure is for an **M5 Max**, not this Air. [Model card](https://huggingface.co/LiquidAI/LFM2.5-2.6B), [release](https://www.liquid.ai/blog/lfm2-5-2-6b)

**LFM2.5-8B-A1B.** Intended for personal-assistant workflows. Sparse activation can reduce computation, but its 8B-class weights still occupy memory; it is not a 1B-memory model. Its published benchmark tables contain different BFCLv4 figures, so they do not establish a clean ranking over 2.6B. [Model card](https://huggingface.co/LiquidAI/LFM2.5-8B-A1B)

Liquid's current **LFM Open License** has a commercial-use revenue threshold of $10 million. It is not Apache-2.0; review the terms when packaging a commercial product. [License](https://huggingface.co/LiquidAI/LFM2.5-2.6B/blob/main/LICENSE)

**Gemma 4.** E4B has 4.5B effective parameters but about **8B including embeddings**; 12B is a larger unified model. Native tools, configurable thinking, vision/audio and **Apache-2.0** make them relevant alternatives. Google's reported Tau2 averages are **42.2 for E4B / 69.0 for 12B**, not directly comparable with a single Tau2 domain. Retain our separate STT/TTS initially. [Architecture and evaluations](https://ai.google.dev/gemma/docs/core/model_card_4), [license/model](https://huggingface.co/google/gemma-4-E4B-it), [release chronology](https://ai.google.dev/gemma/docs/releases)

**Bonsai 2 is the important memory-efficiency development.** The 9B derives from Qwen3.5-9B; 27B derives from Qwen3.8-27B. These are trained ternary models, not an arbitrary ordinary model saved at two bits. The publisher's 27B MLX package is **8.60 GB**, larger than either GGUF packing. Its roughly **47 tokens/s** claim is for M5 Max. “98.2% retained intelligence” is a publisher aggregate, not proof of tool-use equivalence. [9B card](https://huggingface.co/prism-ml/Ternary-Bonsai-2-9B-gguf), [27B card](https://huggingface.co/prism-ml/Ternary-Bonsai-2-27B-gguf), [MLX packaging](https://huggingface.co/prism-ml/Ternary-Bonsai-2-27B-mlx-2bit)

Bonsai's packing and runtime must match. The cards still warn that PTQ1_0/PQ2_0 require Prism's fork. However, upstream Hadamard runtime support merged **11 October**, with an M5 correctness comparison, and appears in llama.cpp v0.7.0. That does **not** prove every vendor file now loads in every app. Test the exact binary, metadata and packing; do not simply rename a file or expand weights to FP16. [Merged upstream support](https://github.com/ggml-org/llama.cpp/pull/29600), [release](https://github.com/ggml-org/llama.cpp/releases/tag/v0.7.0)

**Dory 1.0 4B**, released **16 October**, reuses a layer block for additional inference loops. NVIDIA reports SWE-bench Verified **50.3 / 59.5 / 61.8** for 1/2/4 loops, evaluated in BF16. Those are agent-harness results, not Q5_K_M results on a laptop. The small parameter count hides extra computation. Its card provides a pinned Apple Silicon fork, while upstream support remains open and lists Metal testing as incomplete. Watch/test experimentally; do not make it the always-on default. License: OpenMDW-1.1. [Model card](https://huggingface.co/nvidia/NVIDIA-Nemotron-Labs-Dory1.0-4B-BF16), [runtime PR](https://github.com/ggml-org/llama.cpp/pull/30306)

## Decision specialists: useful, but a different API and job

These choose among supplied options, answer yes/no or rate a supplied scale. They do not generate an arbitrary app path, percentage argument, multi-step recipe or new tool implementation. Our parser can extract numbers and resolve app candidates; a decision model can select an intent/candidate or escalate. A generative planner is still needed for open-ended teaching.

**Liquid d1-3B**, released **7 October**, is immediately testable through an official Q8_0 GGUF of **2.87 GB**, plus a projector only for vision. llama.cpp exposes **`/v1/systemone`**, separately from chat completions. Liquid reports warm M5 Pro latency **30 ms** for one short question, **640 ms** for a 3.4K-token state. Neither is an Air measurement. [Release and methodology](https://www.liquid.ai/blog/d1-open), [GGUF/API](https://huggingface.co/LiquidAI/d1-3B-GGUF)

**vLLM-SR d3-nano / d3-mini**, based on Qwen3.5-2B/4B, offer Apache-2.0 decision checkpoints. They are stronger general-decision candidates than the smallest classifiers. Their official BF16 weights are approximately **4.43 / 9.08 GB** before overhead; mini needs quantization or very careful budgeting here. Upstream llama.cpp support merged **12 October**. The Semantic Router engine documented on the cards is still a development-channel path, with server-GPU timings. Use a verified Metal/GGUF path on this Mac instead of assuming CUDA instructions transfer. [Nano](https://huggingface.co/vllm-sr/d3-nano), [Mini](https://huggingface.co/vllm-sr/d3-mini), [upstream support](https://github.com/ggml-org/llama.cpp/pull/30383)

For a current comparison, I read the actual **Decision Index 0.4** data generated **20 October 14:13 UTC**, rather than repeating older “#1” model-card claims:

| Candidate | Full score | Public score | Availability/fit issue |
|---|---:|---:|---|
| elephant-1 9B | 62.65 | 72.24 | Anonymous repository access failed; not a ready default |
| StartLux Decision v1.1 4B Instant | 56.35 | 67.81 | CC-BY-NC-4.0; specialized inference masking |
| Perplexity Decider Flash v1.2 4B | 55.39 | 60.06 | Card documents CUDA/custom serving and access restrictions |
| vLLM-SR d3-mini 4B | 51.25 | 54.90 | Fresh integration; quantized Mac path needs validation |
| OneJev 1.6 4B | 49.54 | 61.95 | Fresh custom runtime, promising calibration |
| Liquid d1-3B | 32.22 | 48.99 | Convenient official GGUF; LFM license |

Full and Public use different test partitions and are **not percentages of desktop-command success**. Earlier d1 Index 0.2.1 and d3 Index 0.3.2 headlines are not today's ranking. Latencies in this index were measured on server hardware, so I have not reused them as Mac predictions. [Live benchmark data](https://huggingface.co/spaces/multimodalart/jev-decision-index/blob/main/data/index.json); selected fields preserved in `research/decision-index-snapshot-2026-10-20.json`.

StartLux has GGUF/MLX packages but requires its bidirectional masking behavior; ordinary causal serving gives different results. Perplexity's card has a stale/private-access warning despite accessible metadata. These are validation tasks before adoption. [StartLux card](https://huggingface.co/startlux-models/StartLux-Decision-v1.1-4B-Instant), [Perplexity card](https://huggingface.co/perplexity-ai/pplx-decider-flash-v1.2), [OneJev card](https://huggingface.co/OmniJev/OneJev1.6-4B)

For an extremely small router, **Laya 421M** is Apache-2.0 and has Apple-specific runtime work, but its broad benchmark performance is much weaker; evaluate only for a bounded command taxonomy. **d1-omni-600M** accepts audio as well as images/text, but is explicitly experimental. Neither should replace the entire assistant. [Laya](https://huggingface.co/convaiinnovations/laya), [Apple runtime links](https://github.com/NandhaKishorM/laya), [d1 omni](https://huggingface.co/LiquidAI/d1-omni-600M)

An October paper found label/definition bias in several earlier typed-decision implementations. It does not establish failure of every new model, but motivates testing option renaming, swapped descriptions and negation in our own evaluation. Probabilities and valid schemas do not guarantee correct decisions. [Primary study](https://arxiv.org/abs/2610.02586)

## Speed: the evidence we actually have

A self-published reproducible benchmark on a **base M5 with 10 GPU cores and 32 GB**, using older llama.cpp build 8680 / mlx-lm 0.31.2, reports:

| Model | Engine | Generation, tg128 | Prompt processing, pp512 |
|---|---|---:|---:|
| Qwen3.5-4B | MLX 4-bit | 48.7 tok/s | 1,074 tok/s |
| Qwen3.5-4B | GGUF Q4_K_M | 29.4 tok/s | 628 tok/s |
| Qwen3.5-9B | MLX 4-bit | 21.5 tok/s | 403 tok/s |
| Qwen3.5-9B | GGUF Q4_K_M | 13.2 tok/s | 230 tok/s |
| Gemma 4 E4B | GGUF Q4_K_M | 36.7 tok/s | 716 tok/s |

These are short synthetic measurements on another configuration. Our 8-core GPU, thermal behavior, longer prompts, tool templates, schema constraints and live apps can change them. Do not scale them linearly or call them a local benchmark. [Results](https://github.com/enescingoz/mac-llm-bench/blob/main/results/m5/base/speed/README.md), [methodology](https://github.com/enescingoz/mac-llm-bench)

A second experiment on a **16 GB M5 with 10 GPU cores**, using a different OptiQ quant and vllm-mlx, reports about **35 tok/s** single-stream and **1.9 s TTFT** for 2,511 input tokens. It needed a memory-cache fix. Useful evidence for compact prompts, not a speed promise. [Experiment and raw data](https://github.com/rajatsadh24/vllm-mlx-qwen35-benchmark)

For intuition: at 30 generated tokens/s, a 30-token action costs about one second of decoding, while 300 reasoning tokens add ten seconds. Prefill and execution add further latency. This arithmetic is why non-thinking generation, compact schemas, cached prefixes, short action output and recipe replay matter. A decision specialist avoids the generated-token term but still processes its input.

## Runtime choice and development effort

| Runtime | Development fit | Recommendation |
|---|---|---|
| Ollama | Easy model lifecycle, HTTP API, tools/structured output; portable service | First integration for ordinary generative models |
| llama.cpp server | Native binary, explicit memory/context settings, tools, grammar constraints, new decision endpoint | Portable fallback and decision-model experiments |
| LM Studio / llmster | GUI model testing plus headless service; GGUF across OSes and MLX on Apple Silicon | Good manual comparison environment |
| mlx-lm / oMLX | Apple-focused optimization, cache controls and model experiments | Optional backend when measurements justify it |

**Current correction:** Ollama is no longer accurately described as only llama.cpp. It gained an MLX engine in 2026, with separate `-mlx` model tags. Its Qwen library currently includes `qwen3.5:4b` and `qwen3.5:4b-mlx`; tag packaging sizes differ from standalone GGUF. Use an explicit model/tag and record the resolved digest. [Ollama MLX](https://ollama.com/blog/mlx), [model library](https://ollama.com/library/qwen3.5)

Ollama's MLX structured-output enforcement was added in a PR merged **26 August**. That path initially disables speculative decoding for constrained requests and supports a JSON Schema subset. Consequently a headline MTP/DFlash throughput figure may not apply to our constrained actions. Test actual enum/range enforcement and validate again in Rust. [Implementation](https://github.com/ollama/ollama/pull/17929), [structured-output API](https://docs.ollama.com/capabilities/structured-outputs), [tool API](https://docs.ollama.com/capabilities/tool-calling)

llama.cpp's Jinja templates and model-specific tool formats matter; generic fallback can add tokens. The server supports JSON schemas and `/v1/systemone`; the latter is not interchangeable with `/v1/chat/completions`. [Tools](https://github.com/ggml-org/llama.cpp/blob/master/docs/function-calling.md), [server](https://github.com/ggml-org/llama.cpp/blob/master/tools/server/README.md)

LM Studio documents schema constraints for both GGUF and MLX, and a separate headless daemon. Plain mlx-lm offers prompt caching and tool parsing; do not infer every API feature works identically across engines or checkpoints. [LM Studio engines](https://lmstudio.ai/docs/app), [schema implementation](https://lmstudio.ai/docs/developer/openai-compat/structured-output), [mlx-lm](https://github.com/ml-explore/mlx-lm), [oMLX](https://github.com/jundot/omlx)

Versions verified through release metadata today: **Ollama 0.40.6**, **llama.cpp 0.7.0**, **mlx-lm 0.32.2**. Pin tested versions; “supports this architecture” is not the same as passing our tool-use contract. [Ollama release](https://github.com/ollama/ollama/releases/tag/v0.40.6), [llama.cpp release](https://github.com/ggml-org/llama.cpp/releases/tag/v0.7.0), [mlx-lm release](https://github.com/ml-explore/mlx-lm/releases/tag/v0.32.2)

## Other candidates considered

- **Ministral 3 3B/8B**: Apache-2.0, tools and structured output; sensible fallback, not demonstrated superior for this project. [Official 3B documentation](https://docs.mistral.ai/models/ministral-3-3b-25-12)
- **Granite 4.1 3B/8B**: Apache-2.0, RAG and tool calling. Granite Switch adds selectable adapters, but its documented backends are Transformers/vLLM; this is extra work for a Mac prototype. [Granite](https://huggingface.co/ibm-granite/granite-4.1-3b), [Switch](https://huggingface.co/ibm-granite/granite-switch-4.1-3b-preview)
- **Nemotron 3 Nano 4B**: compact reasoning/tool candidate under NVIDIA's own license; reserve as a benchmark alternative. [Card](https://huggingface.co/nvidia/NVIDIA-Nemotron-3-Nano-4B-BF16)
- **FunctionGemma 270M**: specialist intended for task adaptation; Google's Mobile Actions demo shows improvement after fine-tuning. Attractive later for a stable small tool set, not the first unknown-app explorer. [Overview](https://ai.google.dev/gemma/docs/functiongemma), [training recipe](https://ai.google.dev/gemma/docs/mobile-actions)
- **SmolLM3 3B, older Phi/Llama/Qwen models**: useful baselines, with less reason to start there than current candidates. SmolLM's selected BFCL figures are not interchangeable with full BFCL-V4 scores. [SmolLM card](https://huggingface.co/HuggingFaceTB/SmolLM3-3B)
- **xLAM-2 3B**: relevant function-calling specialist, but research/noncommercial licensing complicates later distribution. [Publisher card](https://huggingface.co/Salesforce/xLAM-2-3b-fc-r)
- **BitNet / first-generation Bonsai**: interesting low-bit deployment work; evaluate the newer Bonsai generation for this task before investing in older custom paths. [BitNet](https://github.com/microsoft/BitNet), [original Bonsai](https://huggingface.co/prism-ml/Bonsai-8B-gguf)
- **Ordinary 24–35B quantized models and large MoEs**: unsuitable default memory budgets on 16 GB. Low active-parameter count does not remove the expert weights. Bonsai's specialized ternary representation is a separate case.

## Applying this to the existing project

The current Rust core already has typed actions, validation, exact command parsing and reviewed learned recipes. The cloud planner proposes `Plan` values; it does not implement new tools. Its context includes up to 200 app names/IDs and related recipes. For a local model, retrieve a short app/tool shortlist instead of sending the whole catalogue every turn. Preserve capability checks and OS adapters.

Proposed flow:

```mermaid
flowchart TD
    U[Text from UI or speech] --> E{Exact command or learned phrase?}
    E -->|Yes| V[Rust validation and native adapter]
    E -->|No| L[Local Qwen planner with app and recipe shortlist]
    L --> R[Review proposed action plan]
    L -->|Needs discovery or new capability| T[Teacher: local larger model or cloud]
    T --> X[Bounded app and system inspection tools]
    X --> T
    T --> R
    R --> V
    V --> S[Verify result, then save eligible recipe]
    S --> E
```

A decision specialist can later sit before the planner to choose a known recipe or choose between local planning, clarification and cloud teaching. It should earn its extra memory and integration cost through measured latency/accuracy gains.

For exploration, expose evidence through typed read-only tools: application catalogue, supported capabilities, running apps/windows, allowlisted app metadata, URL schemes, scripting dictionaries, documented CLI help and bounded Accessibility inspection. Add each OS implementation separately. Prefer a documented API or stable action identifier over remembered screen coordinates or invented paths. A model receives this evidence through tools; it does not gain deeper OS privileges merely by being local.

The first improvement loop should save **validated declarative recipes**, aliases, app identities, preconditions and observed outcomes. Existing foreground-window actions remain context-dependent and should retain the prototype's learning restrictions. A successful proposed sequence can become a reusable command after review and outcome verification. A missing native primitive becomes a development proposal, with implementation/testing before promotion into the tool registry. Keep generated executable adapters out of automatic online learning for this first stage.

Use the existing small retrieval system initially. When it outgrows that, add a local searchable store with source paths, stable IDs, timestamps, versions and success/failure evidence; hybrid lexical/semantic retrieval can follow. Embeddings retrieve facts and examples; they do not confer new capabilities. Changing app paths should trigger re-resolution from the catalogue. Never promote a recipe solely because a model says it is confident.

## Benchmark and adoption order

1. Add a provider-neutral local planner interface to the current Rust `Plan` boundary. Start **Qwen3.5-4B**, thinking off, short context/output, local endpoint and one active request. Compare its GGUF and MLX paths with the same test cases.
2. Compare **LFM2.5-2.6B** and **Qwen3.5-9B** only after the first integration works. Measure total valid-plan latency, including hidden/generated reasoning, not only token rate.
3. Benchmark **d1-3B Q8_0** for known-action routing via llama.cpp; compare **d3-nano/mini** if their quantized Mac path is verified. Keep the generative planner for arguments and new recipes.
4. Test **Bonsai 2 9B**, then 27B, as optional teachers in an isolated runtime profile with exact packing/engine versions. Consider Dory only as a separate experiment. Load teachers on demand.
5. Keep cloud escalation for unsupported integrations, difficult exploration and code generation. Store the successful reviewed result so repeated commands avoid both cloud and local inference.

Build a held-out set of approximately 150–200 real commands covering paraphrases, negation, ambiguous/missing apps, percentages, compounds, unknown tools, Polish/English if wanted, and failed/changed state. Test refusal and clarification as well as successful execution. Score tool name, exact arguments, ordering and observed outcome. For classifiers include swapped/renamed labels and reliability by confidence threshold. Start new routes in proposal/shadow mode.

Measure cold load, warm TTFT, total time to validated plan, full speech-to-action latency, p50/p95, peak model/system memory, swap growth and behavior after sustained use. Repeat with normal apps and voice active. Proposed targets—not existing results—are a warm simple local plan within about 1–2 seconds, decision routing below about 300 ms for compact prompts, and zero unintended actions in the evaluation set. If a model cannot meet quality and latency together, use exact recipes or escalate.

The practical first stack is **existing Rust/Tauri app + local HTTP planner + Qwen3.5-4B + existing native adapters**, with Ollama for initial convenience and llama.cpp available for tighter control and decision models. This keeps Windows/Linux work in the adapters and runtime packaging, rather than embedding model-specific behavior throughout the app.

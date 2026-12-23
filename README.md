# Local Assistant

A Mac desktop assistant with a portable Rust command/memory core, a Tauri host, a React interface, and an isolated Swift macOS adapter. No Zigbee radio or Home Assistant installation is needed.

**Status: working prototype, macOS on Apple Silicon only.** Windows and Linux adapters are not implemented.

The current prototype includes local wake listening, reviewed recipe learning and a daily-tools runtime with 90 operations. See the [22 October implementation and acceptance checkpoint](research/daily-tools-implementation-2026-10-22.md). Unattended 24-hour operation is not yet accepted.

## Run

For development, from this directory:

```sh
pnpm install
pnpm dev
```

`pnpm build` creates the release app in `target/release/bundle/macos/`. There is no prebuilt download.

Prerequisites: Node, pnpm 11.7.0, Rust stable, Python 3.12+, and Apple's command-line developer tools. The project runner adds `~/.cargo/bin` to the child process PATH without editing shell configuration. The native helper compiles automatically. `pnpm build` creates the release `.app`; `pnpm build --debug` creates a debug bundle. An ordinary browser can preview the UI, but cannot operate the computer.

Run `pnpm signing:setup` once on this Mac to create a persistent local code-signing identity in login Keychain. Allow `/usr/bin/codesign` to use that key when macOS asks. Packaged builds and the Swift helper then reuse the certificate automatically; its public fingerprint is stored outside the checkout in `~/.local/share/local-assistant/signing.json`. The first switch from ad-hoc signing may need fresh privacy grants, but later builds keep the same certificate-bound identity. No privacy database edits or global trust changes are made. Without local signing setup, builds warn and fall back to ad-hoc signing. This local certificate is not a notarized distribution identity; Developer ID signing is a later release step. See [research and verification](research/fast-mimi-and-stable-signing-2026-10-20.md).

`pnpm dev` and `pnpm build --debug` use **Local Assistant Dev** (`com.yiome.local-assistant.dev`), with separate application data and macOS permission entries. The release remains **Local Assistant** (`com.yiome.local-assistant`). Grant permissions to the copy you run. For voice testing, prefer the installed packaged release or `pnpm build --debug`; the raw `pnpm dev` process is a separate development launch and is not covered by the packaged-app permission retention checks.

## Try it

- `system info`
- `open Calculator`, then `quit Calculator`
- `volume 30` or `set volume to 30 percent`
- `set brightness to 60 percent`
- `show desktop`, `close this window`, `minimize this window` after Accessibility setup

Application matching uses the exact discovered name or bundle ID; ambiguous names need a specific ID. See **Applications** for paths and IDs. Discovery scans `/Applications`, `/System/Applications`, and `~/Applications`, including nested app folders. It refreshes lazily after 30 seconds; **Refresh discovery** rescans immediately. An app removed since discovery cannot be launched from a stale recipe.

**Settings → Voice → Enable wake listening** activates local English wake detection. With **Mimi** selected, say **“Mimi, system info” in one continuous phrase**; there is no need to wait for the wake sound. An early partial Mimi/Hey Mimi result plays the cue while the same recognizer continues capturing the command. “Me me” and “mi mi” spellings are accepted too. This favors fast activation and can produce false wakes. Only a final command is submitted. Exact builtins and learned phrases run directly; model proposals still require review. Silero VAD gates Apple on-device recognition, and silence starts no recognition requests. Lulu-only retains the Sherpa detector. Non-wake audio and text stay in memory; audio is not saved or sent for cloud transcription. If cloud planning is selected, the finalized activated command text can be sent to that planner.

The first native build downloads checksum-pinned Sherpa 1.13.8, the English KWS model, and Silero VAD. Native code is linked statically into the helper; models and notices are bundled in `voice-assets`. No Python runtime or account is needed in the built app. The first packaged provider currently targets Apple Silicon macOS; Windows/Linux audio adapters remain unimplemented.

Short sounds indicate wake, recognized/accepted command, completed actions, failure, or attention required. **Settings → Voice** provides previews, volume, sensitivity and input selection. Pending/partial actions and proposals never receive the completed sound. Wake recognition pauses during our spoken replies and confirmation playback; command capture continues through the wake chirp. Voice interruption of TTS and robust cancellation of unrelated music/TV playback are future work.

**Mute microphone** disables wake listening and releases capture. The menu-bar menu also toggles wake listening. Settings → Voice → Microphone diagnostics shows the active detector, input level, checks and matches. The preference is restored after restart if permissions and the microphone are available. The laptop must remain awake. Capture has a 12-second limit, VAD-based speech ending, and a bounded final-transcript wait; unfinished transcripts do not execute. **Use voice** remains push-to-talk: it fills the field, then Run/Enter executes.

**Settings → Speech → Read replies aloud** reads local/cloud model answers and command results using local Apple speech synthesis. Automatic voice selection prefers the highest-quality installed English voice; **Ava (Premium)** works well if you download it in macOS settings. Select a voice, adjust speed, preview it, then save. **Stop speaking** cancels playback, and each result has a read-aloud button. Voice assets warm silently at startup. Confirmation sounds finish before speech starts; wake recognition pauses during playback. Markdown links become their labels, and URLs/code blocks are omitted. Human naturalness preference still needs listening acceptance. See [speech research and measurements](research/fast-natural-speech-2026-10-20.md).

The app uses dark mode regardless of the system appearance. **Settings → Permissions** shows Microphone, Speech Recognition, and Window Control separately, with links to their macOS settings. Returning to the app refreshes those statuses.

For window and desktop operations, enable Local Assistant under macOS **Privacy & Security → Device Control and Data Access** (called Accessibility on older systems), then refresh permissions. Switch to the target app once and return to the assistant so it can identify the last external window. Show Desktop uses your configured macOS keyboard shortcut and reports a toggle request. Normal quit preserves unsaved-work prompts; close requests can remain pending rather than being reported as completed. Built-in display brightness uses an isolated, undocumented DisplayServices API; external displays are not supported.

## Daily tools

Try `remind me in 10 minutes to check the oven`, `what apps are running`, `what is playing`, `pause music`, `make it quieter`, `calculate (12+3)*4`, `set a timer for 5 minutes`, `note Buy coffee`, `find notes about coffee`, `add milk to my shopping list`, `is it raining in Malmö, Sweden`, `network status`, or `keep awake`.

**Tools** lists the new contracts, actual connection/key state, availability and typed arguments. Use its connection controls for Music/Spotify Automation, Calendar, a Brave Search API key, and explicit file-folder grants. Keys stay in Keychain. Calendar events use an expiring prepare/review/commit draft; file reads are bounded UTF-8 text. Browser extension/native messaging code is included, with installation instructions in the [implementation record](research/daily-tools-implementation-2026-10-22.md); real browser grants have not been accepted yet.

`keep awake` prevents idle system sleep while the helper runs. It allows display sleep, requires an open lid and starts off again after app restart. `allow idle sleep` releases it. Durable timers alert after resume; they do not wake a sleeping computer. **Stop** cancels startup/model/tool work and speech; already dispatched effects are not rolled back. File I/O uses an isolated worker, and native tool deadlines recover a stalled helper without requesting new permissions.

The runtime has 82 new contracts plus eight legacy actions. It implements 89 of the original 152 proposed catalogue IDs; the [coverage file](research/daily-tools-coverage.json) identifies all 63 remaining items. Source implementation does not establish every account/device integration works on this machine.

## Teach → run → learn → replay

1. Choose **Teach command** in Assistant or Memory.
2. Enter a phrase such as `check my computer` and choose **Read system information**.
3. Review the proposed actions, then choose **Run & learn**.
4. After every step completes and memory is saved, repeat `check my computer`.
5. The next request uses **LOCAL MEMORY**, without a model or network request. It survives an app restart.

Recipes compose existing typed tools; the assistant does not write executable code or modify itself. Learned phrases match exactly after case, punctuation, and whitespace normalization. Built-in commands keep their original meaning. Negated phrases, duplicates, and window-relative actions cannot become automatic recipes. Plans contain at most six actions. Failed, pending, and partially completed plans are not promoted. Every action rechecks current capabilities and application IDs. Previously completed steps are not rolled back when a later step fails.

The memory screen can disable or delete recipes. Successful replays increment a usage counter. Local retrieval supplies up to three lexically related recipes to a planner as context; a similar phrase never automatically executes a retrieved recipe. This is the first local retrieval implementation, without an embedding database. The local planner uses the same retrieved examples.

## Local planner

Run `pnpm models:setup` once to install the local Ollama CLI and `qwen3.5:4b-q4_K_M` (approximately 3.3 GB including model packaging). The setup verifies the official macOS archive checksum, stores it under `~/.local/share/local-assistant/ollama/`, and leaves shell profiles and login items unchanged. Model files live in `~/.ollama/models`. On Windows/Linux, install Ollama from its official distribution first; the portable planner itself has no Apple API dependency.

Select **Settings → Planner → Local model**, save, then **Check connection**. The app reuses an existing Ollama server or starts an owned local-only server at `http://127.0.0.1:11434`. `pnpm models:start` runs one manually; `pnpm models:status` shows installed/loaded models. Custom endpoints must be HTTP loopback addresses; cloud-tagged models and redirects are rejected.

Exact commands and learned phrases run first. Unmatched requests ask the local model for a typed plan or clarification, with thinking off, 4K context, a 384-token output cap and one app planner request at a time. **LOCAL MODEL** changes require **Run once** or **Run & learn**. Read tools can execute automatically in a bounded observation loop; results return to the local model so it can answer from current state. All tool calls are validated against their closed schemas. Native capabilities, application IDs, argument bounds and plan shape are rechecked in Rust. There is a 60-second local request timeout; direct commands still work if Ollama is stopped or missing its model.

Answers default to one direct sentence, usually under 25 words; explicit requests for detail allow up to three short sentences. The installed-app catalogue is not treated as live system state. Running-app questions use a real native observation, and never infer running processes from the installed-app catalogue.

The model sees the request, a relevance shortlist with tool descriptions and argument schemas, at most 12 selected app names/IDs, at most three retrieved recipes, and bounded observations when needed. Installation paths, raw audio and the full command history are excluded. The model never receives a shell/code execution tool. App targets must be named in the request or supplied by a named saved routine; guessed/extra targets become a clarification. Negated or conditional English requests cannot become model action plans in this prototype. An app-owned Ollama server disables Ollama cloud access and keeps one model loaded. Local inference never automatically falls back to a cloud provider.

## Optional cloud planner

Add an Anthropic API key in **Settings** and choose a model ID your account can access. The configurable initial model is `claude-haiku-5-5`. The key is stored in macOS Keychain, not a project file or recipe.

Choose **Cloud model** as the unmatched-command planner, or explicitly use **Ask cloud planner** on a local answer/unresolved request. Cloud receives the instruction, selected app names/IDs, available tools and retrieved recipes. Requests have a 35-second network timeout. Proposed recipes use the same review, validation and learning flow as local plans. Cloud execution has not been verified with a live API credential.

## Local data and background behavior

Data lives in `~/Library/Application Support/com.yiome.local-assistant/`:

- `memory.json`: versioned recipes and recent command outcomes, saved atomically; up to 100 recipes and 100 runs.
- `catalog.json`: latest discovered application IDs, names, and paths.
- `tools.sqlite3`: durable timers, notes/tasks/facts, FTS5 index, file grants, cached public evidence, mutation journal and browser jobs.
- `settings.json`: planner provider, local model/endpoint, cloud model, speech voice/rate and read-aloud preference, wake settings and selected microphone; no API key.

Expired tool evidence/jobs are pruned hourly; old result bodies expire after 30 days while mutation fingerprints/status remain. Current time defaults to the system timezone.

Invalid or unsupported-version memory is preserved and writes are blocked with an error. The app doesn't silently replace it with empty memory. Legacy request deduplication is bounded and process-local. New tool mutations also reserve durable request IDs/argument fingerprints in SQLite; interrupted outcomes are unknown and never blindly retried after timeout or restart.

Closing the window hides it while the app remains in the menu bar. Reopen from the Dock or menu-bar menu; **Quit Local Assistant** exits. Wake listening is opt-in. No login item, supervisor, always-awake setting, or new permission grant is installed automatically. Desktop controls require a suitable logged-in session. Unattended 24-hour operation and locked-screen behavior have not been accepted.

## Development and verification

In a fresh clone, run `pnpm install`, `pnpm build:ui` and `pnpm native` before `pnpm test`.

```sh
pnpm test                          # Rust routing/memory/planner tests + UI typecheck
pnpm test:voice                    # offline native/DSP/synthesized-wake tests; no microphone capture
pnpm build:ui                      # production UI build
pnpm native                        # compile/sign the persistent Swift helper
python3 scripts/test-native.py     # read-only Mac adapter integration check
python3 scripts/test-daily-native.py # daily tools, reversible audio/keep-awake checks
python3 scripts/test-browser-bridge.py # isolated native messaging protocol; no browser grants
python3 scripts/test-file-worker.py # signed host file-worker protocol; no UI starts
python3 scripts/test-speech.py     # audible TTS lifecycle/events; no microphone
xcrun swift scripts/benchmark-native-tts.swift output/audio # writes to ignored output/; local PCM timing samples
python3 scripts/check-macos-bundle.py # actual signed bundle/audio entitlement regression check
~/.cargo/bin/cargo clippy --workspace -- -D warnings
```

Proposal-only model evaluation (no OS actions):

```sh
~/.cargo/bin/cargo run -p assistant-planner --bin planner-bench -- research/planner-corpus.json research/my-eval.jsonl qwen3.5:4b-q4_K_M
```

See [PROTOTYPE-STATUS.md](docs/PROTOTYPE-STATUS.md) for tested behavior and outstanding work. The portable core has no Apple framework dependency. Windows/Linux native adapters, audio providers, credentials, packaging, and runtime checks remain future work; the host reports that the adapter is unimplemented on those platforms. Keep native APIs in adapters, not the shared router or recipes.

## Next implementation slices

Next expand human-voice and room-noise acceptance, immediate wake-to-command handoff, and the basic Mac control corpus. Next add portable OS/speech/credential adapters, configured Shortcut execution, Siri App Intents packaging, account integrations, full-duplex audio, startup supervision, and the 24-hour run. Native media transport, Shortcuts discovery, durable reminders and model/tool cancellation are implemented; see the checkpoint for live acceptance limits. A later learning layer can add parameterized recipes and embeddings after exact recipe reuse has enough measured examples. The local interpreter is now implemented; larger teachers and system/app exploration remain later slices. New executable tools should be separately implemented and tested adapters, with learned routines composing their typed interfaces.

Wake architecture and evidence: [research](research/wake-word-and-audio-feedback-2026-10-20.md), [implementation](research/wake-word-implementation.md).

## Repository layout

- `apps/desktop`: Tauri host and React interface
- `crates`: portable command, memory, planner and tool code
- `native/macos`: Swift adapter for voice, audio and system controls
- `integrations/browser`: browser extension
- `docs`: plans, design decisions and prototype status
- `research`: test evidence; `research/runs` holds earlier benchmark runs. Test locations are redacted.

## License

[MIT](LICENSE)

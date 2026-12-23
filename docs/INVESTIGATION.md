# M5 MacBook Air as a 24/7 hybrid voice assistant

Research date: 20 October 2026. This is an options investigation, not an installation or a benchmark. Product capabilities below were checked against current project/vendor documentation. Recommendations and resource allocations are engineering proposals.

## Recommendation

Use Home Assistant as the home-device and automation backend, with a native macOS voice frontend. Keep wake detection, transcription, routine actions, and speech synthesis local. Send selected difficult requests to a cloud language model, then speak the returned text locally.

Prototype the voice frontend before buying home hardware. Compare OpenClaw's Mac app with a small Swift prototype using the same command set. If the existing app meets latency, audio, and reliability requirements, reuse it. Otherwise, build the narrow frontend and reuse existing speech engines and Home Assistant integrations.

A full general-purpose agent is optional for switching lights or opening an app. Those actions should have a direct local route.

Follow-up research: [Apple and Siri integration](APPLE-INTEGRATION.md) describes using App Intents, Shortcuts, Apple speech/TTS, and Foundation Models. This Mac includes the macOS 27 `fm` CLI, but its terms have not been accepted and the on-device language model currently reports `modelNotReady`. Evaluate Apple's local model alongside a separate small-model runtime; retain language and availability fallbacks.

## What was verified on this Mac

| Item | Observed state | Implication |
| --- | --- | --- |
| Hardware | Apple M5, 10 CPU cores, 16 GB unified memory | Suitable starting point for local speech plus a modest assistant workload; inference performance remains unmeasured |
| OS | macOS 27.2 | Meets documented OS floors for the shortlisted native speech tools |
| Storage | Approximately 97 GiB available at inspection | Enough to prototype; reserve space for VM growth, models, and backups |
| AC power | Connected; system sleep 0, display sleep 0 | Already avoids idle system sleep, but the display also stays on indefinitely |
| Battery power | System sleep 1 minute | An unplugged idle host could sleep; battery backup behavior needs a deliberate policy |
| Battery | Normal condition, 100% maximum capacity, 80% charge | No observed battery-health issue; the reason charging was paused was not established |
| Audio | Built-in microphone and speakers are the default devices | No extra microphone is required for a desk prototype |
| Tools | Homebrew, Python, Node, Parallels Desktop 27 installed | Useful development base |
| Services | No listener found on the checked usual HA/Ollama/Wyoming/MQTT ports | No running stack identified; this does not rule out software elsewhere or other ports |
| Parallels | CLI could not connect to its service | Existing VM inventory and HA compatibility were not verified; no restart was attempted |
| Project | Workspace initially empty | No existing implementation to preserve |

No software was installed, microphone recording started, power settings changed, or devices paired during this investigation. The user reports having no existing Home Assistant, Zigbee hub, or music/speaker setup to integrate.

## Third-party assistants and frameworks

| Option | Relevant capabilities | Fit and limitations |
| --- | --- | --- |
| **Home Assistant Assist** | Local intent handling, automations, local speech services, optional cloud conversation integrations | Best foundation for lights, scenes, timers, and home state. Mac application control needs a native helper. A Mac microphone also needs a frontend/satellite; installing a speech server alone does not create an always-listening assistant. |
| **OpenClaw for macOS** | Native wake listening, push-to-talk, Talk mode, local/cloud model providers, Mac command tooling, local system/MLX speech output | Strongest general-agent candidate to trial. Verify the exact installed release, permissions, locked-screen behavior, and local-only speech settings. Its documented wake-command silence window is 2 seconds; Talk mode has different timing. Fast direct actions may need custom routing. |
| **Enconvo** | Native Mac assistant; voice commands, local models and recognition, workflows, MCP, computer/browser use | Commercial desktop option worth trying. Vendor documentation reviewed did not establish a complete 24/7 wake-word, local-TTS, unattended operating mode. Treat those as trial acceptance tests. |
| **OpenVoiceOS** | Extensible voice assistant with skills and replaceable speech components | Interesting open ecosystem. Its current macOS installer support is specifically virtualenv plus the alpha channel. Lower confidence as the first household server installation. |
| **Leon** | Local/remote providers, controlled skills, agent workflows, supported macOS runtime | Interesting developer platform. The current project explicitly labels its new architecture a 2.0 Developer Preview; older guides reflect the legacy version. Better for experimentation than an initial appliance. |
| **Pipecat** | Python voice-pipeline framework, provider adapters, turn handling and local Smart Turn | Good custom-backend option if we want conversational interruption and network clients. We still implement the app, actions, routing, and operational behavior. |
| **LiveKit Agents** | Voice pipelines, interruptions, tool calling, client transports and self-hosting | Good if phone/browser/room clients become central. Requires a LiveKit server or managed service, so more infrastructure than a single native desk assistant needs. |
| **Superwhisper** | Local dictation, optional AI processing, CLI/MCP integrations | Useful for comparing transcription quality. Its documented focus is dictation and meetings; do not assume it supplies the whole home-control assistant. |

Sources: [Assist](https://www.home-assistant.io/voice_control/), [wake-word frontend requirements](https://www.home-assistant.io/voice_control/install_wake_word_add_on/), [OpenClaw Mac wake](https://docs.openclaw.ai/platforms/mac/voicewake), [OpenClaw Talk](https://docs.openclaw.ai/nodes/talk), [OpenClaw Mac app](https://docs.openclaw.ai/platforms/macos), [Enconvo](https://www.enconvo.com/), [OVOS installer](https://github.com/OpenVoiceOS/ovos-installer), [Leon status](https://github.com/leon-ai/leon), [Pipecat](https://docs.pipecat.ai/overview/introduction), [Smart Turn](https://github.com/pipecat-ai/smart-turn), [LiveKit](https://docs.livekit.io/agents/), [Superwhisper](https://superwhisper.com/docs/get-started/introduction).

## Proposed custom architecture

```mermaid
flowchart TD
    Mic[Mac microphone] --> Wake[Local wake detector and speech detection]
    Wake --> STT[Local transcription]
    STT --> Router[Local request router]
    Router --> Direct[Known commands and scenes]
    Router --> Small[Optional small local model]
    Router --> Cloud[Cloud reasoning for selected requests]
    Direct --> Actions[Validated action tools]
    Small --> Actions
    Cloud --> Actions
    Actions --> Mac[Mac apps and playback]
    Actions --> HA[Home Assistant]
    HA --> Zigbee[Coordinator and Zigbee lights]
    HA --> Music[Music Assistant and speakers]
    Actions --> Reply[Result text]
    Cloud --> Reply
    Reply --> TTS[Local speech synthesis]
    TTS --> Speakers[Mac or room speaker]
```

The router should have three routes:

1. **Direct local command:** “Open Safari,” “pause music,” “volume 30 percent,” “bedroom lights off.” Parse the action and its arguments, execute a known tool, and speak a short result. No generative-model round trip is necessary.
2. **Small local model:** Flexible phrasing, selecting among known scenes, or resolving a modest request into a few allowed tools. Start by testing a tool-capable quantized model around 3–4B parameters. Model choice is a benchmark decision, not a commitment to a particular family.
3. **Cloud reasoning:** Research, substantial planning, difficult questions, and long multi-step tasks. Send the selected transcript/context rather than ambient microphone audio. Stream reply text into local TTS. Home Assistant already has [Anthropic](https://www.home-assistant.io/integrations/anthropic/) and [Gemini](https://www.home-assistant.io/integrations/google_generative_ai_conversation/) conversation integrations if we prefer its pipeline.

Do not make every request wait for a local LLM to fail before calling the cloud. Known command matching is first; longer reasoning can go directly to the configured cloud route. Low-quality transcription should trigger a clarification, not a guessed action.

### Native application design

A Swift menu-bar app is the preferred custom frontend: AVAudioEngine audio capture, local wake/speech processing, status indicator, mute control, interruption handling, and native application/Shortcuts actions. A Python backend is optional; add Pipecat only when its conversation machinery earns its complexity.

Expose named tools such as `launch_app`, `set_volume`, `pause_music`, `activate_scene`, and `set_light`. Validate arguments and report actual execution results. App launch and ordinary playback should use native APIs, Shortcuts, or AppleScript where supported. UI automation is a fallback for apps without useful interfaces. Background home services and actions requiring an unlocked desktop are different operating cases and must be tested separately.

Apple documents [command-line Shortcuts](https://support.apple.com/guide/shortcuts-mac/run-shortcuts-from-the-command-line-apd455c82f02/mac) and [launchd agents/daemons](https://developer.apple.com/library/archive/documentation/MacOSX/Conceptual/BPSystemStartup/Chapters/CreatingLaunchdJobs.html). Use a per-user agent for microphone/UI work and verify automatic restart after a crash. Keep credentials in Keychain and give the voice executor a bounded action set.

## Local recognition and local TTS

| Component | Candidates | Proposed starting point |
| --- | --- | --- |
| Speech recognition | FluidAudio/Parakeet; WhisperKit; whisper.cpp; Apple on-device Speech | Compare FluidAudio/Parakeet with WhisperKit using actual voice recordings and intended languages |
| Speech detection / end of turn | Silero VAD; native speech facilities; Pipecat Smart Turn | Start with responsive silence handling, then evaluate more natural turn detection |
| Wake detection | OpenClaw's Apple Speech implementation; openWakeWord with ONNX; a compatible dedicated room device | Use push-to-talk for initial engine comparison; then test sustained wake listening |
| Speech synthesis | macOS downloaded voices; Piper; Kokoro via FluidAudio; other FluidAudio engines | Start with system voices; compare Piper for required languages and Kokoro for supported languages |
| HA speech bridge | Wyoming protocol; community macos-speech-server | Useful when HA owns the pipeline; optional when the native app owns the entire voice loop |

[FluidAudio](https://github.com/FluidInference/FluidAudio) provides Swift/Core ML ASR, TTS, VAD, and audio processing. It documents multilingual Parakeet transcription and a separate English streaming model. Its Kokoro implementation has a specific language set; language support differs by backend. Do not assume English and Polish have identical quality or latency.

[WhisperKit](https://github.com/argmaxinc/argmax-oss-swift) and [whisper.cpp](https://github.com/ggml-org/whisper.cpp) are alternative Apple-silicon speech engines. [Piper](https://github.com/OHF-Voice/piper1-gpl) is a local neural TTS engine with individual voice models. The [community macos-speech-server](https://github.com/dokterbob/macos-speech-server) supplies STT/TTS over Wyoming but does not, by itself, provide the complete microphone/wake/action application.

Keep models warm and synthesize short responses promptly. A provisional target is first action or audible acknowledgement within about one second of finishing a simple command in quiet conditions. This is an acceptance target, not measured performance. Record end-of-speech delay, transcription time, routing/action time, and time to first audio separately. Music playback and room acoustics may dominate recognition quality even with a fast model.

## Home Assistant, Zigbee, and music

For a single-Mac setup, run **Home Assistant OS in an ARM64 VM**, with native speech/LLM processes on macOS. Start around 2 vCPUs and 3–4 GB VM RAM, then adjust from measurements. Use a bridged network so the VM is visible on the home LAN. The exact hypervisor/image combination still needs an M5/macOS 27 smoke test; installed Parallels is not evidence that it is ready. The [official Mac installation guide](https://www.home-assistant.io/installation/macos/) currently documents Apple-silicon VM installation. [HAOS](https://www.home-assistant.io/installation/) includes the managed app ecosystem; HA Container requires separately managed services.

Run [Ollama natively](https://docs.ollama.com/gpu) if we use it, to use Metal acceleration. Its [HA integration](https://www.home-assistant.io/integrations/ollama/) supports tool-capable models but describes device control as experimental. Avoid assuming a larger model will comfortably share 16 GB with macOS, a VM, and development applications. Begin with one small model and watch memory pressure.

The Mac needs a **Zigbee coordinator** to form a Zigbee network. Prefer a supported Ethernet coordinator for this VM-based design; USB is another option after verifying passthrough and reconnection. Use either ZHA or Zigbee2MQTT to own a coordinator, rather than running both against the same radio. Ethernet placement avoids tying the radio to the laptop's USB port. ZHA warns against unstable serial connections over Wi-Fi/WAN/VPN. Sources: [ZHA](https://www.home-assistant.io/integrations/zha/), [Zigbee2MQTT adapters](https://www.zigbee2mqtt.io/guide/adapters/).

For music, first distinguish **controlling a Mac player** from **serving audio to room speakers**. The native app can control supported Mac playback immediately. Add [Music Assistant](https://www.home-assistant.io/integrations/music_assistant/) for a larger catalogue/speaker setup. Its [installation requirements](https://www.music-assistant.io/installation/) emphasize LAN discovery and direct network access. A bridged HAOS VM is a more straightforward starting point than a stack of NATed containers.

Music Assistant supports [AirPlay](https://github.com/music-assistant/music-assistant.io/blob/main/src/content/docs/player-support/airplay.md) and other player providers. Its [Spotify provider](https://www.music-assistant.io/music-providers/spotify/) requires Premium and has playback-engine/account constraints. Its [Apple Music provider](https://www.music-assistant.io/music-providers/apple-music/) requires a paid subscription and says Apple does not officially support its audio playback. Choose the music service and speakers before treating music support as solved. Streaming music can require internet even when recognition and reasoning are local.

## Operating the Mac around the clock

Keep the lid open, allow the display to turn off, and prevent system sleep on AC. Prefer Ethernet for the stationary host, use DHCP reservations, schedule maintenance, and store HA backups off the laptop. [Apple's sleep settings](https://support.apple.com/en-ie/guide/mac-help/mchle41a6ccd/mac) distinguish display sleep from system sleep. For a permanently plugged-in machine, consider Apple's native [80–100% charge limit](https://support.apple.com/en-au/102338) and keep the laptop cool and unobstructed. Battery aging still occurs.

FileVault disables [ordinary automatic login](https://support.apple.com/en-ie/102316). Apple now documents [SSH FileVault unlock after restart](https://support.apple.com/en-ca/guide/deployment/dep82064ec40/web) on Apple silicon with macOS 26+, Remote Login enabled, and an available network. This needs credentials and testing; it is not proof of fully automatic recovery or of a ready GUI session. Pre-login connectivity must not depend on a user-session VPN process. Keep FileVault enabled while evaluating recovery.

The built-in battery can bridge an outage only while the Mac remains awake and charged; the current battery sleep policy may interrupt this. The router and any network coordinator also need power for the house to remain reachable. Measure wall power for the complete setup; no idle-wattage or annual-cost measurement was made here.

If household automation later needs to survive laptop travel, reboots, or development problems, move HAOS to a small dedicated host. Keep the M5 as the speech/agent engine. This is an upgrade path, not required to start.

## Proposed evaluation sequence

1. **Software-only voice test:** Compare native STT engines, system/Piper/Kokoro voices as applicable, and five Mac actions. No Zigbee purchase needed.
2. **Existing assistant trial:** Run OpenClaw against the same commands. Optionally compare Enconvo. Verify local TTS and speech routing, rather than inferring them from a general “offline” claim.
3. **Hybrid route test:** Keep common actions local, add one cloud provider for hard requests, and confirm basic tasks still work with internet disconnected. Apply a cloud usage budget.
4. **Home test:** Start HAOS, add one supported coordinator and one light, and validate real state feedback. Add a music service/output once selected.
5. **24-hour reliability test:** Screen off and locked, music playing, quiet speech, background noise, network interruption, process crash, restart, and unplugged operation. Measure missed/false wakes and duplicate actions.

Choose existing software if it passes these checks with little glue. Choose the custom Swift frontend if low latency, bilingual behavior, local speech guarantees, or Mac action integration remain awkward. The next concrete implementation would be a small voice-and-Mac-action prototype with swappable STT/TTS and explicit local/cloud routing.

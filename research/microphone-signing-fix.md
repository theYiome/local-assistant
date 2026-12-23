# Microphone failure and UI update — 20 October 2026

The running release failed immediately after speech-recognition approval. The macOS TCC log at 12:01:19 reported that `com.yiome.local-assistant` used the hardened runtime without `com.apple.security.device.audio-input`, and explicitly denied microphone access. The previous signing check verified signature integrity, but missed this required entitlement.

Changes:

- Add audio-input entitlement to the Tauri app and the Swift helper; retain hardened runtime.
- Give the helper a fixed signing identifier.
- Expose read-only microphone, speech-recognition, and Accessibility authorization states from the actual helper.
- Recheck microphone authorization after a permission request; distinguish restricted policy from denial.
- Add allowlisted links to the corresponding macOS settings and refresh permission status when returning to the app.
- Make WebView, native window, forms, menus and dialogs dark; remove promotional headings, taglines, overview cards and the learning explainer card.

Verification:

- 18 Rust tests and TypeScript checking passed.
- Production UI, native helper and signed release bundle built successfully; Clippy passed with warnings denied.
- `scripts/check-macos-bundle.py` verified actual audio-input entitlements on both executables, hardened runtime, usage descriptions and strict deep signature verification.
- Read-only native integration verified permission-state reporting and rejection of arbitrary privacy-setting targets.
- Native app screenshot confirmed dark content and title bar; existing memory loaded.
- On the new build, TCC requested renewed approval because its stored ad-hoc code requirement belonged to the previous build. The user approved both prompts. Live capture then transcribed “Hello how are you doing” into the command field. The actual app Settings screen reports Microphone Allowed and Speech recognition Allowed. Window Control remains Denied. Permission prompts were accepted by the user, not automation.

Relevant primary documentation: [Apple hardened runtime](https://developer.apple.com/documentation/xcode/configuring-the-hardened-runtime), [Tauri bundle entitlements](https://v2.tauri.app/distribute/macos-application-bundle/#entitlements).

# Window-control permission — 20 October 2026

Reproduced the mismatch: System Settings displayed Local Assistant as enabled while the running release app reported Window Control Denied. Restarting the helper did not change the result.

The macOS entry's **Show in Finder** action selected `target/debug/bundle/macos/Local Assistant.app`. The running process was `target/release/bundle/macos/Local Assistant.app`. Both bundles previously used the same display name and identifier, despite different signatures.

Fix and prevention:

- Added a separate development configuration: **Local Assistant Dev**, identifier `com.yiome.local-assistant.dev`.
- Development and debug commands automatically use that configuration; release commands keep their existing identity.
- Added two launcher regression tests for identity separation and unchanged release arguments.
- Preserved the legacy debug app in a ZIP and removed the ambiguous generated bundle.
- Kept the current release app unchanged to preserve its working microphone and speech authorization.
- After the user authenticated with Touch ID/password, selected the actual release bundle in macOS's Add application flow. Adding over the existing record and toggling it did not replace the stale code requirement.

The read-only TCC diagnostic confirmed that the grant still required the old debug code hash. Used Apple's supported, app-scoped reset (`tccutil reset Accessibility com.yiome.local-assistant`), then added the release app through System Settings. The stored requirement now matches the current release signature; no TCC database edits were made.

Verified from the actual running app:

- Window Control reports Allowed after Refresh.
- Microphone and Speech Recognition remain Allowed.
- Close Window and Minimize Window are available.
- Opened the disposable Calculator app (95 ms), then minimized its window through the assistant (8 ms, completed).
- Show Desktop is separately marked unsupported until a system Show Desktop keyboard shortcut is configured.
- The release binary was not rebuilt or re-signed during this repair.

Primary reference: [Apple's protected-resource reset documentation](https://developer.apple.com/documentation/xcode/resetting-access-to-protected-resources-in-macos).

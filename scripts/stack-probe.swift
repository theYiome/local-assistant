// Read-only: inspect SpeechTranscriber assets and measure dispatch overhead.
// No microphone recording, asset downloads, model inference, or system changes.
// Build: xcrun swiftc -O scripts/stack-probe.swift -o /tmp/local-ai-stack-probe
import Foundation
import Speech
import AppKit
import ApplicationServices

func measure(_ count: Int, _ operation: () throws -> Void) rethrows -> [String: Double] {
    for _ in 0..<3 { try operation() }
    var samples: [Double] = []
    for _ in 0..<count {
        let start = DispatchTime.now().uptimeNanoseconds
        try operation()
        samples.append(Double(DispatchTime.now().uptimeNanoseconds - start) / 1_000_000)
    }
    samples.sort()
    return ["p50_ms": samples[(samples.count - 1) / 2],
            "p95_ms": samples[min(samples.count - 1, Int(ceil(Double(samples.count) * 0.95)) - 1)],
            "samples": Double(count)]
}

func run(_ executable: String, _ arguments: [String]) throws {
    let process = Process()
    process.executableURL = URL(fileURLWithPath: executable)
    process.arguments = arguments
    process.standardOutput = FileHandle.nullDevice
    process.standardError = FileHandle.nullDevice
    try process.run()
    process.waitUntilExit()
    guard process.terminationStatus == 0 else {
        throw NSError(domain: "StackProbe", code: Int(process.terminationStatus))
    }
}

let supported = await SpeechTranscriber.supportedLocales.map(\.identifier).sorted()
let installed = await SpeechTranscriber.installedLocales.map(\.identifier).sorted()
var appFound = false
let lookup = measure(30) {
    appFound = NSWorkspace.shared.urlForApplication(withBundleIdentifier: "com.apple.Safari") != nil
}
let spawn = try measure(20) { try run("/usr/bin/true", []) }
let script = try measure(20) { try run("/usr/bin/osascript", ["-e", "return 1"]) }
let report: [String: Any] = [
    "measured_at_utc": ISO8601DateFormatter().string(from: Date()),
    "macos": ProcessInfo.processInfo.operatingSystemVersionString,
    "speech_transcriber_available": SpeechTranscriber.isAvailable,
    "speech_transcriber_supported_locales": supported,
    "speech_transcriber_installed_locales": installed,
    "probe_process_accessibility_trusted": AXIsProcessTrusted(),
    "safari_resolves_by_bundle_identifier": appFound,
    "warm_native_app_lookup": lookup,
    "warm_process_spawn_true": spawn,
    "warm_osascript_noop": script,
    "limits": "Read-only capability/dispatch probe; not action, wake, STT, TTS or end-to-end timings. Accessibility status belongs to this probe process, not a future app."
]
let json = try JSONSerialization.data(withJSONObject: report, options: [.prettyPrinted, .sortedKeys])
print(String(decoding: json, as: UTF8.self))

// Read-only capability probe: no recording, generation, permission requests,
// personal-data access, cloud requests, or command execution.
// Run with: xcrun swift scripts/apple-capabilities.swift
import Foundation
import FoundationModels
import Speech
import AVFAudio

let model = SystemLanguageModel.default
let voices = AVSpeechSynthesisVoice.speechVoices()
var locales: [String: Any] = [:]
for identifier in ["en-US", "pl-PL"] {
    let locale = Locale(identifier: identifier)
    let recognizer = SFSpeechRecognizer(locale: locale)
    locales[identifier] = [
        "foundation_model_supported": model.supportsLocale(locale),
        "speech_recognizer_exists": recognizer != nil,
        "speech_supports_on_device": recognizer?.supportsOnDeviceRecognition ?? false,
        "tts_voices": voices.filter { $0.language == identifier }.map { $0.name }.sorted()
    ]
}
let report: [String: Any] = [
    "macos": ProcessInfo.processInfo.operatingSystemVersionString,
    "foundation_model_availability": String(describing: model.availability),
    "speech_authorization": String(describing: SFSpeechRecognizer.authorizationStatus()),
    "locales": locales
]
let data = try JSONSerialization.data(withJSONObject: report, options: [.prettyPrinted, .sortedKeys])
print(String(decoding: data, as: UTF8.self))

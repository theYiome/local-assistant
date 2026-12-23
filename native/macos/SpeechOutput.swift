import Foundation
import AVFoundation

struct SpeechConfiguration {
    var voiceID = ""
    var rate: Float = 1
    static func availableVoices() -> [AVSpeechSynthesisVoice] {
        AVSpeechSynthesisVoice.speechVoices().filter {
            ($0.language.hasPrefix("en") || $0.language.hasPrefix("pl")) &&
            ($0.identifier.hasPrefix("com.apple.voice.") || $0.identifier.hasPrefix("com.apple.siri.natural."))
        }.sorted {
            if $0.quality.rawValue != $1.quality.rawValue { return $0.quality.rawValue > $1.quality.rawValue }
            if $0.language != $1.language { return $0.language < $1.language }
            return $0.identifier < $1.identifier
        }
    }
    static func describe(_ voice: AVSpeechSynthesisVoice) -> [String: Any] {
        ["id":voice.identifier, "name":voice.name, "language":voice.language,
         "quality":voice.quality == .premium ? "premium" : voice.quality == .enhanced ? "enhanced" : "standard"]
    }
    func resolve() throws -> AVSpeechSynthesisVoice {
        if !voiceID.isEmpty {
            guard let value = AVSpeechSynthesisVoice(identifier: voiceID) else {
                throw VoiceError.message("Selected voice is unavailable. Choose another installed voice.")
            }
            return value
        }
        let voices = Self.availableVoices()
        guard let voice = voices.first(where: { $0.language == "en-US" }) ?? voices.first(where: { $0.language.hasPrefix("en") }) ?? AVSpeechSynthesisVoice(language: "en-US") else {
            throw VoiceError.message("No English speech voice is installed.")
        }
        return voice
    }
}

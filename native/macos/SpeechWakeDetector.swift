import Foundation
import AVFoundation
@preconcurrency import Speech

// Short, voice-activity-gated local recognition sessions. Audio and non-wake text
// stay in memory; this class can only signal activation, never execute a command.
@MainActor
final class SpeechWakeDetector {
    struct Control {
        var finish: () -> Void
        var cancel: () -> Void
    }
    typealias Starter = (SFSpeechAudioBufferRecognitionRequest, @escaping @Sendable (String?, Bool, String?) -> Void) throws -> Control
    private let start: Starter
    private let onWake: (String, Bool) -> Void
    private let onUpdate: (String?, Bool, String?) -> Void
    private var request: SFSpeechAudioBufferRecognitionRequest?
    private var control: Control?
    private var session: UUID?
    private var started = Date.distantPast
    private var finishDeadline: Date?
    private var retryAfter = Date.distantPast
    private var phrases: [String] = []
    private var activated = false
    private var latestText = ""
    private var endpointed = false
    private var pendingEndpoint: Date?
    private(set) var audioFrames = 0
    private(set) var framesAfterWake = 0
    private(set) var resultUpdates = 0
    private static let recognizer = SFSpeechRecognizer(locale: Locale(identifier: "en-US"))
    private(set) var checks = 0
    private(set) var matches = 0
    private(set) var lastError: String?
    private(set) var activationMS: Double?
    private(set) var finalizationMS: Double?
    var checking: Bool { session != nil }

    init(start: Starter? = nil, onWake: @escaping (String, Bool) -> Void,
         onUpdate: @escaping (String?, Bool, String?) -> Void = { _,_,_ in }) {
        self.start = start ?? Self.startNative
        self.onWake = onWake
        self.onUpdate = onUpdate
    }
    static func startNative(_ request: SFSpeechAudioBufferRecognitionRequest,
                            _ result: @escaping @Sendable (String?, Bool, String?) -> Void) throws -> Control {
        guard let recognizer,
              recognizer.isAvailable, recognizer.supportsOnDeviceRecognition else {
            throw VoiceError.message("English on-device wake recognition is unavailable.")
        }
        let task = recognizer.recognitionTask(with: request) { value, error in
            result(value?.bestTranscription.formattedString, value?.isFinal ?? false, error?.localizedDescription)
        }
        return Control(finish: { task.finish() }, cancel: { task.cancel() })
    }
    static func wakeRange(_ text: String, phrases: [String]) -> Range<String.Index>? {
        phrases.compactMap { phrase in
            let pattern = phrase == "Mimi" ? "(?:mimi|me\\s+me|mi\\s+mi)" : NSRegularExpression.escapedPattern(for: phrase)
            return text.range(of: "^\\s*(?:hey[\\s,]+)?" + pattern + "(?![\\p{L}\\p{N}'’])",
                              options: [.regularExpression, .caseInsensitive])
        }.first
    }
    static func containsWake(_ text: String, phrases: [String]) -> Bool {
        wakeRange(text, phrases: phrases) != nil
    }
    static func commandText(_ text: String, phrases: [String]) -> String {
        let value = wakeRange(text, phrases: phrases).map { String(text[$0.upperBound...]) } ?? text
        return value.trimmingCharacters(in: .whitespacesAndNewlines.union(.punctuationCharacters))
    }
    func feed(_ samples: [Float], speech: Bool, ended: Bool, preRoll: [Float], phrases: [String], now: Date = Date()) {
        if session == nil {
            guard speech, now >= retryAfter else { return }
            let id = UUID(); session = id; started = now; finishDeadline = nil; self.phrases = phrases
            activated = false; latestText = ""; endpointed = false
            pendingEndpoint = nil; audioFrames = 0; framesAfterWake = 0; resultUpdates = 0
            let request = SFSpeechAudioBufferRecognitionRequest()
            request.requiresOnDeviceRecognition = true
            request.shouldReportPartialResults = true
            // Match push-to-talk's context; biasing only the name can suppress
            // the short command that immediately follows it.
            request.contextualStrings = phrases + ["system info", "open Calculator"]
            self.request = request
            do {
                control = try start(request) { [weak self] text, final, error in
                    Task { @MainActor in self?.receive(text: text, final: final, error: error, session: id) }
                }
                checks += 1; lastError = nil
                // VAD has just confirmed onset. Preserve its lookback without
                // prepending a previous utterance to the required wake prefix.
                append(Array(preRoll.suffix(8000)))
            } catch {
                lastError = error.localizedDescription; stop(); retryAfter = now.addingTimeInterval(1)
            }
        } else if finishDeadline == nil { append(samples) }
        if speech { endpointed = false; pendingEndpoint = nil }
        if ended {
            endpointed = true
            // An isolated wake name must not end the stream before its command.
            if !activated || !Self.commandText(latestText, phrases: phrases).isEmpty { pendingEndpoint = now.addingTimeInterval(0.12) }
        }
        tick(now: now)
    }
    private func append(_ samples: [Float]) {
        guard let request, !samples.isEmpty,
              let format = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: 16000, channels: 1, interleaved: false),
              let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: AVAudioFrameCount(samples.count)) else { return }
        buffer.frameLength = AVAudioFrameCount(samples.count)
        samples.withUnsafeBufferPointer { data in buffer.floatChannelData![0].update(from: data.baseAddress!, count: samples.count) }
        request.append(buffer)
        audioFrames += samples.count
        if activated { framesAfterWake += samples.count }
    }
    private func finish(now: Date) {
        guard session != nil, finishDeadline == nil else { return }
        finishDeadline = now.addingTimeInterval(2)
        request?.endAudio(); control?.finish()
    }
    func endCapture() { finish(now: Date()) }
    func tick(now: Date = Date()) {
        guard session != nil else { return }
        if let deadline = pendingEndpoint, now >= deadline {
            pendingEndpoint = nil; finish(now: now)
        }
        if let deadline = finishDeadline, now >= deadline {
            let notify = activated
            lastError = "Speech recognition did not finalize. Please repeat the command."
            stop(); retryAfter = now.addingTimeInterval(0.1)
            if notify { onUpdate(nil, true, lastError) }
        } else if now.timeIntervalSince(started) >= (activated ? 12 : 8) { finish(now: now) }
    }
    private func receive(text: String?, final: Bool, error: String?, session id: UUID) {
        guard session == id else { return }
        resultUpdates += 1
        if let text { latestText = text }
        if !activated, error == nil, let text, Self.containsWake(text, phrases: phrases) {
            activated = true; matches += 1; activationMS = Date().timeIntervalSince(started) * 1000
            finalizationMS = nil
            if Self.commandText(text, phrases: phrases).isEmpty { pendingEndpoint = nil }
            if final { recordFinalization(); stop() }
            // Wake acknowledgement may be speculative; command execution never is.
            onWake(text, final)
            guard !final, session == id else { return }
        } else if activated {
            if final || error != nil {
                recordFinalization()
                lastError = error; stop()
            }
            onUpdate(text, final || error != nil, error)
        } else if final || error != nil {
            lastError = error; stop(); retryAfter = Date().addingTimeInterval(0.1)
        }
        if session == id, endpointed, activated, !Self.commandText(latestText, phrases: phrases).isEmpty {
            // Decoder results can lag audio. Give fresh speech enough time to
            // re-open VAD before ending on an older silence event.
            if pendingEndpoint == nil, finishDeadline == nil { pendingEndpoint = Date().addingTimeInterval(0.12) }
        }
    }
    private func recordFinalization() {
        if let deadline = finishDeadline {
            finalizationMS = max(0, Date().timeIntervalSince(deadline.addingTimeInterval(-2)) * 1000)
        }
    }
    func stop() {
        // Invalidate first: cancelling can deliver a late result from the previous session.
        session = nil; request?.endAudio(); request = nil
        let old = control; control = nil; finishDeadline = nil; pendingEndpoint = nil
        old?.cancel()
    }
}

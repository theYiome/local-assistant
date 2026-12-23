import Foundation
import AVFoundation
import AppKit
import CoreAudio
import AudioToolbox
@preconcurrency import Speech

// All inference/resampling runs here. The tap only copies into a bounded SPSC ring.
final class AudioWorker: @unchecked Sendable {
    let ring: OpaquePointer
    private let queue = DispatchQueue(label: "local-assistant.audio", qos: .userInitiated)
    private var dsp: OpaquePointer?
    private var timer: DispatchSourceTimer?
    private var mode = 0 // 0: ignore, 1: Sherpa wake, 2: command VAD, 3: speech-wake VAD
    private var dropped: UInt64 = 0
    private let deliverySlots = DispatchSemaphore(value: 64)
    private var scratch = [Float](repeating: 0, count: 4096)
    init(directory: String, keywords: String, threshold: Float, rate: Int32,
         deliver: @escaping @Sendable ([Float], Int32, UInt64, @escaping @Sendable () -> Void) -> Void) throws {
        guard let ring = la_ring_create() else { throw VoiceError.message("Audio buffer allocation failed.") }
        self.ring = ring
        dsp = la_dsp_create(directory, keywords, threshold, rate)
        guard dsp != nil else { throw VoiceError.message("Wake model could not load. Rebuild the native voice assets.") }
        let timer = DispatchSource.makeTimerSource(queue: queue)
        timer.schedule(deadline: .now(), repeating: .milliseconds(20))
        timer.setEventHandler { [weak self] in
            guard let self, let dsp = self.dsp else { return }
            // Bound each poll, and surface overflow instead of routing damaged audio.
            for _ in 0..<8 {
                let capacity = Int32(self.scratch.count)
                let count = la_ring_read(self.ring, &self.scratch, capacity)
                if count == 0 { break }
                let chunk = la_dsp_process(dsp, self.scratch, count, self.mode == 1 ? 1 : 0, (self.mode == 2 || self.mode == 3) ? 1 : 0)
                let drops = la_ring_dropped(self.ring)
                if chunk.count > 0, let samples = chunk.samples {
                    guard self.deliverySlots.wait(timeout: .now()) == .success else { self.dropped += UInt64(chunk.count); continue }
                    let slots = self.deliverySlots
                    deliver(Array(UnsafeBufferPointer(start: samples, count: Int(chunk.count))), chunk.flags, drops + self.dropped, { slots.signal() })
                }
            }
        }
        self.timer = timer; timer.resume()
    }
    func setMode(_ value: Int, seed: [Float] = []) {
        queue.async { [weak self] in
            guard let self, let dsp = self.dsp else { return }
            if self.mode != value { la_dsp_reset(dsp); self.mode = value }
            if !seed.isEmpty { la_dsp_seed_vad(dsp, seed, Int32(seed.count)) }
        }
    }
    func stop() {
        queue.sync {
            timer?.cancel(); timer = nil
            if let dsp { la_dsp_destroy(dsp); self.dsp = nil }
        }
    }
    deinit { timer?.cancel(); if let dsp { la_dsp_destroy(dsp) }; la_ring_destroy(ring) }
}

enum VoiceError: LocalizedError {
    case message(String)
    var errorDescription: String? { switch self { case let .message(text): return text } }
}

struct VoiceConfiguration {
    var phrase = "Mimi or Lulu"
    var sensitivity = 0.5
    var feedback = true
    var volume: Float = 0.45
    var device = "" // system default; explicit UID for a selected input
    static let supportedPhrases = ["Mimi or Lulu", "Mimi", "Lulu"]
    var wakePhrases: [String] { phrase == "Mimi or Lulu" ? ["Mimi", "Lulu"] : [phrase] }
    var usesSpeechWake: Bool { wakePhrases.contains("Mimi") }
    var keywords: String {
        // The English transducer also needs the phonetic ME ME path for Mimi.
        wakePhrases.map { $0 == "Mimi" ? "▁ME ▁ME @Mimi\n▁MI M I @Mimi\n" : "▁ LU LU @Lulu\n" }.joined()
    }
}

@MainActor
final class CuePlayer: NSObject, AVAudioPlayerDelegate {
    let directory: URL
    var enabled = true
    var volume: Float = 0.45
    var onOutput: ((TimeInterval) -> Void)?
    var onEvent: ((String) -> Void)?
    private var pending: [String] = []
    private var player: AVAudioPlayer?
    var busy: Bool { player != nil || !pending.isEmpty }
    init(directory: URL) { self.directory = directory }
    func play(_ name: String, preview: Bool = false) throws {
        guard ["wake", "accepted", "success", "failure", "attention"].contains(name) else { throw VoiceError.message("Unknown confirmation sound.") }
        guard enabled || preview else { return }
        guard pending.count < 10 else { return }
        pending.append(name); next()
    }
    private func next() {
        guard player == nil, !pending.isEmpty else { return }
        let name = pending.removeFirst()
        do {
            let sound = try AVAudioPlayer(contentsOf: directory.appendingPathComponent("\(name).wav"))
            sound.volume = volume; sound.delegate = self
            guard sound.prepareToPlay(), sound.play() else { throw VoiceError.message("Audio output is unavailable.") }
            player = sound; onOutput?(sound.duration + 0.25); onEvent?(name)
        } catch {
            onEvent?("playback_failed"); player = nil; pending.removeAll()
        }
    }
    nonisolated func audioPlayerDidFinishPlaying(_ player: AVAudioPlayer, successfully flag: Bool) {
        Task { @MainActor [weak self] in guard self?.player === player else { return }; self?.player = nil; self?.next() }
    }
    func stop() { pending.removeAll(); player?.stop(); player = nil }
}

func audioInputDevices() -> [[String: String]] {
    var address = AudioObjectPropertyAddress(mSelector:kAudioHardwarePropertyDevices, mScope:kAudioObjectPropertyScopeGlobal, mElement:kAudioObjectPropertyElementMain)
    var size: UInt32 = 0
    guard AudioObjectGetPropertyDataSize(AudioObjectID(kAudioObjectSystemObject), &address, 0, nil, &size) == noErr else { return [] }
    var devices = [AudioDeviceID](repeating:0, count:Int(size)/MemoryLayout<AudioDeviceID>.size)
    guard AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject), &address, 0, nil, &size, &devices) == noErr else { return [] }
    return devices.compactMap { device in
        var streams = AudioObjectPropertyAddress(mSelector:kAudioDevicePropertyStreams, mScope:kAudioDevicePropertyScopeInput, mElement:kAudioObjectPropertyElementMain)
        var bytes: UInt32 = 0
        guard AudioObjectGetPropertyDataSize(device, &streams, 0, nil, &bytes) == noErr, bytes > 0 else { return nil }
        func string(_ selector: AudioObjectPropertySelector) -> String? {
            var p = AudioObjectPropertyAddress(mSelector:selector,mScope:kAudioObjectPropertyScopeGlobal,mElement:kAudioObjectPropertyElementMain)
            var value: Unmanaged<CFString>?; var size=UInt32(MemoryLayout<Unmanaged<CFString>?>.size)
            guard AudioObjectGetPropertyData(device,&p,0,nil,&size,&value) == noErr else { return nil }
            return value?.takeRetainedValue() as String?
        }
        guard let uid=string(kAudioDevicePropertyDeviceUID), let name=string(kAudioObjectPropertyName) else { return nil }
        return ["uid":uid,"name":name]
    }
}

@MainActor
final class VoiceController {
    let engine = AVAudioEngine()
    let directory: URL
    let emit: ([String: Any]) -> Void
    let manualReply: (String, String?, String?) -> Void
    let target: () -> [String: Any]
    var configuration = VoiceConfiguration()
    lazy var speechWake = SpeechWakeDetector(onWake: { [weak self] text, final in
        self?.activateSpeechWake(text, final: final)
    }, onUpdate: { [weak self] text, final, error in
        self?.updateSpeechWake(text, final: final, error: error)
    })
    var speechWakeTurn = false
    var inputLevelDB: Float = -120
    var lastStatus = Date.distantPast
    var enabled = false
    var phase = "off"
    var error: String?
    var worker: AudioWorker?
    var captureGeneration = UUID()
    var activationGeneration = UUID()
    var turn: String?
    var manual: String?
    var targetAtWake: [String: Any] = [:]
    var request: SFSpeechAudioBufferRecognitionRequest?
    var recognition: SFSpeechRecognitionTask?
    var transcript = ""
    var preRoll: [Float] = []
    var turnStarted = Date.distantPast
    var samplesInTurn = 0
    var heardSpeech = false
    var vadEnded = false
    var finalizing = false
    var finalTimer: Task<Void, Never>?
    var endpointTimer: Task<Void, Never>?
    var watchdog: Task<Void, Never>?
    var outputUntil = Date.distantPast
    var speaking = false
    var lastFrame = Date.distantPast
    var configurationQuietUntil = Date.distantPast
    var dropped: UInt64 = 0
    var observer: NSObjectProtocol?
    var sleepObserver: NSObjectProtocol?
    var wakeObserver: NSObjectProtocol?
    var cue: ((String) -> Void)?

    init(directory: URL, emit: @escaping ([String: Any]) -> Void,
         manualReply: @escaping (String, String?, String?) -> Void,
         target: @escaping () -> [String: Any]) {
        self.directory = directory; self.emit = emit; self.manualReply = manualReply; self.target = target
        observer = NotificationCenter.default.addObserver(forName: .AVAudioEngineConfigurationChange, object: engine, queue: .main) { [weak self] _ in
            Task { @MainActor in self?.deviceChanged() }
        }
        sleepObserver = NSWorkspace.shared.notificationCenter.addObserver(forName: NSWorkspace.willSleepNotification, object: nil, queue: .main) { [weak self] _ in
            Task { @MainActor in self?.suspendForSleep() }
        }
        wakeObserver = NSWorkspace.shared.notificationCenter.addObserver(forName: NSWorkspace.didWakeNotification, object: nil, queue: .main) { [weak self] _ in
            Task { @MainActor in self?.recover() }
        }
    }
    func status() -> [String: Any] {
        ["enabled": enabled, "phase": phase, "wake_phrase": configuration.phrase,
         "error": error as Any? ?? NSNull(), "capturing": engine.isRunning, "speaking": speaking,
         "runtime": String(cString: la_runtime_version()), "dropped_samples": dropped,
         "wake_engine": configuration.usesSpeechWake ? "apple_on_device_vad" : "sherpa",
         "wake_checking": speechWake.checking, "wake_checks": speechWake.checks, "wake_matches": speechWake.matches,
         "wake_error": speechWake.lastError as Any? ?? NSNull(), "input_level_db": inputLevelDB,
         "wake_activation_ms": speechWake.activationMS as Any? ?? NSNull(),
         "wake_finalization_ms": speechWake.finalizationMS as Any? ?? NSNull(),
         "wake_audio_ms": Double(speechWake.audioFrames) / 16,
         "wake_audio_after_activation_ms": Double(speechWake.framesAfterWake) / 16,
         "wake_result_updates": speechWake.resultUpdates,
         "last_audio_age_ms": max(0, Date().timeIntervalSince(lastFrame) * 1000)]
    }
    func state(_ value: String, error: String? = nil) {
        phase = value; self.error = error
        var event = status(); event["event"] = "voice-state"; emit(event)
    }
    func authorize() async throws {
        if SFSpeechRecognizer.authorizationStatus() == .notDetermined {
            _ = await withCheckedContinuation { c in SFSpeechRecognizer.requestAuthorization { c.resume(returning: $0) } }
        }
        guard SFSpeechRecognizer.authorizationStatus() == .authorized else { throw VoiceError.message("Allow Speech Recognition for the running Local Assistant in System Settings.") }
        if AVCaptureDevice.authorizationStatus(for: .audio) == .notDetermined { _ = await AVCaptureDevice.requestAccess(for: .audio) }
        guard AVCaptureDevice.authorizationStatus(for: .audio) == .authorized else { throw VoiceError.message("Allow Microphone access for the running Local Assistant in System Settings.") }
        guard let r = SFSpeechRecognizer(locale: Locale(identifier: "en-US")), r.isAvailable, r.supportsOnDeviceRecognition else { throw VoiceError.message("English on-device speech assets are unavailable.") }
    }
    func setEnabled(_ value: Bool) async throws {
        activationGeneration = UUID(); let generation = activationGeneration
        if !value {
            enabled = false; cancelTurn("Listening disabled."); stopCapture(); state("off"); return
        }
        state("starting")
        do {
            try await authorize()
            guard generation == activationGeneration else { return }
            try startCapture(); enabled = true; arm()
        } catch {
            guard generation == activationGeneration else { return }
            enabled = false; stopCapture(); state("blocked", error: error.localizedDescription); throw error
        }
    }
    func startCapture() throws {
        if engine.isRunning { return }
        let input = engine.inputNode
        var selected = AudioDeviceID(0)
        if configuration.device.isEmpty {
            var address = AudioObjectPropertyAddress(mSelector: kAudioHardwarePropertyDefaultInputDevice, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
            var size = UInt32(MemoryLayout<AudioDeviceID>.size)
            _ = AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject), &address, 0, nil, &size, &selected)
        } else {
            var address = AudioObjectPropertyAddress(mSelector: kAudioHardwarePropertyTranslateUIDToDevice, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
            var uid: CFString = configuration.device as CFString
            withUnsafePointer(to: &uid) { pointer in
                withUnsafeMutablePointer(to: &selected) { result in
                    var translation = AudioValueTranslation(mInputData: UnsafeMutableRawPointer(mutating: pointer), mInputDataSize: UInt32(MemoryLayout<CFString>.size), mOutputData: result, mOutputDataSize: UInt32(MemoryLayout<AudioDeviceID>.size))
                    var size = UInt32(MemoryLayout<AudioValueTranslation>.size)
                    _ = AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject), &address, 0, nil, &size, &translation)
                }
            }
        }
        guard selected != 0, let unit = input.audioUnit else { throw VoiceError.message("Selected microphone is disconnected.") }
        var current = AudioDeviceID(0); var deviceSize = UInt32(MemoryLayout<AudioDeviceID>.size)
        _ = AudioUnitGetProperty(unit, kAudioOutputUnitProperty_CurrentDevice, kAudioUnitScope_Global, 0, &current, &deviceSize)
        configurationQuietUntil = Date().addingTimeInterval(0.6)
        if current != selected, AudioUnitSetProperty(unit, kAudioOutputUnitProperty_CurrentDevice, kAudioUnitScope_Global, 0, &selected, deviceSize) != noErr { throw VoiceError.message("Selected microphone is disconnected. Choose System default or reconnect it.") }
        let format = input.outputFormat(forBus: 0)
        guard format.sampleRate >= 8000, format.sampleRate <= 192000, format.channelCount > 0, format.commonFormat == .pcmFormatFloat32 else { throw VoiceError.message("Microphone has no supported Float32 audio format.") }
        captureGeneration = UUID(); let generation = captureGeneration
        let worker = try AudioWorker(directory: directory.path, keywords: configuration.keywords, threshold: Float(max(0.01, 0.5 - configuration.sensitivity * 0.5)), rate: Int32(format.sampleRate)) { [weak self] samples, flags, drops, done in
            Task { @MainActor in
                defer { done() }
                guard let self, self.captureGeneration == generation else { return }
                self.consume(samples, flags: flags, drops: drops)
            }
        }
        self.worker = worker
        input.installTap(onBus: 0, bufferSize: 1024, format: format) { buffer, _ in
            guard let data = buffer.floatChannelData else { return }
            let channels = Int(buffer.format.channelCount)
            let interleaved = buffer.format.isInterleaved
            let right = channels > 1 ? (interleaved ? data[0].advanced(by: 1) : data[1]) : nil
            la_ring_write(worker.ring, data[0], right, interleaved ? Int32(channels) : 1, Int32(buffer.frameLength))
        }
        do { engine.prepare(); try engine.start() }
        catch { input.removeTap(onBus: 0); worker.stop(); self.worker = nil; throw error }
        lastFrame = Date(); dropped = 0
        watchdog?.cancel()
        watchdog = Task { @MainActor [weak self] in
            while !Task.isCancelled {
                do { try await Task.sleep(for: .milliseconds(100)) } catch { return }
                guard let self else { return }
                if self.engine.isRunning, Date().timeIntervalSince(self.lastFrame) > 3 {
                    self.cancelTurn("Microphone stopped delivering audio."); self.stopCapture(); self.state("blocked", error: "Microphone stopped delivering audio. Retry listening."); return
                }
                if self.speechWake.checking { self.speechWake.tick() }
                if self.phase == "listening", self.turn != nil, !self.finalizing {
                    let elapsed = Date().timeIntervalSince(self.turnStarted)
                    if elapsed >= 12 { self.endCapture() }
                    else if elapsed >= 4 && !self.heardSpeech { self.complete(error: "No command heard.") }
                }
                if self.phase == "processing", Date().timeIntervalSince(self.turnStarted) > 90 {
                    self.cancelTurn("Command processing timed out."); self.cue?("failure"); self.arm()
                }
                if self.turn == nil, self.enabled, self.phase == "suspended", !self.speaking, Date() >= self.outputUntil { self.arm() }
            }
        }
    }
    func stopCapture() {
        speechWake.stop()
        captureGeneration = UUID(); watchdog?.cancel(); watchdog = nil
        if worker != nil { engine.stop(); engine.inputNode.removeTap(onBus: 0); worker?.stop(); worker = nil }
        preRoll.removeAll(keepingCapacity: true)
    }
    func arm() {
        guard enabled, turn == nil else { return }
        preRoll.removeAll(keepingCapacity: true)
        if speaking || Date() < outputUntil { worker?.setMode(0); state("suspended") }
        else { worker?.setMode(configuration.usesSpeechWake ? 3 : 1); state("armed") }
    }
    func suppressWake(_ duration: TimeInterval) {
        outputUntil = max(outputUntil, Date().addingTimeInterval(duration))
        if turn == nil && enabled { speechWake.stop(); worker?.setMode(0); state("suspended") }
    }
    func speechActive(_ active: Bool) { speaking = active; if active { suppressWake(0.25) } else { suppressWake(0.3) } }
    func consume(_ samples: [Float], flags: Int32, drops: UInt64) {
        lastFrame = Date()
        if !samples.isEmpty {
            let power = samples.reduce(Float(0)) { $0 + $1 * $1 } / Float(samples.count)
            inputLevelDB = max(-120, 10 * log10(max(1e-12, power)))
        }
        if phase == "armed", Date().timeIntervalSince(lastStatus) >= 1 {
            lastStatus = Date(); var event = status(); event["event"] = "voice-state"; emit(event)
        }
        if drops != dropped {
            dropped = drops
            if turn != nil { complete(error: "Audio buffer overflow. Please repeat the command.") }
            else { speechWake.stop(); preRoll.removeAll(keepingCapacity: true) }
            return
        }
        if phase == "armed" {
            preRoll.append(contentsOf: samples)
            if preRoll.count > 48000 { preRoll.removeFirst(preRoll.count - 48000) }
            if configuration.usesSpeechWake {
                speechWake.feed(samples, speech: flags & 2 != 0, ended: flags & 4 != 0, preRoll: preRoll, phrases: configuration.wakePhrases)
            } else if flags & 1 != 0, enabled, !speaking, Date() >= outputUntil {
                do { try beginTurn(manualID: nil, buffered: preRoll) }
                catch { state("blocked", error: error.localizedDescription); cue?("failure") }
            }
        } else if phase == "listening", !finalizing {
            if speechWakeTurn {
                preRoll.append(contentsOf: samples)
                if preRoll.count > 48000 { preRoll.removeFirst(preRoll.count - 48000) }
                speechWake.feed(samples, speech: flags & 2 != 0, ended: flags & 4 != 0, preRoll: preRoll, phrases: configuration.wakePhrases)
                return
            }
            append(samples); samplesInTurn += samples.count
            // Disregard the wake chirp's first 250 ms for endpointing, not for capture.
            if Date().timeIntervalSince(turnStarted) > 0.25, flags & 2 != 0 {
                heardSpeech = true; vadEnded = false; endpointTimer?.cancel(); endpointTimer = nil
            }
            if flags & 4 != 0 { vadEnded = true }
            if heardSpeech, flags & 4 != 0, !commandText(transcript).isEmpty { queueEndpoint() }
        }
    }
    func append(_ samples: [Float]) {
        guard let request, !samples.isEmpty, let format = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: 16000, channels: 1, interleaved: false),
              let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: AVAudioFrameCount(samples.count)) else { return }
        buffer.frameLength = AVAudioFrameCount(samples.count)
        samples.withUnsafeBufferPointer { p in buffer.floatChannelData![0].update(from: p.baseAddress!, count: samples.count) }
        request.append(buffer)
    }
    func activateSpeechWake(_ text: String, final: Bool = true) {
        guard phase == "armed", enabled, turn == nil, !speaking, Date() >= outputUntil,
              SpeechWakeDetector.containsWake(text, phrases: configuration.wakePhrases) else { return }
        if !final {
            let id = UUID().uuidString
            turn = id; manual = nil; targetAtWake = target(); transcript = text
            turnStarted = Date(); finalizing = false; speechWakeTurn = true
            heardSpeech = !commandText(text).isEmpty
            // Keep the exact decoder and capture stream that heard the wake name.
            // The command may already be arriving while the wake cue plays.
            state("listening"); emit(["event":"listening", "active":true, "turn_id":id])
            emit(["event":"transcript", "text":commandText(text), "turn_id":id]); cue?("wake")
        } else if commandText(text).isEmpty {
            // Even the first callback can finalize just the name. The command
            // may already be in flight, so replay the bounded rolling buffer.
            do { try beginTurn(manualID: nil, buffered: preRoll) }
            catch { state("blocked", error: error.localizedDescription); cue?("failure") }
        } else {
            // A combined wake+command is already final. Reuse its transcript rather
            // than starting a second recognizer with a clipped audio pre-roll.
            let id = UUID().uuidString
            turn = id; manual = nil; targetAtWake = target(); transcript = text
            turnStarted = Date(); finalizing = false
            worker?.setMode(0); state("listening")
            emit(["event":"listening", "active":true, "turn_id":id])
            emit(["event":"transcript", "text":commandText(text), "turn_id":id]); cue?("wake")
            complete()
        }
    }
    func updateSpeechWake(_ text: String?, final: Bool, error: String?) {
        guard speechWakeTurn, let id = turn, phase == "listening" || phase == "finalizing" else { return }
        if let text {
            transcript = text
            emit(["event":"transcript", "text":commandText(text), "turn_id":id])
            if !commandText(text).isEmpty { heardSpeech = true }
        }
        if let error { complete(error: error) }
        else if final {
            if commandText(transcript).isEmpty {
                // Apple may finalize the wake name itself. Preserve the rolling
                // audio during that callback and continue without a second cue.
                let buffered = preRoll
                turn = nil; speechWakeTurn = false
                do { try beginTurn(manualID: nil, buffered: buffered, playWakeCue: false) }
                catch { state("blocked", error: error.localizedDescription); cue?("failure") }
            } else { complete() }
        }
    }
    func beginTurn(manualID: String?, buffered: [Float] = [], playWakeCue: Bool = true) throws {
        guard turn == nil else { throw VoiceError.message("A voice command is already processing.") }
        speechWake.stop()
        speechWakeTurn = false
        guard let recognizer = SFSpeechRecognizer(locale: Locale(identifier: "en-US")), recognizer.isAvailable, recognizer.supportsOnDeviceRecognition else { throw VoiceError.message("English on-device recognition is unavailable.") }
        let id = UUID().uuidString
        turn = id; manual = manualID; targetAtWake = target(); transcript = ""; heardSpeech = false; vadEnded = false; finalizing = false; turnStarted = Date(); samplesInTurn = 0
        let request = SFSpeechAudioBufferRecognitionRequest(); request.requiresOnDeviceRecognition = true; request.shouldReportPartialResults = true
        request.contextualStrings = configuration.wakePhrases + ["system info", "open Calculator"]
        self.request = request; worker?.setMode(2, seed: Array(buffered.suffix(48000)))
        recognition = recognizer.recognitionTask(with: request) { [weak self] result, error in
            let text = result?.bestTranscription.formattedString
            let final = result?.isFinal ?? false
            let message = error?.localizedDescription
            Task { @MainActor in
                guard let self, self.turn == id, self.phase == "listening" || self.phase == "finalizing" else { return }
                if let text { self.transcript = text; self.emit(["event":"transcript", "text": self.commandText(text), "turn_id": id]) }
                if !self.commandText(self.transcript).isEmpty { self.heardSpeech = true; if self.vadEnded && !self.finalizing { self.queueEndpoint() } }
                if final { self.complete() }
                else if let message { self.complete(error: message) }
            }
        }
        state("listening"); emit(["event":"listening", "active":true, "turn_id":id])
        append(buffered); preRoll.removeAll(keepingCapacity: true)
        if playWakeCue { cue?("wake") }
    }
    func startManual(_ id: String) async throws {
        guard turn == nil else { throw VoiceError.message("A voice command is already processing.") }
        try await authorize(); try startCapture(); try beginTurn(manualID: id)
    }
    func commandText(_ text: String) -> String {
        guard manual == nil else { return text.trimmingCharacters(in: .whitespacesAndNewlines) }
        if configuration.usesSpeechWake { return SpeechWakeDetector.commandText(text, phrases: configuration.wakePhrases) }
        // The recognizer receives pre-roll; remove either detected name from its transcript.
        let ranges = configuration.wakePhrases.compactMap { wake in
            text.range(of: "\\b" + NSRegularExpression.escapedPattern(for: wake) + "\\b", options: [.regularExpression, .caseInsensitive])
        }
        if let range = ranges.min(by: { $0.lowerBound < $1.lowerBound }), text.distance(from: text.startIndex, to: range.lowerBound) < 60 {
            return String(text[range.upperBound...]).trimmingCharacters(in: .whitespacesAndNewlines.union(.punctuationCharacters))
        }
        return text.trimmingCharacters(in: .whitespacesAndNewlines.union(.punctuationCharacters))
    }
    func queueEndpoint() {
        guard endpointTimer == nil, !finalizing, let id = turn else { return }
        endpointTimer = Task { @MainActor [weak self] in
            do { try await Task.sleep(for: .milliseconds(120)) } catch { return }
            guard let self else { return }
            self.endpointTimer = nil
            guard self.turn == id, self.phase == "listening", self.vadEnded, self.heardSpeech else { return }
            self.endCapture()
        }
    }
    func endCapture() {
        guard turn != nil, phase == "listening", !finalizing else { return }
        endpointTimer?.cancel(); endpointTimer = nil
        finalizing = true; worker?.setMode(0); state("finalizing")
        if speechWakeTurn { speechWake.endCapture() } else { request?.endAudio(); recognition?.finish() }
        let id = turn
        finalTimer?.cancel()
        finalTimer = Task { @MainActor [weak self] in
            do { try await Task.sleep(for: .seconds(3)) } catch { return }
            guard let self, self.turn == id else { return }
            // Never execute a potentially incomplete partial result.
            self.complete(error: "Speech recognition did not finalize. Please repeat the command.")
        }
    }
    func complete(error message: String? = nil) {
        guard let id = turn, phase == "listening" || phase == "finalizing" else { return }
        finalTimer?.cancel(); finalTimer = nil
        endpointTimer?.cancel(); endpointTimer = nil
        speechWake.stop(); speechWakeTurn = false
        let text = commandText(transcript)
        let manualID = manual
        worker?.setMode(0); request?.endAudio(); recognition?.cancel(); recognition = nil; request = nil
        emit(["event":"listening", "active":false, "turn_id":id])
        let failure = message ?? (text.isEmpty ? "No command heard." : nil)
        if let manualID {
            turn = nil; manual = nil
            if failure != nil { cue?("failure") } else { cue?("accepted") }
            manualReply(manualID, failure == nil ? text : nil, failure)
            if enabled { arm() } else { stopCapture(); state("off") }
        } else if let failure {
            turn = nil; emit(["event":"voice-error", "turn_id":id, "error":failure]); state("error", error: failure); cue?("failure"); arm()
        } else {
            state("processing")
            emit(["event":"voice-command", "turn_id":id, "text":text, "target":targetAtWake])
        }
    }
    func result(_ id: String, status: String) {
        guard turn == id, phase == "processing" else { return }
        turn = nil; arm()
    }
    func cancelTurn(_ reason: String) {
        let id = turn, manualID = manual
        turn = nil; manual = nil; finalizing = false; finalTimer?.cancel(); finalTimer = nil
        endpointTimer?.cancel(); endpointTimer = nil
        speechWake.stop(); speechWakeTurn = false
        request?.endAudio(); recognition?.cancel(); request = nil; recognition = nil; worker?.setMode(0)
        if let manualID { manualReply(manualID, nil, reason) }
        if let id { emit(["event":"voice-cancelled", "turn_id":id, "error":reason]) }
    }
    func deviceChanged() {
        guard worker != nil, Date() >= configurationQuietUntil else { return }
        cancelTurn("Audio device changed. Repeat the command."); stopCapture()
        state("suspended", error: "Audio device changed.")
        Task { @MainActor [weak self] in try? await Task.sleep(for: .milliseconds(400)); self?.recover() }
    }
    func suspendForSleep() { cancelTurn("Computer is sleeping."); stopCapture(); state(enabled ? "suspended" : "off") }
    func recover() {
        guard enabled, worker == nil else { return }
        do { try startCapture(); arm() } catch { state("blocked", error: error.localizedDescription) }
    }
    func shutdown() { enabled = false; activationGeneration = UUID(); cancelTurn("Assistant is stopping."); stopCapture(); state("off") }
}

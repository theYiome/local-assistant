import Foundation
import AVFoundation

// Explicit command-line test path: offline files only, no microphone and no action dispatch.
func runWakeFixture(path: String, phrase: String) {
    do {
        guard VoiceConfiguration.supportedPhrases.contains(phrase) else { throw VoiceError.message("Unknown wake phrase.") }
        let file = try AVAudioFile(forReading: URL(fileURLWithPath: path))
        let format = file.processingFormat
        let directory = URL(fileURLWithPath: CommandLine.arguments[0]).deletingLastPathComponent().appendingPathComponent("voice-assets").path
        let config = VoiceConfiguration(phrase: phrase)
        guard let dsp = la_dsp_create(directory, CommandLine.arguments.count > 5 ? CommandLine.arguments[5] : config.keywords, CommandLine.arguments.count > 4 ? (Float(CommandLine.arguments[4]) ?? 0.25) : 0.25, Int32(format.sampleRate)),
              let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 512) else { throw VoiceError.message("Fixture engine initialization failed.") }
        defer { la_dsp_destroy(dsp) }
        var positions: [Double] = [], samples: Int64 = 0, speechFrames = 0
        var maxChunkMs: Double = 0
        let start = Date()
        while file.framePosition < file.length {
            try file.read(into: buffer, frameCount: 512)
            guard let channels = buffer.floatChannelData else { throw VoiceError.message("Fixture must decode to float audio.") }
            let n = Int(buffer.frameLength)
            var mono = [Float](repeating: 0, count: n)
            for i in 0..<n { mono[i] = channels[0][i] }
            let tick = Date()
            let chunk = la_dsp_process(dsp, mono, Int32(n), 1, 1)
            maxChunkMs = max(maxChunkMs, Date().timeIntervalSince(tick) * 1000)
            samples += Int64(n)
            if chunk.flags & 1 != 0 { positions.append(Double(samples) / format.sampleRate) }
            if chunk.flags & 2 != 0 { speechFrames += 1 }
        }
        let elapsed = Date().timeIntervalSince(start)
        let result: [String: Any] = ["file":URL(fileURLWithPath:path).lastPathComponent,"phrase":phrase,"wake_positions_seconds":positions,"duration_seconds":Double(samples)/format.sampleRate,"processing_seconds":elapsed,"max_chunk_ms":maxChunkMs,"vad_speech_chunks":speechFrames]
        let data = try JSONSerialization.data(withJSONObject: result, options: [.sortedKeys])
        print(String(data:data,encoding:.utf8)!)
    } catch { fputs("Fixture failed: \(error.localizedDescription)\n", stderr); exit(1) }
}

@MainActor
func runWorkerFixture(path: String, phrase: String, vadOnly: Bool = false) async {
    do {
        let file = try AVAudioFile(forReading: URL(fileURLWithPath:path))
        let format=file.processingFormat
        guard let buffer=AVAudioPCMBuffer(pcmFormat:format,frameCapacity:512) else {throw VoiceError.message("Fixture buffer failed.")}
        let config=VoiceConfiguration(phrase:phrase)
        let directory=URL(fileURLWithPath:CommandLine.arguments[0]).deletingLastPathComponent().appendingPathComponent("voice-assets").path
        var wakes=0, frames=0, speechChunks=0, drops:UInt64=0
        let worker=try AudioWorker(directory:directory,keywords:config.keywords,threshold:0.25,rate:Int32(format.sampleRate)) { samples,flags,dropped,done in
            let count=samples.count
            Task { @MainActor in
                defer {done()}
                frames+=count; drops=dropped
                if flags & 1 != 0 {wakes+=1}
                if flags & 2 != 0 {speechChunks+=1}
            }
        }
        worker.setMode(vadOnly ? 3 : 1)
        while file.framePosition < file.length {
            try file.read(into:buffer,frameCount:512)
            guard let data=buffer.floatChannelData else {throw VoiceError.message("Fixture has no float audio.")}
            la_ring_write(worker.ring,data[0],nil,1,Int32(buffer.frameLength))
            try await Task.sleep(for:.milliseconds(12))
        }
        try await Task.sleep(for:.milliseconds(200))
        worker.stop()
        guard (vadOnly ? (wakes==0 && speechChunks>0) : wakes==1), frames>0, drops==0 else {throw VoiceError.message("Worker regression failed: wakes=\(wakes), drops=\(drops).")}
        print("{\"worker_mode\":\(vadOnly ? 3 : 1),\"vad_speech_chunks\":\(speechChunks),\"worker_wakes\":\(wakes),\"delivered_frames\":\(frames),\"dropped_frames\":\(drops),\"microphone_used\":false}")
    } catch {fputs("Worker fixture failed: \(error.localizedDescription)\n",stderr);exit(1)}
}

@MainActor
func runVoiceTextFixture() {
    let voice = VoiceController(directory: URL(fileURLWithPath: "/unused"), emit: { _ in }, manualReply: { _,_,_ in }, target: { [:] })
    let cases = [("Mimi, system info", "system info"), ("LULU! open Calculator", "open Calculator"),
                 ("Lulu open Mimi", "open Mimi"), ("alulu system info", "alulu system info"),
                 ("Hey Computer, system info", "Hey Computer, system info")]
    for (input, expected) in cases { precondition(voice.commandText(input) == expected, input) }
    voice.configuration.phrase = "Mimi"
    precondition(voice.commandText("Lulu system info") == "Lulu system info")
    voice.manual = "manual"
    precondition(voice.commandText("Mimi system info") == "Mimi system info")
    print("{\"transcript_cases\":7,\"passed\":true,\"microphone_used\":false}")
}

@MainActor
func runSpeechWakeFixture() async {
    var results: [@Sendable (String?, Bool, String?) -> Void] = []
    var starts = 0, cancels = 0, finishes = 0, wakes = 0, updates = 0
    let wake = SpeechWakeDetector(start: { request, callback in
        precondition(request.requiresOnDeviceRecognition && request.shouldReportPartialResults)
        precondition(request.contextualStrings == ["Mimi", "system info", "open Calculator"])
        starts += 1; results.append(callback)
        return .init(finish: { finishes += 1 }, cancel: { cancels += 1 })
    }, onWake: { _,_ in wakes += 1 }, onUpdate: { _,_,_ in updates += 1 })
    let now = Date(), silence = [Float](repeating: 0, count: 512)
    func feed(_ speech: Bool, _ ended: Bool = false, at date: Date = Date()) {
        wake.feed(silence, speech: speech, ended: ended, preRoll: silence, phrases: ["Mimi"], now: date)
    }
    func flush() async { try? await Task.sleep(for: .milliseconds(20)) }
    for _ in 0..<30 { feed(false) }
    precondition(starts == 0, "Silence must not start speech recognition")
    feed(true); precondition(starts == 1 && wake.checking)
    results[0]("minimum and mimic", false, nil); await flush()
    precondition(wakes == 0)
    results[0]("Mimi", false, nil); await flush()
    precondition(wakes == 1 && wake.checking && cancels == 0, "Partial wake must acknowledge immediately and retain decoder")
    feed(false, true)
    precondition(finishes == 0, "Silence after the name must allow a following command")
    results[0]("Mimi system", false, nil); await flush()
    precondition(wakes == 1 && updates == 1 && finishes == 0)
    feed(true)
    wake.tick(now: Date().addingTimeInterval(0.13))
    precondition(finishes == 0, "Resumed speech must cancel a pending endpoint")
    feed(false, true)
    wake.tick(now: Date().addingTimeInterval(0.13))
    precondition(finishes == 1)
    results[0]("Mimi system info", true, nil); await flush()
    precondition(wakes == 1 && updates == 2 && !wake.checking && cancels == 1)
    precondition(wake.finalizationMS != nil, "Finalization timing must belong to the current command")
    results[0]("Mimi", true, nil); await flush()
    precondition(wakes == 1 && updates == 2, "Duplicate callbacks must not wake twice")
    feed(true); precondition(starts == 2)
    wake.stop(); results[1]("Mimi", true, nil); await flush()
    precondition(wakes == 1, "A muted/cancelled session cannot wake")
    feed(true, at: now.addingTimeInterval(1)); precondition(starts == 3)
    results[1]("Mimi", false, nil); await flush()
    precondition(wakes == 1 && wake.checking, "Old callbacks cannot activate a successor")
    results[2]("ordinary conversation", true, nil); await flush()
    precondition(!wake.checking && wakes == 1)
    feed(true, at: now.addingTimeInterval(2)); precondition(starts == 4)
    wake.tick(now: now.addingTimeInterval(11)); precondition(finishes == 2)
    wake.tick(now: now.addingTimeInterval(14)); precondition(!wake.checking)
    feed(true, at: now.addingTimeInterval(15)); precondition(starts == 5)
    feed(false, true, at: now.addingTimeInterval(15.5)); precondition(finishes == 2)
    wake.tick(now: now.addingTimeInterval(15.63)); precondition(finishes == 3)
    results[4]("MIMI, system info", true, nil); await flush()
    precondition(wakes == 2 && !wake.checking)
    for text in ["Mimi", "MIMI!", "Hey Mimi, system info", "me me system info", "Mi mi, system info"] {
        precondition(SpeechWakeDetector.containsWake(text, phrases: ["Mimi"]))
    }
    for text in ["minimum", "Mimic", "alumimi", "Mimi2", "Lulu", "meet me", "call Mimi later", "Mimi’s music"] {
        precondition(!SpeechWakeDetector.containsWake(text, phrases: ["Mimi"]))
    }
    precondition(SpeechWakeDetector.commandText("Hey me me, system info", phrases: ["Mimi"]) == "system info")
    var events: [[String: Any]] = [], cues: [String] = []
    var controllerCallbacks: [@Sendable (String?, Bool, String?) -> Void] = []
    var controllerStarts = 0
    let controller = VoiceController(directory: URL(fileURLWithPath: "/unused"), emit: { events.append($0) }, manualReply: { _,_,_ in }, target: { ["token":"captured-target"] })
    controller.speechWake = SpeechWakeDetector(start: { _, callback in
        controllerStarts += 1; controllerCallbacks.append(callback)
        return .init(finish: {}, cancel: {})
    }, onWake: { [weak controller] text, final in controller?.activateSpeechWake(text, final: final) },
       onUpdate: { [weak controller] text, final, error in controller?.updateSpeechWake(text, final: final, error: error) })
    controller.configuration.phrase = "Mimi"; controller.enabled = true; controller.phase = "armed"
    controller.cue = { cues.append($0) }
    controller.consume(silence, flags: 2, drops: 0)
    controllerCallbacks[0]("Mimi", false, nil); await flush()
    precondition(controller.phase == "listening" && controller.speechWakeTurn && cues == ["wake"])
    precondition(!events.contains { $0["event"] as? String == "voice-command" }, "Partial wake cannot execute")
    controller.consume(silence, flags: 2, drops: 0)
    controllerCallbacks[0]("Mimi system", false, nil); await flush()
    precondition(controllerStarts == 1, "Command must use the same recognizer as wake")
    precondition(!events.contains { $0["event"] as? String == "voice-command" }, "Partial command cannot execute")
    controller.consume(silence, flags: 4, drops: 0)
    controllerCallbacks[0]("Mimi system info", true, nil); await flush()
    let commands = events.filter { $0["event"] as? String == "voice-command" }
    precondition(commands.count == 1 && commands[0]["text"] as? String == "system info")
    precondition(events.contains { $0["event"] as? String == "transcript" && $0["text"] as? String == "system info" })
    precondition(controller.phase == "processing" && cues == ["wake"])
    controllerCallbacks[0]("Mimi system info", true, nil); await flush()
    precondition(events.filter { $0["event"] as? String == "voice-command" }.count == 1)
    controller.cancelTurn("Muted"); controller.enabled = false; controller.phase = "off"
    controllerCallbacks[0]("Mimi system info", true, nil); await flush()
    precondition(events.filter { $0["event"] as? String == "voice-command" }.count == 1)
    controller.enabled = true; controller.phase = "armed"
    controller.consume(silence, flags: 2, drops: 0)
    controllerCallbacks[1]("Mimi system", false, nil); await flush()
    controller.speechWake.tick(now: Date().addingTimeInterval(13))
    controller.speechWake.tick(now: Date().addingTimeInterval(16))
    precondition(events.contains { $0["event"] as? String == "voice-error" }, "A non-final command must fail on timeout")
    controllerCallbacks[1]("Mimi system info", true, nil); await flush()
    precondition(events.filter { $0["event"] as? String == "voice-command" }.count == 1, "A late final after timeout cannot execute")
    print("{\"speech_wake_lifecycle\":\"passed\",\"word_boundary_cases\":13,\"streaming_handoff\":\"one recognizer; early partial cue; final-only dispatch\",\"microphone_used\":false,\"recognizer\":\"injected callbacks; Apple accuracy not measured\"}")
}

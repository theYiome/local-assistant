import Foundation
import AVFoundation
import Darwin

final class RenderState: @unchecked Sendable {
    let lock = NSLock()
    var done = false, frames: AVAudioFramePosition = 0
    var first: Double?, firstSpeech: Double?, error: String?
    var file: AVAudioFile?
}
let output = URL(fileURLWithPath: CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "output/audio", isDirectory: true)
try FileManager.default.createDirectory(at: output, withIntermediateDirectories: true)
let text = "Music is open. What would you like to play?"
let defaultVoice = AVSpeechSynthesisVoice(language: "en-US")!
let ids = CommandLine.arguments.count > 2 ? Array(CommandLine.arguments.dropFirst(2)) : [defaultVoice.identifier, "com.apple.voice.premium.en-US.Ava"]
var rows: [[String: Any]] = []
for id in Array(NSOrderedSet(array: ids)) as! [String] {
    guard let voice = AVSpeechSynthesisVoice(identifier: id) else { continue }
    let synth = AVSpeechSynthesizer()
    for trial in 0..<2 {
        let state = RenderState(), start = Date()
        let label = id == "com.apple.voice.premium.en-US.Ava" ? "ava-premium" : id == "com.apple.siri.natural.en-US-F" ? "natural-us" : id == "com.apple.siri.natural.Arthur" ? "natural-uk" : "system-default"
        let path = output.appendingPathComponent("\(label)-\(trial).caf")
        let utterance = AVSpeechUtterance(string: text)
        utterance.voice = voice; utterance.rate = AVSpeechUtteranceDefaultSpeechRate
        synth.write(utterance) { audio in
            guard let pcm = audio as? AVAudioPCMBuffer else { return }
            state.lock.lock(); defer { state.lock.unlock() }
            if pcm.frameLength == 0 { state.done = true; return }
            let elapsed = Date().timeIntervalSince(start) * 1000
            if state.first == nil { state.first = elapsed }
            if state.firstSpeech == nil, let samples = pcm.floatChannelData {
                if (0..<Int(pcm.frameLength)).contains(where: { abs(samples[0][$0]) > 0.0001 }) { state.firstSpeech = elapsed }
            }
            do {
                if state.file == nil { state.file = try AVAudioFile(forWriting: path, settings: pcm.format.settings) }
                try state.file?.write(from: pcm); state.frames += AVAudioFramePosition(pcm.frameLength)
            } catch { state.error = error.localizedDescription; state.done = true }
        }
        while Date().timeIntervalSince(start) < 20 {
            state.lock.lock(); let done = state.done; state.lock.unlock()
            if done { break }
            RunLoop.current.run(until: Date().addingTimeInterval(0.01))
        }
        state.lock.lock()
        let rate = state.file?.processingFormat.sampleRate ?? 0
        state.file = nil
        let row: [String:Any] = ["voice_id":id,"name":voice.name,"quality":voice.quality.rawValue,"trial":trial,"first_buffer_ms":state.first as Any? ?? NSNull(),"first_speech_ms":state.firstSpeech as Any? ?? NSNull(),"render_ms":Date().timeIntervalSince(start)*1000,"audio_seconds":rate>0 ? Double(state.frames)/rate : 0,"completed":state.done,"error":state.error as Any? ?? NSNull(),"file":path.path]
        state.lock.unlock()
        rows.append(row)
        print(String(data:try JSONSerialization.data(withJSONObject:row,options:[.sortedKeys]),encoding:.utf8)!); fflush(stdout)
        synth.stopSpeaking(at: .immediate)
    }
}
let report:[String:Any] = ["date":"2026-10-20","text":text,"note":"PCM generation timings on this Mac, not acoustic speaker latency. Trial 0 is first use in this process, not a cold OS/cache guarantee. Naturalness requires listening.","results":rows]
try JSONSerialization.data(withJSONObject:report,options:[.prettyPrinted,.sortedKeys]).write(to:output.appendingPathComponent("native-tts-benchmark.json"))

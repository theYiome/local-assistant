// Persistent JSON-lines macOS adapter. Only named, validated operations are exposed.
import Foundation
import AppKit
import AVFoundation
@preconcurrency import Speech
import ApplicationServices
import Security
import CoreGraphics
import EventKit
import Darwin

@MainActor
final class Adapter: NSObject, AVSpeechSynthesizerDelegate {
    let eventStore = EKEventStore()
    var calendarDrafts: [String:(EKEvent,Date)] = [:]
    var idleSleepAssertion: UInt32 = 0
    let synth = AVSpeechSynthesizer()
    var currentUtterance: AVSpeechUtterance?
    var speechConfiguration = SpeechConfiguration()
    var speechRequestedAt = Date.distantPast
    var lastSpeechStartMS: Double?
    var warmSynth: AVSpeechSynthesizer?
    var warmedVoices = Set<String>()
    let assetDirectory = URL(fileURLWithPath: CommandLine.arguments[0]).deletingLastPathComponent().appendingPathComponent("voice-assets")
    lazy var cues: CuePlayer = {
        let value = CuePlayer(directory: assetDirectory)
        value.onOutput = { [weak self] duration in self?.voice.suppressWake(duration) }
        value.onEvent = { [weak self] name in self?.emit(["event":"feedback", "cue":name]) }
        return value
    }()
    lazy var voice: VoiceController = {
        let value = VoiceController(directory: assetDirectory, emit: { [weak self] event in self?.emit(event) },
            manualReply: { [weak self] id,text,error in
                if let error { self?.fail(id,error) } else { self?.reply(id,text ?? "") }
            }, target: { [weak self] in self?.captureTarget() ?? [:] })
        value.cue = { [weak self] name in try? self?.cues.play(name) }
        return value
    }()
    var voiceTargets: [String: (pid_t?, AXUIElement?, Date)] = [:]
    var observing: NSObjectProtocol?
    var lastExternalPID: pid_t?
    var apps: [[String: String]] = []
    var catalogTime = Date.distantPast
    let ownID = "com.yiome.local-assistant"
    let keyService = "com.yiome.local-assistant.planner"
    let displayLibrary = dlopen("/System/Library/PrivateFrameworks/DisplayServices.framework/DisplayServices", RTLD_LAZY)
    typealias GetBrightness = @convention(c) (CGDirectDisplayID, UnsafeMutablePointer<Float>) -> Int32
    typealias SetBrightness = @convention(c) (CGDirectDisplayID, Float) -> Int32

    override init() {
        super.init()
        synth.delegate = self
        observing = NSWorkspace.shared.notificationCenter.addObserver(forName: NSWorkspace.didActivateApplicationNotification, object: nil, queue: .main) { [weak self] note in
            guard let app = note.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication else { return }
            let pid = app.processIdentifier
            let id = app.bundleIdentifier ?? ""
            guard pid != getppid(), pid != getpid() else { return }
            Task { @MainActor in
                if !id.hasPrefix("com.yiome.local-assistant") && id != "com.apple.loginwindow" { self?.lastExternalPID = pid }
            }
        }
    }

    func emit(_ value: [String: Any]) {
        guard let data = try? JSONSerialization.data(withJSONObject: value), let line = String(data: data, encoding: .utf8) else { return }
        print(line); fflush(stdout)
    }
    func reply(_ id: String, _ result: Any) { emit(["id": id, "ok": true, "result": result]) }
    func fail(_ id: String, _ error: String) { emit(["id": id, "ok": false, "error": error]) }
    func result(_ detail: String, status: String = "completed") -> [String: String] { ["status": status, "detail": detail] }

    func builtinDisplay() -> CGDirectDisplayID? {
        var displays = [CGDirectDisplayID](repeating: 0, count: 16), count: UInt32 = 0
        guard CGGetOnlineDisplayList(16, &displays, &count) == .success else { return nil }
        return displays.prefix(Int(count)).first { CGDisplayIsBuiltin($0) != 0 }
    }
    func brightness() -> Float? {
        guard let lib = displayLibrary, let symbol = dlsym(lib, "DisplayServicesGetBrightness"), let display = builtinDisplay() else { return nil }
        let get = unsafeBitCast(symbol, to: GetBrightness.self)
        var value: Float = 0
        return get(display, &value) == 0 ? value : nil
    }
    func desktopShortcut() -> (CGKeyCode, CGEventFlags)? {
        guard let domain = UserDefaults.standard.persistentDomain(forName: "com.apple.symbolichotkeys"),
              let hotkeys = domain["AppleSymbolicHotKeys"] as? [String: Any],
              let desktop = hotkeys["36"] as? [String: Any], desktop["enabled"] as? Bool == true,
              let value = desktop["value"] as? [String: Any], let p = value["parameters"] as? [NSNumber], p.count >= 3,
              p[1].intValue >= 0, p[1].intValue < 128 else { return nil }
        return (CGKeyCode(p[1].uint16Value), CGEventFlags(rawValue: p[2].uint64Value))
    }
    func discover() -> [[String: String]] {
        let fm = FileManager.default
        let roots = ["/Applications", "/System/Applications", NSHomeDirectory() + "/Applications"]
        var found: [String: [String: String]] = [:]
        for root in roots {
            guard let e = fm.enumerator(at: URL(fileURLWithPath: root), includingPropertiesForKeys: [.isDirectoryKey], options: [.skipsHiddenFiles]) else { continue }
            while let url = e.nextObject() as? URL {
                if url.pathExtension == "app" {
                    e.skipDescendants()
                    guard let bundle = Bundle(url: url), let id = bundle.bundleIdentifier, !id.hasPrefix(ownID) else { continue }
                    let name = (bundle.object(forInfoDictionaryKey: "CFBundleDisplayName") as? String)
                        ?? (bundle.object(forInfoDictionaryKey: "CFBundleName") as? String) ?? url.deletingPathExtension().lastPathComponent
                    found[id] = ["id": id, "name": name, "path": url.path]
                } else if url.pathComponents.count > URL(fileURLWithPath: root).pathComponents.count + 3 { e.skipDescendants() }
            }
        }
        catalogTime = Date()
        apps = found.values.sorted { $0["name", default: ""].localizedCaseInsensitiveCompare($1["name", default: ""]) == .orderedAscending }
        return apps
    }
    func capabilities() -> [[String: String]] {
        let ax = AXIsProcessTrusted()
        func cap(_ id: String, _ available: Bool = true, _ reason: String = "", permission: Bool = false) -> [String: String] {
            ["id": id, "availability": available ? "available" : (permission ? "permission_required" : "unsupported"), "reason": reason]
        }
        let hasBrightness = brightness() != nil && displayLibrary.flatMap { dlsym($0, "DisplayServicesSetBrightness") } != nil
        return [cap("app.open"), cap("app.quit"), cap("audio.volume.set"),
            cap("display.brightness.set", hasBrightness, hasBrightness ? "Built-in display; undocumented DisplayServices adapter." : "No supported built-in display adapter."),
            cap("desktop.reveal", ax && desktopShortcut() != nil, ax ? "Configure a Show Desktop keyboard shortcut in macOS first." : "Accessibility permission required.", permission: !ax),
            cap("window.close", ax, ax ? "Uses the last external application's focused window." : "Accessibility permission required.", permission: !ax),
            cap("window.minimize", ax, ax ? "Uses the last external application's focused window." : "Accessibility permission required.", permission: !ax),
            cap("system.info"), cap("voice.push_to_talk", AVCaptureDevice.authorizationStatus(for: .audio) == .authorized && SFSpeechRecognizer.authorizationStatus() == .authorized, "English, on-device. Requires Microphone and Speech Recognition.", permission: true),
            cap("voice.wake_word", FileManager.default.fileExists(atPath: assetDirectory.appendingPathComponent("encoder.onnx").path), "Local speech-gated Apple recognition for Mimi; Sherpa-ONNX for Lulu. Enable in Voice settings."),
            cap("siri.app_intents", false, "App Intents packaging is not included in this first prototype.")] + dailyCapabilities() + calendarCapabilities()
    }

    func permissionStatus() -> [String: String] {
        func microphone() -> String {
            switch AVCaptureDevice.authorizationStatus(for: .audio) {
            case .authorized: return "authorized"
            case .denied: return "denied"
            case .restricted: return "restricted"
            case .notDetermined: return "not_determined"
            @unknown default: return "unknown"
            }
        }
        func speech() -> String {
            switch SFSpeechRecognizer.authorizationStatus() {
            case .authorized: return "authorized"
            case .denied: return "denied"
            case .restricted: return "restricted"
            case .notDetermined: return "not_determined"
            @unknown default: return "unknown"
            }
        }
        return ["microphone":microphone(), "speech":speech(), "accessibility":AXIsProcessTrusted() ? "authorized" : "denied"]
    }
    func captureTarget() -> [String: Any] {
        voiceTargets = voiceTargets.filter { Date().timeIntervalSince($0.value.2) < 90 }
        let token = UUID().uuidString
        let front = NSWorkspace.shared.frontmostApplication
        let external = front.flatMap { ($0.bundleIdentifier ?? "").hasPrefix(ownID) || $0.processIdentifier == getppid() ? nil : $0.processIdentifier }
        let pid = external ?? lastExternalPID
        var focused: CFTypeRef?
        if let pid, AXIsProcessTrusted() {
            let target = AXUIElementCreateApplication(pid)
            AXUIElementSetMessagingTimeout(target, 0.3)
            _ = AXUIElementCopyAttributeValue(target, kAXFocusedWindowAttribute as CFString, &focused)
        }
        let window = focused.map { unsafeBitCast($0, to: AXUIElement.self) }
        voiceTargets[token] = (pid, window, Date())
        return ["token":token]
    }
    func windowAction(_ minimize: Bool, token: String? = nil) -> [String: String] {
        guard AXIsProcessTrusted() else { return result("Accessibility permission is required.", status: "blocked") }
        let window: AXUIElement
        if let token {
            guard let (pid, captured, at) = voiceTargets[token], Date().timeIntervalSince(at) < 90,
                  let pid, NSRunningApplication(processIdentifier: pid) != nil, let captured else { return result("The window captured at wake is unavailable. Repeat the command in the target app.", status: "blocked") }
            var role: CFTypeRef?
            guard AXUIElementCopyAttributeValue(captured, kAXRoleAttribute as CFString, &role) == .success else { return result("The captured window no longer exists.", status: "blocked") }
            window = captured
        } else {
            guard let pid = lastExternalPID, NSRunningApplication(processIdentifier: pid) != nil else { return result("Switch to the target app once, then return here. No target window has been captured.", status: "blocked") }
            var value: CFTypeRef?
            guard AXUIElementCopyAttributeValue(AXUIElementCreateApplication(pid), kAXFocusedWindowAttribute as CFString, &value) == .success, let value else { return result("The target app exposes no focused window.", status: "blocked") }
            window = unsafeBitCast(value, to: AXUIElement.self)
        }
        if minimize {
            let error = AXUIElementSetAttributeValue(window, kAXMinimizedAttribute as CFString, kCFBooleanTrue)
            return result(error == .success ? "Window minimized." : "The window could not be minimized.", status: error == .success ? "completed" : "blocked")
        }
        var button: CFTypeRef?
        guard AXUIElementCopyAttributeValue(window, kAXCloseButtonAttribute as CFString, &button) == .success, let button else { return result("The window exposes no close button.", status: "blocked") }
        let error = AXUIElementPerformAction(unsafeBitCast(button, to: AXUIElement.self), kAXPressAction as CFString)
        // Closing may raise a Save dialog; never claim the window definitely disappeared.
        return result(error == .success ? "Close requested. The app may need you to respond to an unsaved-work dialog." : "Close was refused.", status: error == .success ? "pending" : "blocked")
    }
    func execute(_ p: [String: Any]) async -> [String: String] {
        if let turn = p["voice_turn"] as? String, !voice.enabled || voice.turn != turn || voice.phase != "processing" {
            return result("Voice command was cancelled before dispatch.", status:"blocked")
        }
        switch p["tool"] as? String {
        case "app.open", "app.quit":
            guard let id = p["app_id"] as? String, !id.hasPrefix(ownID), let entry = apps.first(where: { $0["id"] == id }), let path = entry["path"], FileManager.default.fileExists(atPath: path) else { return result("Application is no longer installed. Refresh discovery.", status: "blocked") }
            if p["tool"] as? String == "app.open" {
                do {
                    let opened = try await NSWorkspace.shared.openApplication(at: URL(fileURLWithPath: path), configuration: .init())
                    return result("Opened \(opened.localizedName ?? entry["name"] ?? "application").")
                } catch { return result("Could not open application: \(error.localizedDescription)", status: "blocked") }
            }
            if id == "com.apple.finder" || id == "com.apple.dock" { return result("This prototype does not quit desktop system applications.", status: "blocked") }
            let running = NSRunningApplication.runningApplications(withBundleIdentifier: id)
            if running.isEmpty { return result("\(entry["name"] ?? "App") is already closed.") }
            for app in running { if !app.terminate() { return result("The app refused a normal quit request.", status: "blocked") } }
            try? await Task.sleep(for: .milliseconds(500))
            let exited = running.allSatisfy(\.isTerminated)
            return result(exited ? "Quit \(entry["name"] ?? "app")." : "Quit requested; the app is still running and may need you to save work.", status: exited ? "completed" : "pending")
        case "audio.volume.set":
            guard let n = p["percent"] as? Int, (0...100).contains(n) else { return result("Invalid volume.", status: "blocked") }
            var error: NSDictionary?
            let script = NSAppleScript(source: "set volume output volume \(n)")!
            script.executeAndReturnError(&error)
            if error != nil { return result("System volume could not be changed.", status: "blocked") }
            let read = NSAppleScript(source: "output volume of (get volume settings)")!.executeAndReturnError(&error).int32Value
            return result(Int(read) == n ? "Volume set to \(n)%." : "Volume request returned \(read)%; this output may not support software volume.", status: Int(read) == n ? "completed" : "blocked")
        case "display.brightness.set":
            guard let n = p["percent"] as? Int, (0...100).contains(n), let lib = displayLibrary,
                  let symbol = dlsym(lib, "DisplayServicesSetBrightness"), let display = builtinDisplay() else { return result("Brightness is unavailable.", status: "blocked") }
            let set = unsafeBitCast(symbol, to: SetBrightness.self)
            guard set(display, Float(n) / 100) == 0, let read = brightness(), abs(read * 100 - Float(n)) < 3 else { return result("Brightness could not be verified.", status: "blocked") }
            return result("Brightness set to \(n)%.")
        case "desktop.reveal":
            guard AXIsProcessTrusted(), let (key, flags) = desktopShortcut() else { return result("Enable Accessibility and configure a Show Desktop keyboard shortcut.", status: "blocked") }
            let down = CGEvent(keyboardEventSource: nil, virtualKey: key, keyDown: true)
            let up = CGEvent(keyboardEventSource: nil, virtualKey: key, keyDown: false)
            down?.flags = flags; up?.flags = flags
            down?.post(tap: .cghidEventTap); up?.post(tap: .cghidEventTap)
            return result("Show Desktop shortcut sent (toggle).", status: "pending")
        case "window.close": return windowAction(false, token: p["voice_target"] as? String)
        case "window.minimize": return windowAction(true, token: p["voice_target"] as? String)
        case "system.info": return result("\(ProcessInfo.processInfo.operatingSystemVersionString). \(ProcessInfo.processInfo.processorCount) CPU cores, \(ProcessInfo.processInfo.physicalMemory / 1_073_741_824) GB memory. \(apps.count) applications discovered.")
        default: return result("Unknown tool; nothing was executed.", status: "blocked")
        }
    }

    func toolKeyQuery(_ name:String) -> [String:Any] { [kSecClass as String:kSecClassGenericPassword,kSecAttrService as String:"com.yiome.local-assistant.tools",kSecAttrAccount as String:name] }
    func toolKey(_ name:String) -> String? {
        var q=toolKeyQuery(name);q[kSecReturnData as String]=true;q[kSecMatchLimit as String]=kSecMatchLimitOne
        var result:CFTypeRef?;guard SecItemCopyMatching(q as CFDictionary,&result)==errSecSuccess,let data=result as? Data else{return nil};return String(data:data,encoding:.utf8)
    }
    func setToolKey(_ name:String,_ value:String)->OSStatus {
        let q=toolKeyQuery(name);if value.isEmpty{let s=SecItemDelete(q as CFDictionary);return s==errSecItemNotFound ? errSecSuccess:s}
        let attr=[kSecValueData as String:Data(value.utf8)];let s=SecItemUpdate(q as CFDictionary,attr as CFDictionary);if s != errSecItemNotFound{return s};var full=q;full.merge(attr){_,new in new};return SecItemAdd(full as CFDictionary,nil)
    }
    func keyQuery() -> [String: Any] { [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: keyService, kSecAttrAccount as String: "anthropic"] }
    func getKey() -> String? {
        var q = keyQuery(); q[kSecReturnData as String] = true; q[kSecMatchLimit as String] = kSecMatchLimitOne
        var value: CFTypeRef?
        guard SecItemCopyMatching(q as CFDictionary, &value) == errSecSuccess, let data = value as? Data else { return nil }
        return String(data: data, encoding: .utf8)
    }
    func setKey(_ value: String) -> OSStatus {
        let q = keyQuery()
        if value.isEmpty { let s=SecItemDelete(q as CFDictionary); return s == errSecItemNotFound ? errSecSuccess : s }
        let attrs = [kSecValueData as String: Data(value.utf8)]
        let updated = SecItemUpdate(q as CFDictionary, attrs as CFDictionary)
        if updated != errSecItemNotFound { return updated }
        var full = q; full.merge(attrs) { _,new in new }
        return SecItemAdd(full as CFDictionary, nil)
    }

    func speechStatus() -> [String: Any] {
        var value = (try? speechConfiguration.resolve()).map(SpeechConfiguration.describe) ?? [:]
        value["speaking"] = currentUtterance != nil
        value["rate"] = speechConfiguration.rate
        value["start_latency_ms"] = lastSpeechStartMS as Any? ?? NSNull()
        return value
    }
    func emitSpeechState() {
        var value = speechStatus()
        // Top-level id is reserved for JSON-lines RPC replies.
        value["voice_id"] = value.removeValue(forKey: "id")
        value["event"] = "speech-state"; emit(value)
    }
    func warmSpeech() {
        guard let voice = try? speechConfiguration.resolve(), warmedVoices.insert(voice.identifier).inserted else { return }
        let synth = AVSpeechSynthesizer(); warmSynth = synth
        let utterance = AVSpeechUtterance(string: "Ready."); utterance.voice = voice
        // Render silently once to load the selected voice before the first reply.
        synth.write(utterance) { _ in }
    }
    func stopSpeech() {
        currentUtterance = nil
        synth.stopSpeaking(at: .immediate)
        voice.speechActive(false); emitSpeechState()
    }
    func finishSpeech(_ utterance: AVSpeechUtterance) {
        // isSpeaking can remain true in Apple's completion callback.
        guard currentUtterance === utterance else { return }
        currentUtterance = nil
        voice.speechActive(false); emitSpeechState()
    }
    func speakText(_ text: String) async throws -> [String: Any] {
        let selected = try speechConfiguration.resolve()
        stopSpeech()
        let utterance = AVSpeechUtterance(string: text)
        utterance.voice = selected
        utterance.rate = AVSpeechUtteranceDefaultSpeechRate * speechConfiguration.rate
        currentUtterance = utterance; speechRequestedAt = Date(); lastSpeechStartMS = nil
        voice.speechActive(true); emitSpeechState()
        // Preserve confirmation cues, then start the spoken result without overlap.
        while cues.busy, Date().timeIntervalSince(speechRequestedAt) < 2 {
            try await Task.sleep(for: .milliseconds(20))
            guard currentUtterance === utterance else { throw VoiceError.message("Speech cancelled.") }
        }
        guard currentUtterance === utterance else { throw VoiceError.message("Speech cancelled.") }
        synth.speak(utterance)
        return speechStatus()
    }
    nonisolated func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didStart utterance: AVSpeechUtterance) {
        Task { @MainActor [weak self] in
            guard let self, self.currentUtterance === utterance else { return }
            self.lastSpeechStartMS = Date().timeIntervalSince(self.speechRequestedAt) * 1000
            self.voice.speechActive(true); self.emitSpeechState()
        }
    }
    nonisolated func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didFinish utterance: AVSpeechUtterance) {
        Task { @MainActor [weak self] in self?.finishSpeech(utterance) }
    }
    nonisolated func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didCancel utterance: AVSpeechUtterance) {
        Task { @MainActor [weak self] in self?.finishSpeech(utterance) }
    }
    func configureVoice(_ p: [String: Any]) async throws {
        guard let phrase = p["wake_phrase"] as? String, VoiceConfiguration.supportedPhrases.contains(phrase),
              let sensitivity = p["sensitivity"] as? Double, sensitivity.isFinite, (0...1).contains(sensitivity),
              let volume = p["feedback_volume"] as? Double, volume.isFinite, (0...1).contains(volume),
              let feedback = p["audio_feedback"] as? Bool, let enabled = p["enabled"] as? Bool,
              let device = p["input_device"] as? String, device.utf8.count < 256 else { throw VoiceError.message("Invalid voice settings.") }
        let changesCapture = phrase != voice.configuration.phrase || sensitivity != voice.configuration.sensitivity || device != voice.configuration.device
        if changesCapture { try await voice.setEnabled(false) }
        voice.configuration = VoiceConfiguration(phrase: phrase, sensitivity: sensitivity, feedback: feedback, volume: Float(volume), device: device)
        cues.enabled = feedback; cues.volume = Float(volume)
        if enabled != voice.enabled || (enabled && !voice.engine.isRunning) { try await voice.setEnabled(enabled) }
        guard voice.enabled == enabled else { throw VoiceError.message("Listening change was cancelled.") }
    }

    func handle(_ message: [String: Any]) async {
        guard let id = message["id"] as? String, let method = message["method"] as? String else { return }
        let p = message["params"] as? [String: Any] ?? [:]
        switch method {
        case "catalog":
            if p["rescan"] as? Bool == true || Date().timeIntervalSince(catalogTime) > 30 { _ = discover() }
            reply(id,["apps":apps,"capabilities":capabilities(),"connections":toolConnections()])
        case "permissions": reply(id,permissionStatus())
        case "open_privacy_settings":
            let urls = ["microphone":"x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone", "speech":"x-apple.systempreferences:com.apple.preference.security?Privacy_SpeechRecognition", "accessibility":"x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"]
            guard let target=p["target"] as? String, let raw=urls[target], let url=URL(string:raw) else { fail(id,"Unknown permission."); return }
            reply(id,NSWorkspace.shared.open(url))
        case "execute": reply(id,await execute(p))
        case "open_file":
            guard let path=p["path"] as? String,path.hasPrefix("/"),FileManager.default.fileExists(atPath:path)else{fail(id,"File disappeared.");return}
            let url=URL(fileURLWithPath:path)
            if p["reveal"] as? Bool == true{NSWorkspace.shared.activateFileViewerSelecting([url]);reply(id,true)}else{reply(id,NSWorkspace.shared.open(url))}
        case "open_source":
            guard let raw=p["url"] as? String,let url=URL(string:raw),["http","https"].contains(url.scheme ?? ""),url.user==nil,url.password==nil else{fail(id,"Invalid source URL.");return}
            reply(id,NSWorkspace.shared.open(url))
        case "capture_target": reply(id,captureTarget())
        case "request_media":
            guard let player=p["player_id"] as? String,["com.apple.Music","com.spotify.client"].contains(player)else{fail(id,"Unsupported player.");return}
            let status=mediaPermission(player,request:true)
            if status==noErr{reply(id,true)}else{fail(id,"Automation access was not granted (\(status)).")}
        case "request_calendar":
            do {let granted=try await eventStore.requestFullAccessToEvents();reply(id,granted)}catch{fail(id,error.localizedDescription)}
        case "connections_status":
            reply(id,toolConnections())
        case "tool_execute":
            if let turn=p["voice_turn"] as? String, !voice.enabled || voice.turn != turn || voice.phase != "processing" { reply(id,["status":"failed","detail":"Voice turn was cancelled."]); return }
            if let tool=p["tool_id"] as? String,tool.hasPrefix("calendar.") {reply(id,calendarExecute(tool,p["arguments"] as? [String:Any] ?? [:]))}else{reply(id,await dailyExecute(p))}
        case "tool_get_key":
            guard p["name"] as? String == "brave" else { fail(id,"Unknown credential."); return }
            reply(id,toolKey("brave") ?? "")
        case "tool_set_key":
            guard p["name"] as? String == "brave",let key=p["key"] as? String,key.count<500 else{fail(id,"Invalid credential.");return}
            let status=setToolKey("brave",key)
            if status==errSecSuccess{reply(id,true)}else{fail(id,"Keychain write failed (\(status)).")}
        case "tool_alert":
            guard let text=p["text"] as? String,text.count<=4000 else{fail(id,"Invalid alert.");return}
            emit(["event":"tool-alert","idempotency_key":p["id"] ?? "","text":text])
            try? cues.play("attention")
            _=try? await speakText(text)
            reply(id,true)
        case "has_key": reply(id,getKey() != nil)
        case "get_key": if let key=getKey(){reply(id,key)}else{fail(id,"No planner API key. Add one in Settings, or teach a recipe offline.")}
        case "set_key": let status=setKey(p["key"] as? String ?? ""); if status == errSecSuccess{reply(id,true)}else{fail(id,"Keychain write failed (\(status)).")}
        case "request_accessibility": _ = AXIsProcessTrustedWithOptions([kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String:true] as CFDictionary); reply(id,true)
        case "speech_voices": reply(id,SpeechConfiguration.availableVoices().map(SpeechConfiguration.describe))
        case "speech_status": reply(id,speechStatus())
        case "speech_configure":
            guard let voiceID = p["voice_id"] as? String, voiceID.utf8.count < 256,
                  let rate = p["rate"] as? Double, rate.isFinite, (0.75...1.5).contains(rate) else { fail(id,"Invalid speech settings."); return }
            let config = SpeechConfiguration(voiceID: voiceID, rate: Float(rate))
            do { _ = try config.resolve(); speechConfiguration = config; warmSpeech(); reply(id,speechStatus()) }
            catch { fail(id,error.localizedDescription) }
        case "voice_status": reply(id,voice.status())
        case "voice_devices": reply(id,audioInputDevices())
        case "voice_configure":
            do { try await configureVoice(p); reply(id,voice.status()) } catch { fail(id,error.localizedDescription) }
        case "feedback":
            do { try cues.play(p["cue"] as? String ?? "", preview: p["preview"] as? Bool == true); reply(id,true) } catch { fail(id,error.localizedDescription) }
        case "voice_result": voice.result(p["turn_id"] as? String ?? "", status: p["status"] as? String ?? "failed"); reply(id,true)
        case "voice_shutdown": stopSpeech(); warmSynth?.stopSpeaking(at: .immediate); voice.shutdown(); cues.stop(); reply(id,true)
        case "listen":
            stopSpeech()
            do { try await voice.startManual(id) } catch { fail(id,error.localizedDescription) }
        case "stop_listening": voice.endCapture(); reply(id,true)
        case "cancel_work": stopSpeech(); voice.cancelTurn("User stopped command."); reply(id,true)
        case "stop_speaking": stopSpeech(); reply(id,true)
        case "speak":
            guard let text=p["text"] as? String, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty, text.count<=3000 else { fail(id,"Invalid speech text"); return }
            do { reply(id,try await speakText(text)) } catch { fail(id,error.localizedDescription) }
        default: fail(id,"Unsupported adapter method.")
        }
    }
}

@main struct Main {
    static func main() async {
        if CommandLine.arguments.dropFirst().first == "--speech-wake-test" { await runSpeechWakeFixture(); return }
        if CommandLine.arguments.dropFirst().first == "--voice-text-test" { runVoiceTextFixture(); return }
        if CommandLine.arguments.count >= 4, CommandLine.arguments[1] == "--vad-worker-test" {
            await runWorkerFixture(path: CommandLine.arguments[2], phrase: CommandLine.arguments[3], vadOnly: true); return
        }
        if CommandLine.arguments.count >= 4, CommandLine.arguments[1] == "--worker-test" {
            await runWorkerFixture(path: CommandLine.arguments[2], phrase: CommandLine.arguments[3]); return
        }
        if CommandLine.arguments.count >= 4, CommandLine.arguments[1] == "--wake-test" {
            runWakeFixture(path: CommandLine.arguments[2], phrase: CommandLine.arguments[3]); return
        }
        let adapter = Adapter()
        do {
            for try await line in FileHandle.standardInput.bytes.lines {
                guard line.utf8.count < 100_000, let data=line.data(using:.utf8), let message=(try? JSONSerialization.jsonObject(with:data)) as? [String:Any] else { continue }
                Task { @MainActor in await adapter.handle(message) }
            }
        } catch { /* Parent closed its pipe. */ }
        adapter.voice.shutdown(); adapter.cues.stop(); adapter.synth.stopSpeaking(at: .immediate)
    }
}

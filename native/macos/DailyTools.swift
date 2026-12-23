import Foundation
import AppKit
import CoreAudio
import Carbon
import ApplicationServices
import IOKit.pwr_mgt
import Darwin

extension Adapter {
    func toolConnections()->[String:Any] {
        ["music_authorized":mediaPermission("com.apple.Music")==noErr,"spotify_authorized":mediaPermission("com.spotify.client")==noErr,"calendar_authorized":calendarAllowed(),"brave_key_configured":toolKey("brave") != nil,"keep_awake_enabled":idleSleepAssertion != 0]
    }
    func dailyCapabilities() -> [[String:String]] {
        let ax = AXIsProcessTrusted()
        let mediaReady=["com.apple.Music","com.spotify.client"].contains{!NSRunningApplication.runningApplications(withBundleIdentifier:$0).isEmpty && mediaPermission($0)==noErr}
        let available = ["app.running.list","app.active.get","app.focus","audio.volume.get","audio.volume.adjust","audio.mute.set","audio.devices.list","audio.output.select","media.players.list","media.state.get","media.play","media.pause","media.next","media.previous","media.stop","media.seek","display.list","system.health.get","system.keep_awake.set","network.status.get","clipboard.read","clipboard.write","shortcut.list"]
        var caps = available.map { ["id":$0,"availability":"available","reason":$0.hasPrefix("media.") ? "Running Music/Spotify only; per-app Automation consent may be needed. Operations are probed at execution." : "macOS adapter"] }
        if !mediaReady {
            for i in caps.indices where caps[i]["id"]?.hasPrefix("media.")==true && caps[i]["id"] != "media.players.list" {
                caps[i]["availability"]="connection_required";caps[i]["reason"]="Open Music or Spotify and connect it in Tools."
            }
        }
        caps.append(["id":"selection.get","availability":ax ? "available":"permission_required","reason":"Selected text from an accessible captured app; requires Accessibility."])
        for id in ["display.brightness.get","display.brightness.adjust"] { caps.append(["id":id,"availability":brightness() != nil ? "available":"unsupported","reason":"Built-in display; DisplayServices adapter."]) }
        return caps
    }
    func script(_ source:String) throws -> NSAppleEventDescriptor {
        guard let script=NSAppleScript(source:source) else { throw VoiceError.message("Could not compile the registered operation.") }
        var error:NSDictionary?
        let value=script.executeAndReturnError(&error)
        if let error { let number=error[NSAppleScript.errorNumber] as? Int ?? 0
            throw VoiceError.message(number == -1743 ? "Allow Automation access to the target app in System Settings, then retry." : "The app refused this operation (\(number)).") }
        return value
    }
    func audioOutput() throws -> (AudioDeviceID,Int,Bool) {
        var device=AudioDeviceID(0), size=UInt32(MemoryLayout<AudioDeviceID>.size)
        var address=AudioObjectPropertyAddress(mSelector:kAudioHardwarePropertyDefaultOutputDevice,mScope:kAudioObjectPropertyScopeGlobal,mElement:kAudioObjectPropertyElementMain)
        guard AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject),&address,0,nil,&size,&device)==noErr else {throw VoiceError.message("No output audio device.")}
        let volume=try script("output volume of (get volume settings)").int32Value
        let muted=try script("output muted of (get volume settings)").booleanValue
        return (device,Int(volume),muted)
    }
    func outputDevices() -> [[String:Any]] {
        var address=AudioObjectPropertyAddress(mSelector:kAudioHardwarePropertyDevices,mScope:kAudioObjectPropertyScopeGlobal,mElement:kAudioObjectPropertyElementMain)
        var size:UInt32=0
        guard AudioObjectGetPropertyDataSize(AudioObjectID(kAudioObjectSystemObject),&address,0,nil,&size)==noErr else{return []}
        var devices=[AudioDeviceID](repeating:0,count:Int(size)/MemoryLayout<AudioDeviceID>.size)
        let read=devices.withUnsafeMutableBytes { bytes in AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject),&address,0,nil,&size,bytes.baseAddress!) }
        guard read==noErr else{return []}
        return devices.compactMap { device in
            var streams=AudioObjectPropertyAddress(mSelector:kAudioDevicePropertyStreams,mScope:kAudioDevicePropertyScopeOutput,mElement:kAudioObjectPropertyElementMain),streamSize:UInt32=0
            guard AudioObjectGetPropertyDataSize(device,&streams,0,nil,&streamSize)==noErr,streamSize>0 else{return nil}
            var name:Unmanaged<CFString>?, uid:Unmanaged<CFString>?, strSize=UInt32(MemoryLayout<Unmanaged<CFString>?>.size)
            var property=AudioObjectPropertyAddress(mSelector:kAudioObjectPropertyName,mScope:kAudioObjectPropertyScopeGlobal,mElement:kAudioObjectPropertyElementMain)
            guard AudioObjectGetPropertyData(device,&property,0,nil,&strSize,&name)==noErr else{return nil}
            property.mSelector=kAudioDevicePropertyDeviceUID
            guard AudioObjectGetPropertyData(device,&property,0,nil,&strSize,&uid)==noErr else{return nil}
            guard let name,let uid else{return nil}
            return ["device_id":uid.takeRetainedValue() as String,"name":name.takeRetainedValue() as String,"native_id":device]
        }
    }
    func musicPlayer(_ requested:String?) throws -> String {
        let supported=["com.apple.Music","com.spotify.client"]
        let running=supported.filter{ !NSRunningApplication.runningApplications(withBundleIdentifier:$0).isEmpty }
        if let requested, !requested.isEmpty {guard running.contains(requested) else{throw VoiceError.message("That player is not running or supported. Open Music or Spotify first.")};return requested}
        guard running.count==1 else{throw VoiceError.message(running.isEmpty ? "Open Music or Spotify first. No supported player is running." : "Music and Spotify are both running. Specify the player.")}
        return running[0]
    }
    func mediaPermission(_ player:String,request:Bool=false)->OSStatus {
        guard ["com.apple.Music","com.spotify.client"].contains(player)else{return -50}
        var target=AEAddressDesc();let data=Data(player.utf8)
        let made=data.withUnsafeBytes{AECreateDesc(DescType(typeApplicationBundleID),$0.baseAddress,$0.count,&target)}
        guard made==noErr else{return OSStatus(made)};defer{AEDisposeDesc(&target)}
        return AEDeterminePermissionToAutomateTarget(&target,AEEventClass(typeWildCard),AEEventID(typeWildCard),request)
    }
    func playerState(_ player:String) throws -> [String:Any] {
        guard mediaPermission(player)==noErr else{throw VoiceError.message("Connect Music or Spotify in Tools to allow Automation access, then retry.")}

        let d=try script("tell application id \"\(player)\"\nset s to player state as string\ntry\nreturn {s, name of current track as string, artist of current track as string, player position}\non error\nreturn {s, \"\", \"\", 0}\nend try\nend tell")
        return ["player_id":player,"state":d.atIndex(1)?.stringValue ?? "unknown","title":d.atIndex(2)?.stringValue ?? "","artist":d.atIndex(3)?.stringValue ?? "","position":d.atIndex(4)?.doubleValue ?? 0]
    }
    func dailyExecute(_ p:[String:Any]) async -> [String:Any] {
        let tool=p["tool_id"] as? String ?? "",a=p["arguments"] as? [String:Any] ?? [:]
        var data:[String:Any]=[:], detail="",verification="native_observation",status="completed"
        do {
            switch tool {
            case "permissions.status": data=permissionStatus(); detail="Permission state read."
            case "app.running.list":
                let limit=max(1,min(a["limit"] as? Int ?? 20,50))
                let running=NSWorkspace.shared.runningApplications.filter{$0.activationPolicy == .regular && !($0.bundleIdentifier ?? "").hasPrefix(ownID)}
                let selected=running.prefix(limit).map{["id":$0.bundleIdentifier ?? "","name":$0.localizedName ?? "Application","active":$0.isActive] as [String:Any]}
                data=["apps":selected,"truncated":running.count>limit];detail=selected.isEmpty ? "No regular applications are running." : "Running: " + selected.compactMap{$0["name"] as? String}.joined(separator:", ")+"."
            case "app.active.get":
                let token=p["voice_target"] as? String
                let pid=token.flatMap{voiceTargets[$0]}.flatMap{Date().timeIntervalSince($0.2)<90 ? $0.0:nil} ?? lastExternalPID
                guard let pid,let app=NSRunningApplication(processIdentifier:pid) else{throw VoiceError.message("No external app was captured. Switch to the target app first.")}
                data=["app_id":app.bundleIdentifier ?? "","name":app.localizedName ?? "Application"];detail="Active app: \(app.localizedName ?? "Application")."
            case "app.focus":
                guard let id=a["app_id"] as? String,!id.hasPrefix(ownID),let app=NSRunningApplication.runningApplications(withBundleIdentifier:id).first else{throw VoiceError.message("The requested app is not running.")}
                _=app.activate(options:[]);try? await Task.sleep(for:.milliseconds(100))
                let active=NSWorkspace.shared.frontmostApplication?.processIdentifier==app.processIdentifier
                data=["app_id":id,"active":active];detail=active ? "Focused \(app.localizedName ?? "app").":"Focus requested.";status=active ? "completed":"pending"
            case "audio.volume.get":let (device,volume,muted)=try audioOutput();data=["native_device":device,"percent":volume,"muted":muted];detail="Volume \(volume)%, \(muted ? "muted":"unmuted")."
            case "audio.volume.adjust":
                guard let delta=a["delta_points"] as? Int,(-100...100).contains(delta)else{throw VoiceError.message("Invalid volume adjustment.")}
                let (_,before,_)=try audioOutput();let target=max(0,min(100,before+delta))
                let result=await execute(["tool":"audio.volume.set","percent":target]);status=result["status"] ?? "failed";detail=result["detail"] ?? "Volume change failed.";data=["before":before,"percent":target];verification="read_write_read"
            case "audio.mute.set":
                guard let muted=a["muted"] as? Bool else{throw VoiceError.message("Invalid mute state.")}
                _=try script("set volume output muted \(muted ? "true":"false")")
                let (_,volume,read)=try audioOutput();guard read==muted else{throw VoiceError.message("Mute change could not be verified.")};data=["percent":volume,"muted":read];detail=read ? "Muted.":"Unmuted.";verification="read_write_read"
            case "audio.devices.list":data=["devices":outputDevices()];detail=outputDevices().compactMap{$0["name"] as? String}.joined(separator:", ")
            case "audio.output.select":
                guard let uid=a["device_id"] as? String,let found=outputDevices().first(where:{$0["device_id"] as? String==uid}),var device=found["native_id"] as? AudioDeviceID else{throw VoiceError.message("Audio device disappeared. Refresh devices.")}
                var property=AudioObjectPropertyAddress(mSelector:kAudioHardwarePropertyDefaultOutputDevice,mScope:kAudioObjectPropertyScopeGlobal,mElement:kAudioObjectPropertyElementMain)
                guard AudioObjectSetPropertyData(AudioObjectID(kAudioObjectSystemObject),&property,0,nil,UInt32(MemoryLayout<AudioDeviceID>.size),&device)==noErr else{throw VoiceError.message("Output selection was refused.")}
                let (read,_,_)=try audioOutput();guard read==device else{throw VoiceError.message("Output change could not be verified.")};data=found;detail="Selected \(found["name"] ?? "output").";verification="read_write_read"
            case "media.players.list":
                let players=["com.apple.Music","com.spotify.client"].filter{!NSRunningApplication.runningApplications(withBundleIdentifier:$0).isEmpty}.map{["player_id":$0,"name":$0=="com.apple.Music" ? "Music":"Spotify"]}
                data=["players":players];detail=players.isEmpty ? "No supported player is running.":players.compactMap{$0["name"]}.joined(separator:", ")
            case let id where id.hasPrefix("media."):
                let player=try musicPlayer(a["player_id"] as? String)
                let before=try playerState(player)
                if tool != "media.state.get" {
                    let command:String
                    switch tool {
                    case "media.play":command="play"
                    case "media.pause":command="pause"
                    case "media.next":command="next track"
                    case "media.previous":command="previous track"
                    case "media.stop":guard player=="com.apple.Music" else{throw VoiceError.message("Spotify has no stop operation; use pause.")};command="stop"
                    case "media.seek":guard let position=a["position"] as? Double,position.isFinite,(0...86400).contains(position)else{throw VoiceError.message("Invalid position.")};command="set player position to \(position)"
                    default:throw VoiceError.message("Unsupported media operation.")
                    }
                    _=try script("tell application id \"\(player)\" to \(command)")
                    try? await Task.sleep(for:.milliseconds(150))
                }
                data=try playerState(player);let state=data["state"] as? String ?? "unknown"
                if tool=="media.state.get" {let title=data["title"] as? String ?? "";detail=title.isEmpty ? "Player is \(state).":"\(title) by \(data["artist"] as? String ?? "unknown artist"); \(state)."}
                else {let verified:Bool
                    switch tool {
                    case "media.play":verified=state=="playing"
                    case "media.pause":verified=state=="paused" || state=="stopped"
                    case "media.stop":verified=state=="stopped"
                    case "media.seek":verified=abs((data["position"] as? Double ?? -100)-(a["position"] as? Double ?? 0))<3
                    default:verified=(data["title"] as? String != before["title"] as? String) || abs((data["position"] as? Double ?? 0)-(before["position"] as? Double ?? 0))>2
                    }
                    status=verified ? "completed":"pending";verification=verified ? "player_state_after_action":"request_accepted_outcome_unverified";detail=verified ? "Playback \(state).":"Playback command sent; outcome is not verified."
                }
            case "display.list":
                var ids=[CGDirectDisplayID](repeating:0,count:16),count:UInt32=0
                guard CGGetOnlineDisplayList(16,&ids,&count) == .success else{throw VoiceError.message("Displays unavailable.")}
                data=["displays":ids.prefix(Int(count)).map{["id":$0,"built_in":CGDisplayIsBuiltin($0) != 0,"width":CGDisplayPixelsWide($0),"height":CGDisplayPixelsHigh($0)] as [String:Any]}];detail="\(count) connected displays."
            case "display.brightness.get":guard let value=brightness()else{throw VoiceError.message("Brightness is unavailable.")};data=["percent":Int((value*100).rounded())];detail="Brightness \(Int((value*100).rounded()))%."
            case "display.brightness.adjust":
                guard let delta=a["delta_points"] as? Int,(-100...100).contains(delta),let before=brightness()else{throw VoiceError.message("Brightness adjustment unavailable.")}
                let value=max(0,min(100,Int((before*100).rounded())+delta));let result=await execute(["tool":"display.brightness.set","percent":value]);status=result["status"] ?? "failed";detail=result["detail"] ?? "Brightness change failed.";data=["percent":value];verification="read_write_read"
            case "system.health.get":
                let attrs=try FileManager.default.attributesOfFileSystem(forPath:NSHomeDirectory());let free=(attrs[.systemFreeSize] as? NSNumber)?.uint64Value ?? 0
                data=["uptime_seconds":Int(ProcessInfo.processInfo.systemUptime),"memory_bytes":ProcessInfo.processInfo.physicalMemory,"storage_free_bytes":free,"thermal_state":ProcessInfo.processInfo.thermalState.rawValue];detail="\(free/1_073_741_824) GB storage free; uptime \(Int(ProcessInfo.processInfo.systemUptime/3600)) hours."
            case "system.keep_awake.set":
                guard let enabled=a["enabled"] as? Bool else{throw VoiceError.message("Specify whether to keep the computer awake.")}
                if enabled && idleSleepAssertion == 0 {
                    var assertion:IOPMAssertionID=0
                    guard IOPMAssertionCreateWithName(kIOPMAssertionTypeNoIdleSleep as CFString,IOPMAssertionLevel(kIOPMAssertionLevelOn),"Local Assistant host" as CFString,&assertion)==kIOReturnSuccess else{throw VoiceError.message("Could not prevent idle sleep.")}
                    idleSleepAssertion=assertion
                } else if !enabled && idleSleepAssertion != 0 {
                    guard IOPMAssertionRelease(idleSleepAssertion)==kIOReturnSuccess else{throw VoiceError.message("Could not release the idle-sleep assertion.")}
                    idleSleepAssertion=0
                }
                data=["enabled":idleSleepAssertion != 0,"display_may_sleep":true,"overrides_lid_close":false,"persists_after_restart":false]
                detail=enabled ? "Idle sleep prevented while the assistant runs. The display may sleep; keep the lid open.":"Idle sleep prevention released."
                verification="os_power_assertion"
            case "network.status.get":
                var head:UnsafeMutablePointer<ifaddrs>?
                guard getifaddrs(&head)==0,let first=head else{throw VoiceError.message("Network interfaces unavailable.")};defer{freeifaddrs(head)}
                var rows=[[String:String]]();var cursor:UnsafeMutablePointer<ifaddrs>?=first
                while let entry=cursor {
                    let interface=entry.pointee;cursor=interface.ifa_next
                    guard interface.ifa_flags & UInt32(IFF_UP) != 0,interface.ifa_flags & UInt32(IFF_LOOPBACK)==0,let address=interface.ifa_addr else{continue}
                    let family=Int32(address.pointee.sa_family)
                    guard family==AF_INET || family==AF_INET6 else{continue}
                    var buffer=[CChar](repeating:0,count:Int(NI_MAXHOST))
                    guard getnameinfo(address,socklen_t(address.pointee.sa_len),&buffer,socklen_t(buffer.count),nil,0,NI_NUMERICHOST)==0 else{continue}
                    let ip=String(cString:buffer)
                    if family==AF_INET6 && ip.hasPrefix("fe80:"){continue}
                    rows.append(["interface":String(cString:interface.ifa_name),"family":family==AF_INET ? "ipv4":"ipv6","address":ip])
                    if rows.count>=32{break}
                }
                data=["interfaces":rows,"internet_connectivity_verified":false];detail=rows.isEmpty ? "No active network address.":"\(rows.count) active network addresses. Internet connectivity has not been probed."
            case "clipboard.read":let value=NSPasteboard.general.string(forType:.string) ?? "";let bounded=String(value.prefix(4000));data=["text":bounded,"truncated":value.count>4000];detail=bounded.isEmpty ? "Clipboard has no plain text.":bounded
            case "clipboard.write":guard let value=a["text"] as? String,value.count<=4000 else{throw VoiceError.message("Invalid clipboard text.")};NSPasteboard.general.clearContents();guard NSPasteboard.general.setString(value,forType:.string)else{throw VoiceError.message("Clipboard write failed.")};data=["characters":value.count];detail="Copied to clipboard."
            case "selection.get":
                guard AXIsProcessTrusted(),let token=p["voice_target"] as? String,let (pid,_,at)=voiceTargets[token],Date().timeIntervalSince(at)<90,let pid else{throw VoiceError.message("Capture a target app and allow Accessibility to read selected text.")}
                var focused:CFTypeRef?,selected:CFTypeRef?
                guard AXUIElementCopyAttributeValue(AXUIElementCreateApplication(pid),kAXFocusedUIElementAttribute as CFString,&focused) == .success,let focused else{throw VoiceError.message("No accessible selected field.")}
                guard AXUIElementCopyAttributeValue(unsafeBitCast(focused,to:AXUIElement.self),kAXSelectedTextAttribute as CFString,&selected) == .success,let value=selected as? String else{throw VoiceError.message("This app does not expose selected text.")};detail=String(value.prefix(4000));data=["text":detail,"truncated":value.count>4000]
            case "shortcut.list":
                let process=Process();process.executableURL=URL(fileURLWithPath:"/usr/bin/shortcuts");process.arguments=["list"];let pipe=Pipe();process.standardOutput=pipe;process.standardError=FileHandle.nullDevice
                try process.run();let bytes=pipe.fileHandleForReading.readDataToEndOfFile();process.waitUntilExit();guard process.terminationStatus==0,bytes.count<100_000 else{throw VoiceError.message("Shortcuts list is unavailable.")};let names=String(data:bytes,encoding:.utf8)?.split(separator:"\n").prefix(50).map(String.init) ?? [];data=["shortcuts":names];detail=names.isEmpty ? "No Shortcuts found.":names.joined(separator:", ")
            default:throw VoiceError.message("Unsupported daily tool.")
            }
        } catch { return ["status":"failed","detail":error.localizedDescription,"data":[:],"verification":"not_completed"] }
        return ["status":status,"detail":detail,"data":data,"verification":verification]
    }
}

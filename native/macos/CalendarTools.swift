import Foundation
import EventKit

extension Adapter {
    func calendarAllowed()->Bool { EKEventStore.authorizationStatus(for:.event) == .fullAccess }
    func calendarCapabilities()->[[String:String]] {
        ["calendar.list","calendar.agenda","calendar.freebusy","calendar.event.prepare","calendar.event.commit"].map{["id":$0,"availability":calendarAllowed() ? "available":"permission_required","reason":"Connect Calendar in Tools. Reading requires macOS full calendar access; commits require review."]}
    }
    func calendarExecute(_ tool:String,_ a:[String:Any])->[String:Any] {
        guard calendarAllowed()else{return ["status":"failed","detail":"Connect Calendar in Tools first.","verification":"permission_denied","data":[:]]}
        func result(_ detail:String,_ data:[String:Any],_ status:String="completed")->[String:Any]{["status":status,"detail":detail,"data":data,"verification":"eventkit_observation"]}
        let formatter=ISO8601DateFormatter()
        func date(_ key:String)->Date? {guard let value=a[key] as? String else{return nil};return formatter.date(from:value)}
        switch tool {
        case "calendar.list":
            let rows=eventStore.calendars(for:.event).map{["id":$0.calendarIdentifier,"name":$0.title,"writable":$0.allowsContentModifications] as [String:Any]}
            return result(rows.compactMap{$0["name"] as? String}.joined(separator:", "),["calendars":rows])
        case "calendar.agenda","calendar.freebusy":
            guard let start=date("start"),let end=date("end"),end>start,end.timeIntervalSince(start)<=31*86400 else{return result("Use a valid RFC3339 interval of at most 31 days.",[:],"failed")}
            let id=a["calendar_id"] as? String;let calendars=id.flatMap{eventStore.calendar(withIdentifier:$0)}.map{[$0]}
            if id != nil && calendars==nil{return result("Calendar no longer exists.",[:],"failed")}
            let events=eventStore.events(matching:eventStore.predicateForEvents(withStart:start,end:end,calendars:calendars)).sorted{$0.startDate<$1.startDate}.prefix(50)
            let rows=events.map{event in var row:[String:Any]=["start":formatter.string(from:event.startDate),"end":formatter.string(from:event.endDate),"all_day":event.isAllDay];if tool=="calendar.agenda"{row["id"]=event.eventIdentifier ?? "";row["title"]=String((event.title ?? "Event").prefix(250));row["calendar_id"]=event.calendar.calendarIdentifier};return row}
            let detail=tool=="calendar.freebusy" ? "\(rows.count) busy intervals." : rows.map{"\($0["title"] ?? "Event") at \($0["start"] ?? "")"}.joined(separator:". ")
            return result(rows.isEmpty ? "No events in this interval.":detail,["events":rows,"truncated":rows.count==50])
        case "calendar.event.prepare":
            guard let start=date("start"),let end=date("end"),end>start,end.timeIntervalSince(start)<=7*86400,let title=a["title"] as? String,title.count<=250,let calID=a["calendar_id"] as? String,let calendar=eventStore.calendar(withIdentifier:calID),calendar.allowsContentModifications else{return result("Select a writable calendar and valid title/start/end.",[:],"failed")}
            let event=EKEvent(eventStore:eventStore);event.calendar=calendar;event.title=title;event.startDate=start;event.endDate=end
            let token=UUID().uuidString;calendarDrafts=calendarDrafts.filter{Date().timeIntervalSince($0.value.1)<300};calendarDrafts[token]=(event,Date())
            return result("Draft: \(title), \(formatter.string(from:start)) to \(formatter.string(from:end)), in \(calendar.title). Not saved.",["draft_id":token,"title":title,"start":formatter.string(from:start),"end":formatter.string(from:end),"calendar":calendar.title,"attendees":[],"expires_in_seconds":300])
        case "calendar.event.commit":
            guard let token=a["draft_id"] as? String,let (event,at)=calendarDrafts.removeValue(forKey:token),Date().timeIntervalSince(at)<300 else{return result("Draft expired or already used. Prepare and review a fresh draft.",[:],"failed")}
            do {try eventStore.save(event,span:.thisEvent,commit:true)
                guard let ident=event.eventIdentifier,eventStore.event(withIdentifier:ident) != nil else{return result("Save requested; event could not be read back.",[:],"pending")}
                return result("Created \(event.title ?? "event").",["event_id":ident,"title":event.title ?? "Event","start":formatter.string(from:event.startDate)])
            }catch{return result("Calendar save failed: \(error.localizedDescription)",[:],"failed")}
        default:return result("Unsupported calendar operation.",[:],"failed")
        }
    }
}

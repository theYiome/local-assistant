use crate::{limit, text, Call, Output};
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::path::Path;
use uuid::Uuid;

pub struct Store {
    pub db: Connection,
}
fn err(e: impl std::fmt::Display) -> String {
    format!("Local tool store: {e}")
}
fn id() -> String {
    Uuid::new_v4().to_string()
}
impl Store {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(err)?;
        }
        let db = Connection::open(path).map_err(err)?;
        db.busy_timeout(std::time::Duration::from_secs(2))
            .map_err(err)?;
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;
        CREATE TABLE IF NOT EXISTS journal(id TEXT PRIMARY KEY,tool TEXT NOT NULL,fingerprint TEXT NOT NULL,status TEXT NOT NULL,result TEXT,at INTEGER NOT NULL);
        CREATE TABLE IF NOT EXISTS docs(id TEXT PRIMARY KEY,kind TEXT NOT NULL,title TEXT NOT NULL,body TEXT NOT NULL,list_name TEXT NOT NULL DEFAULT '',done INTEGER NOT NULL DEFAULT 0,revision INTEGER NOT NULL DEFAULT 1,created_at INTEGER NOT NULL,due INTEGER,notified INTEGER NOT NULL DEFAULT 0);
        CREATE VIRTUAL TABLE IF NOT EXISTS docs_fts USING fts5(id UNINDEXED,title,body);
        CREATE TRIGGER IF NOT EXISTS docs_ai AFTER INSERT ON docs BEGIN INSERT INTO docs_fts(id,title,body) VALUES(new.id,new.title,new.body); END;
        CREATE TRIGGER IF NOT EXISTS docs_ad AFTER DELETE ON docs BEGIN DELETE FROM docs_fts WHERE id=old.id; END;
        CREATE TRIGGER IF NOT EXISTS docs_au AFTER UPDATE ON docs BEGIN DELETE FROM docs_fts WHERE id=old.id; INSERT INTO docs_fts(id,title,body) VALUES(new.id,new.title,new.body); END;
        CREATE TABLE IF NOT EXISTS timers(id TEXT PRIMARY KEY,label TEXT NOT NULL,state TEXT NOT NULL,deadline INTEGER NOT NULL,remaining INTEGER NOT NULL,kind TEXT NOT NULL,notified INTEGER NOT NULL DEFAULT 0);
        CREATE TABLE IF NOT EXISTS browser_jobs(id TEXT PRIMARY KEY,body TEXT NOT NULL,expires INTEGER NOT NULL,state TEXT NOT NULL DEFAULT 'pending',result TEXT);
        CREATE TABLE IF NOT EXISTS roots(id TEXT PRIMARY KEY,path TEXT NOT NULL UNIQUE);
        CREATE TABLE IF NOT EXISTS cache(key TEXT PRIMARY KEY,body TEXT NOT NULL,expires INTEGER NOT NULL);").map_err(err)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for p in [
                path.to_path_buf(),
                std::path::PathBuf::from(format!("{}-wal", path.display())),
                std::path::PathBuf::from(format!("{}-shm", path.display())),
            ] {
                if p.exists() {
                    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o600))
                        .map_err(err)?;
                }
            }
        }
        Ok(Self { db })
    }
    /// Reservation precedes every side effect. Incomplete reservations are deliberately not replayed.
    pub fn reserve(&self, request: &str, call: &Call) -> Result<Option<Output>, String> {
        use sha2::{Digest, Sha256};
        let fingerprint = format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(call).map_err(err)?)
        );
        let previous: Option<(String, String, Option<String>)> = self
            .db
            .query_row(
                "SELECT fingerprint,status,result FROM journal WHERE id=?1",
                [request],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(err)?;
        if let Some((hash, status, result)) = previous {
            if hash != fingerprint {
                return Err("Request ID was already used for different arguments.".into());
            }
            return Ok(Some(if let Some(result) = result {
                serde_json::from_str(&result).map_err(err)?
            } else {
                let mut out = Output::error(
                    request,
                    if status == "started" {
                        "Previous execution was interrupted; outcome is unknown and was not retried."
                    } else {
                        "Previous execution was already recorded; detailed output expired. Nothing was retried."
                    },
                );
                out.status = if status == "started" {
                    "unknown".into()
                } else {
                    status
                };
                out.verification = "journal_record".into();
                out.data = json!({"detailed_output_expired":true});
                out
            }));
        }
        self.db
            .execute(
                "INSERT INTO journal(id,tool,fingerprint,status,at) VALUES(?1,?2,?3,'started',?4)",
                params![request, call.tool_id, fingerprint, Utc::now().timestamp()],
            )
            .map_err(err)?;
        Ok(None)
    }
    pub fn finish(&self, out: &Output) -> Result<(), String> {
        self.db
            .execute(
                "UPDATE journal SET status=?2,result=?3 WHERE id=?1",
                params![
                    out.request_id,
                    out.status,
                    serde_json::to_string(out).map_err(err)?
                ],
            )
            .map_err(err)?;
        Ok(())
    }
    /// Reclaim expired evidence/jobs, while retaining journal fingerprints so
    /// cleanup can never turn an old mutation ID into a fresh execution.
    pub fn maintain(&self) -> Result<(), String> {
        if self.cache_get("maintenance:last").is_some() {
            return Ok(());
        }
        let seconds = Utc::now().timestamp();
        self.db.execute_batch("BEGIN IMMEDIATE").map_err(err)?;
        let cleaned = (|| {
            self.db.execute("DELETE FROM cache WHERE key IN (SELECT key FROM cache WHERE expires<=?1 LIMIT 1000)",[seconds]).map_err(err)?;
            self.db.execute("DELETE FROM browser_jobs WHERE id IN (SELECT id FROM browser_jobs WHERE expires<?1 LIMIT 500)",[(seconds-86400)*1000]).map_err(err)?;
            self.db.execute("UPDATE journal SET result=NULL WHERE id IN (SELECT id FROM journal WHERE at<?1 AND result IS NOT NULL LIMIT 500)",[seconds-30*86400]).map_err(err)?;
            self.db.execute("DELETE FROM timers WHERE id IN (SELECT id FROM timers WHERE deadline<?1 AND (notified=1 OR state='cancelled') LIMIT 500)",[seconds-30*86400]).map_err(err)?;
            self.cache_put("maintenance:last", &json!({"at":seconds}), 3600)?;
            Ok::<(), String>(())
        })();
        if let Err(error) = cleaned {
            let _ = self.db.execute_batch("ROLLBACK");
            return Err(error);
        }
        let result = self.db.execute_batch("COMMIT").map_err(err);
        if result.is_err() {
            let _ = self.db.execute_batch("ROLLBACK");
        }
        result
    }
    pub fn cache_get(&self, key: &str) -> Option<Value> {
        let value: Option<String> = self
            .db
            .query_row(
                "SELECT body FROM cache WHERE key=?1 AND expires>?2",
                params![key, Utc::now().timestamp()],
                |r| r.get(0),
            )
            .optional()
            .ok()?;
        value.and_then(|s| serde_json::from_str(&s).ok())
    }
    pub fn cache_put(&self, key: &str, value: &Value, seconds: i64) -> Result<(), String> {
        self.db.execute("INSERT INTO cache(key,body,expires) VALUES(?1,?2,?3) ON CONFLICT(key) DO UPDATE SET body=excluded.body,expires=excluded.expires",params![key,value.to_string(),Utc::now().timestamp()+seconds]).map_err(err)?;
        Ok(())
    }
    pub fn run(&self, request: &str, call: &Call) -> Result<Output, String> {
        crate::validate(&call.tool_id, &call.arguments)?;
        let a = &call.arguments;
        let tool = call.tool_id.as_str();
        let now = Utc::now().timestamp();
        let out = match tool {
            "time.get" => {
                let zone = text(a, "timezone");
                if zone.is_empty() {
                    let time = chrono::Local::now();
                    return Ok(Output::completed(
                        request,
                        time.format("%A, %-d %B %Y, %H:%M").to_string(),
                        crate::clock_context(),
                    ));
                }
                let zone = &zone;
                let tz: chrono_tz::Tz = zone.parse().map_err(|_| "Unknown IANA timezone.")?;
                let time = Utc::now().with_timezone(&tz);
                Output::completed(
                    request,
                    time.format("%A, %-d %B %Y, %H:%M %Z").to_string(),
                    json!({"time":time.to_rfc3339(),"timezone":zone}),
                )
            }
            "calculate" => {
                let expr = text(a, "expression");
                if expr.len() > 300 {
                    return Err("Expression is too long.".into());
                }
                let value = meval::eval_str(&expr).map_err(|_| "Invalid arithmetic expression.")?;
                if !value.is_finite() {
                    return Err("Calculation is undefined or outside the numeric range.".into());
                }
                Output::completed(
                    request,
                    format!("{value}"),
                    json!({"value":value,"expression":expr}),
                )
            }
            "units.convert" => {
                let value = a["value"].as_f64().unwrap();
                let from = text(a, "from_unit");
                let to = text(a, "to_unit");
                let n = convert(value, &from, &to)?;
                Output::completed(request, format!("{n} {to}"), json!({"value":n,"unit":to}))
            }
            "timer.create" | "alarm.schedule" => {
                let deadline = if tool == "alarm.schedule" {
                    parse_due(&text(a, "when"), now)?
                } else {
                    now + a["seconds"].as_i64().unwrap()
                };
                let kind = if tool.starts_with("alarm") {
                    "alarm"
                } else {
                    "timer"
                };
                let label = text(a, "label");
                let label = if label.is_empty() {
                    kind.to_owned()
                } else {
                    label
                };
                let ident = id();
                self.db.execute("INSERT INTO timers(id,label,state,deadline,remaining,kind) VALUES(?1,?2,'active',?3,?4,?5)",params![ident,label,deadline,deadline-now,kind]).map_err(err)?;
                Output::completed(
                    request,
                    format!(
                        "{} set for {}.",
                        label,
                        DateTime::from_timestamp(deadline, 0)
                            .unwrap()
                            .with_timezone(&chrono::Local)
                            .format("%H:%M:%S")
                    ),
                    json!({"id":ident,"label":label,"deadline":deadline,"seconds":deadline-now,"sleep_policy":"alert_on_resume"}),
                )
            }
            "timer.list" => {
                let mut stmt=self.db.prepare("SELECT id,label,state,deadline,remaining,kind FROM timers WHERE state IN ('active','paused') ORDER BY deadline LIMIT 50").map_err(err)?;
                let rows=stmt.query_map([],|r|{let deadline:i64=r.get(3)?;let state:String=r.get(2)?;let remaining:i64=if state=="paused"{r.get(4)?}else{(deadline-now).max(0)};Ok(json!({"id":r.get::<_,String>(0)?,"label":r.get::<_,String>(1)?,"state":state,"remaining_seconds":remaining,"kind":r.get::<_,String>(5)?}))}).map_err(err)?.collect::<Result<Vec<_>,_>>().map_err(err)?;
                let detail = if rows.is_empty() {
                    "No active timers or alarms.".into()
                } else {
                    rows.iter()
                        .map(|v| {
                            format!(
                                "{}: {} seconds, {}",
                                v["label"].as_str().unwrap(),
                                v["remaining_seconds"],
                                v["state"].as_str().unwrap()
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(". ")
                };
                Output::completed(request, detail, json!({"timers":rows}))
            }
            "timer.control" | "alarm.cancel" => {
                let mut ident = text(
                    a,
                    if tool == "alarm.cancel" {
                        "alarm_id"
                    } else {
                        "timer_id"
                    },
                );
                if ident.is_empty() {
                    let mut stmt=self.db.prepare("SELECT id FROM timers WHERE state IN ('active','paused') AND kind='timer' LIMIT 2").map_err(err)?;
                    let ids = stmt
                        .query_map([], |r| r.get::<_, String>(0))
                        .map_err(err)?
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(err)?;
                    if ids.len() != 1 {
                        return Err(
                            "Specify a timer ID; there is not exactly one active timer.".into()
                        );
                    }
                    ident = ids[0].clone();
                }
                let (state, deadline, remaining): (String, i64, i64) = self
                    .db
                    .query_row(
                        "SELECT state,deadline,remaining FROM timers WHERE id=?1",
                        [&ident],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .map_err(|_| "Timer not found.")?;
                let op = if tool == "alarm.cancel" {
                    "cancel".into()
                } else {
                    text(a, "operation")
                };
                let (new, deadline, left) = match op.as_str() {
                    "cancel" => ("cancelled", deadline, 0),
                    "pause" if state == "active" => ("paused", deadline, (deadline - now).max(0)),
                    "resume" if state == "paused" => ("active", now + remaining, remaining),
                    _ => return Err("Timer is not in the required state.".into()),
                };
                self.db
                    .execute(
                        "UPDATE timers SET state=?2,deadline=?3,remaining=?4 WHERE id=?1",
                        params![ident, new, deadline, left],
                    )
                    .map_err(err)?;
                Output::completed(
                    request,
                    format!("Timer {new}."),
                    json!({"id":ident,"state":new}),
                )
            }
            "note.create" | "memory.remember" | "task.add" | "reminder.create" => {
                let kind = tool.split('.').next().unwrap();
                let ident = id();
                let body = text(a, "text");
                let title = text(a, "title");
                let list = text(a, "list");
                let due = if a.get("due").is_some() {
                    Some(parse_due(&text(a, "due"), now)?)
                } else {
                    None
                };
                self.db.execute("INSERT INTO docs(id,kind,title,body,list_name,created_at,due) VALUES(?1,?2,?3,?4,?5,?6,?7)",params![ident,kind,title,body,list,now,due]).map_err(err)?;
                Output::completed(
                    request,
                    if kind == "reminder" {
                        due.and_then(|seconds| DateTime::from_timestamp(seconds, 0))
                            .map(|time| {
                                time.with_timezone(&chrono::Local)
                                    .format("Reminder set for %-d %B %Y at %H:%M.")
                                    .to_string()
                            })
                            .unwrap_or_else(|| "Reminder saved without an alert time.".into())
                    } else {
                        format!(
                            "{} saved.",
                            match kind {
                                "note" => "Note",
                                "task" => "Task",
                                _ => "Memory",
                            }
                        )
                    },
                    json!({"id":ident,"kind":kind,"revision":1,"due":due}),
                )
            }
            "note.search" | "memory.search" | "task.list" | "reminder.list" => {
                let kind = tool.split('.').next().unwrap();
                let mut stmt=self.db.prepare("SELECT id,title,body,revision,due,list_name FROM docs WHERE kind=?1 AND done=0 AND (?2='' OR list_name=?2) AND (?3='' OR id IN (SELECT id FROM docs_fts WHERE docs_fts MATCH ?3)) ORDER BY created_at DESC LIMIT ?4").map_err(err)?;
                let q = text(a, "query");
                let terms: Vec<_> = q
                    .split_whitespace()
                    .filter(|w| w.chars().any(char::is_alphanumeric))
                    .take(12)
                    .map(|w| format!("\"{}\"", w.replace('"', "\"\"")))
                    .collect();
                let query = terms.join(" OR ");
                let list = text(a, "list");
                let rows = stmt
                    .query_map(params![kind, list, query, limit(a)], doc_row)
                    .map_err(err)?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(err)?;
                let detail = if rows.is_empty() {
                    "No matching items.".into()
                } else {
                    rows.iter()
                        .take(10)
                        .map(|r| {
                            r["text"]
                                .as_str()
                                .unwrap()
                                .chars()
                                .take(200)
                                .collect::<String>()
                        })
                        .collect::<Vec<_>>()
                        .join(". ")
                };
                Output::completed(request, detail, json!({"items":rows}))
            }
            "note.read" => {
                let row=self.db.query_row("SELECT id,title,body,revision,due,list_name FROM docs WHERE id=?1 AND kind='note'",[text(a,"note_id")],doc_row).map_err(|_|"Note not found.")?;
                Output::completed(request, row["text"].as_str().unwrap(), row.clone())
            }
            "note.append" => {
                let changed=self.db.execute("UPDATE docs SET body=body||char(10)||?2,revision=revision+1 WHERE id=?1 AND kind='note' AND revision=?3 AND length(body)+length(?2)<16000",params![text(a,"note_id"),text(a,"text"),a["revision"].as_i64().unwrap()]).map_err(err)?;
                if changed == 0 {
                    return Err(
                        "Note changed, is too large, or no longer exists. Read it again.".into(),
                    );
                }
                Output::completed(
                    request,
                    "Note updated.",
                    json!({"revision":a["revision"].as_i64().unwrap()+1}),
                )
            }
            "task.complete" | "reminder.complete" | "memory.forget" => {
                let kind = tool.split('.').next().unwrap();
                let ident = text(a, &format!("{kind}_id"));
                let sql = if kind == "memory" {
                    "DELETE FROM docs WHERE id=?1 AND kind=?2"
                } else {
                    "UPDATE docs SET done=1,revision=revision+1 WHERE id=?1 AND kind=?2"
                };
                if self.db.execute(sql, params![ident, kind]).map_err(err)? == 0 {
                    return Err("Item not found.".into());
                }
                Output::completed(
                    request,
                    if kind == "memory" {
                        "Memory forgotten."
                    } else {
                        "Marked complete."
                    },
                    json!({"id":ident}),
                )
            }
            "history.inspect" => {
                let mut stmt=self.db.prepare("SELECT id,tool,status,at FROM journal ORDER BY at DESC,rowid DESC LIMIT ?1").map_err(err)?;
                let rows=stmt.query_map([limit(a)],|r|Ok(json!({"id":r.get::<_,String>(0)?,"tool":r.get::<_,String>(1)?,"status":r.get::<_,String>(2)?,"at":r.get::<_,i64>(3)?}))).map_err(err)?.collect::<Result<Vec<_>,_>>().map_err(err)?;
                Output::completed(
                    request,
                    format!("{} recent tool calls.", rows.len()),
                    json!({"calls":rows}),
                )
            }
            _ => return Err("Tool does not use the local store.".into()),
        };
        Ok(out)
    }
    pub fn due(&self) -> Result<Vec<Value>, String> {
        let now = Utc::now().timestamp();
        let mut out = vec![];
        let mut stmt=self.db.prepare("SELECT id,label,kind FROM timers WHERE state='active' AND deadline<=?1 AND notified=0 LIMIT 20").map_err(err)?;
        for row in stmt.query_map([now],|r|Ok(json!({"id":r.get::<_,String>(0)?,"text":r.get::<_,String>(1)?,"kind":r.get::<_,String>(2)?}))).map_err(err)?{out.push(row.map_err(err)?);}
        let mut stmt=self.db.prepare("SELECT id,body FROM docs WHERE kind='reminder' AND done=0 AND due<=?1 AND notified=0 LIMIT 20").map_err(err)?;
        for row in stmt.query_map([now],|r|Ok(json!({"id":r.get::<_,String>(0)?,"text":r.get::<_,String>(1)?,"kind":"reminder"}))).map_err(err)?{out.push(row.map_err(err)?);}
        Ok(out)
    }
    pub fn delivered(&self, value: &Value) -> Result<(), String> {
        let ident = text(value, "id");
        self.db
            .execute(
                if value["kind"] == "reminder" {
                    "UPDATE docs SET notified=1 WHERE id=?1"
                } else {
                    "UPDATE timers SET notified=1,state='fired' WHERE id=?1"
                },
                [ident],
            )
            .map_err(err)?;
        Ok(())
    }
}
fn doc_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    let body: String = r.get(2)?;
    Ok(
        json!({"id":r.get::<_,String>(0)?,"title":r.get::<_,String>(1)?,"text":body.chars().take(4000).collect::<String>(),"revision":r.get::<_,i64>(3)?,"due":r.get::<_,Option<i64>>(4)?,"list":r.get::<_,String>(5)?}),
    )
}
fn parse_due(s: &str, now: i64) -> Result<i64, String> {
    let date = DateTime::parse_from_rfc3339(s)
        .map_err(|_| "Use an RFC3339 date/time including timezone.")?
        .timestamp();
    if date <= now || date > now + 366 * 86400 {
        return Err("Choose a future time within one year.".into());
    }
    Ok(date)
}
fn convert(value: f64, from: &str, to: &str) -> Result<f64, String> {
    fn unit(s: &str) -> Option<(&'static str, f64, f64)> {
        Some(match s.to_lowercase().as_str() {
            "m" | "meter" | "meters" => ("length", 1., 0.),
            "km" | "kilometers" => ("length", 1000., 0.),
            "cm" => ("length", 0.01, 0.),
            "mm" => ("length", 0.001, 0.),
            "mi" | "miles" => ("length", 1609.344, 0.),
            "ft" | "feet" => ("length", 0.3048, 0.),
            "in" | "inches" => ("length", 0.0254, 0.),
            "kg" => ("mass", 1., 0.),
            "g" => ("mass", 0.001, 0.),
            "lb" | "lbs" => ("mass", 0.45359237, 0.),
            "oz" => ("mass", 0.028349523125, 0.),
            "c" | "celsius" => ("temperature", 1., 273.15),
            "f" | "fahrenheit" => ("temperature", 5. / 9., 255.3722222222222),
            "k" | "kelvin" => ("temperature", 1., 0.),
            "s" | "seconds" => ("time", 1., 0.),
            "min" | "minutes" => ("time", 60., 0.),
            "h" | "hours" => ("time", 3600., 0.),
            "l" | "liters" => ("volume", 1., 0.),
            "ml" => ("volume", 0.001, 0.),
            _ => return None,
        })
    }
    let (d, f, o) = unit(from).ok_or("Unknown source unit.")?;
    let (e, g, p) = unit(to).ok_or("Unknown destination unit.")?;
    if d != e {
        return Err("These units have different dimensions.".into());
    }
    let base = value * f + o;
    if d == "temperature" && base < 0. {
        return Err("Temperature is below absolute zero.".into());
    }
    Ok((base - p) / g)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn call(t: &str, a: Value) -> Call {
        Call {
            tool_id: t.into(),
            arguments: a,
        }
    }
    #[test]
    fn maintenance_expires_payloads_without_reenabling_old_mutations() {
        let d = tempfile::tempdir().unwrap();
        let s = Store::open(&d.path().join("t.db")).unwrap();
        let c = call("timer.create", json!({"seconds":30}));
        s.reserve("old", &c).unwrap();
        s.finish(&Output::completed(
            "old",
            "created",
            json!({"private":"old output"}),
        ))
        .unwrap();
        s.db.execute("UPDATE journal SET at=0", []).unwrap();
        s.cache_put("expired", &json!({"text":"expired evidence"}), -1)
            .unwrap();
        s.db.execute(
            "INSERT INTO browser_jobs(id,body,expires,state) VALUES('old','{}',0,'done')",
            [],
        )
        .unwrap();
        s.run("active", &c).unwrap();
        s.maintain().unwrap();
        assert!(s.cache_get("expired").is_none());
        let result: Option<String> =
            s.db.query_row("SELECT result FROM journal WHERE id='old'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert!(result.is_none());
        let recorded = s.reserve("old", &c).unwrap().unwrap();
        assert_eq!(recorded.status, "completed");
        assert_eq!(recorded.verification, "journal_record");
        assert!(s
            .reserve("old", &call("timer.create", json!({"seconds":40})))
            .is_err());
        let jobs: i64 =
            s.db.query_row("SELECT count(*) FROM browser_jobs", [], |r| r.get(0))
                .unwrap();
        assert_eq!(jobs, 0);
        assert_eq!(
            s.run("list", &call("timer.list", json!({}))).unwrap().data["timers"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }
    #[test]
    fn journal_survives_restart_and_never_replays_unknown_effect() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("tools.db");
        let c = call("timer.create", json!({"seconds":30}));
        {
            let s = Store::open(&p).unwrap();
            assert!(s.reserve("a", &c).unwrap().is_none());
        }
        let s = Store::open(&p).unwrap();
        assert_eq!(s.reserve("a", &c).unwrap().unwrap().status, "unknown");
        assert!(s
            .reserve("a", &call("timer.create", json!({"seconds":40})))
            .is_err());
    }
    #[test]
    fn notes_revision_search_and_persistence() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("t.db");
        let ident;
        {
            let s = Store::open(&p).unwrap();
            let o = s
                .run(
                    "a",
                    &call("note.create", json!({"text":"buy fresh coffee"})),
                )
                .unwrap();
            ident = o.data["id"].as_str().unwrap().to_owned();
            s.run(
                "b",
                &call(
                    "note.append",
                    json!({"note_id":ident,"text":"and milk","revision":1}),
                ),
            )
            .unwrap();
            assert!(s
                .run(
                    "c",
                    &call(
                        "note.append",
                        json!({"note_id":ident,"text":"x","revision":1})
                    )
                )
                .is_err());
        }
        let s = Store::open(&p).unwrap();
        let o = s
            .run("d", &call("note.search", json!({"query":"milk"})))
            .unwrap();
        assert_eq!(o.data["items"][0]["revision"], 2);
        assert_eq!(o.data["items"][0]["id"], ident);
    }
    #[test]
    fn due_alerts_and_pause_survive_store_reopen() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("t.db");
        let s = Store::open(&p).unwrap();
        s.run("a", &call("timer.create", json!({"seconds":30})))
            .unwrap();
        s.run("b", &call("timer.control", json!({"operation":"pause"})))
            .unwrap();
        assert!(s.due().unwrap().is_empty());
        s.run("c", &call("timer.control", json!({"operation":"resume"})))
            .unwrap();
        s.db.execute("UPDATE timers SET deadline=0", []).unwrap();
        drop(s);
        let s = Store::open(&p).unwrap();
        let due = s.due().unwrap();
        assert_eq!(due.len(), 1);
        s.delivered(&due[0]).unwrap();
        assert!(s.due().unwrap().is_empty());
    }
    #[test]
    fn arithmetic_and_units_fail_closed() {
        let d = tempfile::tempdir().unwrap();
        let s = Store::open(&d.path().join("t.db")).unwrap();
        assert_eq!(
            s.run("a", &call("calculate", json!({"expression":"(2+3)*4"})))
                .unwrap()
                .data["value"],
            20.
        );
        assert!(s
            .run("a", &call("calculate", json!({"expression":"1/0"})))
            .is_err());
        assert!(convert(1., "kg", "km").is_err());
        assert!((convert(32., "f", "c").unwrap()).abs() < 0.00001);
    }
}

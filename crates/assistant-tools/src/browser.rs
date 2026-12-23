use crate::{Call, Output, Store};
use rusqlite::{params, OptionalExtension};
#[cfg(test)]
use serde_json::json;
use serde_json::Value;
impl Store {
    pub fn browser_connected(&self) -> bool {
        self.cache_get("browser:connected").is_some()
    }
    pub fn browser_enqueue(&self, id: &str, call: &Call) -> Result<(), String> {
        if !self.browser_connected() {
            return Err("Connect the browser extension using its toolbar button first.".into());
        }
        self.db
            .execute(
                "INSERT INTO browser_jobs(id,body,expires) VALUES(?1,?2,?3)",
                params![
                    id,
                    serde_json::to_string(call).map_err(|e| e.to_string())?,
                    chrono::Utc::now().timestamp_millis() + 6000
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn browser_result(&self, id: &str) -> Result<Option<Output>, String> {
        let result: Option<Option<String>> = self
            .db
            .query_row("SELECT result FROM browser_jobs WHERE id=?1", [id], |r| {
                r.get(0)
            })
            .optional()
            .map_err(|e| e.to_string())?;
        result
            .flatten()
            .map(|body| {
                let v: Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
                if v["ok"] != true {
                    return Ok(Output::error(
                        id,
                        v["error"].as_str().unwrap_or("Browser operation failed."),
                    ));
                }
                let data = v["data"].clone();
                let detail = data["text"]
                    .as_str()
                    .or_else(|| data["title"].as_str())
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        if let Some(tabs) = data["tabs"].as_array() {
                            tabs.iter()
                                .filter_map(|t| t["title"].as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        } else {
                            "Browser operation completed.".into()
                        }
                    });
                let mut out = Output::completed(id, detail, data);
                out.verification = "browser_extension_observation".into();
                Ok(out)
            })
            .transpose()
    }
    pub fn browser_cancel(&self, id: &str) {
        let _ = self.db.execute(
            "UPDATE browser_jobs SET state='cancelled' WHERE id=?1 AND state='pending'",
            [id],
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn disconnected_or_cancelled_jobs_do_not_run() {
        let d = tempfile::tempdir().unwrap();
        let s = Store::open(&d.path().join("t.db")).unwrap();
        let call = Call {
            tool_id: "browser.tab.close".into(),
            arguments: json!({"tab_handle":"1:test"}),
        };
        assert!(s.browser_enqueue("a", &call).is_err());
        s.cache_put("browser:connected", &json!({}), 5).unwrap();
        s.browser_enqueue("a", &call).unwrap();
        s.browser_cancel("a");
        let state: String =
            s.db.query_row("SELECT state FROM browser_jobs WHERE id='a'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(state, "cancelled");
    }
}

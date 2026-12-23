//! Portable daily-assistant tool contracts. Adapters never receive unvalidated model code.
pub mod browser;
pub mod files;
pub mod intent;
pub mod registry;
pub mod store;
pub mod web;
pub use registry::{find, specs, validate, Effect, ToolSpec};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
pub use store::Store;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Call {
    pub tool_id: String,
    pub arguments: Value,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Output {
    pub request_id: String,
    pub status: String,
    pub detail: String,
    pub data: Value,
    pub observed_at: String,
    pub verification: String,
    pub sources: Vec<Value>,
}
impl Output {
    pub fn completed(id: &str, detail: impl Into<String>, data: Value) -> Self {
        Self {
            request_id: id.into(),
            status: "completed".into(),
            detail: detail.into(),
            data,
            observed_at: chrono::Utc::now().to_rfc3339(),
            verification: "local_read_or_transaction".into(),
            sources: vec![],
        }
    }
    pub fn error(id: &str, error: impl Into<String>) -> Self {
        let mut out = Self::completed(id, error, json!({}));
        out.status = "failed".into();
        out.verification = "not_completed".into();
        out
    }
}
pub fn text(value: &Value, name: &str) -> String {
    value[name].as_str().unwrap_or_default().to_owned()
}
pub fn limit(value: &Value) -> usize {
    value["limit"].as_u64().unwrap_or(10).min(50) as usize
}
pub fn clock_context() -> Value {
    let utc = chrono::Utc::now();
    let local = utc.with_timezone(&chrono::Local);
    json!({"time":local.to_rfc3339(),"utc":utc.to_rfc3339(),"local":local.to_rfc3339(),"utc_offset":local.format("%:z").to_string(),"timezone":"system"})
}

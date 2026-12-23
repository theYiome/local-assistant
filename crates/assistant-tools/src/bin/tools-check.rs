//! Headless acceptance harness for portable tools. No desktop action adapter or permissions.
use assistant_tools::{Call, Effect, Output, Store};
use serde::Deserialize;
use serde_json::json;
use std::io::BufRead;
#[derive(Deserialize)]
struct Request {
    id: String,
    call: Call,
}
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args().nth(1).as_deref() == Some("--catalogue") {
        println!(
            "{}",
            serde_json::to_string_pretty(assistant_tools::specs())?
        );
        return Ok(());
    }
    let path = std::env::args()
        .nth(1)
        .ok_or("Usage: tools-check DATABASE_PATH < JSON_LINES")?;
    let store = Store::open(std::path::Path::new(&path))?;
    for line in std::io::stdin().lock().lines() {
        let r: Request = serde_json::from_str(&line?)?;
        let result = async {
            assistant_tools::validate(&r.call.tool_id, &r.call.arguments)?;
            let spec = assistant_tools::find(&r.call.tool_id).ok_or("Unknown tool")?;
            let mutate = spec.effect != Effect::Read;
            if mutate {
                if let Some(out) = store.reserve(&r.id, &r.call)? {
                    return Ok::<Output, String>(out);
                }
            }
            let out = match spec.adapter.as_str() {
                "local" => store.run(&r.id, &r.call),
                "files" => store.file_run(&r.id, &r.call),
                "web" => assistant_tools::web::run(&r.id, &r.call, None, None).await,
                _ => Err("This harness has no native or browser adapter.".into()),
            }
            .unwrap_or_else(|e| Output::error(&r.id, e));
            if mutate {
                store.finish(&out)?;
            }
            Ok(out)
        }
        .await
        .unwrap_or_else(|e| Output::error(&r.id, e));
        println!("{}", json!(result));
    }
    Ok(())
}

//! Proposal-only integration benchmark. This executable has no OS action adapter.
use assistant_core::{Action, Application, Capability};
use assistant_planner::{plan, Backend, Input, Planned, DEFAULT_ENDPOINT, DEFAULT_LOCAL_MODEL};
use serde::Deserialize;
use serde_json::json;
use std::{io::Write, path::PathBuf};

#[derive(Deserialize)]
struct Case {
    id: String,
    phrase: String,
    expected_steps: Option<Vec<Action>>,
}
#[derive(Deserialize)]
struct Suite {
    apps: Vec<Application>,
    capabilities: Vec<Capability>,
    cases: Vec<Case>,
}

fn canonical_steps(steps: &[Action]) -> Vec<Action> {
    steps
        .iter()
        .cloned()
        .map(|mut action| {
            if let Action::Tool { tool_id, arguments } = &mut action {
                // Local/file list adapters share this documented default. An explicit
                // default has the same behavior as omission, but other values differ.
                if assistant_tools::find(tool_id).is_some_and(|s| {
                    matches!(s.adapter.as_str(), "local" | "files")
                        && s.input_schema["properties"].get("limit").is_some()
                }) && arguments["limit"].as_u64()
                    == Some(assistant_tools::limit(&json!({})) as u64)
                {
                    arguments.as_object_mut().unwrap().remove("limit");
                }
            }
            action
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tool(id: &str, arguments: serde_json::Value) -> Action {
        Action::Tool {
            tool_id: id.into(),
            arguments,
        }
    }
    #[test]
    fn only_equivalent_local_defaults_compare_equal() {
        let implicit = vec![tool("note.search", json!({"query":"coffee"}))];
        assert_eq!(
            canonical_steps(&implicit),
            canonical_steps(&[tool("note.search", json!({"query":"coffee","limit":10}))])
        );
        assert_ne!(
            canonical_steps(&implicit),
            canonical_steps(&[tool("note.search", json!({"query":"coffee","limit":20}))])
        );
        assert_ne!(
            canonical_steps(&implicit),
            canonical_steps(&[tool("note.search", json!({"query":"tea","limit":10}))])
        );
        assert_ne!(
            canonical_steps(&[tool("app.running.list", json!({}))]),
            canonical_steps(&[tool("app.running.list", json!({"limit":10}))])
        );
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.len() < 2 {
        return Err("Usage: planner-bench SUITE.json REPORT.jsonl [MODEL] [LIMIT]".into());
    }
    let suite: Suite = serde_json::from_slice(&std::fs::read(&args[0])?)?;
    let model = args
        .get(2)
        .map(String::as_str)
        .unwrap_or(DEFAULT_LOCAL_MODEL);
    let endpoint =
        std::env::var("ASSISTANT_OLLAMA_URL").unwrap_or_else(|_| DEFAULT_ENDPOINT.into());
    let limit = args
        .get(3)
        .and_then(|v| v.parse().ok())
        .unwrap_or(usize::MAX);
    let path = PathBuf::from(&args[1]);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut output = std::fs::File::create(path)?;
    let mut passed = 0;
    let mut total = 0;
    for case in suite.cases.iter().take(limit) {
        let result = plan(
            Backend::Ollama {
                endpoint: &endpoint,
                model,
            },
            Input {
                phrase: &case.phrase,
                apps: &suite.apps,
                capabilities: &suite.capabilities,
                related: &[],
            },
        )
        .await;
        let (matched, record) = match result {
            Ok(outcome) => {
                let matched = match (&outcome.planned, &case.expected_steps) {
                    (Planned::Actions { plan }, Some(steps)) => {
                        canonical_steps(&plan.steps) == canonical_steps(steps)
                    }
                    (Planned::Answer { .. }, None) => true,
                    _ => false,
                };
                (
                    matched,
                    json!({"id":case.id,"phrase":case.phrase,"expected_steps":case.expected_steps,"matched":matched,"actual":outcome.planned,"metrics":outcome.metrics}),
                )
            }
            Err(error) => (
                false,
                json!({"id":case.id,"phrase":case.phrase,"expected_steps":case.expected_steps,"matched":false,"error":error}),
            ),
        };
        total += 1;
        passed += usize::from(matched);
        writeln!(output, "{record}")?;
        output.flush()?;
        println!(
            "{}/{} {} {} {} ms",
            passed,
            total,
            case.id,
            if matched { "PASS" } else { "FAIL" },
            record["metrics"]["elapsed_ms"]
        );
    }
    println!("Proposals only: {passed}/{total} matched. No actions executed.");
    Ok(())
}

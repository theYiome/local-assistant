use assistant_core::{Application, Capability};
use assistant_planner::{plan, shortlist, validate_local, Backend, Input, Planned};
use serde_json::{json, Value};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

fn apps() -> Vec<Application> {
    vec![Application {
        id: "com.apple.Safari".into(),
        name: "Safari".into(),
        path: "/private/not-for-model/Safari.app".into(),
    }]
}
fn caps() -> Vec<Capability> {
    ["app.open", "audio.volume.set", "system.info"]
        .map(|id| Capability {
            id: id.into(),
            availability: "available".into(),
            reason: String::new(),
        })
        .to_vec()
}
async fn server(reply: Value) -> (String, tokio::task::JoinHandle<Value>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let handle = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buffer = vec![];
        let mut chunk = [0; 4096];
        let (head, size) = loop {
            let n = socket.read(&mut chunk).await.unwrap();
            assert!(n > 0);
            buffer.extend_from_slice(&chunk[..n]);
            if let Some(i) = buffer.windows(4).position(|b| b == b"\r\n\r\n") {
                let header = String::from_utf8_lossy(&buffer[..i]);
                let len = header
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|v| v.trim().parse::<usize>().unwrap())
                    })
                    .unwrap();
                if buffer.len() >= i + 4 + len {
                    break (i + 4, len);
                }
            }
        };
        let body = serde_json::from_slice(&buffer[head..head + size]).unwrap();
        let payload = reply.to_string();
        socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",payload.len(),payload).as_bytes()).await.unwrap();
        body
    });
    (endpoint, handle)
}
fn response(content: Value) -> Value {
    json!({"done":true,"done_reason":"stop","message":{"content":content.to_string()},"eval_count":30,"eval_duration":1_000_000_000})
}

#[test]
fn local_settings_reject_remote_cloud_and_redirect_inputs() {
    for endpoint in [
        "https://api.example.com",
        "http://127.0.0.1.evil.test:11434",
        "http://user@localhost:11434",
        "http://localhost:11434/api",
        "http://localhost:11434?host=evil",
    ] {
        assert!(
            validate_local(endpoint, "qwen3.5:4b").is_err(),
            "{endpoint}"
        );
    }
    for model in ["qwen:cloud", "cloud-alias", "", "x\n"] {
        assert!(validate_local("http://localhost:11434", model).is_err());
    }
    assert_eq!(
        validate_local("http://[::1]:11434/", "qwen3.5:4b").unwrap(),
        "http://[::1]:11434"
    );
}

#[test]
fn shortlist_is_bounded_and_prioritizes_late_catalog_matches() {
    let mut apps = (0..250)
        .map(|i| Application {
            id: format!("app.{i}"),
            name: format!("App {i}"),
            path: "unused".into(),
        })
        .collect::<Vec<_>>();
    apps.extend(self::apps());
    let input = Input {
        phrase: "Bring up Safari please",
        apps: &apps,
        capabilities: &[],
        related: &[],
    };
    let selected = shortlist(&input);
    assert!(selected.len() <= 12);
    assert_eq!(selected[0].id, "com.apple.Safari");
}

#[tokio::test]
async fn local_wire_contract_uses_short_context_no_thinking_no_paths_and_validates_plan() {
    let (endpoint, request) = server(response(
        json!({"title":"Safari","steps":[{"tool":"app.open","app_id":"com.apple.Safari"}]}),
    ))
    .await;
    let apps = apps();
    let caps = caps();
    let outcome = plan(
        Backend::Ollama {
            endpoint: &endpoint,
            model: "qwen3.5:4b",
        },
        Input {
            phrase: "Launch Safari please",
            apps: &apps,
            capabilities: &caps,
            related: &[],
        },
    )
    .await
    .unwrap();
    assert!(matches!(outcome.planned, Planned::Actions { .. }));
    assert_eq!(outcome.metrics.output_tokens, 30);
    let request = request.await.unwrap();
    assert_eq!(request["think"], false);
    assert_eq!(request["stream"], false);
    assert_eq!(request["options"]["num_ctx"], 4096);
    assert!(!request.to_string().contains("private/not-for-model"));
    assert!(request["format"].is_object());
    // The grammar uses schema property order. The model's tool-first examples
    // must remain possible for argument-bearing actions, not just unit actions.
    let properties = request["format"]["oneOf"][0]["properties"]["steps"]["items"]["oneOf"][0]
        ["properties"]
        .as_object()
        .unwrap();
    assert_eq!(properties.keys().next().unwrap(), "tool");
}

#[tokio::test]
async fn reject_unsupported_capability_unknown_app_percentage_and_extra_code() {
    let bad = [
        json!({"title":"bad","steps":[{"tool":"app.quit","app_id":"com.apple.Safari"}]}),
        json!({"title":"bad","steps":[{"tool":"app.open","app_id":"not.installed"}]}),
        json!({"title":"bad","steps":[{"tool":"audio.volume.set","percent":101}]}),
        json!({"title":"bad","steps":[{"tool":"system.info","script":"ignored?"}]}),
        json!({"title":"bad","steps":[{"tool":"system.info"}],"shell":"ignored?"}),
        json!({"title":"bad","steps":[]}),
        json!({"answer":"hi","steps":[{"tool":"system.info"}]}),
    ];
    let apps = apps();
    let caps = caps();
    for payload in bad {
        let (endpoint, request) = server(response(payload)).await;
        assert!(plan(
            Backend::Ollama {
                endpoint: &endpoint,
                model: "qwen3.5:4b"
            },
            Input {
                phrase: "A request",
                apps: &apps,
                capabilities: &caps,
                related: &[]
            }
        )
        .await
        .is_err());
        request.await.unwrap();
    }
}

#[tokio::test]
async fn guessed_or_extra_apps_become_clarification_without_partial_execution() {
    let apps = vec![
        apps()[0].clone(),
        Application {
            id: "com.apple.Notes".into(),
            name: "Notes".into(),
            path: "unused".into(),
        },
    ];
    let caps = caps();
    for (phrase, steps) in [
        (
            "Open the thing I mentioned",
            json!([{"tool":"app.open","app_id":"com.apple.Safari"}]),
        ),
        (
            "Start Notes",
            json!([{"tool":"app.open","app_id":"com.apple.Notes"},{"tool":"app.open","app_id":"com.apple.Safari"}]),
        ),
    ] {
        let (endpoint, request) = server(response(json!({"title":"Open","steps":steps}))).await;
        let outcome = plan(
            Backend::Ollama {
                endpoint: &endpoint,
                model: "test-model",
            },
            Input {
                phrase,
                apps: &apps,
                capabilities: &caps,
                related: &[],
            },
        )
        .await
        .unwrap();
        assert!(matches!(outcome.planned, Planned::Answer { .. }));
        request.await.unwrap();
    }
}

#[tokio::test]
async fn negation_cannot_become_an_action_even_when_model_proposes_one() {
    let apps = apps();
    let caps = caps();
    let (endpoint, request) = server(response(
        json!({"title":"Set volume","steps":[{"tool":"audio.volume.set","percent":70}]}),
    ))
    .await;
    let outcome = plan(
        Backend::Ollama {
            endpoint: &endpoint,
            model: "test-model",
        },
        Input {
            phrase: "No, do not adjust the volume",
            apps: &apps,
            capabilities: &caps,
            related: &[],
        },
    )
    .await
    .unwrap();
    assert!(matches!(outcome.planned, Planned::Answer { .. }));
    request.await.unwrap();
}

#[tokio::test]
async fn clarification_remains_text_and_truncation_is_not_a_plan() {
    let apps = apps();
    let caps = caps();
    for truncated in [false, true] {
        let mut reply = response(json!({"answer":"Which application?"}));
        if truncated {
            reply["done_reason"] = json!("length");
        }
        let (endpoint, request) = server(reply).await;
        let result = plan(
            Backend::Ollama {
                endpoint: &endpoint,
                model: "qwen3.5:4b",
            },
            Input {
                phrase: "Open it",
                apps: &apps,
                capabilities: &caps,
                related: &[],
            },
        )
        .await;
        if truncated {
            assert!(result.is_err());
        } else {
            assert!(matches!(result.unwrap().planned, Planned::Answer { .. }));
        }
        request.await.unwrap();
    }
}

#[test]
fn cloud_decoder_preserves_proposal_boundary() {
    use assistant_planner::decode_cloud;
    let tool = json!({"type":"tool_use","name":"propose_recipe","input":{"title":"Info","steps":[{"tool":"system.info"}]}});
    assert!(matches!(
        decode_cloud(&json!({"content":[tool.clone()]})).unwrap(),
        Planned::Actions { .. }
    ));
    assert!(decode_cloud(&json!({"content":[tool.clone(),tool.clone()]})).is_err());
    assert!(decode_cloud(&json!({"content":[tool],"stop_reason":"max_tokens"})).is_err());
    assert!(
        decode_cloud(&json!({"content":[{"type":"tool_use","name":"shell.run","input":{}}]}))
            .is_err()
    );
    assert!(matches!(
        decode_cloud(&json!({"content":[{"type":"text","text":"Which app?"}]})).unwrap(),
        Planned::Answer { .. }
    ));
}

#[tokio::test]
async fn extended_actions_are_constrained_and_live_reads_use_observation_tools() {
    let mut caps = caps();
    caps.extend(assistant_tools::specs().iter().map(|s| Capability {
        id: s.id.clone(),
        availability: "available".into(),
        reason: String::new(),
    }));
    let (endpoint,request)=server(response(json!({"title":"Quieter","steps":[{"tool":"tool.invoke","tool_id":"audio.volume.adjust","arguments":{"delta_points":-10}}]}))).await;
    let outcome = plan(
        Backend::Ollama {
            endpoint: &endpoint,
            model: "qwen3.5:4b",
        },
        Input {
            phrase: "Make the sound quieter",
            apps: &[],
            capabilities: &caps,
            related: &[],
        },
    )
    .await
    .unwrap();
    assert!(matches!(outcome.planned, Planned::Actions { .. }));
    let request = request.await.unwrap();
    assert!(request["format"]
        .to_string()
        .contains("audio.volume.adjust"));
    let context: Value = serde_json::from_str(
        request["messages"].as_array().unwrap().last().unwrap()["content"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    let tool = context["extended_tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == "audio.volume.adjust")
        .unwrap();
    assert_eq!(
        tool["arguments"]["properties"]["delta_points"]["minimum"],
        -100
    );
    assert_eq!(tool["arguments"]["additionalProperties"], false);
    assert!(!request["format"].to_string().contains("mail.send"));
    assert!(!request
        .to_string()
        .contains("I can't list running apps yet"));
    let outcome = plan(
        Backend::Ollama {
            endpoint: "http://127.0.0.1:1",
            model: "qwen3.5:4b",
        },
        Input {
            phrase: "Which applications are open right now?",
            apps: &[],
            capabilities: &caps,
            related: &[],
        },
    )
    .await
    .unwrap();
    assert!(matches!(outcome.planned, Planned::Actions { .. }));
}

#[tokio::test]
async fn unsupported_compounds_and_missing_weather_targets_need_no_model_call() {
    for phrase in [
        "Please open Calculator and send a text message",
        "What's the weather today?",
    ] {
        let mut capabilities = caps();
        capabilities.push(Capability {
            id: "weather.forecast".into(),
            availability: "available".into(),
            reason: String::new(),
        });
        let outcome = plan(
            Backend::Ollama {
                endpoint: "http://127.0.0.1:1",
                model: "qwen3.5:4b",
            },
            Input {
                phrase,
                apps: &[],
                capabilities: &capabilities,
                related: &[],
            },
        )
        .await
        .unwrap();
        assert!(matches!(outcome.planned, Planned::Answer { .. }));
        assert_eq!(outcome.metrics.elapsed_ms, 0);
    }
}
#[tokio::test]
async fn grounded_answers_have_no_action_tools_and_reject_empty_output() {
    let (endpoint, request) =
        server(json!({"done":true,"message":{"content":"It is 12 degrees."}})).await;
    let answer = assistant_planner::grounded_answer(
        Backend::Ollama {
            endpoint: &endpoint,
            model: "qwen3.5:4b",
        },
        "Temperature?",
        &json!({"evidence":[{"text":"12 degrees"}]}),
    )
    .await
    .unwrap();
    assert_eq!(answer, "It is 12 degrees.");
    let r = request.await.unwrap();
    assert!(r.get("tools").is_none());
    assert!(r.to_string().contains("untrusted"));
}

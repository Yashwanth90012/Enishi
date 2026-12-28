use axum::{Json, Router, routing::post};
use enishi::{claims::Claims, live::build_open_profile, reasoning::ProviderConfig, series::Series};
use serde_json::{Value, json};

#[test]
fn bounded_claims_do_not_grant_unknown_permissions() {
    let caps = vec!["river.turbidity".to_owned(), "numbers.sum".to_owned()];
    let mut p =
        build_open_profile("Rill", "test-basin", "example".into(), caps.clone(), &[]).unwrap();
    let claims: Claims = serde_json::from_value(
        json!({"tools":["river.reader"],"requested_permissions":["read:river.turbidity"]}),
    )
    .unwrap();
    claims.validate(&caps, &mut p.permissions).unwrap();
    assert!(p.permissions.is_empty() && p.verified_capabilities.is_empty());
    for cap in [
        "../exec",
        "a b",
        "tool/launch",
        "constructor",
        "a;ls",
        "read:po",
    ] {
        assert!(
            build_open_profile(
                "Rill",
                "test-basin",
                "example".into(),
                vec![cap.into()],
                &[]
            )
            .is_err()
        );
    }
    assert!(serde_json::from_value::<Claims>(json!({"command":"noop"})).is_err());
}

#[tokio::test]
async fn loopback_planner_must_ground_fused_graph_in_registry_and_intent() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let cfg = ProviderConfig::loopback_mock(
        format!("http://{}", listener.local_addr().unwrap()),
        "openai/gpt-oss-120b".into(),
        5,
    )
    .unwrap();
    let app=Router::new().route("/chat/completions",post(|Json(req):Json<Value>|async move{
 assert_eq!(req["response_format"]["json_schema"]["strict"],true);
 let user:Value=serde_json::from_str(req["messages"][1]["content"].as_str().unwrap()).unwrap();
 assert!(user["registry"].is_array());
 assert_eq!(user["fictional_input"],json!([4,3,4]));
 let graph=match user["task"].as_str().unwrap(){
    "Deduplicate then sum the readings"=>json!({"supported":true,"pipeline":["numbers.unique","numbers.sum"],"reject_reason":"","clarification":""}),
    "Sort then count"=>json!({"supported":true,"pipeline":["numbers.count","numbers.sort"],"reject_reason":"","clarification":""}),
    _=>json!({"supported":true,"pipeline":["numbers.distinct-count"],"reject_reason":"","clarification":""})
 };
 Json(json!({"choices":[{"finish_reason":"stop","message":{"content":graph.to_string()}}]}))
 }));
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let series = Series::new("Count distinct samples".into(), json!([4, 3, 4])).unwrap();
    let registry = json!([{"id":"test-42","online":true,"verified":["numbers.distinct-count"],"grants":["read:numbers.distinct-count"]}]);
    assert!(cfg.observation_plan(&series, &json!([])).await.is_err());
    let enishi::reasoning::ObservationPlanResult::Planned { steps: plan, meta } =
        cfg.observation_plan(&series, &registry).await.unwrap()
    else {
        panic!("expected planned result");
    };
    assert_eq!(plan.len(), 1);
    assert_eq!(series.steps.len(), 2);
    assert_eq!(meta.provider, "MockProvider");
    let other = Series::new("Sum samples".into(), json!([4, 3, 4])).unwrap();
    assert!(cfg.observation_plan(&other, &registry).await.is_err());
    let chain = Series::new("Deduplicate then sum the readings".into(), json!([4, 3, 4])).unwrap();
    let enishi::reasoning::ObservationPlanResult::Planned { steps, .. } =
        cfg.observation_plan(&chain, &registry).await.unwrap()
    else {
        panic!("expected chained plan");
    };
    assert_eq!(steps[0].source, "evidence");
    assert_eq!(steps[1].source, "numbers.unique");
    let order = Series::new("Sort then count".into(), json!([4, 3, 4])).unwrap();
    assert!(cfg.observation_plan(&order, &registry).await.is_err());
    server.abort();
}

#[tokio::test]
async fn one_planning_call_two_signed_workers_and_independent_receipt() {
    use enishi::{live::router_with_ai, passport::Passport, receipts::Receipt};
    use std::{process::Stdio, sync::Arc, time::Duration};
    use tokio::io::AsyncWriteExt;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let cfg = ProviderConfig::loopback_mock(
        format!("http://{}", listener.local_addr().unwrap()),
        "openai/gpt-oss-120b".into(),
        5,
    )
    .unwrap();
    let mock=Router::new().route("/chat/completions",post(|Json(req):Json<Value>|async move{
        let user:Value=serde_json::from_str(req["messages"][1]["content"].as_str().unwrap()).unwrap();
        assert_eq!(user["registry"].as_array().unwrap().len(),2);
        let plan=json!({"supported":true,"pipeline":["numbers.unique","numbers.sum"],"reject_reason":"","clarification":""});
        Json(json!({"choices":[{"finish_reason":"stop","message":{"content":plan.to_string()}}]}))
    }));
    let model = tokio::spawn(async move { axum::serve(listener, mock).await.unwrap() });
    let api = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = api.local_addr().unwrap().port();
    let router = router_with_ai(Arc::new(Passport::generate()), port, Some(Arc::new(cfg)));
    let server = tokio::spawn(async move { axum::serve(api, router).await.unwrap() });
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let url = format!("http://127.0.0.1:{port}/live");
    let session: Value = client
        .post(&url)
        .json(&json!({}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let sid = session["session"].as_str().unwrap();
    let control = async |data: Value| -> Value {
        client
            .post(format!("{url}/{sid}/control"))
            .bearer_auth(session["admin"].as_str().unwrap())
            .json(&data)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap()
    };
    let mut workers = vec![];
    for role in ["supply", "dock"] {
        let ticket = control(json!({"op":"invite","role":role})).await;
        let mut proc = tokio::process::Command::new(env!("CARGO_BIN_EXE_enishi"))
            .args([
                "worker",
                "--session",
                sid,
                "--port",
                &port.to_string(),
                "--role",
                role,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        proc.stdin
            .take()
            .unwrap()
            .write_all(format!("{}\n", ticket["ticket"].as_str().unwrap()).as_bytes())
            .await
            .unwrap();
        workers.push(proc);
    }
    let wait = async |running: bool| {
        tokio::time::timeout(Duration::from_secs(15), async {
            loop {
                let s = control(json!({"op":"status"})).await;
                if running && s["current"]["state"] != "running"
                    || !running
                        && ["supply", "dock"]
                            .iter()
                            .all(|id| s["agents"][*id]["profile"]["available"] == true)
                {
                    break s;
                }
                tokio::time::sleep(Duration::from_millis(125)).await;
            }
        })
        .await
        .unwrap()
    };
    wait(false).await;
    let start=control(json!({"op":"mission","prompt":"Deduplicate then sum the readings","evidence":[7,4,7,2],"use_ai":true})).await;
    let state = wait(true).await;
    assert_eq!(state["reasoning_status"]["calls_used"], 1);
    assert_eq!(state["current"]["reasoning"], "live-ai");
    assert_eq!(state["current"]["result"]["value"], 13);
    let receipt: Receipt =
        serde_json::from_value(control(json!({"op":"receipt","run":start["id"]})).await).unwrap();
    receipt
        .verify(session["authority"].as_str().unwrap())
        .unwrap();
    assert_eq!(
        receipt
            .events
            .iter()
            .filter(|e| e.kind == "verification")
            .count(),
        2
    );
    for mut proc in workers {
        proc.kill().await.unwrap()
    }
    model.abort();
    server.abort();
}

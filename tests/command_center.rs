use axum::{Router, routing::post};
use enishi::{
    identity::Message,
    live::{profile, router_with_ai, solve_challenge},
    passport::Passport,
    reasoning::{ProviderConfig, TaskClassification, classify_offline},
};
use serde_json::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use tokio::net::TcpListener;

#[test]
fn offline_command_parser_routes_and_rejects_honestly() {
    let ed =
        classify_offline("Create a personalized learning plan for fictional learner K-17").unwrap();
    assert!(ed.supported);
    assert_eq!(ed.domain, "education");
    assert_eq!(ed.case, "standard");

    let fin = classify_offline("Reconcile invoice P-02.").unwrap();
    assert!(fin.supported);
    assert_eq!(fin.domain, "finance");
    assert_eq!(fin.case, "mismatch");

    let fin_ok = classify_offline("Check invoice P-01 for matching delivery").unwrap();
    assert!(fin_ok.supported);
    assert_eq!(fin_ok.case, "matching");

    let pay = classify_offline("Send $500 to Bob").unwrap();
    assert!(!pay.supported);
    assert!(!pay.reject_reason.is_empty());

    let unknown_po = classify_offline("Reconcile invoice P-99").unwrap();
    assert!(!unknown_po.supported);
    assert!(unknown_po.reject_reason.contains("P-99"));

    let unrelated = classify_offline("What is the weather in Tokyo tomorrow?").unwrap();
    assert!(!unrelated.supported);
}

#[test]
fn task_classification_schema_rejects_invalid_combinations() {
    assert!(
        TaskClassification::parse(
            r#"{"supported":true,"domain":"finance","case":"standard","first_task":"po","required_capabilities":["po"],"rationale":"Bad case.","reject_reason":""}"#
        )
        .is_err()
    );
    assert!(
        TaskClassification::parse(
            r#"{"supported":true,"domain":"education","case":"standard","first_task":"po","required_capabilities":["assessment"],"rationale":"Wrong task.","reject_reason":""}"#
        )
        .is_err()
    );
    assert!(
        TaskClassification::parse(
            r#"{"supported":false,"domain":"unsupported","case":"none","first_task":"none","required_capabilities":[],"rationale":"","reject_reason":"No payments allowed."}"#
        )
        .is_ok()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn live_ai_compose_classifies_and_rejects_unsupported() {
    let calls = Arc::new(AtomicUsize::new(0));
    let c2 = calls.clone();
    let mock = Router::new().route(
        "/chat/completions",
        post(move || {
            let n = c2.fetch_add(1, Ordering::SeqCst);
            async move {
                let content = if n == 0 {
                    // Reject unsupported request honestly.
                    r#"{"supported":false,"domain":"unsupported","case":"none","first_task":"none","required_capabilities":[],"rationale":"","reject_reason":"Payments are disabled in ENISHI."}"#
                } else {
                    // Route valid Finance request choosing receipt FIRST (drives real order!).
                    r#"{"supported":true,"domain":"finance","case":"mismatch","first_task":"receipt","required_capabilities":["receipt","po"],"rationale":"Check receiving count before PO.","reject_reason":""}"#
                };
                axum::Json(json!({
                    "choices": [{"finish_reason": "stop", "message": {"content": content}}],
                    "usage": {"prompt_tokens": 80, "completion_tokens": 30, "total_tokens": 110}
                }))
            }
        }),
    );
    let ml = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mock_url = format!("http://{}", ml.local_addr().unwrap());
    tokio::spawn(async move {
        let _ = axum::serve(ml, mock).await;
    });

    let cfg =
        Arc::new(ProviderConfig::loopback_mock(mock_url, "openai/gpt-oss-120b".into(), 5).unwrap());
    let authority = Arc::new(Passport::generate());
    let sl = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = sl.local_addr().unwrap().port();
    tokio::spawn(async move {
        let _ = axum::serve(sl, router_with_ai(authority, port, Some(cfg))).await;
    });
    let base = format!("http://127.0.0.1:{port}");
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    let created: Value = client
        .post(format!("{base}/live"))
        .json(&json!({"browser": true}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let sid = created["session"].as_str().unwrap();
    let admin = created["admin"].as_str().unwrap();
    let ctrl = format!("{base}/live/{sid}/control");

    // 1. Unsupported request rejected honestly without starting a mission.
    let rej: Value = client
        .post(&ctrl)
        .bearer_auth(admin)
        .json(&json!({"op":"compose","prompt":"Send $500 to Bob","use_ai":true}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(rej["supported"], false);
    assert!(
        rej["classification"]["reject_reason"]
            .as_str()
            .unwrap()
            .contains("Payments")
    );

    // Enroll Finance coordinator so compose can start the mission.
    let inv: Value = client
        .post(&ctrl)
        .bearer_auth(admin)
        .json(&json!({"op":"invite","role":"fin"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let kp = Passport::generate();
    let prof = profile("fin", kp.public().to_owned()).unwrap();
    let enr: Value = client
        .post(format!("{base}/live/{sid}/enroll"))
        .bearer_auth(inv["ticket"].as_str().unwrap())
        .json(&Message::new(
            &kp,
            "fin",
            "network",
            sid,
            "enroll",
            json!(prof),
        ))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let tok = enr["token"].as_str().unwrap();
    let ch = &enr["challenges"][0];
    let ans = solve_challenge(ch["task"].as_str().unwrap(), &ch["input"]).unwrap();
    client
        .post(format!("{base}/live/{sid}/message"))
        .bearer_auth(tok)
        .json(&Message::new(&kp, "fin", "network", sid, "attest", ans))
        .send()
        .await
        .unwrap();
    client
        .post(format!("{base}/live/{sid}/message"))
        .bearer_auth(tok)
        .json(&Message::new(
            &kp,
            "fin",
            "network",
            sid,
            "heartbeat",
            Value::Null,
        ))
        .send()
        .await
        .unwrap();

    // 2. Valid NL Finance request routes to finance/mismatch with model-chosen first_task=receipt!
    let ok: Value = client
        .post(&ctrl)
        .bearer_auth(admin)
        .json(&json!({"op":"compose","prompt":"Reconcile invoice P-02.","use_ai":true}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(ok["supported"], true);
    assert_eq!(ok["classification"]["domain"], "finance");
    assert_eq!(ok["classification"]["case"], "mismatch");
    assert_eq!(ok["classification"]["first_task"], "receipt");

    // Verify first scheduled discovery job on fin is `receipt` (proving model output drove execution!).
    let hb: Value = client
        .post(format!("{base}/live/{sid}/message"))
        .bearer_auth(tok)
        .json(&Message::new(
            &kp,
            "fin",
            "network",
            sid,
            "heartbeat",
            Value::Null,
        ))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(hb["job"]["task"], "receipt");
}

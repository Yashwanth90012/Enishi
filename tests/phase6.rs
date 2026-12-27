use axum::{Router, http::StatusCode, routing::post};
use enishi::reasoning::ProviderConfig;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::net::TcpListener;

async fn spawn_mock(handler: Router) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, handler).await;
    });
    format!("http://{addr}")
}

#[tokio::test]
async fn provider_handles_rate_limit_404_invalid_json_and_timeout() {
    // 429 rate limit
    let url_429 = spawn_mock(Router::new().route(
        "/chat/completions",
        post(|| async { (StatusCode::TOO_MANY_REQUESTS, r#"{"error":"rate limit"}"#) }),
    ))
    .await;
    let cfg = ProviderConfig::loopback_mock(url_429, "openai/gpt-oss-120b".into(), 3).unwrap();
    let err = cfg
        .coordinate_plan("coach", "education", &["assessment", "curriculum"], "ctx")
        .await
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("429") || err.to_lowercase().contains("rate limit"),
        "got: {err}"
    );

    // 404 unavailable model
    let url_404 = spawn_mock(Router::new().route(
        "/chat/completions",
        post(|| async { (StatusCode::NOT_FOUND, r#"{"error":"model not found"}"#) }),
    ))
    .await;
    let cfg = ProviderConfig::loopback_mock(url_404, "missing-model".into(), 3).unwrap();
    let err = cfg
        .coordinate_plan("coach", "education", &["assessment", "curriculum"], "ctx")
        .await
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("404") || err.to_lowercase().contains("unavailable"),
        "got: {err}"
    );

    // Invalid JSON content
    let url_bad = spawn_mock(Router::new().route(
        "/chat/completions",
        post(|| async {
            axum::Json(json!({
                "choices": [{"finish_reason": "stop", "message": {"content": "not json {{"}}],
                "usage": {"prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15}
            }))
        }),
    ))
    .await;
    let cfg = ProviderConfig::loopback_mock(url_bad, "openai/gpt-oss-120b".into(), 3).unwrap();
    let err = cfg
        .coordinate_plan("coach", "education", &["assessment", "curriculum"], "ctx")
        .await
        .unwrap_err()
        .to_string();
    assert!(err.to_lowercase().contains("json"), "got: {err}");

    // Timeout
    let url_slow = spawn_mock(Router::new().route(
        "/chat/completions",
        post(|| async {
            tokio::time::sleep(Duration::from_secs(3)).await;
            axum::Json(json!({}))
        }),
    ))
    .await;
    let cfg = ProviderConfig::loopback_mock(url_slow, "openai/gpt-oss-120b".into(), 1).unwrap();
    let err = cfg
        .coordinate_plan("coach", "education", &["assessment", "curriculum"], "ctx")
        .await
        .unwrap_err()
        .to_string();
    assert!(err.to_lowercase().contains("timed out"), "got: {err}");
}

#[test]
fn groq_endpoint_and_gpt_oss_detection() {
    let cfg = ProviderConfig::loopback_mock(
        "http://127.0.0.1:9999/openai/v1".into(),
        "openai/gpt-oss-120b".into(),
        5,
    )
    .unwrap();
    assert_eq!(
        cfg.endpoint(),
        "http://127.0.0.1:9999/openai/v1/chat/completions"
    );
    assert!(cfg.is_groq_or_gpt_oss());
    assert!(cfg.verify_demo_token(None));
}

#[tokio::test]
async fn live_ai_workflow_rejects_hallucinated_score_via_mock() {
    use enishi::{
        identity::Message,
        live::{profile, router_with_ai, solve_challenge},
        passport::Passport,
    };
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    let counter = Arc::new(AtomicUsize::new(0));
    let c2 = counter.clone();
    let mock_url = spawn_mock(Router::new().route(
        "/chat/completions",
        post(move || {
            let n = c2.fetch_add(1, Ordering::SeqCst);
            async move {
                // First call = coordinator plan (valid). Second call = analyst returns wrong score (3 instead of 1)!
                let content = if n == 0 {
                    r#"{"first_task":"assessment","rationale":"Check answers first.","required_capabilities":["assessment","curriculum"]}"#
                } else {
                    r#"{"score":3,"total":3,"gap_questions":[],"rationale":"Hallucinated perfect score."}"#
                };
                axum::Json(json!({
                    "choices": [{"finish_reason": "stop", "message": {"content": content}}],
                    "usage": {"prompt_tokens": 50, "completion_tokens": 20, "total_tokens": 70}
                }))
            }
        }),
    ))
    .await;

    let cfg =
        Arc::new(ProviderConfig::loopback_mock(mock_url, "openai/gpt-oss-120b".into(), 5).unwrap());
    let authority = Arc::new(Passport::generate());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let _ = axum::serve(listener, router_with_ai(authority, port, Some(cfg))).await;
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

    // Enroll coach + analyst directly (attestation included)
    let mut tokens = std::collections::HashMap::new();
    let mut keys = std::collections::HashMap::new();
    for role in ["coach", "analyst"] {
        let inv: Value = client
            .post(&ctrl)
            .bearer_auth(admin)
            .json(&json!({"op":"invite","role":role}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let kp = Passport::generate();
        let prof = profile(role, kp.public().to_owned()).unwrap();
        let enr: Value = client
            .post(format!("{base}/live/{sid}/enroll"))
            .bearer_auth(inv["ticket"].as_str().unwrap())
            .json(&Message::new(
                &kp,
                role,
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
        let tok = enr["token"].as_str().unwrap().to_string();
        let ch = &enr["challenges"][0];
        let ans = solve_challenge(ch["task"].as_str().unwrap(), &ch["input"]).unwrap();
        client
            .post(format!("{base}/live/{sid}/message"))
            .bearer_auth(&tok)
            .json(&Message::new(&kp, role, "network", sid, "attest", ans))
            .send()
            .await
            .unwrap();
        client
            .post(format!("{base}/live/{sid}/message"))
            .bearer_auth(&tok)
            .json(&Message::new(
                &kp,
                role,
                "network",
                sid,
                "heartbeat",
                Value::Null,
            ))
            .send()
            .await
            .unwrap();
        tokens.insert(role, tok);
        keys.insert(role, kp);
    }

    // Start LIVE AI Education mission
    let st_res = client
        .post(&ctrl)
        .bearer_auth(admin)
        .json(&json!({"op":"start","workflow":{"domain":"education","case":"standard"},"use_ai":true}))
        .send()
        .await
        .unwrap();
    assert_eq!(st_res.status(), 200);

    // Drive coach discovery job once plan completes, then wait for analyst AI check to reject hallucinated score.
    let mut halted = false;
    for _ in 0..40 {
        tokio::time::sleep(Duration::from_millis(120)).await;
        let hb: Value = client
            .post(format!("{base}/live/{sid}/message"))
            .bearer_auth(&tokens["coach"])
            .json(&Message::new(
                &keys["coach"],
                "coach",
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
        if !hb["job"].is_null() {
            let job = &hb["job"];
            if job["action"] == "discover" {
                let cands =
                    serde_json::from_value::<Vec<_>>(job["input"]["candidates"].clone()).unwrap();
                let excl = serde_json::from_value(job["input"]["excluded"].clone()).unwrap();
                let (_, rank) =
                    enishi::discovery::rank(&cands, job["task"].as_str().unwrap(), &excl);
                client
                    .post(format!("{base}/live/{sid}/message"))
                    .bearer_auth(&tokens["coach"])
                    .json(&Message::new(
                        &keys["coach"],
                        "coach",
                        "network",
                        job["run"].as_str().unwrap(),
                        "discover",
                        rank,
                    ))
                    .send()
                    .await
                    .unwrap();
            }
        }
        let st: Value = client
            .post(&ctrl)
            .bearer_auth(admin)
            .json(&json!({"op":"status"}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        if st["current"]["state"] == "halted" {
            let r = st["current"]["result"]["reason"].as_str().unwrap_or("");
            assert!(r.contains("rejected"), "expected rejection halt, got: {r}");
            halted = true;
            break;
        }
    }
    assert!(halted, "expected hallucinated specialist score to halt run");
}

#[test]
fn unit_price_vs_total_price_prose_contradiction_rejected() {
    use enishi::reasoning::check_po_prose_contradiction;
    // Exact original Phase 6 Groq mistake: labeling unit price (1000 cents) as total price for 100 units.
    let bad = "Order P-02 specifies 100 units at a total price of 1000 cents.";
    assert!(check_po_prose_contradiction(100, 1000, bad).is_some());

    let bad_dollars = "Order P-02 has 100 units with a total cost of $10.00.";
    assert!(check_po_prose_contradiction(100, 1000, bad_dollars).is_some());

    // Correct unit price phrasing passes.
    let ok_unit = "Order P-02 specifies 100 units at 1000 cents each ($10.00/unit).";
    assert!(check_po_prose_contradiction(100, 1000, ok_unit).is_none());

    // Explicitly stating correct total (100000 cents / $1000.00) passes.
    let ok_total =
        "Order P-02 specifies 100 units at 1000 cents each, total price of 100000 cents.";
    assert!(check_po_prose_contradiction(100, 1000, ok_total).is_none());
}

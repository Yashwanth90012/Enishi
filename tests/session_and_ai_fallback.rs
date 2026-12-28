use axum::{Router, http::StatusCode, routing::post};
use enishi::{
    identity::Message,
    live::{profile, router_with_ai, solve_challenge},
    passport::Passport,
    reasoning::ProviderConfig,
};
use reqwest::{Client, header};
use serde_json::{Value, json};
use std::{
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};
use tokio::{net::TcpListener, time::sleep};

struct Guard(Child);
impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

async fn spawn_mock(handler: Router) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, handler).await;
    });
    format!("http://{addr}")
}

async fn spawn_live_with_ai(cfg: Option<Arc<ProviderConfig>>) -> String {
    let key = Arc::new(Passport::generate());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let _ = axum::serve(listener, router_with_ai(key, port, cfg)).await;
    });
    format!("http://127.0.0.1:{port}")
}

fn extract_cookie(headers: &header::HeaderMap) -> String {
    headers
        .get(header::SET_COOKIE)
        .expect("missing Set-Cookie")
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string()
}

async fn enroll_role(
    client: &Client,
    base: &str,
    sid: &str,
    admin: &str,
    role: &str,
) -> (Passport, String) {
    let ctrl = format!("{base}/live/{sid}/control");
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
    for ch in enr["challenges"].as_array().unwrap() {
        let ans = solve_challenge(ch["task"].as_str().unwrap(), &ch["input"]).unwrap();
        client
            .post(format!("{base}/live/{sid}/message"))
            .bearer_auth(&tok)
            .json(&Message::new(&kp, role, "network", sid, "attest", ans))
            .send()
            .await
            .unwrap();
    }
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
    (kp, tok)
}

#[tokio::test]
async fn session_cookie_resumption_offline_distinction_and_isolation() {
    let base = spawn_live_with_ai(None).await;
    let client = Client::builder().no_proxy().build().unwrap();

    // 1. Create browser session -> secure HttpOnly SameSite=Lax cookie issued
    let r1 = client
        .post(format!("{base}/live"))
        .json(&json!({"browser": true}))
        .send()
        .await
        .unwrap();
    assert_eq!(r1.status(), 200);
    let set_cookie = r1
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(set_cookie.contains("enishi_session="));
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("SameSite=Lax"));
    assert!(set_cookie.contains("Path=/live"));
    let cookie1 = extract_cookie(r1.headers());
    let b1: Value = r1.json().await.unwrap();
    let sid1 = b1["session"].as_str().unwrap();
    let admin1 = b1["admin"].as_str().unwrap();

    // 2. Enroll coach and pause it -> verify retained offline vs deleted distinction
    let (_kp, _tok) = enroll_role(&client, &base, sid1, admin1, "coach").await;
    let paused: Value = client
        .post(format!("{base}/live/{sid1}/control"))
        .header(header::COOKIE, &cookie1)
        .json(&json!({"op":"switch","role":"coach","on":false}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(paused["workers"]["coach"]["paused"], true);
    assert_eq!(paused["workers"]["coach"]["registered"], true);
    assert_eq!(paused["workers"]["coach"]["deleted"], false);
    assert_eq!(
        paused["workers"]["coach"]["offline_reason"],
        "operator revoked access"
    );

    // 3. Resume via HttpOnly cookie -> same session, NO admin secret returned!
    let res = client
        .post(format!("{base}/live/resume"))
        .header(header::COOKIE, &cookie1)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    let resumed: Value = res.json().await.unwrap();
    assert_eq!(resumed["session"], sid1);
    assert_eq!(resumed["resumed"], true);
    assert!(resumed.get("admin").is_none());

    // 4. Control using cookie only preserves enrolled coach & paused state
    let st: Value = client
        .post(format!("{base}/live/{sid1}/control"))
        .header(header::COOKIE, &cookie1)
        .json(&json!({"op":"status"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(st["agents"].get("coach").is_some());
    assert_eq!(st["workers"]["coach"]["paused"], true);

    // 5. Second browser session is completely isolated
    let r2 = client
        .post(format!("{base}/live"))
        .json(&json!({"browser": true}))
        .send()
        .await
        .unwrap();
    let cookie2 = extract_cookie(r2.headers());
    let b2: Value = r2.json().await.unwrap();
    let sid2 = b2["session"].as_str().unwrap();
    assert_ne!(sid1, sid2);
    assert_eq!(
        client
            .post(format!("{base}/live/{sid1}/control"))
            .header(header::COOKIE, &cookie2)
            .json(&json!({"op":"status"}))
            .send()
            .await
            .unwrap()
            .status(),
        403
    );

    // 6. Explicit close clears cookie and invalidates session
    let cl = client
        .post(format!("{base}/live/{sid1}/control"))
        .header(header::COOKIE, &cookie1)
        .json(&json!({"op":"close"}))
        .send()
        .await
        .unwrap();
    assert_eq!(cl.status(), 200);
    assert!(
        cl.headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .contains("Max-Age=0")
    );
    assert_eq!(
        client
            .post(format!("{base}/live/resume"))
            .header(header::COOKIE, &cookie1)
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    assert_eq!(
        client
            .post(format!("{base}/live/{sid1}/control"))
            .header(header::COOKIE, &cookie1)
            .json(&json!({"op":"status"}))
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
}

#[tokio::test]
async fn idle_expiry_closes_session_without_pagehide() {
    let exe = env!("CARGO_BIN_EXE_enishi");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let _srv = Guard(
        Command::new(exe)
            .args(["serve", "--port", &port.to_string()])
            .env("ENISHI_SESSION_IDLE_SECS", "5")
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let base = format!("http://127.0.0.1:{port}");
    for _ in 0..40 {
        if tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .is_ok()
        {
            break;
        }
        sleep(Duration::from_millis(80)).await;
    }
    let client = Client::builder().no_proxy().build().unwrap();
    let r = client
        .post(format!("{base}/live"))
        .json(&json!({"browser": true}))
        .send()
        .await
        .unwrap();
    let cookie = extract_cookie(r.headers());
    let body: Value = r.json().await.unwrap();
    let sid = body["session"].as_str().unwrap();
    assert_eq!(body["idle_timeout_secs"], 5);

    sleep(Duration::from_secs(6)).await;
    assert_eq!(
        client
            .post(format!("{base}/live/resume"))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    assert_eq!(
        client
            .post(format!("{base}/live/{sid}/control"))
            .header(header::COOKIE, &cookie)
            .json(&json!({"op":"status"}))
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
}

#[tokio::test]
async fn default_live_ai_success_quota_exhaustion_outage_and_fallback() {
    // 1. Success (no token required!) -> then quota exhaustion (budget_per_session = 1) -> auto offline fallback
    let calls = Arc::new(AtomicUsize::new(0));
    let c2 = calls.clone();
    let ok_url = spawn_mock(Router::new().route(
        "/chat/completions",
        post(move || {
            let n = c2.fetch_add(1, Ordering::SeqCst);
            async move {
                let body = if n == 0 {
                    r#"{"supported":true,"domain":"education","case":"standard","first_task":"assessment","required_capabilities":["assessment","curriculum"],"rationale":"Match K-17 rubric.","reject_reason":""}"#
                } else {
                    "not valid json {{"
                };
                axum::Json(json!({
                    "choices": [{"finish_reason": "stop", "message": {"content": body}}],
                    "usage": {"prompt_tokens": 40, "completion_tokens": 18, "total_tokens": 58}
                }))
            }
        }),
    ))
    .await;
    let cfg = Arc::new(
        ProviderConfig::loopback_mock(ok_url, "openai/gpt-oss-120b".into(), 5)
            .unwrap()
            .with_budgets(1, 4, 8),
    );
    let base = spawn_live_with_ai(Some(cfg)).await;
    let client = Client::builder().no_proxy().build().unwrap();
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
    enroll_role(&client, &base, sid, admin, "coach").await;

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
    assert_eq!(st["reasoning_status"]["default_mode"], "live-ai");
    assert_eq!(st["reasoning_status"]["demo_token_required"], false);

    // First compose uses LIVE AI (no token needed!)
    let first: Value = client
        .post(&ctrl)
        .bearer_auth(admin)
        .json(&json!({"op":"compose","prompt":"Create a personalized learning plan for fictional learner K-17","use_ai":true}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(first["supported"], true);
    assert_eq!(first["reasoning"], "live-ai");
    let run1 = first["id"].as_str().unwrap();
    client
        .post(&ctrl)
        .bearer_auth(admin)
        .json(&json!({"op":"stop","run":run1}))
        .send()
        .await
        .unwrap();

    // Second compose hits session budget (1/1) -> automatically falls back to offline deterministic planner
    let second: Value = client
        .post(&ctrl)
        .bearer_auth(admin)
        .json(&json!({"op":"compose","prompt":"Create a personalized learning plan for fictional learner K-17","use_ai":true}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(second["supported"], true);
    assert_eq!(second["reasoning"], "offline-fallback");
    assert!(
        second["fallback_reason"]
            .as_str()
            .unwrap()
            .to_lowercase()
            .contains("budget")
    );
    client
        .post(&ctrl)
        .bearer_auth(admin)
        .json(&json!({"op":"stop","run":second["id"].as_str().unwrap()}))
        .send()
        .await
        .unwrap();

    // Unsupported request under fallback still halts/rejects safely!
    let unsup: Value = client
        .post(&ctrl)
        .bearer_auth(admin)
        .json(&json!({"op":"compose","prompt":"Send $500 to Bob","use_ai":true}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(unsup["supported"], false);
    assert_eq!(unsup["reasoning"], "offline-fallback");

    // 2. Provider outage (HTTP 500) -> automatic offline fallback
    let err_url = spawn_mock(Router::new().route(
        "/chat/completions",
        post(|| async { (StatusCode::INTERNAL_SERVER_ERROR, "outage") }),
    ))
    .await;
    let cfg_outage = Arc::new(
        ProviderConfig::loopback_mock(err_url, "openai/gpt-oss-120b".into(), 3)
            .unwrap()
            .with_budgets(4, 4, 8),
    );
    let base2 = spawn_live_with_ai(Some(cfg_outage)).await;
    let c2_s: Value = client
        .post(format!("{base2}/live"))
        .json(&json!({"browser": true}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let sid2 = c2_s["session"].as_str().unwrap();
    let admin2 = c2_s["admin"].as_str().unwrap();
    let ctrl2 = format!("{base2}/live/{sid2}/control");
    enroll_role(&client, &base2, sid2, admin2, "coach").await;
    let fb: Value = client
        .post(&ctrl2)
        .bearer_auth(admin2)
        .json(&json!({"op":"compose","prompt":"Create a personalized learning plan for fictional learner K-17","use_ai":true}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(fb["supported"], true);
    assert_eq!(fb["reasoning"], "offline-fallback");
    assert!(!fb["fallback_reason"].as_str().unwrap().is_empty());

    // 3. Invalid JSON + 429 rate limit on PendingAi::Plan -> automatic offline fallback
    let rl_url = spawn_mock(Router::new().route(
        "/chat/completions",
        post(|| async { (StatusCode::TOO_MANY_REQUESTS, r#"{"error":"rate limit"}"#) }),
    ))
    .await;
    let cfg_rl = Arc::new(
        ProviderConfig::loopback_mock(rl_url, "openai/gpt-oss-120b".into(), 3)
            .unwrap()
            .with_budgets(4, 4, 8),
    );
    let base3 = spawn_live_with_ai(Some(cfg_rl)).await;
    let c3_s: Value = client
        .post(format!("{base3}/live"))
        .json(&json!({"browser": true}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let sid3 = c3_s["session"].as_str().unwrap();
    let admin3 = c3_s["admin"].as_str().unwrap();
    let ctrl3 = format!("{base3}/live/{sid3}/control");
    enroll_role(&client, &base3, sid3, admin3, "coach").await;
    let started: Value = client
        .post(&ctrl3)
        .bearer_auth(admin3)
        .json(&json!({"op":"start","workflow":{"domain":"education","case":"standard"},"use_ai":true}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(started["reasoning"], "live-ai");
    let mut saw_fallback = false;
    for _ in 0..30 {
        sleep(Duration::from_millis(120)).await;
        let evs: Value = client
            .post(&ctrl3)
            .bearer_auth(admin3)
            .json(&json!({"op":"events","from":0}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        if evs["events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["kind"] == "ai_fallback")
        {
            saw_fallback = true;
            break;
        }
    }
    assert!(saw_fallback, "expected automatic ai_fallback on 429");
}

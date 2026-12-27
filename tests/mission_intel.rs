use enishi::{
    api, discovery,
    identity::Message,
    live::{open_agent_id, profile, solve_challenge},
    passport::Passport,
    reputation::Stats,
    team::{self, CandidateInput},
    workflow,
};
use reqwest::Client;
use serde_json::{Value, json};
use std::{collections::BTreeSet, time::Duration};
use tokio::net::TcpListener;

async fn spawn_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, api::router()).await;
    });
    format!("http://{addr}")
}

async fn enroll_builtin(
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
    let p = profile(role, kp.public().to_owned()).unwrap();
    let enr: Value = client
        .post(format!("{base}/live/{sid}/enroll"))
        .bearer_auth(inv["ticket"].as_str().unwrap())
        .json(&Message::new(&kp, role, "network", sid, "enroll", json!(p)))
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

#[allow(clippy::too_many_arguments)]
async fn enroll_open(
    client: &Client,
    base: &str,
    sid: &str,
    admin: &str,
    kp: &Passport,
    name: &str,
    owner: &str,
    cap: &str,
    attest_now: bool,
) -> (String, String, u16) {
    let ctrl = format!("{base}/live/{sid}/control");
    let inv: Value = client
        .post(&ctrl)
        .bearer_auth(admin)
        .json(&json!({"op":"open_invite","allowed_capabilities":[cap]}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let ticket = inv["ticket"].as_str().unwrap();
    let pk = kp.public().to_owned();
    let ext_id = open_agent_id(&pk);
    let resp = client
        .post(format!("{base}/live/{sid}/enroll"))
        .bearer_auth(ticket)
        .json(&Message::new(
            kp,
            &ext_id,
            "network",
            sid,
            "enroll",
            json!({"name":name,"owner":owner,"public_key":pk,"capabilities":[cap]}),
        ))
        .send()
        .await
        .unwrap();
    let status = resp.status().as_u16();
    if status != 200 {
        return (ext_id, String::new(), status);
    }
    let enr: Value = resp.json().await.unwrap();
    let tok = enr["token"].as_str().unwrap().to_string();
    if attest_now {
        for ch in enr["challenges"].as_array().unwrap() {
            let ans = solve_challenge(ch["task"].as_str().unwrap(), &ch["input"]).unwrap();
            client
                .post(format!("{base}/live/{sid}/message"))
                .bearer_auth(&tok)
                .json(&Message::new(kp, &ext_id, "network", sid, "attest", ans))
                .send()
                .await
                .unwrap();
        }
    }
    client
        .post(format!("{base}/live/{sid}/message"))
        .bearer_auth(&tok)
        .json(&Message::new(
            kp,
            &ext_id,
            "network",
            sid,
            "heartbeat",
            Value::Null,
        ))
        .send()
        .await
        .unwrap();
    (ext_id, tok, status)
}

async fn heartbeat_job(
    client: &Client,
    base: &str,
    sid: &str,
    id: &str,
    kp: &Passport,
    tok: &str,
) -> Value {
    let reply: Value = client
        .post(format!("{base}/live/{sid}/message"))
        .bearer_auth(tok)
        .json(&Message::new(
            kp,
            id,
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
    reply["job"].clone()
}

async fn drive_discover(
    client: &Client,
    base: &str,
    sid: &str,
    run_id: &str,
    coach_kp: &Passport,
    coach_tok: &str,
) -> (String, Option<String>) {
    let job = heartbeat_job(client, base, sid, "coach", coach_kp, coach_tok).await;
    let task = job["task"].as_str().unwrap().to_string();
    let cands = serde_json::from_value::<Vec<_>>(job["input"]["candidates"].clone()).unwrap();
    let excl = serde_json::from_value(job["input"]["excluded"].clone()).unwrap();
    let (winner, report) = discovery::rank(&cands, &task, &excl);
    client
        .post(format!("{base}/live/{sid}/message"))
        .bearer_auth(coach_tok)
        .json(&Message::new(
            coach_kp, "coach", "network", run_id, "discover", report,
        ))
        .send()
        .await
        .unwrap();
    (task, winner)
}

#[test]
fn team_composer_benchmark_and_hard_filters() {
    let bench = team::synthetic_benchmark();
    let report = &bench["report"];
    assert_eq!(report["complete"], true);

    let w = &report["weights"];
    let sum = w["capability_trust"].as_f64().unwrap()
        + w["availability"].as_f64().unwrap()
        + w["workload"].as_f64().unwrap()
        + w["ownership_diversity"].as_f64().unwrap()
        + w["backup_coverage"].as_f64().unwrap();
    assert!((sum - 1.0).abs() < 1e-9);

    let selected = report["selected"]["team_key"].as_str().unwrap();
    assert_eq!(selected, "assessment=specialist-b,curriculum=generalist-a");
    let baseline_keys: Vec<&str> = report["baseline_global"]["assignments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["agent_id"].as_str().unwrap())
        .collect();
    assert_eq!(baseline_keys, vec!["generalist-a", "generalist-a"]);
    assert!(
        report["selected"]["breakdown"]["total"].as_f64().unwrap()
            > report["baseline_global"]["team_score_under_composer"]
                .as_f64()
                .unwrap()
    );

    let low_global = CandidateInput {
        profile: enishi::registry::Profile {
            id: "penalized".into(),
            name: "Penalized".into(),
            owner: "o".into(),
            public_key: "k".into(),
            fingerprint: "f".into(),
            capabilities: vec!["po".into()],
            verified_capabilities: vec!["po".into()],
            permissions: vec!["read:po".into()],
            available: true,
        },
        global: Stats {
            successes: 0,
            failures: 1,
            score: 100.0 * 2.0 / 6.0,
        },
        cap_stats: Default::default(),
        active_workload: 0,
    };
    let rep = team::compose(&[low_global], &["po"], &BTreeSet::new());
    assert!(!rep.complete);
    assert_eq!(rep.missing_capability.as_deref(), Some("po"));
    assert_eq!(rep.rejected[0].reason, "below global reputation floor");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn waiting_for_capability_ineligible_duplicate_resume_and_replay() {
    let base = spawn_server().await;
    let client = Client::builder().no_proxy().build().unwrap();
    let sess: Value = client
        .post(format!("{base}/live"))
        .json(&json!({"browser": true}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let sid = sess["session"].as_str().unwrap();
    let admin = sess["admin"].as_str().unwrap();
    let authority = sess["authority"].as_str().unwrap();
    let ctrl = format!("{base}/live/{sid}/control");

    let (coach_kp, coach_tok) = enroll_builtin(&client, &base, sid, admin, "coach").await;
    let (spec_kp, spec_tok) = enroll_builtin(&client, &base, sid, admin, "specialist").await;

    let start: Value = client
        .post(&ctrl)
        .bearer_auth(admin)
        .json(&json!({
            "op": "start",
            "workflow": {"domain": "education", "case": "standard"},
            "wait_secs": 30
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let run_id = start["id"].as_str().unwrap();

    // No assessment agent -> enters WAITING_FOR_CAPABILITY.
    let (_, w1) = drive_discover(&client, &base, sid, run_id, &coach_kp, &coach_tok).await;
    assert!(w1.is_none());

    let st_wait: Value = client
        .post(&ctrl)
        .bearer_auth(admin)
        .json(&json!({"op":"status"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(st_wait["current"]["state"], "waiting_for_capability");
    assert_eq!(st_wait["current"]["waiting_for"], "assessment");

    // Ineligible candidate (wrong capability) must NOT resolve vacancy.
    let bad_kp = Passport::generate();
    let (_, _, bad_st) = enroll_open(
        &client,
        &base,
        sid,
        admin,
        &bad_kp,
        "Wrong Cap",
        "team-bad",
        "review",
        true,
    )
    .await;
    assert_eq!(bad_st, 200);
    let st_still: Value = client
        .post(&ctrl)
        .bearer_auth(admin)
        .json(&json!({"op":"status"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(st_still["current"]["state"], "waiting_for_capability");

    // Brand-new eligible agent enrolls + attests -> duplicate rejected -> autonomous rediscovery resumes mission.
    let good_kp = Passport::generate();
    let (ext_id, ext_tok, st_ok) = enroll_open(
        &client,
        &base,
        sid,
        admin,
        &good_kp,
        "Nova Assessor",
        "team-nova",
        "assessment",
        true,
    )
    .await;
    assert_eq!(st_ok, 200);
    let (_, _, dup_st) = enroll_open(
        &client,
        &base,
        sid,
        admin,
        &good_kp,
        "Nova Clone",
        "team-clone",
        "assessment",
        true,
    )
    .await;
    assert_eq!(dup_st, 403);

    // Confirm event-driven resumption occurred automatically.
    let st_resumed: Value = client
        .post(&ctrl)
        .bearer_auth(admin)
        .json(&json!({"op":"status"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(st_resumed["current"]["state"], "running");

    // Coach discovers Nova -> Nova solves assessment.
    let (t1, winner1) = drive_discover(&client, &base, sid, run_id, &coach_kp, &coach_tok).await;
    assert_eq!(t1, "assessment");
    assert_eq!(winner1.as_deref(), Some(ext_id.as_str()));
    let job_a = heartbeat_job(&client, &base, sid, &ext_id, &good_kp, &ext_tok).await;
    let ans_a = workflow::solve("assessment", &job_a["input"]).unwrap();
    client
        .post(format!("{base}/live/{sid}/message"))
        .bearer_auth(&ext_tok)
        .json(&Message::new(
            &good_kp,
            &ext_id,
            "coach",
            run_id,
            "read:assessment",
            ans_a,
        ))
        .send()
        .await
        .unwrap();

    // Coach discovers specialist -> specialist solves curriculum.
    let (t2, winner2) = drive_discover(&client, &base, sid, run_id, &coach_kp, &coach_tok).await;
    assert_eq!(t2, "curriculum");
    assert_eq!(winner2.as_deref(), Some("specialist"));
    let job_c = heartbeat_job(&client, &base, sid, "specialist", &spec_kp, &spec_tok).await;
    let ans_c = workflow::solve("curriculum", &job_c["input"]).unwrap();
    client
        .post(format!("{base}/live/{sid}/message"))
        .bearer_auth(&spec_tok)
        .json(&Message::new(
            &spec_kp,
            "specialist",
            "coach",
            run_id,
            "read:curriculum",
            ans_c,
        ))
        .send()
        .await
        .unwrap();

    // Coach submits final result.
    let job_r = heartbeat_job(&client, &base, sid, "coach", &coach_kp, &coach_tok).await;
    let ans_r = workflow::solve("result", &job_r["input"]).unwrap();
    client
        .post(format!("{base}/live/{sid}/message"))
        .bearer_auth(&coach_tok)
        .json(&Message::new(
            &coach_kp, "coach", "network", run_id, "result", ans_r,
        ))
        .send()
        .await
        .unwrap();

    // Verify capability-specific reputation recorded (Nova assessment: 60.0, 1 success).
    let st_done: Value = client
        .post(&ctrl)
        .bearer_auth(admin)
        .json(&json!({"op":"status"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(st_done["current"]["state"], "completed");
    assert_eq!(
        st_done["agents"][&ext_id]["capability_reputation"]["assessment"]["score"],
        60.0
    );
    assert_eq!(
        st_done["agents"][&ext_id]["capability_reputation"]["assessment"]["successes"],
        1
    );

    // Export receipt and verify via POST /receipt/verify (including rejection matrix).
    let raw_receipt = client
        .post(&ctrl)
        .bearer_auth(admin)
        .json(&json!({"op":"receipt","run":run_id}))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();

    // Valid receipt + separate trusted pin.
    let ok_verify: Value = client
        .post(format!("{base}/receipt/verify"))
        .json(&json!({"receipt_json": raw_receipt, "trusted_pin": authority}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(ok_verify["verified"], true);
    let rec_events = ok_verify["receipt"]["events"].as_array().unwrap();
    assert!(
        rec_events
            .iter()
            .any(|e| e["kind"] == "waiting_for_capability")
    );
    assert!(rec_events.iter().any(|e| e["kind"] == "vacancy_resolved"));
    assert!(rec_events.iter().any(|e| e["kind"] == "registration"));
    assert!(rec_events.iter().any(|e| e["kind"] == "team_recomposed"));

    // Missing pin -> 400
    assert_eq!(
        client
            .post(format!("{base}/receipt/verify"))
            .json(&json!({"receipt_json": raw_receipt, "trusted_pin": ""}))
            .send()
            .await
            .unwrap()
            .status(),
        400
    );
    // Wrong pin -> 400
    let wrong_pin = Passport::generate().public().to_owned();
    assert_eq!(
        client
            .post(format!("{base}/receipt/verify"))
            .json(&json!({"receipt_json": raw_receipt, "trusted_pin": wrong_pin}))
            .send()
            .await
            .unwrap()
            .status(),
        400
    );
    // Tampered receipt -> 400
    let tampered = raw_receipt.replace("learning-plan", "altered-plan");
    assert_eq!(
        client
            .post(format!("{base}/receipt/verify"))
            .json(&json!({"receipt_json": tampered, "trusted_pin": authority}))
            .send()
            .await
            .unwrap()
            .status(),
        400
    );
    // Malformed receipt -> 400
    assert_eq!(
        client
            .post(format!("{base}/receipt/verify"))
            .json(&json!({"receipt_json": "{\"not\":\"a receipt\"}", "trusted_pin": authority}))
            .send()
            .await
            .unwrap()
            .status(),
        400
    );
    // Oversized receipt (>512KB) -> 413
    let huge = "x".repeat(520 * 1024);
    assert_eq!(
        client
            .post(format!("{base}/receipt/verify"))
            .json(&json!({"receipt_json": huge, "trusted_pin": authority}))
            .send()
            .await
            .unwrap()
            .status(),
        413
    );

    // Also verify compare_team endpoint reports live capability scores + synthetic benchmark.
    let cmp: Value = client
        .post(&ctrl)
        .bearer_auth(admin)
        .json(&json!({"op":"compare_team","domain":"education","case":"standard"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(cmp["live"]["complete"], true);
    assert!(
        cmp["benchmark"]["label"]
            .as_str()
            .unwrap()
            .contains("synthetic")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn waiting_timeout_and_stop_before_late_arrival() {
    let base = spawn_server().await;
    let client = Client::builder().no_proxy().build().unwrap();
    let sess: Value = client
        .post(format!("{base}/live"))
        .json(&json!({"browser": true}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let sid = sess["session"].as_str().unwrap();
    let admin = sess["admin"].as_str().unwrap();
    let ctrl = format!("{base}/live/{sid}/control");
    let (coach_kp, coach_tok) = enroll_builtin(&client, &base, sid, admin, "coach").await;

    // 1. Timeout case (wait_secs = 1)
    let s1: Value = client
        .post(&ctrl)
        .bearer_auth(admin)
        .json(&json!({"op":"start","workflow":{"domain":"education","case":"standard"},"wait_secs":1}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    drive_discover(
        &client,
        &base,
        sid,
        s1["id"].as_str().unwrap(),
        &coach_kp,
        &coach_tok,
    )
    .await;
    tokio::time::sleep(Duration::from_millis(1200)).await;
    let st_to: Value = client
        .post(&ctrl)
        .bearer_auth(admin)
        .json(&json!({"op":"status"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(st_to["current"]["state"], "halted");
    assert!(
        st_to["current"]["result"]["reason"]
            .as_str()
            .unwrap()
            .contains("timed out")
    );

    // 2. STOP while waiting + late arrival must NOT restart cancelled mission.
    let s2: Value = client
        .post(&ctrl)
        .bearer_auth(admin)
        .json(&json!({"op":"start","workflow":{"domain":"education","case":"standard"},"wait_secs":30}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let run2 = s2["id"].as_str().unwrap();
    drive_discover(&client, &base, sid, run2, &coach_kp, &coach_tok).await;
    let stopped: Value = client
        .post(&ctrl)
        .bearer_auth(admin)
        .json(&json!({"op":"stop","run":run2}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(stopped["current"]["state"], "cancelled");

    let late_kp = Passport::generate();
    let (_, _, late_st) = enroll_open(
        &client,
        &base,
        sid,
        admin,
        &late_kp,
        "Late Assessor",
        "team-late",
        "assessment",
        true,
    )
    .await;
    assert_eq!(late_st, 200);
    let st_after: Value = client
        .post(&ctrl)
        .bearer_auth(admin)
        .json(&json!({"op":"status"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(st_after["current"]["state"], "cancelled");
    assert_eq!(st_after["current"]["id"], run2);
}

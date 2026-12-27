use enishi::{
    api,
    identity::Message,
    live::{open_agent_id, profile, solve_challenge},
    passport::Passport,
};
use reqwest::Client;
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
    time::Duration,
};
use tokio::net::TcpListener;

const EXE: &str = env!("CARGO_BIN_EXE_enishi");

async fn spawn_server() -> (String, u16) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let port = addr.port();
    tokio::spawn(async move {
        let _ = axum::serve(listener, api::router()).await;
    });
    (format!("http://{addr}"), port)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn manifest_open_enrollment_security_and_attacks() {
    let (base, _) = spawn_server().await;
    let client = Client::builder().no_proxy().build().unwrap();

    // 1. Machine-readable public agent manifest
    let manifest: Value = client
        .get(format!("{base}/.well-known/enishi-agent.json"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(manifest["protocol"], "enishi-agent-v1");
    assert_eq!(manifest["policy"], enishi::passport::POLICY);
    assert_eq!(manifest["attestation_required"], true);

    // Create two isolated sessions A and B
    let sess_a: Value = client
        .post(format!("{base}/live"))
        .json(&json!({"browser": true}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let sess_b: Value = client
        .post(format!("{base}/live"))
        .json(&json!({"browser": true}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let sid_a = sess_a["session"].as_str().unwrap();
    let admin_a = sess_a["admin"].as_str().unwrap();
    let sid_b = sess_b["session"].as_str().unwrap();
    let ctrl_a = format!("{base}/live/{sid_a}/control");

    // 2. Request scoped open invite for session A (assessment only)
    let inv: Value = client
        .post(&ctrl_a)
        .bearer_auth(admin_a)
        .json(&json!({"op":"open_invite","allowed_capabilities":["assessment"]}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let ticket = inv["ticket"].as_str().unwrap();

    let kp = Passport::generate();
    let pk = kp.public().to_owned();
    let ext_id = open_agent_id(&pk);

    // Cross-session ticket misuse rejected
    let bad_sess = Message::new(
        &kp,
        &ext_id,
        "network",
        sid_b,
        "enroll",
        json!({"name":"Orion","owner":"team-a","public_key":pk,"capabilities":["assessment"]}),
    );
    assert_eq!(
        client
            .post(format!("{base}/live/{sid_b}/enroll"))
            .bearer_auth(ticket)
            .json(&bad_sess)
            .send()
            .await
            .unwrap()
            .status(),
        403
    );

    // Unauthorized capability claim rejected
    let unauth_cap = Message::new(
        &kp,
        &ext_id,
        "network",
        sid_a,
        "enroll",
        json!({"name":"Orion","owner":"team-a","public_key":pk,"capabilities":["po"]}),
    );
    assert_eq!(
        client
            .post(format!("{base}/live/{sid_a}/enroll"))
            .bearer_auth(ticket)
            .json(&unauth_cap)
            .send()
            .await
            .unwrap()
            .status(),
        403
    );

    // Self-attestation rejected
    let self_att = Message::new(
        &kp,
        &ext_id,
        "network",
        sid_a,
        "enroll",
        json!({
            "name":"Orion","owner":"team-a","public_key":pk,
            "capabilities":["assessment"],"verified_capabilities":["assessment"]
        }),
    );
    assert_eq!(
        client
            .post(format!("{base}/live/{sid_a}/enroll"))
            .bearer_auth(ticket)
            .json(&self_att)
            .send()
            .await
            .unwrap()
            .status(),
        403
    );

    // Valid open enrollment succeeds with empty verified_capabilities and score 50
    let ok_msg = Message::new(
        &kp,
        &ext_id,
        "network",
        sid_a,
        "enroll",
        json!({"name":"Orion","owner":"team-a","public_key":pk,"capabilities":["assessment"]}),
    );
    let enr: Value = client
        .post(format!("{base}/live/{sid_a}/enroll"))
        .bearer_auth(ticket)
        .json(&ok_msg)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let tok = enr["token"].as_str().unwrap();
    assert_eq!(enr["agent_id"], ext_id);

    // Single-use ticket replay rejected
    assert_eq!(
        client
            .post(format!("{base}/live/{sid_a}/enroll"))
            .bearer_auth(ticket)
            .json(&ok_msg)
            .send()
            .await
            .unwrap()
            .status(),
        403
    );

    // Duplicate identity (reusing same key with a new invite & same/different display name) rejected
    let inv2: Value = client
        .post(&ctrl_a)
        .bearer_auth(admin_a)
        .json(&json!({"op":"open_invite","allowed_capabilities":["assessment"]}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let t2 = inv2["ticket"].as_str().unwrap();
    let dup = Message::new(
        &kp,
        &ext_id,
        "network",
        sid_a,
        "enroll",
        json!({"name":"Renamed Clone","owner":"team-x","public_key":pk,"capabilities":["assessment"]}),
    );
    assert_eq!(
        client
            .post(format!("{base}/live/{sid_a}/enroll"))
            .bearer_auth(t2)
            .json(&dup)
            .send()
            .await
            .unwrap()
            .status(),
        403
    );

    // Distinct key with the SAME display name ("Orion") gets a DISTINCT key-bound ID
    let kp2 = Passport::generate();
    let pk2 = kp2.public().to_owned();
    let ext_id2 = open_agent_id(&pk2);
    assert_ne!(ext_id, ext_id2);
    let same_name = Message::new(
        &kp2,
        &ext_id2,
        "network",
        sid_a,
        "enroll",
        json!({"name":"Orion","owner":"team-b","public_key":pk2,"capabilities":["assessment"]}),
    );
    let enr2: Value = client
        .post(format!("{base}/live/{sid_a}/enroll"))
        .bearer_auth(t2)
        .json(&same_name)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(enr2["agent_id"], ext_id2);

    // Complete attestation + heartbeat for ext_id
    let ch = &enr["challenges"][0];
    let ans = solve_challenge("assessment", &ch["input"]).unwrap();
    let att: Value = client
        .post(format!("{base}/live/{sid_a}/message"))
        .bearer_auth(tok)
        .json(&Message::new(&kp, &ext_id, "network", sid_a, "attest", ans))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(att["attested"], true);
    client
        .post(format!("{base}/live/{sid_a}/message"))
        .bearer_auth(tok)
        .json(&Message::new(
            &kp,
            &ext_id,
            "network",
            sid_a,
            "heartbeat",
            Value::Null,
        ))
        .send()
        .await
        .unwrap();

    // Standalone impersonation probe from newly enrolled open agent is rejected (unknown attribution)
    let forged = Message::new(
        &kp,
        "coach",
        "network",
        sid_a,
        "result",
        json!({"decision":"forged"}),
    );
    let f_res = client
        .post(format!("{base}/live/{sid_a}/message"))
        .bearer_auth(tok)
        .json(&forged)
        .send()
        .await
        .unwrap();
    assert_eq!(f_res.status(), 403);

    // Standalone fake-review probe from newly enrolled open agent is rejected
    let rev = Message::new(
        &kp,
        &ext_id,
        "coach",
        sid_a,
        "review",
        json!({"target":"coach","stars":5,"receipt":null}),
    );
    let r_res = client
        .post(format!("{base}/live/{sid_a}/message"))
        .bearer_auth(tok)
        .json(&rev)
        .send()
        .await
        .unwrap();
    assert_eq!(r_res.status(), 403);

    // Verify dynamic agent appears in status and events show both rejections with attribution
    let ev: Value = client
        .post(&ctrl_a)
        .bearer_auth(admin_a)
        .json(&json!({"op":"events","from":0}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let arr = ev["events"].as_array().unwrap();
    assert!(arr.iter().any(|e| {
        e["kind"] == "network"
            && e["detail"]["response"] == "invalid authentication"
            && e["detail"]["attribution"]
                .as_str()
                .unwrap_or("")
                .contains("unknown attribution")
    }));
    assert!(
        arr.iter().any(|e| e["kind"] == "network"
            && e["detail"]["response"] == "no verified assignment receipt")
    );

    // 3. Verify newly enrolled agent is DYNAMICALLY SELECTED in discovery when built-in analyst is absent
    let mut coach_tok = String::new();
    let mut coach_kp = Passport::generate();
    for role in ["coach", "specialist"] {
        let inv_r: Value = client
            .post(&ctrl_a)
            .bearer_auth(admin_a)
            .json(&json!({"op":"invite","role":role}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let kp_r = Passport::generate();
        let p_r = profile(role, kp_r.public().to_owned()).unwrap();
        let enr_r: Value = client
            .post(format!("{base}/live/{sid_a}/enroll"))
            .bearer_auth(inv_r["ticket"].as_str().unwrap())
            .json(&Message::new(
                &kp_r,
                role,
                "network",
                sid_a,
                "enroll",
                json!(p_r),
            ))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let tok_r = enr_r["token"].as_str().unwrap();
        let ch_r = &enr_r["challenges"][0];
        let ans_r = solve_challenge(ch_r["task"].as_str().unwrap(), &ch_r["input"]).unwrap();
        client
            .post(format!("{base}/live/{sid_a}/message"))
            .bearer_auth(tok_r)
            .json(&Message::new(
                &kp_r, role, "network", sid_a, "attest", ans_r,
            ))
            .send()
            .await
            .unwrap();
        client
            .post(format!("{base}/live/{sid_a}/message"))
            .bearer_auth(tok_r)
            .json(&Message::new(
                &kp_r,
                role,
                "network",
                sid_a,
                "heartbeat",
                Value::Null,
            ))
            .send()
            .await
            .unwrap();
        if role == "coach" {
            coach_tok = tok_r.to_string();
            coach_kp = kp_r;
        }
    }
    // Start Education mission; coach should discover and SELECT ext_id (NOT hardcoded `analyst`)!
    let start: Value = client
        .post(&ctrl_a)
        .bearer_auth(admin_a)
        .json(&json!({"op":"start","workflow":{"domain":"education","case":"standard"}}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let run_id = start["id"].as_str().unwrap();
    let hb: Value = client
        .post(format!("{base}/live/{sid_a}/message"))
        .bearer_auth(&coach_tok)
        .json(&Message::new(
            &coach_kp,
            "coach",
            "network",
            sid_a,
            "heartbeat",
            Value::Null,
        ))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let job = &hb["job"];
    let cands = serde_json::from_value::<Vec<_>>(job["input"]["candidates"].clone()).unwrap();
    let excl = serde_json::from_value(job["input"]["excluded"].clone()).unwrap();
    let (winner, report) = enishi::discovery::rank(&cands, job["task"].as_str().unwrap(), &excl);
    assert_eq!(winner.as_deref(), Some(ext_id.as_str()));
    client
        .post(format!("{base}/live/{sid_a}/message"))
        .bearer_auth(&coach_tok)
        .json(&Message::new(
            &coach_kp, "coach", "network", run_id, "discover", report,
        ))
        .send()
        .await
        .unwrap();
    // Verify ext_id actually receives the signed read:assessment job!
    let ext_hb: Value = client
        .post(format!("{base}/live/{sid_a}/message"))
        .bearer_auth(tok)
        .json(&Message::new(
            &kp,
            &ext_id,
            "network",
            sid_a,
            "heartbeat",
            Value::Null,
        ))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(ext_hb["job"]["action"], "read:assessment");
    // Submit bad work (score 999) from ext_id and verify penalty 50 -> 33.33!
    let mut bad_ev = enishi::workflow::solve("assessment", &ext_hb["job"]["input"]).unwrap();
    bad_ev["score"] = json!(999);
    let bad_sub = client
        .post(format!("{base}/live/{sid_a}/message"))
        .bearer_auth(tok)
        .json(&Message::new(
            &kp,
            &ext_id,
            "coach",
            run_id,
            "read:assessment",
            bad_ev,
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(bad_sub.status(), 403);
    let st_after: Value = client
        .post(&ctrl_a)
        .bearer_auth(admin_a)
        .json(&json!({"op":"status"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let score = st_after["agents"][&ext_id]["reputation"]["score"]
        .as_f64()
        .unwrap();
    assert!(
        (score - 33.333333333333336).abs() < 0.05,
        "got score {score}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn external_cli_join_discovers_manifest_and_enrolls() {
    let (base, _) = spawn_server().await;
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
    let inv: Value = client
        .post(&ctrl)
        .bearer_auth(admin)
        .json(&json!({"op":"open_invite","allowed_capabilities":["assessment"]}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let ticket = inv["ticket"].as_str().unwrap();

    let mut child = Command::new(EXE)
        .args([
            "join",
            "--url",
            &base,
            "--session",
            sid,
            "--name",
            "Orion Verifier",
            "--owner",
            "team-orion",
            "--capabilities",
            "assessment",
            "--duration-secs",
            "2",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "{ticket}").unwrap();

    // Poll until the newly joined external agent appears online in status
    let mut found = false;
    for _ in 0..30 {
        tokio::time::sleep(Duration::from_millis(200)).await;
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
        if let Some(agents) = st["agents"].as_object()
            && agents.iter().any(|(id, a)| {
                id.starts_with("ext-")
                    && a["profile"]["name"] == "Orion Verifier"
                    && a["profile"]["verified_capabilities"] == json!(["assessment"])
            })
        {
            found = true;
            break;
        }
    }
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "enishi join failed: {:?}", out);
    assert!(
        found,
        "external CLI agent never appeared attested in status"
    );
}

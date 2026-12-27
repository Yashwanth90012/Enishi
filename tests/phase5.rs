use enishi::{
    api, discovery,
    identity::Message,
    live::{profile, solve_challenge},
    passport::Passport,
    reasoning::{CoordinatorPlan, SpecialistNote, SynthesisNote},
    registry::Profile,
    worker::normalize_base_url,
};
use reqwest::Client;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use tokio::net::TcpListener;

async fn spawn_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, api::router()).await;
    });
    format!("http://{addr}")
}

#[test]
fn discovery_distinguishes_unverified_and_ineligible() {
    let make = |id: &str, cap: &str, verified: bool, perms: &[&str], avail: bool| Profile {
        id: id.into(),
        name: id.into(),
        owner: format!("owner-{id}"),
        public_key: "k".into(),
        fingerprint: "f".into(),
        capabilities: vec![cap.into()],
        verified_capabilities: if verified { vec![cap.into()] } else { vec![] },
        permissions: perms.iter().map(|s| s.to_string()).collect(),
        available: avail,
    };
    let candidates = vec![
        (make("a-unverified", "po", false, &["read:po"], true), 90.0),
        (
            make("b-missing", "receipt", true, &["read:receipt"], true),
            90.0,
        ),
        (make("c-noperms", "po", true, &["review"], true), 90.0),
        (make("d-offline", "po", true, &["read:po"], false), 90.0),
        (make("e-lowrep", "po", true, &["read:po"], true), 35.0),
        (make("f-excluded", "po", true, &["read:po"], true), 99.0),
        (make("g-valid", "po", true, &["read:po"], true), 50.0),
    ];
    let mut excluded = BTreeSet::new();
    excluded.insert("f-excluded".into());
    let (winner, report) = discovery::rank(&candidates, "po", &excluded);
    assert_eq!(winner.as_deref(), Some("g-valid"));
    let rows = report["candidates"].as_array().unwrap();
    let reason = |id: &str| {
        rows.iter().find(|r| r["id"] == id).unwrap()["reason"]
            .as_str()
            .unwrap()
    };
    assert_eq!(reason("a-unverified"), "capability unverified");
    assert_eq!(reason("b-missing"), "missing capability");
    assert_eq!(reason("c-noperms"), "tool not authorized");
    assert_eq!(reason("d-offline"), "unavailable");
    assert_eq!(reason("e-lowrep"), "below reputation floor");
    assert_eq!(reason("f-excluded"), "failed verification; excluded");
    assert_eq!(reason("g-valid"), "selected");
}

#[test]
fn external_worker_url_validation() {
    assert!(
        normalize_base_url(8000, None)
            .unwrap()
            .starts_with("http://127.0.0.1:8000")
    );
    assert_eq!(
        normalize_base_url(
            8000,
            Some("https://enishi-observatory.onrender.com/".into())
        )
        .unwrap(),
        "https://enishi-observatory.onrender.com"
    );
    assert!(normalize_base_url(8000, Some("http://example.com".into())).is_err());
    assert!(normalize_base_url(8000, Some("https://user:pass@example.com".into())).is_err());
}

#[test]
fn structured_ai_schemas_reject_invalid_payloads() {
    let ok_plan = CoordinatorPlan::parse(
        r#"{"first_task":"assessment","rationale":"Check learner answers first."}"#,
        &["assessment", "curriculum"],
    )
    .unwrap();
    assert_eq!(ok_plan.first_task, "assessment");
    assert!(
        CoordinatorPlan::parse(
            r#"{"first_task":"arbitrary","rationale":"Nope."}"#,
            &["assessment", "curriculum"],
        )
        .is_err()
    );
    assert!(
        CoordinatorPlan::parse(
            r#"{"first_task":"assessment","rationale":"Ok.","extra":1}"#,
            &["assessment"],
        )
        .is_err()
    );

    assert!(
        SpecialistNote::parse(r#"{"summary":"Gap in fractions.","confidence":"high"}"#).is_ok()
    );
    assert!(
        SpecialistNote::parse(r#"{"summary":"Gap in fractions.","confidence":"certain"}"#).is_err()
    );

    assert!(
        SynthesisNote::parse(
            r#"{"plan_summary":"Assign ORBIT-F1 and ORBIT-A2.","key_risk":"Low confidence on Q2."}"#
        )
        .is_ok()
    );
    assert!(SynthesisNote::parse(r#"{"plan_summary":"","key_risk":"None"}"#).is_err());
}

#[tokio::test]
async fn capability_attestation_lifecycle_and_ai_gate() {
    let base = spawn_server().await;
    let client = Client::builder().no_proxy().build().unwrap();

    let created: Value = client
        .post(format!("{base}/live"))
        .json(&json!({}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let sid = created["session"].as_str().unwrap();
    let admin = created["admin"].as_str().unwrap();
    let ctrl = format!("{base}/live/{sid}/control");

    // 1. Hosted/unconfigured AI mode must reject billable use_ai=true requests.
    let ai_deny = client
        .post(&ctrl)
        .bearer_auth(admin)
        .json(&json!({"op":"start","workflow":{"domain":"education","case":"standard"},"use_ai":true}))
        .send()
        .await
        .unwrap();
    assert_eq!(ai_deny.status(), 403);

    // 2. Invite an external worker (`analyst`).
    let inv: Value = client
        .post(&ctrl)
        .bearer_auth(admin)
        .json(&json!({"op":"invite","role":"analyst"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let ticket = inv["ticket"].as_str().unwrap();

    let kp = Passport::generate();
    let mut forged_profile = profile("analyst", kp.public().to_owned()).unwrap();
    forged_profile.verified_capabilities = vec!["assessment".into()];
    let self_attest = Message::new(
        &kp,
        "analyst",
        "network",
        sid,
        "enroll",
        json!(forged_profile),
    );
    let self_res = client
        .post(format!("{base}/live/{sid}/enroll"))
        .bearer_auth(ticket)
        .json(&self_attest)
        .send()
        .await
        .unwrap();
    assert_eq!(self_res.status(), 403);

    // Valid enrollment starts with zero verified capabilities and receives a challenge.
    let clean_profile = profile("analyst", kp.public().to_owned()).unwrap();
    let enroll_msg = Message::new(
        &kp,
        "analyst",
        "network",
        sid,
        "enroll",
        json!(clean_profile),
    );
    let enrolled: Value = client
        .post(format!("{base}/live/{sid}/enroll"))
        .bearer_auth(ticket)
        .json(&enroll_msg)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let token = enrolled["token"].as_str().unwrap();
    let challenge = &enrolled["challenges"][0];
    assert_eq!(challenge["action"], "attest");

    let st_before: Value = client
        .post(&ctrl)
        .bearer_auth(admin)
        .json(&json!({"op":"status"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        st_before["agents"]["analyst"]["profile"]["verified_capabilities"],
        json!([])
    );

    // Solve challenge and submit signed attestation.
    let answer = solve_challenge("assessment", &challenge["input"]).unwrap();
    let attest_msg = Message::new(&kp, "analyst", "network", sid, "attest", answer);
    let attest_res: Value = client
        .post(format!("{base}/live/{sid}/message"))
        .bearer_auth(token)
        .json(&attest_msg)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(attest_res["attested"], true);
    assert_eq!(attest_res["verified_capabilities"], json!(["assessment"]));

    // Replay of the exact same signed attestation must be rejected.
    let replay_res = client
        .post(format!("{base}/live/{sid}/message"))
        .bearer_auth(token)
        .json(&attest_msg)
        .send()
        .await
        .unwrap();
    assert_eq!(replay_res.status(), 403);

    // Reputation must NOT increase merely for registration or challenge success.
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
    assert_eq!(st_after["agents"]["analyst"]["reputation"]["score"], 50.0);
    assert_eq!(
        st_after["agents"]["analyst"]["profile"]["verified_capabilities"],
        json!(["assessment"])
    );
}

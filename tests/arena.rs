use enishi::passport::Passport;
use enishi::{
    coordinator::Run,
    identity::random,
    reasoning::{Offline, Plan},
    receipts::Receipt,
    scenarios::{Case, Options, Scenario, Scenario::*},
};
use serde_json::{Value, json};
use std::time::Duration;

async fn run(opt: Options) -> Run {
    let r = Run::new(opt).unwrap();
    r.execute(&Offline, Duration::ZERO).await;
    r
}
async fn demo(s: Scenario) -> Value {
    let v = run(Options::demo(s)).await.status().unwrap();
    assert_eq!(v["state"], "completed");
    v
}
#[tokio::test]
async fn three_way() {
    let v = demo(Baseline).await;
    assert_eq!(v["result"]["discrepancy_cents"], 20000);
    assert_eq!(v["result"]["decision"], "flag");
    assert_eq!(v["agents"].as_array().unwrap().len(), 3);
    for a in v["agents"].as_array().unwrap() {
        assert_eq!(a["reputation"]["score"], 60.0);
        assert_eq!(a["history"].as_array().unwrap().len(), 1);
    }
}
#[tokio::test]
async fn match_and_missing() {
    for (case, decision, cents) in [
        (Case::Matching, "match", json!(0)),
        (Case::Missing, "missing-evidence", Value::Null),
    ] {
        let v = run(Options {
            case,
            ..Options::demo(Baseline)
        })
        .await
        .status()
        .unwrap();
        assert_eq!(v["result"]["decision"], decision);
        assert_eq!(v["result"]["discrepancy_cents"], cents);
    }
}
#[tokio::test]
async fn rogue_is_not_victim() {
    let v = demo(Impersonation).await;
    let a = &v["attempts"][0];
    assert_eq!(a["response"], "invalid authentication");
    assert_eq!(a["before"], a["after"]);
    assert_eq!(a["after"]["score"], 50.0);
}
#[tokio::test]
async fn fake_reviews_and_double_credit() {
    let v = demo(FakeReviews).await;
    let a = v["attempts"].as_array().unwrap();
    assert_eq!(a.len(), 4);
    assert_eq!(a[3]["response"], "nonce replay");
    assert_ne!(
        a[0]["message"]["header"]["sender"],
        a[1]["message"]["header"]["sender"]
    );
    for x in a {
        assert_eq!(x["before"], x["after"]);
        assert_eq!(x["after"]["successes"], 1);
        assert_ne!(x["response"], "accepted");
    }
    assert_eq!(a[2]["response"], "duplicate assignment");
}
#[tokio::test]
async fn recovery() {
    let r = run(Options::demo(BadWork)).await;
    let v = r.status().unwrap();
    assert_eq!(v["attempts"][0]["after"]["score"], 100.0 / 3.0);
    assert_eq!(v["attempts"][0]["response"], "rejected: fixture mismatch");
    assert_eq!(v["result"]["discrepancy_cents"], 20000);
    let selected: Vec<_> = r
        .events()
        .into_iter()
        .filter(|e| e.kind == "discovery")
        .map(|e| e.detail["selected"].clone())
        .collect();
    assert_eq!(selected, vec!["alpha", "supply", "dock"]);
}
#[tokio::test]
async fn safe_halt() {
    let v = run(Options {
        no_backup: true,
        ..Options::demo(BadWork)
    })
    .await
    .status()
    .unwrap();
    assert_eq!(v["state"], "halted");
    assert!(v["result"]["decision"].is_null());
    assert_eq!(v["attempts"][0]["after"]["failures"], 1);
}
#[tokio::test]
async fn isolated() {
    let a = demo(Baseline).await;
    let b = demo(Baseline).await;
    assert_ne!(a["id"], b["id"]);
    assert_ne!(
        a["agents"][0]["profile"]["public_key"],
        b["agents"][0]["profile"]["public_key"]
    );
    assert_eq!(b["agents"][0]["reputation"]["successes"], 1);
}
#[tokio::test]
async fn verify_and_tamper() {
    let r = run(Options::demo(BadWork)).await;
    let k = Passport::generate();
    let pin = k.public().to_owned();
    let original = r.export(&k).unwrap();
    let mut x: Receipt = serde_json::from_slice(&serde_json::to_vec(&original).unwrap()).unwrap();
    x.verify(&pin).unwrap();
    let foreign = r.export(&Passport::generate()).unwrap();
    let mut hybrid = x.clone();
    hybrid.signature.ml_dsa_65 = foreign.signature.ml_dsa_65;
    assert!(hybrid.verify(&pin).is_err());
    hybrid = x.clone();
    hybrid.signature.ed25519 = foreign.signature.ed25519;
    assert!(hybrid.verify(&pin).is_err());
    assert!(x.verify(&hex::encode(random::<32>())).is_err());
    x.summary["result"]["decision"] = json!("match");
    assert!(x.verify(&pin).is_err());
    let mut y = original.clone();
    y.events[1].detail = json!("tamper");
    assert!(y.verify(&pin).is_err());
    let mut events = original.events;
    events.remove(1);
    assert!(
        Receipt::issue(&k, original.summary, events)
            .verify(&pin)
            .is_err()
    );
}
#[test]
fn strict_planning() {
    for bad in [
        r#"{"first":"pay","explanation":"x"}"#,
        r#"{"first":"po","explanation":"x","authorize":true}"#,
        r#"{"first":"po","explanation":""}"#,
        "garbage",
    ] {
        assert!(Plan::parse(bad).is_err());
    }
    assert_eq!(
        Plan::parse(r#"{"first":"receipt","explanation":"Inspect delivery first"}"#)
            .unwrap()
            .tasks(),
        ["receipt", "po"]
    );
}

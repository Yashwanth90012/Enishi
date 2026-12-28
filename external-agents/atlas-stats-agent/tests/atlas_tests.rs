use atlas_stats_agent::{
    CAPABILITIES, build_enrollment, normalize_base_url,
    protocol::{MAX_BODY_BYTES, Message, Passport},
    solve_challenge, solve_series, verify_series,
};
use serde_json::json;

#[test]
fn atlas_scope_crypto_and_aggregation() {
    let key = Passport::generate();
    let e = build_enrollment(key.public_key().to_owned());
    e.validate().unwrap();
    assert!(e.verified_capabilities.is_empty());
    let msg = Message::new(
        &key,
        key.agent_id(),
        "network",
        &"a".repeat(32),
        "enroll",
        json!(e),
    );
    assert!(serde_json::to_vec(&msg).unwrap().len() <= MAX_BODY_BYTES);
    msg.authenticate(key.public_key(), &"a".repeat(32)).unwrap();

    let data = json!([5, 8, 12, 20]);
    for cap in CAPABILITIES {
        let out = solve_series(cap, &data).unwrap();
        assert!(verify_series(cap, &data, &out));
        let ch = solve_challenge(cap, &json!({"challenge_id": "c1", "values": data})).unwrap();
        assert_eq!(ch["capability"], *cap);
    }
    assert_eq!(
        solve_series("numbers.sum", &data).unwrap()["value"],
        json!(45)
    );
    assert!(solve_series("numbers.unique", &data).is_err());
    assert!(normalize_base_url("http://example.com").is_err());
}

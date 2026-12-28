use serde_json::json;
use starter_external_agent::{
    build_enrollment, handle_challenge, handle_task,
    protocol::{MAX_BODY_BYTES, Message, Passport},
};

#[test]
fn starter_template_enrolls_and_solves_locally() {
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
    assert_eq!(
        handle_task("numbers.count", &json!([1, 2, 3])).unwrap()["value"],
        json!(3)
    );
    assert_eq!(
        handle_challenge("numbers.count", &json!({"challenge_id":"c","values":[4,5]})).unwrap()["proof"]
            ["value"],
        json!(2)
    );
    assert!(handle_task("numbers.sum", &json!([1, 2])).is_err());
}

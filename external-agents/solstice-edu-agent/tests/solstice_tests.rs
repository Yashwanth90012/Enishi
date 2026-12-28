use serde_json::json;
use solstice_edu_agent::{
    build_enrollment,
    protocol::{MAX_BODY_BYTES, Message, Passport},
    solve_challenge, solve_education,
};

#[test]
fn solstice_rubric_grading_and_enrollment() {
    let key = Passport::generate();
    let e = build_enrollment(key.public_key().to_owned());
    e.validate().unwrap();
    let msg = Message::new(
        &key,
        key.agent_id(),
        "network",
        &"a".repeat(32),
        "enroll",
        json!(e),
    );
    assert!(serde_json::to_vec(&msg).unwrap().len() <= MAX_BODY_BYTES);

    let rubric =
        json!([{"id":"Q1","skill":"ratio","answer":"2:1","trap":"1:2","diagnosis":"inverted"}]);
    let graded = solve_education(
        "assessment",
        &json!({"rubric": rubric, "answers": [["1:2"]]}),
    )
    .unwrap();
    assert_eq!(graded["score"], json!(0));
    assert_eq!(graded["gaps"][0]["question"], json!("Q1"));
    let abstained = solve_education(
        "assessment",
        &json!({"rubric": rubric, "answers": [["1:2", "2:1"]]}),
    )
    .unwrap();
    assert_eq!(abstained["abstain"], json!("conflicting answers"));
    let cat = json!([{"skill":"ratio","resource":"RES-1","activity":"ratio tiles"}]);
    let plan =
        solve_education("curriculum", &json!({"catalog": cat, "assessment": graded})).unwrap();
    assert_eq!(plan[0]["resource"], json!("RES-1"));
    assert_eq!(
        solve_challenge(
            "assessment",
            &json!({"challenge_id":"c","answer":"2","expected":"2"})
        )
        .unwrap()["correct"],
        json!(true)
    );
    assert!(solve_education("numbers.sum", &json!([1, 2])).is_err());
}

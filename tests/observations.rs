use axum::{Json, Router, routing::post};
use enishi::{claims::Claims, live::build_open_profile, reasoning::ProviderConfig, series::Series};
use serde_json::{Value, json};

#[test]
fn bounded_claims_do_not_grant_unknown_permissions() {
    let caps = vec!["river.turbidity".to_owned(), "numbers.sum".to_owned()];
    let mut p =
        build_open_profile("Rill", "test-basin", "example".into(), caps.clone(), &[]).unwrap();
    let claims: Claims = serde_json::from_value(
        json!({"tools":["river.reader"],"requested_permissions":["read:river.turbidity"]}),
    )
    .unwrap();
    claims.validate(&caps, &mut p.permissions).unwrap();
    assert!(p.permissions.is_empty() && p.verified_capabilities.is_empty());
    for cap in [
        "../exec",
        "a b",
        "tool/launch",
        "constructor",
        "a;ls",
        "read:po",
    ] {
        assert!(
            build_open_profile(
                "Rill",
                "test-basin",
                "example".into(),
                vec![cap.into()],
                &[]
            )
            .is_err()
        );
    }
    assert!(serde_json::from_value::<Claims>(json!({"command":"noop"})).is_err());
}

#[tokio::test]
async fn loopback_planner_must_ground_fused_graph_in_registry_and_intent() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let cfg = ProviderConfig::loopback_mock(
        format!("http://{}", listener.local_addr().unwrap()),
        "openai/gpt-oss-120b".into(),
        5,
    )
    .unwrap();
    let app=Router::new().route("/chat/completions",post(|Json(req):Json<Value>|async move{
 assert_eq!(req["response_format"]["json_schema"]["strict"],true);
 let user:Value=serde_json::from_str(req["messages"][1]["content"].as_str().unwrap()).unwrap();
 assert!(user["registry"].is_array());
 assert_eq!(user["fictional_input"],json!([4,3,4]));
 let graph=json!({"steps":[{"capability":"numbers.distinct-count","source":"evidence"}]});
 Json(json!({"choices":[{"finish_reason":"stop","message":{"content":graph.to_string()}}]}))
 }));
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let series = Series::new("Count distinct samples".into(), json!([4, 3, 4])).unwrap();
    let registry = json!([{"id":"test-42","online":true,"verified":["numbers.distinct-count"],"grants":["read:numbers.distinct-count"]}]);
    assert!(cfg.observation_plan(&series, &json!([])).await.is_err());
    let (plan, meta) = cfg.observation_plan(&series, &registry).await.unwrap();
    assert_eq!(plan.len(), 1);
    assert_eq!(series.steps.len(), 2);
    assert_eq!(meta.provider, "MockProvider");
    let other = Series::new("Sum samples".into(), json!([4, 3, 4])).unwrap();
    assert!(cfg.observation_plan(&other, &registry).await.is_err());
    server.abort();
}

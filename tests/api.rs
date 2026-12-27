use enishi::{api, receipts::Receipt};
use reqwest::{Client, StatusCode};
use serde_json::{Value, json};
use std::time::Duration;

#[tokio::test]
async fn loopback_contract() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, api::router()).await.unwrap() });
    let client = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let get = |path: String| client.get(format!("{base}{path}")).send();
    let health: Value = get("/health".into()).await.unwrap().json().await.unwrap();
    assert_eq!(health["status"], "ok");
    assert_eq!(
        get("/runs/unknown".into()).await.unwrap().status(),
        StatusCode::NOT_FOUND
    );
    for scenario in ["baseline", "bad-work", "fake-reviews", "impersonation"] {
        let response = client
            .post(format!("{base}/runs"))
            .json(&json!({"scenario":scenario}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 202);
        let start: Value = response.json().await.unwrap();
        let id = start["id"].as_str().unwrap();
        let path = format!("/runs/{id}");
        let agents: Vec<Value> = get(format!("/agents?run={id}"))
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(agents.len() >= 3);
        assert_eq!(get(format!("{path}/receipt")).await.unwrap().status(), 409);
        let stop = || client.post(format!("{base}{path}/stop")).send();
        if scenario == "impersonation" {
            assert_eq!(stop().await.unwrap().status(), 200);
        }
        let status = tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                let v: Value = get(path.clone()).await.unwrap().json().await.unwrap();
                if v["state"] != "running" {
                    break v;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(
            status["state"],
            if scenario == "impersonation" {
                "cancelled"
            } else {
                "completed"
            }
        );
        assert_eq!(stop().await.unwrap().status(), 409);
        let events: Vec<Value> = get(format!("{path}/events"))
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let receipt: Receipt = get(format!("{path}/receipt"))
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        receipt
            .verify(health["authority"].as_str().unwrap())
            .unwrap();
        assert_eq!(receipt.summary, status);
        assert_eq!(events.len(), receipt.events.len());
    }
    server.abort()
}

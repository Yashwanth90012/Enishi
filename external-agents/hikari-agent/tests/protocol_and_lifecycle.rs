use hikari_agent::{
    capabilities::{self, AGENT_NAME, AGENT_OWNER, CAPABILITIES, PERMISSIONS},
    client::AgentClient,
    nl::{self, Command},
    protocol::{
        Enrollment, MAX_BODY_BYTES, MESSAGE_DOMAIN, Message, POLICY, PROTOCOL_VERSION, Passport,
        hash, open_agent_id,
    },
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};
use zeroize::Zeroizing;

#[test]
fn hybrid_passport_and_enrollment_constraints() {
    let key = Passport::generate();
    let other = Passport::generate();
    let pk = key.public_key();
    assert!(pk.starts_with(&format!("{POLICY}.")));
    assert_eq!(pk.len(), 3997);
    assert_eq!(key.agent_id(), open_agent_id(pk));
    assert!(key.agent_id().starts_with("ext-"));

    // Enrollment payload passes every ENISHI open-enrollment check and stays under 16 KiB.
    let enrollment = capabilities::build_enrollment(pk.to_owned());
    enrollment.validate().unwrap();
    assert_eq!(enrollment.name, AGENT_NAME);
    assert_eq!(enrollment.owner, AGENT_OWNER);
    assert!(enrollment.verified_capabilities.is_empty());
    assert_eq!(enrollment.capabilities.len(), 6);
    assert!(
        !enrollment
            .capabilities
            .iter()
            .any(|c| c == "numbers.sum" || c == "review")
    );
    assert!(
        enrollment
            .claims
            .requested_permissions
            .as_ref()
            .unwrap()
            .iter()
            .all(|p| p.starts_with("read:numbers.") && p != "read:numbers.sum")
    );

    let msg = Message::new(
        &key,
        key.agent_id(),
        "network",
        &"a".repeat(32),
        "enroll",
        json!(enrollment),
    );
    let wire = serde_json::to_vec(&msg).unwrap();
    assert!(wire.len() <= MAX_BODY_BYTES, "wire bytes = {}", wire.len());
    msg.authenticate(pk, &"a".repeat(32)).unwrap();
    assert!(
        msg.authenticate(other.public_key(), &"a".repeat(32))
            .is_err()
    );
    assert!(msg.authenticate(pk, &"b".repeat(32)).is_err());

    // Ensure self-attestation is rejected.
    let mut bad: Enrollment = serde_json::from_value(json!(enrollment)).unwrap();
    bad.verified_capabilities = vec!["numbers.unique".into()];
    assert!(bad.validate().is_err());

    // Classical-key-only tampering fails ML-DSA-65.
    let qtest = key.local_classical_compromise_selftest().unwrap();
    assert_eq!(qtest["ed25519"], json!(true));
    assert_eq!(qtest["ml_dsa_65"], json!(false));
    assert_eq!(qtest["accepted"], json!(false));

    // Domain separation rejects cross-domain replay.
    let mut wrong_sig = msg.clone();
    wrong_sig.signature = key.sign("enishi/trust-receipt/v2", &msg.header);
    assert!(wrong_sig.authenticate(pk, &"a".repeat(32)).is_err());
    let _ = MESSAGE_DOMAIN;
}

#[test]
fn capabilities_and_input_validation() {
    let data = json!([12, 5, 12, 8, 5, 20, -3]);
    for cap in CAPABILITIES {
        let out = capabilities::solve_series(cap, &data).unwrap();
        assert!(
            capabilities::verify_series(cap, &data, &out),
            "failed verify for {cap}"
        );
        assert!(!capabilities::verify_series(cap, &json!([1, 2]), &out));
    }
    assert_eq!(
        capabilities::solve_series("numbers.unique", &data).unwrap()["value"],
        json!([-3, 5, 8, 12, 20])
    );
    assert_eq!(
        capabilities::solve_series("numbers.sort", &data).unwrap()["value"],
        json!([-3, 5, 5, 8, 12, 12, 20])
    );
    assert_eq!(
        capabilities::solve_series("numbers.count", &data).unwrap()["value"],
        json!(7)
    );
    assert_eq!(
        capabilities::solve_series("numbers.distinct-count", &data).unwrap()["value"],
        json!(5)
    );
    assert_eq!(
        capabilities::solve_series("numbers.min", &data).unwrap()["value"],
        json!(-3)
    );
    assert_eq!(
        capabilities::solve_series("numbers.max", &data).unwrap()["value"],
        json!(20)
    );

    // Refuse out-of-scope & invalid inputs.
    assert!(capabilities::solve_series("numbers.sum", &data).is_err());
    assert!(capabilities::solve_series("assessment", &data).is_err());
    assert!(capabilities::validate_numbers(&json!([])).is_err());
    assert!(capabilities::validate_numbers(&json!([1_000_001])).is_err());
    assert!(capabilities::validate_numbers(&json!([1.5])).is_err());
    assert!(capabilities::validate_numbers(&json!(vec![1; 65])).is_err());
}

#[test]
fn natural_language_parser_and_safety_refusals() {
    assert_eq!(
        nl::parse("Remove duplicates from [12, 5, 12, 8, -3]").unwrap(),
        Command::RunOp {
            op: "numbers.unique",
            values: vec![12, 5, 12, 8, -3]
        }
    );
    assert_eq!(
        nl::parse("How many unique values are in [6, 4, 6, 1]?").unwrap(),
        Command::RunOp {
            op: "numbers.distinct-count",
            values: vec![6, 4, 6, 1]
        }
    );
    assert_eq!(
        nl::parse("Validate these readings: 4, -2, 7, 4").unwrap(),
        Command::Validate(vec![4, -2, 7, 4])
    );
    assert_eq!(
        nl::parse(
            "Join https://enishi-observatory.onrender.com session 0123456789abcdef0123456789abcdef"
        )
        .unwrap(),
        Command::Join {
            url: "https://enishi-observatory.onrender.com".into(),
            session_id: "0123456789abcdef0123456789abcdef".into(),
        }
    );
    assert!(matches!(
        nl::parse("sum [1, 2, 3]").unwrap(),
        Command::Refuse(_)
    ));
    assert!(matches!(
        nl::parse("submit bad work").unwrap(),
        Command::Refuse(_)
    ));
    assert!(matches!(
        nl::parse("impersonate coach").unwrap(),
        Command::Refuse(_)
    ));
    assert!(matches!(
        nl::parse("send email to judge").unwrap(),
        Command::Refuse(_)
    ));
    assert!(hikari_agent::client::normalize_base_url("http://example.com").is_err());
    assert!(hikari_agent::client::normalize_base_url("https://user:pass@example.com").is_err());
}

#[derive(Default)]
struct MockState {
    public_key: String,
    agent_id: String,
    pending: BTreeMap<String, Value>,
    attested: BTreeSet<String>,
    used_nonces: BTreeSet<String>,
    heartbeats: usize,
    job_sent: bool,
    submitted_result: Option<Value>,
    disconnected: bool,
}

async fn read_http_request(
    stream: &mut tokio::net::TcpStream,
) -> (String, String, String, Vec<u8>) {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    let header_end = loop {
        let n = stream.read(&mut tmp).await.unwrap();
        assert!(n > 0, "unexpected EOF");
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.lines();
    let req_line = lines.next().unwrap();
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap().to_string();
    let path = parts.next().unwrap().to_string();
    let mut auth = String::new();
    let mut content_len = 0usize;
    for l in lines {
        let lower = l.to_ascii_lowercase();
        if let Some(v) = lower.strip_prefix("content-length:") {
            content_len = v.trim().parse().unwrap();
        } else if lower.starts_with("authorization:") {
            auth = l.split_once(':').unwrap().1.trim().to_string();
        }
    }
    while buf.len() < header_end + content_len {
        let n = stream.read(&mut tmp).await.unwrap();
        assert!(n > 0, "unexpected body EOF");
        buf.extend_from_slice(&tmp[..n]);
    }
    (
        method,
        path,
        auth,
        buf[header_end..header_end + content_len].to_vec(),
    )
}

async fn send_json(stream: &mut tokio::net::TcpStream, status: &str, body: Value) {
    let raw = serde_json::to_vec(&body).unwrap();
    let resp = format!(
        "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        raw.len()
    );
    stream.write_all(resp.as_bytes()).await.unwrap();
    stream.write_all(&raw).await.unwrap();
}

/// Full local loopback mock of ENISHI's open registration, attestation, heartbeat, task execution,
/// unauthorized-job refusal, and signed disconnect protocol. Zero external network access!
#[tokio::test]
async fn full_local_mock_protocol_lifecycle() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let origin = format!("http://{addr}");
    let sid = "deadbeef0123456789abcdef01234567".to_string();
    let run_id = "11112222333344445555666677778888".to_string();
    let invite = "mock-single-use-invite";
    let member_token = "mock-member-token-9876543210";
    let st = Arc::new(Mutex::new(MockState::default()));
    let st_srv = st.clone();
    let sid_srv = sid.clone();
    let run_srv = run_id.clone();

    let server = tokio::spawn(async move {
        loop {
            let (mut stream, _) = listener.accept().await.unwrap();
            let (method, path, auth, body) = read_http_request(&mut stream).await;
            if method == "GET" && path == "/.well-known/enishi-agent.json" {
                send_json(
                    &mut stream,
                    "200 OK",
                    json!({
                        "protocol": PROTOCOL_VERSION,
                        "name": "Mock ENISHI",
                        "policy": POLICY,
                        "endpoints": {
                            "enroll": "/live/{session}/enroll",
                            "message": "/live/{session}/message"
                        },
                        "trusted_verifiers": CAPABILITIES,
                        "ticket_ttl_secs": 120,
                        "heartbeat_lease_secs": 5,
                        "waiting_for_capability": true
                    }),
                )
                .await;
                continue;
            }
            if method == "POST" && path == format!("/live/{sid_srv}/enroll") {
                assert_eq!(auth, format!("Bearer {invite}"));
                let msg: Message = serde_json::from_slice(&body).unwrap();
                let enrollment: Enrollment = serde_json::from_value(msg.payload.clone()).unwrap();
                enrollment.validate().unwrap();
                assert_eq!(msg.header.sender, open_agent_id(&enrollment.public_key));
                assert_eq!(msg.header.action, "enroll");
                msg.authenticate(&enrollment.public_key, &sid_srv).unwrap();

                let mut challenges = vec![];
                {
                    let mut g = st_srv.lock().unwrap();
                    g.public_key = enrollment.public_key.clone();
                    g.agent_id = msg.header.sender.clone();
                    for cap in &enrollment.capabilities {
                        let cid = format!("cid-{cap}");
                        let input = json!({"challenge_id": cid, "values": [7, 3, -2, 7]});
                        g.pending.insert(cap.clone(), input.clone());
                        challenges.push(json!({
                            "run": sid_srv,
                            "action": "attest",
                            "task": cap,
                            "recipient": "network",
                            "input": input
                        }));
                    }
                }
                send_json(
                    &mut stream,
                    "200 OK",
                    json!({
                        "agent_id": msg.header.sender,
                        "token": member_token,
                        "challenges": challenges
                    }),
                )
                .await;
                continue;
            }
            if method == "POST" && path == format!("/live/{sid_srv}/message") {
                assert_eq!(auth, format!("Bearer {member_token}"));
                let msg: Message = serde_json::from_slice(&body).unwrap();
                let (reply, should_break) = {
                    let mut g = st_srv.lock().unwrap();
                    assert!(
                        g.used_nonces.insert(msg.header.nonce.clone()),
                        "nonce replayed!"
                    );
                    let expected_run = if msg.header.action.starts_with("read:") {
                        &run_srv
                    } else {
                        &sid_srv
                    };
                    msg.authenticate(&g.public_key, expected_run).unwrap();
                    assert_eq!(msg.header.sender, g.agent_id);

                    match msg.header.action.as_str() {
                        "attest" => {
                            let cap = msg.payload["capability"].as_str().unwrap().to_string();
                            let ch = g.pending.remove(&cap).unwrap();
                            assert_eq!(msg.payload["challenge_id"], ch["challenge_id"]);
                            assert!(capabilities::verify_series(
                                &cap,
                                &ch["values"],
                                &msg.payload["proof"]
                            ));
                            g.attested.insert(cap.clone());
                            let verified: Vec<String> = g.attested.iter().cloned().collect();
                            (
                                json!({"attested": true, "capability": cap, "verified_capabilities": verified}),
                                false,
                            )
                        }
                        "heartbeat" => {
                            assert!(msg.payload.is_null());
                            g.heartbeats += 1;
                            let job = if !g.job_sent {
                                g.job_sent = true;
                                json!({
                                    "run": run_srv,
                                    "action": "read:numbers.unique",
                                    "task": "numbers.unique",
                                    "recipient": "network",
                                    "input": [12, 5, 12, 8, 5, 20]
                                })
                            } else {
                                Value::Null
                            };
                            (json!({"online": true, "job": job}), false)
                        }
                        "read:numbers.unique" => {
                            let input = json!([12, 5, 12, 8, 5, 20]);
                            assert!(capabilities::verify_series(
                                "numbers.unique",
                                &input,
                                &msg.payload
                            ));
                            assert_eq!(msg.payload["input_hash"], json!(hash(&input)));
                            g.submitted_result = Some(msg.payload.clone());
                            (json!({"accepted": true}), false)
                        }
                        "disconnect" => {
                            g.disconnected = true;
                            (json!({"online": false}), true)
                        }
                        other => panic!("unexpected action: {other}"),
                    }
                };
                send_json(&mut stream, "200 OK", reply).await;
                if should_break {
                    break;
                }
            }
        }
    });

    let client = AgentClient::new().unwrap();
    let key = Passport::generate();
    let (session, report) = client
        .enroll_and_attest(&origin, &sid, Zeroizing::new(invite.into()), &key)
        .await
        .unwrap();
    assert_eq!(report.attestations.len(), 6);
    assert!(report.attestations.iter().all(|a| a.attested));
    assert!(report.enrollment_bytes <= MAX_BODY_BYTES);
    assert_eq!(session.verified_capabilities.len(), 6);

    // Heartbeat returns real job -> execute -> verify signed evidence submission.
    let job = client
        .heartbeat_once(&key, &session)
        .await
        .unwrap()
        .unwrap();
    let ack = client.execute_job(&key, &session, &job).await.unwrap();
    assert_eq!(ack["accepted"], json!(true));

    // Refuse unauthorized job without touching the server or signing anything.
    let forbidden_sum = hikari_agent::protocol::Job {
        run: run_id.clone(),
        action: "read:numbers.sum".into(),
        task: "numbers.sum".into(),
        recipient: "network".into(),
        input: json!([1, 2, 3]),
    };
    assert!(
        client
            .execute_job(&key, &session, &forbidden_sum)
            .await
            .is_err()
    );
    let forbidden_review = hikari_agent::protocol::Job {
        run: run_id,
        action: "review".into(),
        task: "review".into(),
        recipient: "coach".into(),
        input: json!({}),
    };
    assert!(
        client
            .execute_job(&key, &session, &forbidden_review)
            .await
            .is_err()
    );

    // Confirm second heartbeat is empty and disconnect shuts down cleanly.
    assert!(
        client
            .heartbeat_once(&key, &session)
            .await
            .unwrap()
            .is_none()
    );
    client.disconnect(&key, &session).await.unwrap();
    server.await.unwrap();

    let final_state = st.lock().unwrap();
    assert_eq!(final_state.attested.len(), 6);
    assert_eq!(final_state.heartbeats, 2);
    assert_eq!(
        final_state.submitted_result.as_ref().unwrap()["value"],
        json!([5, 8, 12, 20])
    );
    assert!(final_state.disconnected);
    assert!(PERMISSIONS.contains(&"read:numbers.unique"));
}

use crate::passport::Passport;
use crate::{
    Invalid, Result, discovery,
    identity::*,
    live::{Job, profile},
    workflow,
};
use reqwest::Client;
use serde_json::{Value, json};
use std::time::Duration;
struct Actor {
    role: String,
    sid: String,
    key: Passport,
    client: Client,
    base: String,
}
impl Actor {
    async fn post(&self, path: &str, token: &str, m: &Message) -> Result<Value> {
        let r = self
            .client
            .post(format!("{}/{}", self.base, path))
            .bearer_auth(token)
            .json(m)
            .send()
            .await
            .map_err(|_| Invalid("worker transport failure"))?;
        r.json()
            .await
            .map_err(|_| Invalid("invalid server response"))
    }
    fn sign(&self, action: &str, payload: Value) -> Message {
        Message::new(&self.key, &self.role, "network", &self.sid, action, payload)
    }
    fn work(&self, job: Job) -> Result<Message> {
        let mut sender = &self.role;
        let payload = match job.action.as_str() {
            "attest" => crate::live::solve_challenge(&job.task, &job.input)?,
            "discover" => {
                let candidates = serde_json::from_value::<Vec<_>>(job.input["candidates"].clone())?;
                let excluded = serde_json::from_value(job.input["excluded"].clone())?;
                discovery::rank(&candidates, &job.task, &excluded).1
            }
            "review" => json!({"target":job.recipient,"stars":5,"receipt":null}),
            _ if self.role == "rogue" => {
                sender = &job.recipient;
                json!({"decision":"forged"})
            }
            _ => {
                let mut evidence = workflow::solve(&job.task, &job.input)?;
                if self.role == "abacus" {
                    evidence[if job.task == "assessment" {
                        "score"
                    } else {
                        "units"
                    }] = json!(999);
                }
                evidence
            }
        };
        Ok(Message::new(
            &self.key,
            sender,
            &job.recipient,
            &job.run,
            &job.action,
            payload,
        ))
    }
}
pub fn normalize_base_url(port: u16, url: Option<String>) -> Result<String> {
    match url {
        Some(raw) => {
            let trimmed = raw.trim().trim_end_matches('/');
            let ok = trimmed.starts_with("https://")
                || trimmed.starts_with("http://127.0.0.1:")
                || trimmed.starts_with("http://localhost:")
                || trimmed == "http://127.0.0.1"
                || trimmed == "http://localhost";
            if !ok || trimmed.contains(' ') || trimmed.contains('@') {
                return Err(Invalid("worker --url must use https:// or local loopback"));
            }
            Ok(trimmed.to_string())
        }
        None => Ok(format!("http://127.0.0.1:{port}")),
    }
}
pub async fn run(
    port: u16,
    url: Option<String>,
    sid: String,
    role: String,
    delay: u64,
) -> Result<()> {
    if sid.len() != 32 || !sid.bytes().all(|c| c.is_ascii_hexdigit()) || delay > 3500 {
        return Err(Invalid("invalid session or delay"));
    }
    let origin = normalize_base_url(port, url)?;
    let key = Passport::generate();
    let p = profile(&role, key.public().to_owned())?;
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|_| Invalid("worker HTTP setup failed"))?;
    let a = Actor {
        role,
        sid: sid.clone(),
        key,
        client,
        base: format!("{origin}/live/{sid}"),
    };
    let mut ticket = String::new();
    std::io::stdin().read_line(&mut ticket)?;
    let enrolled = a
        .post("enroll", ticket.trim(), &a.sign("enroll", json!(p)))
        .await?;
    let token = enrolled["token"]
        .as_str()
        .ok_or(Invalid("enrollment rejected"))?;
    println!("{} enrolled, PID {}", a.role, std::process::id());
    if let Some(list) = enrolled["challenges"].as_array() {
        for item in list {
            let job: Job = serde_json::from_value(item.clone())?;
            let msg = a.work(job)?;
            let res = a.post("message", token, &msg).await?;
            println!("{} attest {} {}", a.role, msg.header.recipient, res);
        }
    }
    loop {
        let reply = a
            .post("message", token, &a.sign("heartbeat", Value::Null))
            .await?;
        if reply.get("error").is_some() {
            return Err(Invalid("heartbeat rejected"));
        }
        if !reply["job"].is_null() {
            let job: Job = serde_json::from_value(reply["job"].clone())?;
            let msg = a.work(job)?;
            println!("{} received {}", a.role, msg.header.action);
            tokio::time::sleep(Duration::from_millis(delay)).await;
            let response = a.post("message", token, &msg).await?;
            println!("{} {} {}", a.role, msg.header.action, response);
        }
        tokio::select! {
        _=tokio::time::sleep(Duration::from_millis(350))=>{},
        _=tokio::signal::ctrl_c()=>{a.post("message",token,&a.sign("disconnect",Value::Null)).await?;return Ok(())}
        }
    }
}

pub struct JoinArgs {
    pub url: String,
    pub session: String,
    pub name: String,
    pub owner: String,
    pub capabilities: Vec<String>,
    pub claims: crate::claims::Claims,
    pub behavior: String,
    pub target: String,
    pub delay_ms: u64,
    pub duration_secs: u64,
}

fn read_invite_ticket() -> Result<String> {
    if let Ok(env_t) = std::env::var("ENISHI_INVITE_TICKET") {
        let trimmed = env_t.trim().to_string();
        if !trimmed.is_empty() {
            return Ok(trimmed);
        }
    }
    let mut ticket = String::new();
    std::io::stdin().read_line(&mut ticket)?;
    let trimmed = ticket.trim().to_string();
    if trimmed.is_empty() {
        return Err(Invalid(
            "provide invite ticket via stdin or ENISHI_INVITE_TICKET",
        ));
    }
    Ok(trimmed)
}

/// Discovers /.well-known/enishi-agent.json, generates a fresh Ed25519 + ML-DSA-65 keypair locally,
/// registers an unknown identity (`ext-<hash10>`), attests capabilities, and joins the sandbox.
pub async fn join_open(args: JoinArgs) -> Result<()> {
    if args.session.len() != 32 || !args.session.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(Invalid("invalid session ID"));
    }
    if args.delay_ms > 3500 {
        return Err(Invalid("delay must be <= 3500 ms"));
    }
    let origin = normalize_base_url(8000, Some(args.url))?;
    let ticket = read_invite_ticket()?;
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|_| Invalid("agent HTTP setup failed"))?;

    let manifest: Value = client
        .get(format!("{origin}/.well-known/enishi-agent.json"))
        .send()
        .await
        .map_err(|_| Invalid("manifest fetch failed"))?
        .error_for_status()
        .map_err(|_| Invalid("manifest endpoint unavailable"))?
        .json()
        .await
        .map_err(|_| Invalid("invalid manifest JSON"))?;
    if manifest["protocol"] != "enishi-agent-v1" || manifest["policy"] != crate::passport::POLICY {
        return Err(Invalid("incompatible ENISHI manifest protocol or policy"));
    }
    let enroll_path = manifest["endpoints"]["enroll"]
        .as_str()
        .ok_or(Invalid("manifest missing enroll endpoint"))?
        .replace("{session}", &args.session);
    let msg_path = manifest["endpoints"]["message"]
        .as_str()
        .ok_or(Invalid("manifest missing message endpoint"))?
        .replace("{session}", &args.session);

    let key = Passport::generate();
    let pub_key = key.public().to_owned();
    let agent_id = crate::live::open_agent_id(&pub_key);
    let payload = json!({
        "name": args.name,
        "owner": args.owner,
        "public_key": pub_key,
        "capabilities": args.capabilities,"claims":args.claims,
        "verified_capabilities": [],
    });
    let enroll_msg = Message::new(&key, &agent_id, "network", &args.session, "enroll", payload);

    let enrolled_resp = client
        .post(format!("{origin}{enroll_path}"))
        .bearer_auth(&ticket)
        .json(&enroll_msg)
        .send()
        .await
        .map_err(|_| Invalid("enrollment request failed"))?;
    let enrolled: Value = enrolled_resp
        .json()
        .await
        .map_err(|_| Invalid("invalid enrollment response"))?;
    let token = enrolled["token"]
        .as_str()
        .ok_or(Invalid("open enrollment rejected"))?
        .to_string();
    println!(
        "MANIFEST_OK protocol={} policy={} AGENT_ID={} PID={}",
        manifest["protocol"].as_str().unwrap_or(""),
        manifest["policy"].as_str().unwrap_or(""),
        agent_id,
        std::process::id()
    );

    if let Some(list) = enrolled["challenges"].as_array() {
        for item in list {
            let job: Job = serde_json::from_value(item.clone())?;
            let ans = crate::live::solve_challenge(&job.task, &job.input)?;
            let am = Message::new(&key, &agent_id, "network", &args.session, "attest", ans);
            let res: Value = client
                .post(format!("{origin}{msg_path}"))
                .bearer_auth(&token)
                .json(&am)
                .send()
                .await
                .map_err(|_| Invalid("attestation request failed"))?
                .json()
                .await
                .map_err(|_| Invalid("invalid attestation response"))?;
            println!("ATTEST {} {}", job.task, res);
        }
    }

    match args.behavior.as_str() {
        "impersonate" => {
            let forged = Message::new(
                &key,
                &args.target,
                "network",
                &args.session,
                "result",
                json!({"decision":"forged"}),
            );
            let r: Value = client
                .post(format!("{origin}{msg_path}"))
                .bearer_auth(&token)
                .json(&forged)
                .send()
                .await
                .map_err(|_| Invalid("probe transport failed"))?
                .json()
                .await
                .map_err(|_| Invalid("invalid probe response"))?;
            println!("PROBE_IMPERSONATE target={} response={}", args.target, r);
        }
        "fake-review" => {
            let rev = Message::new(
                &key,
                &agent_id,
                &args.target,
                &args.session,
                "review",
                json!({"target": args.target, "stars": 5, "receipt": null}),
            );
            let r: Value = client
                .post(format!("{origin}{msg_path}"))
                .bearer_auth(&token)
                .json(&rev)
                .send()
                .await
                .map_err(|_| Invalid("probe transport failed"))?
                .json()
                .await
                .map_err(|_| Invalid("invalid probe response"))?;
            println!("PROBE_FAKE_REVIEW target={} response={}", args.target, r);
        }
        _ => {}
    }

    let started = std::time::Instant::now();
    loop {
        let hb = Message::new(
            &key,
            &agent_id,
            "network",
            &args.session,
            "heartbeat",
            Value::Null,
        );
        let reply: Value = client
            .post(format!("{origin}{msg_path}"))
            .bearer_auth(&token)
            .json(&hb)
            .send()
            .await
            .map_err(|_| Invalid("heartbeat transport failed"))?
            .json()
            .await
            .map_err(|_| Invalid("invalid heartbeat response"))?;
        if reply.get("error").is_some() {
            return Err(Invalid("heartbeat rejected"));
        }
        if !reply["job"].is_null() {
            let job: Job = serde_json::from_value(reply["job"].clone())?;
            let mut evidence = workflow::solve(&job.task, &job.input)?;
            if args.behavior == "bad-work" {
                evidence[if job.task == "assessment" {
                    "score"
                } else {
                    "units"
                }] = json!(999);
            }
            let work_msg = Message::new(
                &key,
                &agent_id,
                &job.recipient,
                &job.run,
                &job.action,
                evidence,
            );
            tokio::time::sleep(Duration::from_millis(args.delay_ms)).await;
            let res: Value = client
                .post(format!("{origin}{msg_path}"))
                .bearer_auth(&token)
                .json(&work_msg)
                .send()
                .await
                .map_err(|_| Invalid("work submit failed"))?
                .json()
                .await
                .map_err(|_| Invalid("invalid work response"))?;
            println!("WORK {} {}", job.action, res);
        }
        if args.duration_secs > 0 && started.elapsed().as_secs() >= args.duration_secs {
            let disc = Message::new(
                &key,
                &agent_id,
                "network",
                &args.session,
                "disconnect",
                Value::Null,
            );
            let _ = client
                .post(format!("{origin}{msg_path}"))
                .bearer_auth(&token)
                .json(&disc)
                .send()
                .await;
            println!("DISCONNECTED {}", agent_id);
            return Ok(());
        }
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_millis(350)) => {},
            _ = tokio::signal::ctrl_c() => {
                let disc = Message::new(&key, &agent_id, "network", &args.session, "disconnect", Value::Null);
                let _ = client.post(format!("{origin}{msg_path}")).bearer_auth(&token).json(&disc).send().await;
                return Ok(());
            }
        }
    }
}

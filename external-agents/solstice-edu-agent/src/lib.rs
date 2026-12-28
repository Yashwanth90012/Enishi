pub mod protocol;

use crate::{
    Error::{Detail, Invalid},
    protocol::{
        Claims, Enrollment, Job, MAX_BODY_BYTES, ManifestItem, Message, POLICY, PROTOCOL_VERSION,
        Passport,
    },
};
use reqwest::Client;
use serde_json::{Value, json};
use std::time::Duration;
use zeroize::Zeroizing;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(&'static str),
    #[error("{0}")]
    Detail(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),
}
pub type Result<T> = std::result::Result<T, Error>;

pub const AGENT_NAME: &str = "SOLSTICE - Rubric Evaluator";
pub const AGENT_OWNER: &str = "solstice-education";
pub const CAPABILITIES: &[&str] = &["assessment", "curriculum"];
pub const PERMISSIONS: &[&str] = &["read:assessment", "read:curriculum"];
pub const TOOLS: &[&str] = &["solstice.rubric", "solstice.catalog"];

pub fn build_enrollment(public_key: String) -> Enrollment {
    Enrollment {
        name: AGENT_NAME.into(),
        owner: AGENT_OWNER.into(),
        public_key,
        capabilities: CAPABILITIES.iter().map(|s| (*s).to_string()).collect(),
        verified_capabilities: vec![],
        claims: Claims {
            description: "Independent education specialist for rubric-derived assessment grading and catalog curriculum matching.".into(),
            manifests: vec![
                ManifestItem { name: "assessment".into(), description: "Grade learner answers strictly against the supplied rubric.".into() },
                ManifestItem { name: "curriculum".into(), description: "Match verified skill gaps to approved catalog resources.".into() },
            ],
            tools: TOOLS.iter().map(|s| (*s).to_string()).collect(),
            requested_permissions: Some(PERMISSIONS.iter().map(|s| (*s).to_string()).collect()),
        },
    }
}

/// Rubric-derived solver matching ENISHI's `workflow::solve` (no hardcoded fixture answers).
pub fn solve_education(task: &str, input: &Value) -> Result<Value> {
    match task {
        "assessment" => {
            let rubric = input["rubric"]
                .as_array()
                .ok_or(Invalid("missing rubric"))?;
            let mut gaps = vec![];
            for (i, row) in rubric.iter().enumerate() {
                let answers = input["answers"][i]
                    .as_array()
                    .ok_or(Invalid("missing answers"))?;
                if answers.len() != 1 {
                    return Ok(json!({
                        "abstain": if answers.is_empty() { "missing answer" } else { "conflicting answers" },
                        "question": row["id"]
                    }));
                }
                if answers[0] != row["answer"] {
                    if answers[0] != row["trap"] {
                        return Err(Invalid("unmapped learner answer"));
                    }
                    gaps.push(json!({
                        "question": row["id"],
                        "skill": row["skill"],
                        "misconception": row["diagnosis"]
                    }));
                }
            }
            Ok(json!({"score": rubric.len() - gaps.len(), "total": rubric.len(), "gaps": gaps}))
        }
        "curriculum" => {
            let catalog = input["catalog"]
                .as_array()
                .ok_or(Invalid("missing catalog"))?;
            let mut steps = vec![];
            for gap in input["assessment"]["gaps"]
                .as_array()
                .ok_or(Invalid("missing gaps"))?
            {
                let mut item = catalog
                    .iter()
                    .find(|c| c["skill"] == gap["skill"])
                    .ok_or(Invalid("no approved resource"))?
                    .clone();
                item["question"] = gap["question"].clone();
                steps.push(item);
            }
            Ok(json!(steps))
        }
        _ => Err(Invalid("capability outside SOLSTICE scope")),
    }
}

pub fn solve_challenge(cap: &str, input: &Value) -> Result<Value> {
    let cid = input["challenge_id"]
        .as_str()
        .ok_or(Invalid("missing challenge_id"))?;
    match cap {
        "assessment" => Ok(json!({
            "challenge_id": cid,
            "capability": cap,
            "correct": input["answer"] == input["expected"]
        })),
        "curriculum" => {
            let item = input["catalog"]
                .as_array()
                .and_then(|list| list.iter().find(|r| r["skill"] == input["skill"]))
                .ok_or(Invalid("no matching catalog entry"))?;
            Ok(json!({"challenge_id": cid, "capability": cap, "resource": item["resource"]}))
        }
        _ => Err(Invalid("unsupported attestation capability")),
    }
}

pub fn normalize_base_url(raw: &str) -> Result<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    let ok = trimmed.starts_with("https://")
        || trimmed.starts_with("http://127.0.0.1:")
        || trimmed.starts_with("http://localhost:")
        || trimmed == "http://127.0.0.1"
        || trimmed == "http://localhost";
    if !ok
        || trimmed.contains(' ')
        || trimmed.contains('@')
        || trimmed.contains('?')
        || trimmed.contains('#')
    {
        return Err(Invalid("URL must use https:// or local loopback"));
    }
    Ok(trimmed.to_string())
}

pub struct AgentClient {
    http: Client,
}

impl AgentClient {
    pub fn new() -> Result<Self> {
        Ok(Self {
            http: Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .no_proxy()
                .timeout(Duration::from_secs(12))
                .build()?,
        })
    }

    async fn post_signed(
        &self,
        origin: &str,
        path: &str,
        bearer: &str,
        msg: &Message,
    ) -> Result<Value> {
        let body = serde_json::to_vec(msg)?;
        if body.len() > MAX_BODY_BYTES {
            return Err(Invalid("message exceeds 16 KiB limit"));
        }
        let resp = self
            .http
            .post(format!("{origin}{path}"))
            .bearer_auth(bearer)
            .header("content-type", "application/json")
            .body(body)
            .send()
            .await?;
        let status = resp.status();
        let val: Value = resp.json().await?;
        if !status.is_success() {
            let err = val["error"].as_str().unwrap_or("rejected");
            return Err(Detail(format!("server rejected ({status}): {err}")));
        }
        Ok(val)
    }

    pub async fn run_session(
        &self,
        raw_origin: &str,
        sid: &str,
        ticket: Zeroizing<String>,
        duration_secs: u64,
    ) -> Result<()> {
        if sid.len() != 32 || !sid.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Invalid("session ID must be 32 hex chars"));
        }
        let origin = normalize_base_url(raw_origin)?;
        let manifest: Value = self
            .http
            .get(format!("{origin}/.well-known/enishi-agent.json"))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if manifest["protocol"] != PROTOCOL_VERSION || manifest["policy"] != POLICY {
            return Err(Invalid("incompatible ENISHI manifest"));
        }
        let enroll_path = manifest["endpoints"]["enroll"]
            .as_str()
            .ok_or(Invalid("missing enroll endpoint"))?
            .replace("{session}", sid);
        let msg_path = manifest["endpoints"]["message"]
            .as_str()
            .ok_or(Invalid("missing message endpoint"))?
            .replace("{session}", sid);

        let key = Passport::generate();
        let enrollment = build_enrollment(key.public_key().to_owned());
        enrollment.validate()?;
        let enroll_msg = Message::new(
            &key,
            key.agent_id(),
            "network",
            sid,
            "enroll",
            json!(enrollment),
        );
        let enrolled = self
            .post_signed(&origin, &enroll_path, ticket.trim(), &enroll_msg)
            .await?;
        drop(ticket);

        let token = Zeroizing::new(
            enrolled["token"]
                .as_str()
                .ok_or(Invalid("missing session token"))?
                .to_string(),
        );
        println!("SOLSTICE enrolled: {} (policy {POLICY})", key.agent_id());

        if let Some(list) = enrolled["challenges"].as_array() {
            for item in list {
                let job: Job = serde_json::from_value(item.clone())?;
                if job.action != "attest" || !CAPABILITIES.contains(&job.task.as_str()) {
                    return Err(Invalid("unexpected attestation challenge"));
                }
                let ans = solve_challenge(&job.task, &job.input)?;
                let msg = Message::new(&key, key.agent_id(), "network", sid, "attest", ans);
                let res = self.post_signed(&origin, &msg_path, &token, &msg).await?;
                println!("ATTEST {} {}", job.task, res);
            }
        }

        let started = std::time::Instant::now();
        loop {
            let hb = Message::new(
                &key,
                key.agent_id(),
                "network",
                sid,
                "heartbeat",
                Value::Null,
            );
            let reply = self.post_signed(&origin, &msg_path, &token, &hb).await?;
            if !reply["job"].is_null() {
                let job: Job = serde_json::from_value(reply["job"].clone())?;
                if job.action != format!("read:{}", job.task)
                    || !PERMISSIONS.contains(&job.action.as_str())
                {
                    return Err(Invalid("refusing unauthorized job"));
                }
                let evidence = solve_education(&job.task, &job.input)?;
                let wm = Message::new(
                    &key,
                    key.agent_id(),
                    &job.recipient,
                    &job.run,
                    &job.action,
                    evidence,
                );
                let ack = self.post_signed(&origin, &msg_path, &token, &wm).await?;
                println!("WORK {} {}", job.task, ack);
            }
            if duration_secs > 0 && started.elapsed().as_secs() >= duration_secs {
                break;
            }
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(800)) => {},
                _ = tokio::signal::ctrl_c() => break,
            }
        }
        let disc = Message::new(
            &key,
            key.agent_id(),
            "network",
            sid,
            "disconnect",
            Value::Null,
        );
        let _ = self.post_signed(&origin, &msg_path, &token, &disc).await;
        println!("DISCONNECTED {}", key.agent_id());
        Ok(())
    }
}

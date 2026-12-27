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

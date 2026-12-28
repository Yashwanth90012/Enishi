//! ENISHI HTTPS/loopback client with strict security boundaries.
//! Tickets and session bearer tokens are held in `Zeroizing<String>` and never logged.
use crate::{
    Error::{Detail, Invalid},
    Result,
    capabilities::{self, is_supported},
    protocol::{Job, MAX_BODY_BYTES, Message, POLICY, PROTOCOL_VERSION, Passport},
};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;
use zeroize::Zeroizing;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredManifest {
    pub protocol: String,
    pub policy: String,
    pub name: String,
    pub enroll_endpoint: String,
    pub message_endpoint: String,
    pub trusted_verifiers: Vec<String>,
    pub supported_by_hikari: Vec<String>,
    pub ticket_ttl_secs: u64,
    pub heartbeat_lease_secs: u64,
    pub waiting_for_capability: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct AttestationResult {
    pub capability: String,
    pub attested: bool,
    pub verified_capabilities: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EnrollReport {
    pub agent_id: String,
    pub origin: String,
    pub session_id: String,
    pub protocol: String,
    pub policy: String,
    pub enrollment_bytes: usize,
    pub attestations: Vec<AttestationResult>,
}

pub struct ActiveSession {
    pub origin: String,
    pub session_id: String,
    pub message_path: String,
    pub agent_id: String,
    pub verified_capabilities: Vec<String>,
    pub token: Zeroizing<String>,
}

impl ActiveSession {
    pub fn redacting_summary(&self) -> Value {
        json!({
            "connected": true,
            "origin": self.origin,
            "session_id": self.session_id,
            "agent_id": self.agent_id,
            "verified_capabilities": self.verified_capabilities,
            "token_present": !self.token.is_empty(),
        })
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
        return Err(Invalid(
            "URL must use https:// or local loopback without credentials, query, or fragment",
        ));
    }
    Ok(trimmed.to_string())
}

pub fn validate_hex_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn validate_endpoint_path(path: &str) -> Result<String> {
    if !path.starts_with('/') || path.starts_with("//") || path.contains("..") || path.contains(' ')
    {
        return Err(Invalid("manifest returned unsafe endpoint path"));
    }
    Ok(path.to_string())
}

pub struct AgentClient {
    http: Client,
}

impl AgentClient {
    pub fn new() -> Result<Self> {
        let http = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .timeout(Duration::from_secs(12))
            .build()?;
        Ok(Self { http })
    }

    pub async fn discover_manifest(&self, raw_origin: &str) -> Result<DiscoveredManifest> {
        let origin = normalize_base_url(raw_origin)?;
        let raw: Value = self
            .http
            .get(format!("{origin}/.well-known/enishi-agent.json"))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        let protocol = raw["protocol"]
            .as_str()
            .ok_or(Invalid("manifest missing protocol"))?
            .to_string();
        let policy = raw["policy"]
            .as_str()
            .ok_or(Invalid("manifest missing policy"))?
            .to_string();
        if protocol != PROTOCOL_VERSION || policy != POLICY {
            return Err(Detail(format!(
                "incompatible ENISHI protocol ({protocol}) or policy ({policy})"
            )));
        }
        let enroll_endpoint = validate_endpoint_path(
            raw["endpoints"]["enroll"]
                .as_str()
                .ok_or(Invalid("manifest missing enroll endpoint"))?,
        )?;
        let message_endpoint = validate_endpoint_path(
            raw["endpoints"]["message"]
                .as_str()
                .ok_or(Invalid("manifest missing message endpoint"))?,
        )?;
        let trusted_verifiers: Vec<String> = raw["trusted_verifiers"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        let supported_by_hikari: Vec<String> = capabilities::CAPABILITIES
            .iter()
            .filter(|c| trusted_verifiers.iter().any(|t| t == *c))
            .map(|c| (*c).to_string())
            .collect();

        Ok(DiscoveredManifest {
            protocol,
            policy,
            name: raw["name"].as_str().unwrap_or("ENISHI").to_string(),
            enroll_endpoint,
            message_endpoint,
            trusted_verifiers,
            supported_by_hikari,
            ticket_ttl_secs: raw["ticket_ttl_secs"].as_u64().unwrap_or(120),
            heartbeat_lease_secs: raw["heartbeat_lease_secs"].as_u64().unwrap_or(5),
            waiting_for_capability: raw["waiting_for_capability"].as_bool().unwrap_or(false),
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
            return Err(Detail(format!(
                "signed message ({} bytes) exceeds ENISHI {MAX_BODY_BYTES}-byte limit",
                body.len()
            )));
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
            let reason = val["error"].as_str().unwrap_or("request rejected");
            return Err(Detail(format!("server rejected ({status}): {reason}")));
        }
        Ok(val)
    }

    pub async fn enroll_and_attest(
        &self,
        raw_origin: &str,
        session_id: &str,
        ticket: Zeroizing<String>,
        key: &Passport,
    ) -> Result<(ActiveSession, EnrollReport)> {
        if !validate_hex_id(session_id) {
            return Err(Invalid("session ID must be 32 hexadecimal characters"));
        }
        if ticket.trim().is_empty() {
            return Err(Invalid("invite ticket is empty"));
        }
        let origin = normalize_base_url(raw_origin)?;
        let manifest = self.discover_manifest(&origin).await?;
        if manifest.supported_by_hikari.len() != capabilities::CAPABILITIES.len() {
            return Err(Invalid(
                "server manifest does not trust all HIKARI capabilities",
            ));
        }

        let enroll_path = manifest.enroll_endpoint.replace("{session}", session_id);
        let message_path = manifest.message_endpoint.replace("{session}", session_id);
        let enrollment = capabilities::build_enrollment(key.public_key().to_owned());
        enrollment.validate()?;

        let enroll_msg = Message::new(
            key,
            key.agent_id(),
            "network",
            session_id,
            "enroll",
            json!(enrollment),
        );
        let enrollment_bytes = serde_json::to_vec(&enroll_msg)?.len();
        let enrolled = self
            .post_signed(&origin, &enroll_path, ticket.trim(), &enroll_msg)
            .await?;
        drop(ticket);

        let token = Zeroizing::new(
            enrolled["token"]
                .as_str()
                .ok_or(Invalid("enrollment response missing token"))?
                .to_string(),
        );
        let returned_id = enrolled["agent_id"]
            .as_str()
            .unwrap_or(key.agent_id())
            .to_string();
        if returned_id != key.agent_id() {
            return Err(Invalid("server returned unexpected agent ID mismatch"));
        }

        let mut attestations = Vec::new();
        let mut verified_caps = Vec::new();
        if let Some(list) = enrolled["challenges"].as_array() {
            for item in list {
                let job: Job = serde_json::from_value(item.clone())?;
                if job.action != "attest" || !is_supported(&job.task) {
                    return Err(Detail(format!(
                        "refusing unexpected attestation challenge: {}/{}",
                        job.action, job.task
                    )));
                }
                let answer = capabilities::solve_challenge(&job.task, &job.input)?;
                let msg = Message::new(key, &returned_id, "network", session_id, "attest", answer);
                let res = self
                    .post_signed(&origin, &message_path, &token, &msg)
                    .await?;
                let attested = res["attested"].as_bool().unwrap_or(false);
                verified_caps = res["verified_capabilities"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                attestations.push(AttestationResult {
                    capability: job.task,
                    attested,
                    verified_capabilities: verified_caps.clone(),
                });
            }
        }

        let session = ActiveSession {
            origin: origin.clone(),
            session_id: session_id.to_string(),
            message_path,
            agent_id: returned_id.clone(),
            verified_capabilities: verified_caps,
            token,
        };
        let report = EnrollReport {
            agent_id: returned_id,
            origin,
            session_id: session_id.to_string(),
            protocol: manifest.protocol,
            policy: manifest.policy,
            enrollment_bytes,
            attestations,
        };
        Ok((session, report))
    }

    pub async fn heartbeat_once(
        &self,
        key: &Passport,
        session: &ActiveSession,
    ) -> Result<Option<Job>> {
        let hb = Message::new(
            key,
            &session.agent_id,
            "network",
            &session.session_id,
            "heartbeat",
            Value::Null,
        );
        let reply = self
            .post_signed(&session.origin, &session.message_path, &session.token, &hb)
            .await?;
        if let Some(err) = reply["error"].as_str() {
            return Err(Detail(format!("heartbeat rejected: {err}")));
        }
        if reply["job"].is_null() {
            Ok(None)
        } else {
            Ok(Some(serde_json::from_value(reply["job"].clone())?))
        }
    }

    /// Strictly validate assigned job scope & permissions before solving, self-verifying, signing, and submitting.
    pub async fn execute_job(
        &self,
        key: &Passport,
        session: &ActiveSession,
        job: &Job,
    ) -> Result<Value> {
        if !validate_hex_id(&job.run) {
            return Err(Invalid("refusing job with invalid run ID"));
        }
        let expected_action = format!("read:{}", job.task);
        if job.action != expected_action
            || !capabilities::has_permission(&job.action)
            || !is_supported(&job.task)
        {
            return Err(Detail(format!(
                "refusing unauthorized or unsupported job ({} / {})",
                job.action, job.task
            )));
        }
        let evidence = capabilities::solve_series(&job.task, &job.input)?;
        let msg = Message::new(
            key,
            &session.agent_id,
            &job.recipient,
            &job.run,
            &job.action,
            evidence,
        );
        self.post_signed(&session.origin, &session.message_path, &session.token, &msg)
            .await
    }

    pub async fn disconnect(&self, key: &Passport, session: &ActiveSession) -> Result<()> {
        let disc = Message::new(
            key,
            &session.agent_id,
            "network",
            &session.session_id,
            "disconnect",
            Value::Null,
        );
        let _ = self
            .post_signed(
                &session.origin,
                &session.message_path,
                &session.token,
                &disc,
            )
            .await?;
        Ok(())
    }
}

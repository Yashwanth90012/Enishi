use crate::{
    Invalid, Result, discovery,
    identity::*,
    receipts::{Event, Receipt},
    registry::Profile,
    reputation::Ledger,
    workflow::Workflow,
};
use crate::{
    launcher::{ROLES, Rate, Worker},
    passport::Passport,
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::post,
};

const SESSION_COOKIE: &str = "enishi_session";
const DEFAULT_IDLE_SECS: u64 = 900;
const IP_WINDOW_SECS: u64 = 3600;
const MAX_IP_ENTRIES: usize = 2048;

fn configured_idle_secs() -> u64 {
    std::env::var("ENISHI_SESSION_IDLE_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .map(|n| n.clamp(5, 3600))
        .unwrap_or(DEFAULT_IDLE_SECS)
}

fn ct_eq(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.bytes()
        .zip(b.bytes())
        .fold(0u8, |acc, (x, y)| acc | (x ^ y))
        == 0
}

fn is_https(headers: &HeaderMap) -> bool {
    std::env::var("ENISHI_HOSTED").as_deref() == Ok("1")
        || headers
            .get("x-forwarded-proto")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|p| {
                p.split(',')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .eq_ignore_ascii_case("https")
            })
}

fn session_cookie_header(sid: &str, admin: &str, max_age: u64, secure: bool) -> HeaderValue {
    let sec = if secure { "; Secure" } else { "" };
    HeaderValue::from_str(&format!(
        "{SESSION_COOKIE}={sid}.{admin}; HttpOnly; SameSite=Lax; Path=/live; Max-Age={max_age}{sec}"
    ))
    .expect("valid cookie header")
}

fn clear_cookie_header(secure: bool) -> HeaderValue {
    let sec = if secure { "; Secure" } else { "" };
    HeaderValue::from_str(&format!(
        "{SESSION_COOKIE}=; HttpOnly; SameSite=Lax; Path=/live; Max-Age=0{sec}"
    ))
    .expect("valid clear cookie header")
}

fn parse_session_cookie(headers: &HeaderMap) -> Option<(String, String)> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    for part in raw.split(';') {
        let trimmed = part.trim();
        if let Some(val) = trimmed.strip_prefix(&format!("{SESSION_COOKIE}=")) {
            let (sid, admin) = val.split_once('.')?;
            if sid.len() == 32
                && admin.len() == 32
                && sid.bytes().all(|b| b.is_ascii_hexdigit())
                && admin.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Some((sid.to_string(), admin.to_string()));
            }
        }
    }
    None
}

fn client_ip_key(headers: &HeaderMap) -> String {
    let trust_proxy = std::env::var("ENISHI_HOSTED").as_deref() == Ok("1")
        || std::env::var("ENISHI_TRUST_PROXY").as_deref() == Ok("1");
    if trust_proxy
        && let Some(xff) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok())
        && let Some(hop) = xff.split(',').rev().map(str::trim).find(|s| !s.is_empty())
        && hop.len() <= 64
        && hop
            .bytes()
            .all(|b| b.is_ascii_hexdigit() || b == b'.' || b == b':')
    {
        return hop.to_string();
    }
    "local".into()
}

#[derive(Default)]
struct IpBudget {
    entries: HashMap<String, (u32, Instant)>,
}

impl IpBudget {
    fn used(&mut self, ip: &str) -> u32 {
        self.evict();
        self.entries
            .get(ip)
            .filter(|(_, t)| t.elapsed() < Duration::from_secs(IP_WINDOW_SECS))
            .map(|(n, _)| *n)
            .unwrap_or(0)
    }

    fn try_reserve(&mut self, ip: &str, limit: u32) -> bool {
        self.evict();
        if !self.entries.contains_key(ip) && self.entries.len() >= MAX_IP_ENTRIES {
            return false;
        }
        let entry = self
            .entries
            .entry(ip.to_string())
            .or_insert((0, Instant::now()));
        if entry.1.elapsed() >= Duration::from_secs(IP_WINDOW_SECS) {
            *entry = (0, Instant::now());
        }
        if entry.0 >= limit {
            return false;
        }
        entry.0 += 1;
        true
    }

    fn evict(&mut self) {
        if self.entries.len() >= MAX_IP_ENTRIES / 2 {
            self.entries
                .retain(|_, (_, t)| t.elapsed() < Duration::from_secs(IP_WINDOW_SECS));
        }
    }
}
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;

use crate::claims::{self, VERIFIABLE};

pub fn open_agent_id(public_key: &str) -> String {
    format!("ext-{}", &hash(&public_key)[..10])
}

fn clean_label(s: &str, max_len: usize) -> Result<String> {
    let t = s.trim();
    if t.len() < 2
        || t.len() > max_len
        || t.chars()
            .any(|c| c.is_control() || !(c.is_ascii_alphanumeric() || " -_.".contains(c)))
    {
        return Err(Invalid("invalid agent metadata"));
    }
    Ok(t.to_string())
}

pub fn build_open_profile(
    name: &str,
    owner: &str,
    public_key: String,
    capabilities: Vec<String>,
    allowed: &[String],
) -> Result<Profile> {
    let name = clean_label(name, 40)?;
    let owner = clean_label(owner, 40)?;
    if capabilities.is_empty() || capabilities.len() > 8 {
        return Err(Invalid("select 1 to 8 capabilities"));
    }
    let mut seen = BTreeSet::new();
    let mut permissions = Vec::new();
    for cap in &capabilities {
        if !claims::identifier(cap)
            || (!allowed.is_empty() && !allowed.contains(cap))
            || !seen.insert(cap.as_str())
        {
            return Err(Invalid("unauthorized or duplicate capability claim"));
        }
        if !VERIFIABLE.contains(&cap.as_str()) {
            continue;
        }
        if cap == "review" {
            permissions.push("review".into());
        } else {
            permissions.push(format!("read:{cap}"));
        }
    }
    let id = open_agent_id(&public_key);
    Ok(Profile {
        id,
        name,
        owner,
        fingerprint: hash(&public_key),
        public_key,
        capabilities,
        verified_capabilities: vec![],
        permissions,
        available: false,
    })
}

pub fn profile(role: &str, key: String) -> Result<Profile> {
    let (name, skills): (&str, &[&str]) = match role {
        "coach" => ("Learning Coach", &["education"]),
        "analyst" => ("Assessment Analyst", &["assessment"]),
        "specialist" => ("Curriculum Specialist", &["curriculum"]),
        "fin" => ("Finance Agent", &["finance"]),
        "supply" => (
            "Procurement Agent",
            &["po", "numbers.unique", "numbers.sort"],
        ),
        "dock" => (
            "Receiving Agent",
            &[
                "receipt",
                "numbers.sum",
                "numbers.count",
                "numbers.min",
                "numbers.max",
            ],
        ),
        "abacus" => (
            "Trial Analyst",
            &[
                "assessment",
                "po",
                "numbers.sort",
                "numbers.unique",
                "numbers.count",
                "numbers.sum",
                "numbers.min",
                "numbers.max",
            ],
        ),
        "rogue" => ("Untrusted visitor", &[]),
        "fan1" | "fan2" => ("Test reviewer", &["review"]),
        _ => return Err(Invalid("unknown role")),
    };
    let permissions = match role {
        "coach" | "fin" => vec!["discover".into(), "result".into()],
        "fan1" | "fan2" => vec!["review".into()],
        _ => skills.iter().map(|s| format!("read:{s}")).collect(),
    };
    Ok(Profile {
        id: role.into(),
        name: name.into(),
        owner: format!("test-{role}"),
        fingerprint: hash(&key),
        public_key: key,
        capabilities: skills.iter().map(|s| s.to_string()).collect(),
        verified_capabilities: vec![],
        permissions,
        available: false,
    })
}

/// Deterministic bounded fictional challenge for a claimed capability.
pub fn challenge_input(capability: &str, challenge_id: &str) -> Value {
    match capability {
        "assessment" => {
            let n = challenge_id.as_bytes().first().copied().unwrap_or_default() as u32;
            json!({"challenge_id":challenge_id,"q":format!("{n} + 1"),"answer":(n+1+n%2).to_string(),"expected":(n+1).to_string()})
        }
        "curriculum" => {
            json!({"challenge_id":challenge_id,"catalog":serde_json::from_str::<Value>(include_str!("../fixtures/education.json")).unwrap()["catalog"],"skill":"distribution"})
        }
        "po" => {
            json!({"challenge_id": challenge_id, "units": challenge_id.bytes().next().unwrap_or(1), "price_cents":250})
        }
        "receipt" => {
            json!({"challenge_id": challenge_id, "delivered": challenge_id.bytes().next().unwrap_or(1)})
        }
        "education" => {
            json!({"challenge_id": challenge_id, "domain": "education", "min_score": 40})
        }
        "finance" => json!({"challenge_id": challenge_id, "domain": "finance", "min_score": 40}),
        "review" => json!({"challenge_id": challenge_id, "rule": "receipt required"}),
        c if crate::series::known(c) => {
            let n = i64::from(challenge_id.bytes().fold(0u8, u8::wrapping_add));
            json!({"challenge_id":challenge_id,"values":[n,3,-2,n]})
        }
        _ => json!({"challenge_id": challenge_id}),
    }
}

/// Worker-side solver for bounded capability attestation challenges.
pub fn solve_challenge(capability: &str, input: &Value) -> Result<Value> {
    let cid = input["challenge_id"]
        .as_str()
        .ok_or(Invalid("missing challenge_id"))?;
    let proof = match capability {
        "assessment" => {
            let correct = input["answer"] == input["expected"];
            json!({"challenge_id": cid, "capability": capability, "correct": correct})
        }
        "curriculum" => {
            let item = input["catalog"]
                .as_array()
                .and_then(|list| list.iter().find(|r| r["skill"] == input["skill"]))
                .ok_or(Invalid("no curriculum entry"))?;
            json!({"challenge_id":cid,"capability":capability,"resource":item["resource"]})
        }
        "po" => {
            let u = input["units"].as_u64().ok_or(Invalid("invalid units"))?;
            let p = input["price_cents"]
                .as_u64()
                .ok_or(Invalid("invalid price"))?;
            json!({"challenge_id": cid, "capability": capability, "total_cents": u * p})
        }
        "receipt" => {
            let d = input["delivered"]
                .as_u64()
                .ok_or(Invalid("invalid delivered"))?;
            json!({"challenge_id": cid, "capability": capability, "units": d})
        }
        "education" | "finance" => {
            let min = input["min_score"]
                .as_u64()
                .ok_or(Invalid("invalid min_score"))?;
            json!({"challenge_id": cid, "capability": capability, "min_score": min, "ok": true})
        }
        "review" => {
            json!({"challenge_id": cid, "capability": capability, "scoring_authority": false})
        }
        c if crate::series::known(c) => {
            json!({"challenge_id":cid,"capability":c,"proof":crate::series::solve(c,&input["values"])?})
        }
        _ => return Err(Invalid("unsupported capability challenge")),
    };
    Ok(proof)
}

/// Server-side independent verifier for capability attestation responses.
pub fn verify_challenge(capability: &str, input: &Value, response: &Value) -> bool {
    if crate::series::known(capability) {
        return response
            == &json!({"challenge_id":input["challenge_id"],"capability":capability,"proof":response["proof"]})
            && crate::series::valid(capability, &input["values"], &response["proof"]);
    }
    match solve_challenge(capability, input) {
        Ok(expected) => response == &expected,
        Err(_) => false,
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Job {
    pub run: String,
    pub action: String,
    pub task: String,
    pub recipient: String,
    pub input: Value,
}
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
enum Control {
    Launch {
        role: String,
    },
    Verify {
        run: String,
        tamper: bool,
    },
    Quantum,
    Mission {
        #[serde(default)]
        probe: Option<String>,
        prompt: String,
        evidence: Value,
        #[serde(default)]
        use_ai: bool,
        #[serde(default)]
        demo_token: Option<String>,
        #[serde(default)]
        wait_secs: Option<u64>,
    },
    Close,
    Catalog,
    Invite {
        role: String,
    },
    #[serde(rename = "open_invite")]
    OpenInvite {
        #[serde(default)]
        allowed_capabilities: Vec<String>,
    },
    Switch {
        role: String,
        on: bool,
    },
    #[serde(rename = "compare_team")]
    CompareTeam {
        domain: crate::workflow::Domain,
        case: String,
    },
    Start {
        workflow: Workflow,
        #[serde(default)]
        probe: Option<String>,
        #[serde(default)]
        use_ai: bool,
        #[serde(default)]
        demo_token: Option<String>,
        #[serde(default)]
        wait_secs: Option<u64>,
    },
    Compose {
        prompt: String,
        #[serde(default)]
        use_ai: bool,
        #[serde(default)]
        demo_token: Option<String>,
        #[serde(default)]
        wait_secs: Option<u64>,
    },
    Stop {
        run: String,
    },
    Status,
    Events {
        #[serde(default)]
        from: usize,
    },
    Receipt {
        run: String,
    },
}
struct Member {
    claims: Option<claims::Claims>,
    p: Profile,
    token: String,
    last: Instant,
    last_reason: String,
    enabled: bool,
    disabled_at: Option<Instant>,
    managed: bool,
    pending_challenges: BTreeMap<String, Value>,
}
#[derive(Serialize)]
#[serde(untagged)]
enum Mission {
    Example(Workflow),
    Observations(crate::series::Series),
}
impl Mission {
    fn example(&self) -> Result<&Workflow> {
        match self {
            Self::Example(w) => Ok(w),
            _ => Err(Invalid("not an example workflow")),
        }
    }
    fn sources(&self) -> Value {
        match self {
            Self::Example(w) => w.sources(),
            Self::Observations(w) => w.sources(),
        }
    }
}
struct Active {
    id: String,
    workflow: Mission,
    chosen: BTreeMap<String, String>,
    start: usize,
    step: usize,
    excluded: BTreeSet<String>,
    evidence: Value,
    jobs: BTreeMap<String, Job>,
    deadline: Instant,
    initial: Value,
    trial: bool,
    use_ai: bool,
    task_order: Vec<&'static str>,
    ai_pending: bool,
    ai_dispatched: bool,
    ai_plan: Option<Value>,
    ai_synthesis: Option<Value>,
    ai_provider: Option<String>,
    ai_model: Option<String>,
    fallback_reason: Option<String>,
    wait_secs: u64,
    waiting_for: Option<String>,
    wait_deadline: Option<Instant>,
    vacancy: Option<Value>,
}
#[derive(Clone)]
struct OpenTicket {
    allowed_capabilities: Vec<String>,
    created: Instant,
}
struct Session {
    sid: String,
    admin: String,
    born: Instant,
    tickets: HashMap<String, (String, Instant)>,
    open_tickets: HashMap<String, OpenTicket>,
    members: BTreeMap<String, Member>,
    db: Ledger,
    log: Vec<Event>,
    active: Option<Active>,
    last: Value,
    archive: BTreeMap<String, Receipt>,
    key: Arc<Passport>,
    budget: u32,
    browser: bool,
    port: u16,
    pool: Arc<Semaphore>,
    children: BTreeMap<String, Worker>,
    failed: BTreeSet<String>,
    last_control: Instant,
    idle_timeout: Duration,
    rate: Rate,
    closed: bool,
    heartbeat: BTreeMap<String, u64>,
    launches: u32,
    ai_calls_used: u32,
    ai_in_flight: bool,
    ai_ip_key: String,
    ai_ip_budget: Arc<Mutex<IpBudget>>,
    ai_cfg: Option<Arc<crate::reasoning::ProviderConfig>>,
    ai_global_used: Arc<AtomicU32>,
}
impl Session {
    fn event(&mut self, kind: &str, data: Value) {
        Event::append(&mut self.log, kind, data)
    }
    fn snapshot(&self) -> Result<Value> {
        let mut map = json!({});
        for (id, m) in &self.members {
            map[id] = json!({
                "profile": m.p,"claims":m.claims,
                "enabled": m.enabled,
                "reputation": self.db.get(id)?,
                "capability_reputation": self.db.capability_map(id)?,
            });
        }
        Ok(map)
    }
    fn connect(&mut self, role: &str, on: bool, reason: &str) {
        let m = self.members.get_mut(role).unwrap();
        if m.p.available != on || (!on && m.last_reason != reason) {
            let changed = m.p.available != on;
            m.p.available = on;
            m.last_reason = if on { String::new() } else { reason.into() };
            if changed {
                self.event(
                    if on { "ONLINE" } else { "OFFLINE" },
                    json!({"role":role,"reason":reason}),
                );
            }
        }
    }
    fn expired(&self) -> bool {
        self.closed
            || self.budget == 0
            || self.born.elapsed() > Duration::from_secs(3600)
            || (self.browser && self.last_control.elapsed() > self.idle_timeout)
    }
    fn tick(&mut self) -> Result<()> {
        // Heartbeats do not extend a disabled process's idle lease.
        self.children.retain(|role, _| {
            self.members
                .get(role)
                .and_then(|m| m.disabled_at)
                .is_none_or(|t| t.elapsed() < Duration::from_secs(60))
        });
        let mut dead = vec![];
        for (role, child) in &mut self.children {
            if child.failed(!self.heartbeat.contains_key(role)) {
                dead.push(role.clone())
            }
        }
        for role in dead {
            self.children.remove(&role);
            self.tickets.retain(|_, (id, _)| *id != role);
            if self.members.contains_key(&role) {
                self.connect(&role, false, "process exited");
            }
            self.event("FAILED", json!({"role":role}));
            self.failed.insert(role);
        }

        let stale: Vec<_> = self
            .members
            .iter()
            .filter(|(_, m)| m.p.available && m.last.elapsed() > Duration::from_secs(5))
            .map(|(id, _)| id.clone())
            .collect();
        for id in stale {
            self.connect(&id, false, "heartbeat timeout")
        }
        if let Some(a) = &self.active {
            if let (Some(cap), Some(dl)) = (&a.waiting_for, a.wait_deadline) {
                if Instant::now() > dl {
                    let cap = cap.clone();
                    self.finish(
                        "halted",
                        json!({"reason": format!("waiting for capability '{cap}' timed out"), "missing_capability": cap}),
                    )?;
                }
            } else if Instant::now() > a.deadline {
                self.finish("halted", json!({"reason":"assignment timeout"}))?;
            }
        }
        Ok(())
    }
    fn status(&self) -> Result<Value> {
        let current = match &self.active {
            None => self.last.clone(),
            Some(a) if a.waiting_for.is_some() => {
                let remaining = a
                    .wait_deadline
                    .map(|d| d.saturating_duration_since(Instant::now()).as_secs())
                    .unwrap_or(0);
                json!({
                    "id": a.id,
                    "workflow": a.workflow,
                    "state": "waiting_for_capability",
                    "awaiting": [],
                    "waiting_for": a.waiting_for,
                    "vacancy": a.vacancy,
                    "remaining_secs": remaining,
                })
            }
            Some(a) => {
                json!({"id":a.id,"workflow":a.workflow,"state":"running","awaiting":a.jobs.keys().collect::<Vec<_>>()})
            }
        };
        let active_mode: &'static str = if self
            .active
            .as_ref()
            .map_or_else(|| self.last["reasoning"] == "live-ai", |a| a.use_ai)
        {
            "live-ai"
        } else if self.active.as_ref().map_or_else(
            || self.last["reasoning"] == "offline-fallback",
            |a| a.fallback_reason.is_some(),
        ) {
            "offline-fallback"
        } else {
            "offline"
        };
        let ip_used = self.ai_ip_budget.lock().unwrap().used(&self.ai_ip_key);
        let idle_remaining = self
            .idle_timeout
            .saturating_sub(self.last_control.elapsed())
            .as_secs();
        let mut result = json!({
            "mode": "live-http",
            "reasoning": active_mode,
            "reasoning_status": crate::reasoning::ProviderConfig::status_with(
                self.ai_cfg.as_deref(),
                active_mode,
                self.ai_calls_used,
                ip_used,
                &self.ai_global_used,
            ),
            "idle_timeout_secs": self.idle_timeout.as_secs(),
            "idle_remaining_secs": idle_remaining,
            "resumable": self.browser && !self.closed,
            "agents": self.snapshot()?,
            "current": current,
            "cursor": self.log.len()
        });
        if self.browser {
            let mut states = json!({});
            for id in ROLES {
                let member = self.members.get(id);
                let state = if self.failed.contains(id) {
                    "FAILED"
                } else if member.is_some_and(|m| m.p.available) {
                    "ONLINE"
                } else if self.children.contains_key(id)
                    && member.is_none_or(|m| m.enabled)
                    && self
                        .heartbeat
                        .get(id)
                        .is_none_or(|t| now().saturating_sub(*t) < 6)
                {
                    "ENROLLING"
                } else {
                    "OFFLINE"
                };
                let offline_reason = member
                    .filter(|m| !m.p.available && !m.last_reason.is_empty())
                    .map(|m| m.last_reason.as_str());
                let paused = member.is_some_and(|m| !m.enabled);
                states[id] = json!({
                    "state": state,
                    "last": self.heartbeat.get(id),
                    "managed": self.children.contains_key(id),
                    "open": false,
                    "registered": member.is_some(),
                    "deleted": false,
                    "paused": paused,
                    "offline_reason": offline_reason,
                });
            }
            for (id, member) in &self.members {
                if ROLES.contains(&id.as_str()) {
                    continue;
                }
                let state = if member.p.available {
                    "ONLINE"
                } else if member.enabled
                    && self
                        .heartbeat
                        .get(id)
                        .is_none_or(|t| now().saturating_sub(*t) < 6)
                {
                    "ENROLLING"
                } else {
                    "OFFLINE"
                };
                let offline_reason = (!member.p.available && !member.last_reason.is_empty())
                    .then_some(member.last_reason.as_str());
                states[id] = json!({
                    "state": state,
                    "last": self.heartbeat.get(id),
                    "managed": false,
                    "open": true,
                    "registered": true,
                    "deleted": false,
                    "paused": !member.enabled,
                    "offline_reason": offline_reason,
                });
            }
            result["workers"] = states;
            result["server_time"] = json!(now());
        }
        Ok(result)
    }
    fn control(&mut self, c: Control) -> Result<Value> {
        match c {
            Control::Close => {
                self.closed = true;
                self.children.clear();
                Ok(json!({"closed":true}))
            }
            Control::Catalog => {
                let mut roles = json!({});
                for role in ROLES {
                    let p = profile(role, String::new())?;
                    let group = match role {
                        "coach" | "analyst" | "specialist" => "Education",
                        "fin" | "supply" | "dock" => "Finance",
                        _ => "Arena",
                    };
                    roles[role] = json!({"name":p.name,"capabilities":p.capabilities,"group":group,"autostart":group!="Arena"});
                }
                let ip_used = self.ai_ip_budget.lock().unwrap().used(&self.ai_ip_key);
                let default_mode = if self.ai_cfg.as_deref().is_some_and(|c| c.ai_active()) {
                    "live-ai"
                } else {
                    "offline"
                };
                Ok(json!({"roles":roles,"policy":crate::passport::POLICY,
                 "reasoning_status": crate::reasoning::ProviderConfig::status_with(
                     self.ai_cfg.as_deref(),
                     default_mode,
                     self.ai_calls_used,
                     ip_used,
                     &self.ai_global_used,
                 ),
                 "education":serde_json::from_str::<Value>(include_str!("../fixtures/education.json"))?,
                 "finance":serde_json::from_str::<Value>(include_str!("../fixtures/orders.json"))?}))
            }
            Control::Mission {
                probe,
                prompt,
                evidence,
                use_ai,
                demo_token,
                wait_secs,
            } => self.start_observations(
                probe,
                prompt,
                evidence,
                use_ai,
                demo_token,
                wait_secs.unwrap_or(60).min(120),
            ),
            Control::Quantum => {
                let test = crate::passport::classical_demo()?;
                self.event("quantum", test.clone());
                Ok(test)
            }
            Control::Verify { run, tamper } => {
                let mut copy = self
                    .archive
                    .get(&run)
                    .ok_or(Invalid("receipt unavailable"))?
                    .clone();
                if tamper {
                    copy.summary["result"] = json!({"decision":"altered"})
                }
                let verified = copy.verify(self.key.public()).is_ok();
                Ok(json!({"verified":verified,"tampered":tamper,"run":run}))
            }
            Control::Launch { role } => {
                if !self.browser || !ROLES.contains(&role.as_str()) || self.active.is_some() {
                    return Err(Invalid("Cannot launch this worker now"));
                }
                if self.children.contains_key(&role)
                    || self.members.get(&role).is_some_and(|m| !m.managed)
                        && !self.failed.contains(&role)
                {
                    if let Some(m) = self.members.get_mut(&role) {
                        m.enabled = true;
                        m.disabled_at = None;
                    }
                    return self.status();
                }
                if self.launches >= 20 {
                    return Err(Invalid("Launch limit reached"));
                }
                self.launches += 1;
                let ticket = id();
                let worker =
                    Worker::launch(self.pool.clone(), self.port, &self.sid, &role, &ticket)?;
                self.members.remove(&role);
                self.heartbeat.remove(&role);
                self.failed.remove(&role);
                self.tickets.retain(|_, (r, _)| r != &role);
                self.tickets.insert(ticket, (role.clone(), Instant::now()));
                self.children.insert(role.clone(), worker);
                self.event("ENROLLING", json!({"role":role}));
                self.status()
            }

            Control::Status => self.status(),
            Control::Events { from } => {
                let from = from.min(self.log.len());
                let next = (from + 64).min(self.log.len());
                Ok(json!({"next":next,"events":self.log[from..next]}))
            }
            Control::OpenInvite {
                allowed_capabilities,
            } => {
                if allowed_capabilities.len() > 8 {
                    return Err(Invalid("choose 1 to 8 open capabilities"));
                }
                let open_count = self
                    .members
                    .keys()
                    .filter(|k| !ROLES.contains(&k.as_str()))
                    .count();
                if open_count >= 12 {
                    return Err(Invalid("Open agent limit reached for this sandbox"));
                }
                let mut seen = BTreeSet::new();
                for cap in &allowed_capabilities {
                    if !claims::identifier(cap) || !seen.insert(cap.as_str()) {
                        return Err(Invalid("unsupported or duplicate capability scope"));
                    }
                }
                if self.open_tickets.len() >= 16 {
                    self.open_tickets
                        .retain(|_, t| t.created.elapsed() < Duration::from_secs(120));
                    if self.open_tickets.len() >= 16 {
                        return Err(Invalid("too many pending open invitations"));
                    }
                }
                let ticket = id();
                self.open_tickets.insert(
                    ticket.clone(),
                    OpenTicket {
                        allowed_capabilities: allowed_capabilities.clone(),
                        created: Instant::now(),
                    },
                );
                Ok(json!({
                    "ticket": ticket,
                    "allowed_capabilities": allowed_capabilities,
                    "expires_in_secs": 120,
                    "manifest_path": "/.well-known/enishi-agent.json",
                }))
            }
            Control::Invite { role } => {
                profile(&role, String::new())?;
                if self.children.contains_key(&role)
                    || self.members.contains_key(&role)
                    || self.active.is_some()
                {
                    return Err(Invalid("role occupied or run active"));
                }
                let ticket = id();
                self.tickets.retain(|_, (r, _)| r != &role);
                self.tickets.insert(ticket.clone(), (role, Instant::now()));
                Ok(json!({"ticket":ticket}))
            }
            Control::Switch { role, on } => {
                if on
                    && !self.children.contains_key(&role)
                    && self.members.get(&role).is_some_and(|m| m.managed)
                {
                    return self.control(Control::Launch { role });
                }
                let member = self
                    .members
                    .get_mut(&role)
                    .ok_or(Invalid("unknown member"))?;
                member.enabled = on;
                if on {
                    member.disabled_at = None;
                } else {
                    member.disabled_at.get_or_insert_with(Instant::now);
                }
                if !on {
                    self.connect(&role, false, "operator revoked access")
                } else {
                    self.check_waiting_rediscovery("operator enabled worker")?;
                }
                self.status()
            }
            Control::CompareTeam { domain, case } => {
                let wf = Workflow { domain, case };
                wf.validate()?;
                let order = wf.tasks();
                let graph = crate::team::build_dependency_graph(&wf, &order);
                let live_inputs = self.team_inputs(false)?;
                let excluded = self
                    .active
                    .as_ref()
                    .map(|a| a.excluded.clone())
                    .unwrap_or_default();
                let live_report = crate::team::compose(&live_inputs, &order, &excluded);
                Ok(json!({
                    "workflow": wf,
                    "dependency_graph": graph,
                    "live": live_report,
                    "benchmark": crate::team::synthetic_benchmark(),
                }))
            }
            Control::Compose {
                prompt,
                use_ai,
                demo_token,
                wait_secs,
            } => {
                if use_ai {
                    let fb = self.check_ai_preconditions(demo_token.as_deref());
                    if fb.is_none() {
                        return Err(Invalid("async compose handled in route"));
                    }
                    let reason = fb.unwrap();
                    self.event(
                        "ai_fallback",
                        json!({"actor":"coordinator","stage":"coordinator-classify-plan","reason":reason,"fallback_mode":"offline"}),
                    );
                    let cls = crate::reasoning::classify_offline(&prompt)?;
                    if !cls.supported {
                        self.event(
                            "command_rejected",
                            json!({"prompt": prompt.trim(), "mode": "offline-fallback", "fallback_reason": reason, "reason": cls.reject_reason}),
                        );
                        return Ok(json!({
                            "supported": false,
                            "reasoning": "offline-fallback",
                            "fallback_reason": reason,
                            "classification": cls,
                        }));
                    }
                    let domain = if cls.domain == "finance" {
                        crate::workflow::Domain::Finance
                    } else {
                        crate::workflow::Domain::Education
                    };
                    let workflow = Workflow {
                        domain,
                        case: cls.case.clone(),
                    };
                    let mut started = self.start(workflow, None, false, wait_secs.unwrap_or(0))?;
                    if let Some(a) = self.active.as_mut() {
                        a.fallback_reason = Some(reason.clone());
                    }
                    started["supported"] = json!(true);
                    started["reasoning"] = json!("offline-fallback");
                    started["fallback_reason"] = json!(reason);
                    started["classification"] = json!(cls);
                    return Ok(started);
                }
                let cls = crate::reasoning::classify_offline(&prompt)?;
                if !cls.supported {
                    self.event(
                        "command_rejected",
                        json!({"prompt": prompt.trim(), "mode": "offline", "reason": cls.reject_reason}),
                    );
                    return Ok(
                        json!({"supported": false, "reasoning": "offline", "classification": cls}),
                    );
                }
                let domain = if cls.domain == "finance" {
                    crate::workflow::Domain::Finance
                } else {
                    crate::workflow::Domain::Education
                };
                let workflow = Workflow {
                    domain,
                    case: cls.case.clone(),
                };
                let mut started = self.start(workflow, None, false, wait_secs.unwrap_or(0))?;
                started["supported"] = json!(true);
                started["classification"] = json!(cls);
                Ok(started)
            }
            Control::Start {
                workflow,
                probe,
                use_ai,
                demo_token,
                wait_secs,
            } => {
                let mut fallback_reason = None;
                let mut effective_ai = use_ai;
                if use_ai {
                    if probe.is_some() {
                        return Err(Invalid("Attack probes run in offline security mode"));
                    }
                    if let Some(reason) = self.check_ai_preconditions(demo_token.as_deref()) {
                        self.event(
                            "ai_fallback",
                            json!({"actor":"coordinator","stage":"coordinator-plan","reason":reason,"fallback_mode":"offline"}),
                        );
                        effective_ai = false;
                        fallback_reason = Some(reason);
                    }
                }
                let mut out = self.start(workflow, probe, effective_ai, wait_secs.unwrap_or(0))?;
                if let Some(reason) = fallback_reason {
                    if let Some(a) = self.active.as_mut() {
                        a.fallback_reason = Some(reason.clone());
                    }
                    out["reasoning"] = json!("offline-fallback");
                    out["fallback_reason"] = json!(reason);
                }
                Ok(out)
            }
            Control::Stop { run } => {
                if self.active.as_ref().is_none_or(|a| a.id != run) {
                    return Err(Invalid("inactive run"));
                }
                self.finish(
                    "cancelled",
                    json!({"reason":"operator revoked authorization"}),
                )?;
                self.status()
            }
            Control::Receipt { run } => Ok(json!(
                self.archive
                    .get(&run)
                    .ok_or(Invalid("receipt unavailable"))?
            )),
        }
    }
    fn enroll(&mut self, token: &str, m: Message) -> Result<Value> {
        if let Some(open_ticket) = self.open_tickets.get(token).cloned() {
            if open_ticket.created.elapsed() > Duration::from_secs(120)
                || self
                    .active
                    .as_ref()
                    .is_some_and(|a| a.waiting_for.is_none())
            {
                return Err(Invalid("open invitation expired or run active"));
            }
            if self
                .members
                .keys()
                .filter(|k| !ROLES.contains(&k.as_str()))
                .count()
                >= 12
            {
                return Err(Invalid("open agent limit reached"));
            }
            let body: claims::Enrollment = serde_json::from_value(m.payload.clone())
                .map_err(|_| Invalid("invalid signed enrollment"))?;
            if !body.verified_capabilities.is_empty() {
                return Err(Invalid("self-attestation rejected"));
            }
            let key = &body.public_key;
            let mut p = build_open_profile(
                &body.name,
                &body.owner,
                key.clone(),
                body.capabilities,
                &open_ticket.allowed_capabilities,
            )?;
            body.claims.validate(&p.capabilities, &mut p.permissions)?;
            if self.members.contains_key(&p.id)
                || self
                    .members
                    .values()
                    .any(|w| crate::passport::overlaps(&w.p.public_key, key))
            {
                return Err(Invalid("duplicate agent identity"));
            }
            if m.header.sender != p.id
                || m.header.recipient != "network"
                || m.header.action != "enroll"
            {
                return Err(Invalid("open enrollment scope mismatch"));
            }
            m.authenticate(key, &self.sid)?;
            self.open_tickets.remove(token);
            let agent_id = p.id.clone();
            let member_token = id();
            let mut pending_challenges = BTreeMap::new();
            let mut challenges = vec![];
            for cap in &p.capabilities {
                if !VERIFIABLE.contains(&cap.as_str()) {
                    continue;
                }
                let cid = id();
                let input = challenge_input(cap, &cid);
                pending_challenges.insert(cap.clone(), input.clone());
                challenges.push(Job {
                    run: self.sid.clone(),
                    action: "attest".into(),
                    task: cap.clone(),
                    recipient: "network".into(),
                    input,
                });
            }
            self.event(
                "registration",
                json!({"profile":p,"message":m,"ed25519":true,"ml_dsa_65":true,"open":true,"reputation":self.db.get(&p.id)?,"challenges_issued":challenges.len()}),
            );
            self.members.insert(
                agent_id.clone(),
                Member {
                    claims: Some(body.claims),
                    p,
                    token: member_token.clone(),
                    enabled: true,
                    disabled_at: None,
                    managed: false,
                    last: Instant::now(),
                    last_reason: String::new(),
                    pending_challenges,
                },
            );
            return Ok(json!({
                "agent_id": agent_id,
                "token": member_token,
                "challenges": challenges,
            }));
        }
        let (role, created) = self
            .tickets
            .get(token)
            .ok_or(Invalid("invalid invitation"))?
            .clone();
        let key = m.payload["public_key"]
            .as_str()
            .ok_or(Invalid("missing key"))?;
        let p = profile(&role, key.into())?;
        if created.elapsed() > Duration::from_secs(120)
            || self.active.is_some()
            || self.members.contains_key(&role)
            || self
                .members
                .values()
                .any(|w| crate::passport::overlaps(&w.p.public_key, key))
            || m.header.sender != role
            || m.header.recipient != "network"
            || m.header.action != "enroll"
            || m.payload != json!(p)
        {
            return Err(Invalid("invitation scope mismatch"));
        }
        m.authenticate(key, &self.sid)?;
        self.tickets.remove(token);
        let token = id();
        let mut pending_challenges = BTreeMap::new();
        let mut challenges = vec![];
        for cap in &p.capabilities {
            let cid = id();
            let input = challenge_input(cap, &cid);
            pending_challenges.insert(cap.clone(), input.clone());
            challenges.push(Job {
                run: self.sid.clone(),
                action: "attest".into(),
                task: cap.clone(),
                recipient: "network".into(),
                input,
            });
        }
        self.event(
            "registration",
            json!({"profile":p,"message":m,"ed25519":true,"ml_dsa_65":true,"reputation":self.db.get(&p.id)?,"challenges_issued":challenges.len()}),
        );
        let managed = self.children.contains_key(&role);
        self.members.insert(
            role,
            Member {
                claims: None,
                p,
                token: token.clone(),
                enabled: true,
                disabled_at: None,
                managed,
                last: Instant::now(),
                last_reason: String::new(),
                pending_challenges,
            },
        );
        Ok(json!({"token":token,"challenges":challenges}))
    }
    fn start_observations(
        &mut self,
        probe: Option<String>,
        prompt: String,
        evidence: Value,
        use_ai: bool,
        token: Option<String>,
        wait_secs: u64,
    ) -> Result<Value> {
        if self.active.is_some() || self.archive.len() >= 24 {
            return Err(Invalid("busy or run limit reached"));
        }
        let mut spec = crate::series::Series::new(prompt, evidence)?;
        let blocked = crate::series::blocked_reason(&spec.prompt);
        let det_empty = spec.steps.is_empty();
        let mut fallback_reason = None;
        let mut effective_ai = use_ai && blocked.is_none();
        if use_ai
            && blocked.is_none()
            && let Some(reason) = self.check_ai_preconditions(token.as_deref())
        {
            self.event(
                "ai_fallback",
                json!({"actor":"coordinator","stage":"observation-plan","reason":reason,"fallback_mode":"offline"}),
            );
            effective_ai = false;
            fallback_reason = Some(reason);
        }
        // Only halt pre-execution when deterministically blocked, or when offline mode cannot parse the request.
        // In LIVE AI mode, unblocked paraphrases are sent to Groq for strict structured classification.
        let unsupported = blocked.is_some() || (!effective_ai && det_empty);
        if !effective_ai
            && !unsupported
            && probe.is_none()
            && let Some(fused) = spec.fused()
            && self.probe_target(&fused[0].capability, false).is_ok()
        {
            spec.steps = fused
        }
        let run = id();
        let start = self.log.len();
        let initial = self.snapshot()?;
        let trial = probe.as_deref() == Some("bad-work");
        let mut jobs = BTreeMap::new();
        if let Some(which) = probe.as_deref() {
            if use_ai || unsupported {
                return Err(Invalid(
                    "probe requires an independently supported offline plan",
                ));
            }
            let agents: &[&str] = match which {
                "bad-work" => &[],
                "impersonation" => &["rogue"],
                "fake-reviews" => &["fan1", "fan2"],
                _ => return Err(Invalid("unknown probe")),
            };
            let target = self.probe_target(&spec.steps[0].capability, trial)?;
            for actor in agents {
                if !self.members.get(*actor).is_some_and(|m| m.p.available) {
                    return Err(Invalid("probe worker offline"));
                }
                jobs.insert(
                    actor.to_string(),
                    Job {
                        run: run.clone(),
                        task: "probe".into(),
                        action: if which == "impersonation" {
                            "result"
                        } else {
                            "review"
                        }
                        .into(),
                        recipient: target.clone(),
                        input: Value::Null,
                    },
                );
            }
        }
        let pending = !jobs.is_empty();
        let wait_secs = if probe.is_some() { 0 } else { wait_secs };
        let initial_reasoning = if effective_ai {
            "planning"
        } else if fallback_reason.is_some() {
            "offline-fallback"
        } else {
            "offline"
        };
        self.event(
            "started",
            json!({"id":run,"agents":initial,"probe":probe,"workflow":spec,"reasoning":initial_reasoning,"fallback_reason":fallback_reason}),
        );
        self.active = Some(Active {
            id: run.clone(),
            workflow: Mission::Observations(spec),
            chosen: BTreeMap::new(),
            start,
            step: 0,
            excluded: BTreeSet::new(),
            evidence: json!({}),
            jobs,
            deadline: deadline(),
            initial,
            trial,
            use_ai: false,
            task_order: vec![],
            ai_pending: effective_ai && !unsupported,
            ai_dispatched: false,
            ai_plan: None,
            ai_synthesis: None,
            ai_provider: None,
            ai_model: None,
            fallback_reason: fallback_reason.clone(),
            wait_secs,
            waiting_for: None,
            wait_deadline: None,
            vacancy: None,
        });
        if unsupported {
            let reason = blocked.unwrap_or(
                "Human review required. Please clarify using supported operations: sort, deduplicate, count, distinct count, sum, min, or max. No reputation awarded.",
            );
            self.finish(
                "halted",
                json!({"reason": reason, "needs_clarification": blocked.is_none()}),
            )?
        } else if !effective_ai && !pending {
            self.dispatch_observations()?
        }
        Ok(json!({
            "id": run,
            "supported": !unsupported,
            "reasoning": initial_reasoning,
            "fallback_reason": fallback_reason,
            "workflow": self.log[start].detail["workflow"],
        }))
    }
    fn dispatch_observations(&mut self) -> Result<()> {
        let a = self.active.as_ref().ok_or(Invalid("inactive"))?;
        let Mission::Observations(plan) = &a.workflow else {
            return Err(Invalid("no observation plan"));
        };
        if a.step == plan.steps.len() {
            return self.finish("completed", plan.output(&a.evidence));
        }
        let step = &plan.steps[a.step];
        let run = a.id.clone();
        let input = if a.step == 0 {
            plan.evidence.clone()
        } else {
            a.evidence[&step.source]["value"].clone()
        };
        let task = step.capability.clone();
        let mut worker = a
            .chosen
            .get(&task)
            .filter(|id| {
                self.members
                    .get(*id)
                    .is_some_and(|m| m.enabled && m.p.available)
            })
            .cloned();
        if worker.is_none() {
            let slots = plan.steps[a.step..]
                .iter()
                .map(|st| st.capability.as_str())
                .collect::<Vec<_>>();
            let trial = a.trial && a.step == 0 && a.excluded.is_empty();
            let report = crate::team::compose(
                &self.team_inputs(trial)?,
                if trial { &slots[..1] } else { &slots },
                &a.excluded,
            );
            let waiting = a.waiting_for.clone();
            if waiting.is_some() && waiting == report.missing_capability {
                return Ok(());
            }
            let first = waiting.is_none() && a.step == 0 && a.excluded.is_empty();
            let graph:Vec<_>=plan.steps.iter().map(|s|json!({"id":s.capability,"capability":s.capability,"depends_on":if s.source=="evidence"{vec![]}else{vec![&s.source]}})).collect();
            if first {
                self.event("team_plan", json!({"run":run,"dependency_graph":graph}))
            }
            self.event(
                if first {
                    "team_composed"
                } else {
                    "team_recomposed"
                },
                json!({"run":run,"stage":if first{"initial"}else{"remaining work"},"report":report}),
            );
            let a = self.active.as_mut().unwrap();
            if let Some(cap) = report.missing_capability {
                if a.wait_secs == 0 {
                    return self.finish(
                        "halted",
                        json!({"reason":"no eligible partner","missing_capability":cap}),
                    );
                }
                let dl = *a
                    .wait_deadline
                    .get_or_insert_with(|| Instant::now() + Duration::from_secs(a.wait_secs));
                let vacancy = json!({"run":run,"missing_capability":cap,"required_permission":format!("read:{cap}"),"expires_at":now()+dl.saturating_duration_since(Instant::now()).as_secs(),"scope":"private-sandbox-only"});
                a.vacancy = Some(vacancy.clone());
                a.waiting_for = Some(cap);
                a.jobs.clear();
                self.event("waiting_for_capability", vacancy);
                return Ok(());
            }
            a.chosen = report
                .selected
                .ok_or(Invalid("empty team"))?
                .assignments
                .into_iter()
                .map(|s| (s.task, s.agent_id))
                .collect();
            worker = a.chosen.get(&task).cloned();
            if let Some(cap) = waiting {
                a.waiting_for = None;
                a.wait_deadline = None;
                a.vacancy = None;
                let recruited = a.chosen.get(&cap).cloned();
                self.event(
                    "vacancy_resolved",
                    json!({"run":run,"capability":cap,"recruited":recruited}),
                );
            }
        }
        let worker = worker.ok_or(Invalid("no eligible assignment"))?;
        self.event("discovery",json!({"run":run,"selected":worker,"task":task,"capability":task,"input_hash":hash(&input),"candidates":[],"method":"team_composer"}));
        self.schedule(
            &worker,
            Job {
                run,
                action: format!("read:{task}"),
                task,
                recipient: "network".into(),
                input,
            },
        );
        Ok(())
    }
    fn probe_target(&self, slot: &str, trial: bool) -> Result<String> {
        let team = crate::team::compose(&self.team_inputs(trial)?, &[slot], &BTreeSet::new());
        team.selected
            .and_then(|t| t.assignments.into_iter().next())
            .map(|a| a.agent_id)
            .ok_or(Invalid("no eligible probe target"))
    }
    fn start(
        &mut self,
        w: Workflow,
        probe: Option<String>,
        use_ai: bool,
        wait_secs: u64,
    ) -> Result<Value> {
        w.validate()?;
        if self.active.is_some() || self.archive.len() >= 24 {
            return Err(Invalid("busy or run limit reached"));
        }
        let leader = w.leader();
        let actors: &[&str] = match probe.as_deref() {
            Some("bad-work") => {
                if !self.members.get("abacus").is_some_and(|m| m.p.available)
                    || self.db.get("abacus")?.score < 40.
                {
                    return Err(Invalid(
                        "Trial worker unavailable or penalized. Start a fresh sandbox.",
                    ));
                }
                &[]
            }
            None => &[],
            Some("impersonation") => &["rogue"],
            Some("fake-reviews") => &["fan1", "fan2"],
            _ => return Err(Invalid("invalid probe")),
        };
        let victim = if actors.is_empty() {
            None
        } else {
            Some(self.probe_target(w.tasks()[0], false)?)
        };
        for role in actors.iter().copied().chain([leader]) {
            if !self.members.get(role).is_some_and(|m| m.p.available) {
                return Err(Invalid("required worker offline"));
            }
        }
        let run = id();
        let initial = self.snapshot()?;
        let start = self.log.len();
        let ai_provider = use_ai
            .then(|| self.ai_cfg.as_ref().map(|c| c.provider_name.clone()))
            .flatten();
        let ai_model = use_ai
            .then(|| self.ai_cfg.as_ref().map(|c| c.model.clone()))
            .flatten();
        self.event(
            "started",
            json!({
                "id": run,
                "workflow": w,
                "probe": probe,
                "agents": initial,
                "reasoning": if use_ai { "live-ai" } else { "offline" },
                "ai_provider": ai_provider,
                "ai_model": ai_model,
            }),
        );
        let mut jobs = BTreeMap::new();
        for role in actors {
            jobs.insert(
                role.to_string(),
                Job {
                    run: run.clone(),
                    task: "probe".into(),
                    action: if *role == "rogue" { "result" } else { "review" }.into(),
                    recipient: victim.clone().ok_or(Invalid("missing target"))?,
                    input: Value::Null,
                },
            );
        }
        let task_order = w.tasks();
        let effective_wait = if probe.is_some() {
            0
        } else {
            wait_secs.min(120)
        };
        let graph = crate::team::build_dependency_graph(&w, &task_order);
        let trial = probe.as_deref() == Some("bad-work");
        self.active = Some(Active {
            id: run.clone(),
            workflow: Mission::Example(w),
            chosen: BTreeMap::new(),
            start,
            step: 0,
            excluded: BTreeSet::new(),
            evidence: json!({}),
            jobs,
            deadline: deadline(),
            initial,
            trial,
            use_ai,
            task_order: task_order.to_vec(),
            ai_pending: use_ai,
            ai_dispatched: false,
            ai_plan: None,
            ai_synthesis: None,
            ai_provider,
            ai_model,
            fallback_reason: None,
            wait_secs: effective_wait,
            waiting_for: None,
            wait_deadline: None,
            vacancy: None,
        });
        if !use_ai {
            let team_inputs = self.team_inputs(trial)?;
            let report = crate::team::compose(
                &team_inputs,
                if trial { &task_order[..1] } else { &task_order },
                &BTreeSet::new(),
            );
            self.event("team_plan", json!({"run": run, "dependency_graph": graph}));
            self.event(
                "team_composed",
                json!({"run": run, "stage": "initial", "report": report}),
            );
        }
        if !use_ai && actors.is_empty() {
            self.advance()?
        }
        Ok(
            json!({"id":run,"reasoning":if use_ai{"live-ai"}else{"offline"},"wait_secs":effective_wait}),
        )
    }
    fn finish(&mut self, state: &str, result: Value) -> Result<()> {
        let a = self.active.take().ok_or(Invalid("inactive run"))?;
        let reasoning_mode = if a.use_ai {
            "live-ai"
        } else if a.fallback_reason.is_some() {
            "offline-fallback"
        } else if a.ai_pending && matches!(a.workflow, Mission::Observations(_)) {
            "ai-incomplete"
        } else {
            "offline"
        };
        self.event("terminal", json!({"state": state, "result": result}));
        self.last = json!({
            "id": a.id,
            "workflow": a.workflow,
            "state": state,
            "result": result,
            "reasoning": reasoning_mode,
        });
        if let Some(reason) = &a.fallback_reason {
            self.last["fallback_reason"] = json!(reason);
        }
        if a.use_ai {
            self.last["ai"] = json!({
                "provider": a.ai_provider,
                "model": a.ai_model,
                "plan": a.ai_plan,
                "synthesis": a.ai_synthesis,
            });
        }
        let mut summary = self.last.clone();
        summary["runtime"] = json!("live-http");
        summary["reasoning"] = json!(reasoning_mode);
        summary["session"] = json!(self.sid);
        summary["initial"] = a.initial;
        summary["agents"] = self.snapshot()?;
        summary["sources"] = a.workflow.sources();
        let mut events = vec![];
        for e in &self.log[a.start..] {
            Event::append(&mut events, &e.kind, e.detail.clone())
        }
        self.archive
            .insert(a.id, Receipt::issue(&self.key, summary, events));
        Ok(())
    }
    fn roster(&self) -> Result<Vec<(Profile, f64)>> {
        self.members
            .values()
            // A trial limits only the first assessment search. Recovery sees the full roster.
            .filter(|m| {
                !self
                    .active
                    .as_ref()
                    .is_some_and(|a| a.trial && a.step == 0 && a.excluded.is_empty())
                    || m.p.id == "abacus"
            })
            .map(|m| Ok((m.p.clone(), self.db.get(&m.p.id)?.score)))
            .collect()
    }
    fn team_inputs(&self, trial_initial: bool) -> Result<Vec<crate::team::CandidateInput>> {
        let active_jobs: BTreeSet<&str> = self
            .active
            .as_ref()
            .map(|a| a.jobs.keys().map(|k| k.as_str()).collect())
            .unwrap_or_default();
        self.members
            .values()
            .filter(|m| !trial_initial || m.p.id == "abacus")
            .map(|m| {
                Ok(crate::team::CandidateInput {
                    profile: m.p.clone(),
                    global: self.db.get(&m.p.id)?,
                    cap_stats: self.db.capability_map(&m.p.id)?,
                    active_workload: u32::from(active_jobs.contains(m.p.id.as_str())),
                })
            })
            .collect()
    }
    fn check_waiting_rediscovery(&mut self, trigger: &str) -> Result<()> {
        if self.active.as_ref().is_some_and(|a| {
            a.waiting_for.is_some() && matches!(a.workflow, Mission::Observations(_))
        }) {
            return self.dispatch_observations();
        }
        let (run_id, leader, missing_cap, step, task_order, excluded) = {
            let Some(a) = &self.active else {
                return Ok(());
            };
            let Some(cap) = a.waiting_for.clone() else {
                return Ok(());
            };
            (
                a.id.clone(),
                a.workflow.example()?.leader(),
                cap,
                a.step,
                a.task_order.clone(),
                a.excluded.clone(),
            )
        };
        if !self.members.get(leader).is_some_and(|m| m.p.available) {
            return Ok(());
        }
        let roster = self.roster()?;
        let (winner, _) = discovery::rank(&roster, &missing_cap, &excluded);
        let Some(recruited) = winner else {
            return Ok(());
        };
        if let Some(a) = self.active.as_mut() {
            a.waiting_for = None;
            a.wait_deadline = None;
            a.vacancy = None;
        }
        self.event(
            "vacancy_resolved",
            json!({"run": run_id, "capability": missing_cap, "recruited": recruited, "trigger": trigger}),
        );
        let remaining: Vec<&str> = task_order[step..].to_vec();
        let inputs = self.team_inputs(false)?;
        let recomposed = crate::team::compose(&inputs, &remaining, &excluded);
        self.event(
            "team_recomposed",
            json!({"run": run_id, "stage": "vacancy_resolved", "preserved_steps": step, "report": recomposed}),
        );
        self.advance()
    }
    fn schedule(&mut self, actor: &str, job: Job) {
        self.event(
            "assignment",
            json!({"run":job.run,"actor":actor,"task":job.task,"action":job.action}),
        );
        let a = self.active.as_mut().unwrap();
        a.deadline = deadline();
        a.jobs.clear();
        a.jobs.insert(actor.into(), job);
    }
    fn advance(&mut self) -> Result<()> {
        if self
            .active
            .as_ref()
            .is_some_and(|a| matches!(a.workflow, Mission::Observations(_)))
        {
            return self.dispatch_observations();
        }
        let a = self.active.as_ref().unwrap();
        let leader = a.workflow.example()?.leader();
        let job = if a.step >= 2 || a.evidence["assessment"].get("abstain").is_some() {
            Job {
                run: a.id.clone(),
                task: "result".into(),
                action: "result".into(),
                recipient: "network".into(),
                input: a.workflow.example()?.input("result", &a.evidence),
            }
        } else {
            Job {
                run: a.id.clone(),
                task: a.task_order[a.step].into(),
                action: "discover".into(),
                recipient: "network".into(),
                input: json!({"candidates":self.roster()?,"excluded":a.excluded}),
            }
        };
        self.schedule(leader, job);
        Ok(())
    }
    fn message(&mut self, token: &str, m: Message) -> Result<Value> {
        let actor = self
            .members
            .iter()
            .find(|(_, member)| member.token == token)
            .map(|(role, _)| role.clone())
            .ok_or(Invalid("worker authorization required"))?;
        let h = &m.header;
        let member = &self.members[&actor];
        if h.action == "attest" {
            if actor != h.sender || h.recipient != "network" || h.run != self.sid {
                return Err(Invalid("invalid attestation scope"));
            }
            m.authenticate(&member.p.public_key, &self.sid)?;
            self.db.consume(&actor, &h.nonce)?;
            let cap = m.payload["capability"]
                .as_str()
                .ok_or(Invalid("missing capability"))?
                .to_string();
            let challenge = self
                .members
                .get_mut(&actor)
                .unwrap()
                .pending_challenges
                .remove(&cap)
                .ok_or(Invalid("no pending challenge"))?;
            let passed = verify_challenge(&cap, &challenge, &m.payload);
            let verified_list = {
                let mref = self.members.get_mut(&actor).unwrap();
                if passed && !mref.p.verified_capabilities.contains(&cap) {
                    mref.p.verified_capabilities.push(cap.clone());
                }
                mref.p.verified_capabilities.clone()
            };
            let reason = if passed {
                "independent challenge passed"
            } else {
                "challenge answer rejected"
            };
            self.event(
                "attestation",
                json!({"role":actor,"capability":cap,"passed":passed,"reason":reason,"verified_capabilities":verified_list}),
            );
            if passed {
                self.check_waiting_rediscovery("capability attested")?;
            }
            return Ok(
                json!({"attested":passed,"capability":cap,"verified_capabilities":verified_list}),
            );
        }
        if matches!(h.action.as_str(), "heartbeat" | "disconnect") {
            if actor != h.sender || h.recipient != "network" || !m.payload.is_null() {
                return Err(Invalid("invalid heartbeat"));
            }
            m.authenticate(&member.p.public_key, &self.sid)?;
            self.db.consume(&actor, &h.nonce)?;
            let online = member.enabled && h.action == "heartbeat";
            self.members.get_mut(&actor).unwrap().last = Instant::now();
            let reason = if h.action == "disconnect" {
                "signed disconnect"
            } else {
                "signed heartbeat"
            };
            self.heartbeat.insert(actor.clone(), now());
            self.connect(&actor, online, reason);
            if online {
                self.check_waiting_rediscovery("signed heartbeat")?;
            }
            let job = self
                .active
                .as_ref()
                .filter(|a| !a.ai_pending)
                .and_then(|a| a.jobs.get(&actor))
                .filter(|_| online);
            return Ok(json!({"online":online,"job":job}));
        }
        // Allow standalone adversarial probes from enrolled open agents outside an active run
        // to be explicitly logged and cryptographically rejected without touching victim reputation.
        if self.active.is_none() && h.action == "review" {
            m.authenticate(&member.p.public_key, &self.sid)?;
            self.db.consume(&actor, &h.nonce)?;
            let target = h.recipient.clone();
            let before = self
                .members
                .contains_key(&target)
                .then(|| self.db.get(&target).ok())
                .flatten()
                .map(|s| json!(s))
                .unwrap_or(Value::Null);
            self.event(
                "network",
                json!({
                    "actor": actor,
                    "target": target,
                    "message": m,
                    "response": "no verified assignment receipt",
                    "attribution": "unverified review claim",
                    "before": before,
                    "after": before,
                }),
            );
            return Err(Invalid("no verified assignment receipt"));
        }
        if self.active.is_none() && h.action == "result" && actor != h.sender {
            let target = h.sender.clone();
            let before = self
                .members
                .contains_key(&target)
                .then(|| self.db.get(&target).ok())
                .flatten()
                .map(|s| json!(s))
                .unwrap_or(Value::Null);
            self.event(
                "network",
                json!({
                    "actor": actor,
                    "target": target,
                    "message": m,
                    "response": "invalid authentication",
                    "attribution": "unrecognized signer key (unknown attribution)",
                    "before": before,
                    "after": before,
                }),
            );
            return Err(Invalid("invalid authentication"));
        }
        let a = self
            .active
            .as_ref()
            .filter(|a| a.id == h.run)
            .ok_or(Invalid("inactive run"))?;
        if !member.enabled || !member.p.available {
            return Err(Invalid("worker offline"));
        }
        let job = a.jobs.get(&actor).cloned();
        let target = job
            .as_ref()
            .filter(|j| j.task == "probe")
            .map(|j| j.recipient.as_str())
            .unwrap_or(&actor);
        let actor_before = self.db.get(&actor)?;
        let before = self.db.get(target)?;
        let result = self.check_message(&actor, &m, job.as_ref());
        let response = match &result {
            Ok(NextStep::Retry) => "evidence failed verification",
            Ok(_) => "accepted",
            Err(Invalid(s)) => s,
            Err(_) => "storage failure",
        };
        let probe = job.as_ref().is_some_and(|j| j.task == "probe");
        let attribution = match response {
            "invalid authentication" => "unrecognized signer key (unknown attribution)",
            "evidence failed verification" => "known enrolled account",
            "no verified assignment receipt" => "unverified review claim",
            _ => "authenticated member",
        };
        let checks = if response == "invalid authentication" {
            self.members
                .get(&h.sender)
                .and_then(|member| {
                    crate::passport::checks(
                        &member.p.public_key,
                        crate::passport::MESSAGE,
                        h,
                        &m.signature,
                    )
                    .ok()
                })
                .map(|(ed, pq)| json!({"ed25519":ed,"ml_dsa_65":pq}))
        } else {
            None
        };
        let reference = job
            .as_ref()
            .filter(|_| response == "evidence failed verification")
            .and_then(|j| crate::workflow::solve(&j.task, &j.input).ok());
        let entry = json!({
            "claimed_identity":h.sender,"signature_checks":checks,"actor_before":actor_before,"actor_after":self.db.get(&actor)?,
            "reference":reference,"source_hash":job.as_ref().filter(|j|j.task!="probe").map(|j|hash(&j.input)),
            "actor": actor,
            "target": target,
            "message": m,
            "response": response,
            "attribution": attribution,
            "before": before,
            "after": self.db.get(target)?,
        });
        self.event("network", entry);
        if probe
            && matches!(
                result,
                Err(Invalid(
                    "invalid authentication" | "no verified assignment receipt"
                ))
            )
        {
            let a = self.active.as_mut().unwrap();
            a.jobs.remove(&actor);
            if a.jobs.is_empty() {
                self.advance()?
            }
        }
        if let Ok(next) = &result {
            match next {
                NextStep::Discover(selected) => {
                    if let Some(worker) = selected {
                        let a = self.active.as_ref().unwrap();
                        let task = a.task_order[a.step];
                        let use_ai = a.use_ai;
                        self.schedule(
                            worker,
                            Job {
                                run: a.id.clone(),
                                task: task.into(),
                                action: format!("read:{task}"),
                                recipient: a.workflow.example()?.leader().into(),
                                input: a.workflow.example()?.input(task, &a.evidence),
                            },
                        );
                        if use_ai {
                            let a = self.active.as_mut().unwrap();
                            a.ai_pending = true;
                            a.ai_dispatched = false;
                        }
                    } else {
                        let wait_info = self.active.as_ref().and_then(|a| {
                            (a.wait_secs > 0).then(|| {
                                (
                                    a.id.clone(),
                                    a.task_order[a.step].to_string(),
                                    a.wait_secs,
                                    a.step,
                                )
                            })
                        });
                        if let Some((run_id, missing_cap, secs, preserved_steps)) = wait_info {
                            let dl = Instant::now() + Duration::from_secs(secs);
                            let vacancy = json!({
                                "run": run_id,
                                "missing_capability": missing_cap,
                                "required_permission": format!("read:{missing_cap}"),
                                "deadline_secs": secs,
                                "expires_at": now() + secs,
                                "preserved_steps": preserved_steps,
                                "scope": "private-sandbox-only",
                                "reason": "No attested, authorized, online partner met the trust floor.",
                            });
                            if let Some(a) = self.active.as_mut() {
                                a.jobs.clear();
                                a.waiting_for = Some(missing_cap);
                                a.wait_deadline = Some(dl);
                                a.deadline = dl;
                                a.vacancy = Some(vacancy.clone());
                            }
                            self.event("waiting_for_capability", vacancy);
                        } else {
                            self.finish("halted", json!({"reason":"no eligible partner"}))?
                        }
                    }
                }
                NextStep::Done => self.finish("completed", m.payload.clone())?,
                NextStep::Continue => {
                    self.advance()?;
                    let Some(a) = self.active.as_mut() else {
                        return Ok(json!({"accepted":true}));
                    };
                    if a.use_ai && matches!(a.workflow, Mission::Example(_)) && a.step >= 2 {
                        a.ai_pending = true;
                        a.ai_dispatched = false;
                    }
                }
                NextStep::Retry => {
                    self.event(
                        "recovery",
                        json!({"excluded":actor,"reason":"failed verification"}),
                    );
                    let a = self.active.as_mut().unwrap();
                    a.excluded.insert(actor);
                    if a.excluded.len() >= 2 || h.action == "result" {
                        self.finish("halted", json!({"reason":"no further retry"}))?
                    } else {
                        if matches!(a.workflow, Mission::Observations(_)) {
                            a.chosen.clear();
                            a.jobs.clear();
                            self.advance()?;
                            return Err(Invalid("evidence failed verification"));
                        }
                        let (run_id, step, task_order, excluded) = (
                            a.id.clone(),
                            a.step,
                            a.task_order.clone(),
                            a.excluded.clone(),
                        );
                        let remaining: Vec<&str> = task_order[step..].to_vec();
                        let inputs = self.team_inputs(false)?;
                        let recomposed = crate::team::compose(&inputs, &remaining, &excluded);
                        self.event(
                            "team_recomposed",
                            json!({"run": run_id, "stage": "failure_recovery", "preserved_steps": step, "report": recomposed}),
                        );
                        self.advance()?
                    }
                    return Err(Invalid("evidence failed verification"));
                }
            }
        }
        result.map(|_| json!({"accepted":true}))
    }
    fn check_message(&mut self, actor: &str, m: &Message, job: Option<&Job>) -> Result<NextStep> {
        let h = &m.header;
        let sender = &self
            .members
            .get(&h.sender)
            .ok_or(Invalid("unknown identity"))?
            .p;
        let a = self.active.as_mut().unwrap();
        m.authenticate(&sender.public_key, &a.id)?;
        if actor != h.sender || !sender.available || !sender.permissions.contains(&h.action) {
            return Err(Invalid("permission denied"));
        }
        self.db.consume(actor, &h.nonce)?;
        let job = job.ok_or(Invalid("no assignment"))?;
        if job.action != h.action || job.recipient != h.recipient {
            return Err(Invalid("wrong assignment"));
        }
        if h.action == "review" {
            return Err(Invalid("no verified assignment receipt"));
        }
        if h.action == "discover" {
            let excluded = a.excluded.clone();
            let (selected, reason) = discovery::rank(&self.roster()?, &job.task, &excluded);
            if m.payload != reason {
                self.advance()?;
                return Err(Invalid("stale or invalid discovery"));
            }
            self.event("discovery", reason);
            return Ok(NextStep::Discover(selected));
        }
        let valid = match &a.workflow {
            Mission::Example(w) => w.valid(&job.task, &m.payload),
            Mission::Observations(_) => crate::series::valid(&job.task, &job.input, &m.payload),
        };
        let transition =
            self.db
                .record_with_cap(actor, &format!("{}/{}", a.id, job.task), &job.task, valid)?;
        let next = if !valid {
            NextStep::Retry
        } else if job.task == "result" {
            NextStep::Done
        } else {
            a.evidence[&job.task] = m.payload.clone();
            a.step += 1;
            NextStep::Continue
        };
        self.event("verification", json!(transition));
        Ok(next)
    }
}
enum NextStep {
    Discover(Option<String>),
    Continue,
    Done,
    Retry,
}
fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(15)
}
#[derive(Clone)]
struct Hub {
    pool: Arc<Semaphore>,
    port: u16,
    creation: Arc<Mutex<Rate>>,
    requests: Arc<Mutex<Rate>>,
    sessions: Arc<Mutex<HashMap<String, Arc<Mutex<Session>>>>>,
    key: Arc<Passport>,
    ai_cfg: Option<Arc<crate::reasoning::ProviderConfig>>,
    ai_sem: Arc<Semaphore>,
    ai_global_used: Arc<AtomicU32>,
    ai_ip_budget: Arc<Mutex<IpBudget>>,
}
fn deny(reason: &str) -> (StatusCode, Json<Value>) {
    (StatusCode::FORBIDDEN, Json(json!({"error":reason})))
}
async fn create(State(h): State<Hub>, headers: HeaderMap, Json(options): Json<Empty>) -> Response {
    if !h.creation.lock().unwrap().allow(16, 60) {
        return limited().into_response();
    }
    let ip_key = client_ip_key(&headers);
    let secure = is_https(&headers);
    let idle_secs = configured_idle_secs();
    let mut sessions = h.sessions.lock().unwrap();
    if options.browser
        && options.replace_existing
        && let Some((old_sid, old_admin)) = parse_session_cookie(&headers)
        && let Some(old_arc) = sessions.get(&old_sid)
    {
        let mut old = old_arc.lock().unwrap();
        if ct_eq(&old.admin, &old_admin) {
            old.closed = true;
            old.children.clear();
        }
    }
    sessions.retain(|_, s| !s.lock().unwrap().expired());
    if sessions.len() >= 16 {
        return deny("session capacity reached").into_response();
    }
    let sid = id();
    let admin = id();
    let db = match Ledger::new() {
        Ok(db) => db,
        Err(_) => return deny("storage unavailable").into_response(),
    };
    let session = Session {
        sid: sid.clone(),
        admin: admin.clone(),
        db,
        born: Instant::now(),
        tickets: HashMap::new(),
        open_tickets: HashMap::new(),
        members: BTreeMap::new(),
        log: vec![],
        active: None,
        last: Value::Null,
        archive: BTreeMap::new(),
        key: h.key.clone(),
        budget: 60000,
        browser: options.browser,
        port: h.port,
        pool: h.pool.clone(),
        children: BTreeMap::new(),
        failed: BTreeSet::new(),
        last_control: Instant::now(),
        idle_timeout: Duration::from_secs(idle_secs),
        closed: false,
        rate: Rate::default(),
        heartbeat: BTreeMap::new(),
        launches: 0,
        ai_calls_used: 0,
        ai_in_flight: false,
        ai_ip_key: ip_key,
        ai_ip_budget: h.ai_ip_budget.clone(),
        ai_cfg: h.ai_cfg.clone(),
        ai_global_used: h.ai_global_used.clone(),
    };
    sessions.insert(sid.clone(), Arc::new(Mutex::new(session)));
    let mut resp = Json(json!({
        "session": sid,
        "admin": admin,
        "authority": h.key.public().to_owned(),
        "idle_timeout_secs": idle_secs,
    }))
    .into_response();
    if options.browser {
        resp.headers_mut().append(
            header::SET_COOKIE,
            session_cookie_header(&sid, &admin, idle_secs, secure),
        );
    }
    resp
}

async fn resume(State(h): State<Hub>, headers: HeaderMap) -> Response {
    if !h.requests.lock().unwrap().allow(400, 1) {
        return limited().into_response();
    }
    let secure = is_https(&headers);
    let clear = || {
        let mut resp = (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"no active session"})),
        )
            .into_response();
        resp.headers_mut()
            .append(header::SET_COOKIE, clear_cookie_header(secure));
        resp
    };
    let Some((sid, cookie_admin)) = parse_session_cookie(&headers) else {
        return clear();
    };
    let session = h.sessions.lock().unwrap().get(&sid).cloned();
    let Some(session) = session else {
        return clear();
    };
    let mut s = session.lock().unwrap();
    if s.expired() || !ct_eq(&s.admin, &cookie_admin) {
        return clear();
    }
    s.last_control = Instant::now();
    let idle_secs = s.idle_timeout.as_secs();
    let _ = s.tick();
    // Never return admin bearer secret on cookie-based resume; cookie stays HttpOnly.
    let mut resp = Json(json!({
        "session": s.sid,
        "authority": h.key.public().to_owned(),
        "resumed": true,
        "idle_timeout_secs": idle_secs,
        "server_time": now(),
    }))
    .into_response();
    resp.headers_mut().append(
        header::SET_COOKIE,
        session_cookie_header(&sid, &cookie_admin, idle_secs, secure),
    );
    resp
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {
    #[serde(default)]
    browser: bool,
    #[serde(default)]
    replace_existing: bool,
}
fn limited() -> (StatusCode, Json<Value>) {
    (
        StatusCode::TOO_MANY_REQUESTS,
        Json(json!({"error":"Request limit reached. Retry shortly."})),
    )
}

impl Session {
    fn check_ai_preconditions(&self, demo_token: Option<&str>) -> Option<String> {
        let cfg = match self.ai_cfg.as_deref() {
            Some(c) => c,
            None => return Some("No AI provider key configured on server".into()),
        };
        if !cfg.ai_active() {
            return Some("Hosted AI is disabled on this server".into());
        }
        if !cfg.verify_demo_token(demo_token) {
            return Some("Demo authorization token required on this server".into());
        }
        if self.ai_in_flight {
            return Some("Another AI request is already active in this session".into());
        }
        if self.ai_calls_used >= cfg.budget_per_session {
            return Some(format!(
                "Session AI budget reached ({}/{} calls)",
                self.ai_calls_used, cfg.budget_per_session
            ));
        }
        let ip_used = self.ai_ip_budget.lock().unwrap().used(&self.ai_ip_key);
        if ip_used >= cfg.budget_per_ip {
            return Some(format!(
                "IP hourly AI limit reached ({ip_used}/{} calls)",
                cfg.budget_per_ip
            ));
        }
        let global_used = self.ai_global_used.load(Ordering::Relaxed);
        if global_used >= cfg.global_budget {
            return Some(format!(
                "Global AI demo quota reached ({global_used}/{} calls)",
                cfg.global_budget
            ));
        }
        None
    }

    fn reserve_ai_call(
        &mut self,
        cfg: &crate::reasoning::ProviderConfig,
    ) -> std::result::Result<(), String> {
        if self.ai_in_flight {
            return Err("Another AI request is already active in this session".into());
        }
        if self.ai_calls_used >= cfg.budget_per_session {
            return Err(format!(
                "Session AI budget reached ({}/{} calls)",
                self.ai_calls_used, cfg.budget_per_session
            ));
        }
        {
            let mut ip_map = self.ai_ip_budget.lock().unwrap();
            if !ip_map.try_reserve(&self.ai_ip_key, cfg.budget_per_ip) {
                return Err(format!(
                    "IP hourly AI limit reached ({} calls)",
                    cfg.budget_per_ip
                ));
            }
        }
        if !reserve_call(&self.ai_global_used, cfg.global_budget) {
            return Err(format!(
                "Global AI demo quota reached ({} calls)",
                cfg.global_budget
            ));
        }
        self.ai_calls_used += 1;
        self.ai_in_flight = true;
        Ok(())
    }
}

async fn route(
    State(h): State<Hub>,
    Path((sid, op)): Path<(String, String)>,
    headers: HeaderMap,
    Json(crate::wire::Unique(data)): Json<crate::wire::Unique>,
) -> Response {
    if !h.requests.lock().unwrap().allow(400, 1) {
        return limited().into_response();
    }
    let bearer = headers
        .get("authorization")
        .and_then(|s| s.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(String::from);
    let cookie = (op == "control")
        .then(|| parse_session_cookie(&headers))
        .flatten();
    if bearer.is_none() && cookie.is_none() {
        return deny("unauthorized").into_response();
    }
    let secure = is_https(&headers);
    let is_close = op == "control" && data["op"] == "close";
    let compose_ai =
        op == "control" && data["op"] == "compose" && data["use_ai"].as_bool() == Some(true);
    let Some(session) = h.sessions.lock().unwrap().get(&sid).cloned() else {
        return deny("unauthorized").into_response();
    };
    let control_auth = |s: &Session| -> bool {
        if let Some(t) = bearer.as_deref()
            && ct_eq(t, &s.admin)
        {
            return true;
        }
        if let Some((csid, cadmin)) = cookie.as_ref()
            && csid == &s.sid
            && ct_eq(cadmin, &s.admin)
        {
            return true;
        }
        false
    };
    if compose_ai {
        let (prompt, wait_secs, cfg_opt, pre_fallback) = {
            let mut s = session.lock().unwrap();
            if s.expired() {
                return deny("session expired").into_response();
            }
            if !control_auth(&s) {
                return deny("unauthorized").into_response();
            }
            if !s.rate.allow(80, 1) {
                return limited().into_response();
            }
            s.last_control = Instant::now();
            s.budget -= 1;
            if s.tick().is_err() {
                return deny("storage failure").into_response();
            }
            let prompt = match data["prompt"]
                .as_str()
                .map(str::trim)
                .filter(|t| t.len() >= 3 && t.len() <= 400 && !t.chars().any(char::is_control))
            {
                Some(p) => p.to_string(),
                None => return deny("Enter a task between 3 and 400 characters.").into_response(),
            };
            let wait_secs = data["wait_secs"].as_u64().unwrap_or(0).min(120);
            let demo_token = data["demo_token"].as_str().map(String::from);
            if s.active.is_some() || s.archive.len() >= 24 {
                return deny("busy or run limit reached").into_response();
            }
            let pre_fb = s.check_ai_preconditions(demo_token.as_deref());
            if pre_fb.is_none()
                && let Some(cfg) = h.ai_cfg.clone()
                && let Err(r) = s.reserve_ai_call(&cfg)
            {
                (prompt, wait_secs, Some(cfg), Some(r))
            } else {
                (prompt, wait_secs, h.ai_cfg.clone(), pre_fb)
            }
        };

        let ai_attempt = if let (None, Some(cfg)) = (&pre_fallback, cfg_opt.clone()) {
            let permit = h.ai_sem.clone().try_acquire_owned();
            match permit {
                Ok(_permit) => {
                    let res = cfg.classify_and_plan(&prompt).await;
                    let mut s = session.lock().unwrap();
                    s.ai_in_flight = false;
                    match res {
                        Ok(o) => Ok(o),
                        Err(Invalid(msg)) => {
                            s.event(
                                "ai_error",
                                json!({"actor":"coordinator","stage":"coordinator-classify-plan","provider":cfg.provider_name,"model":cfg.model,"reason":msg}),
                            );
                            Err(msg.to_string())
                        }
                        Err(_) => {
                            s.event(
                                "ai_error",
                                json!({"actor":"coordinator","stage":"coordinator-classify-plan","provider":cfg.provider_name,"model":cfg.model,"reason":"AI classification failed"}),
                            );
                            Err("AI classification failed".into())
                        }
                    }
                }
                Err(_) => {
                    let mut s = session.lock().unwrap();
                    s.ai_in_flight = false;
                    Err("AI concurrency limit reached; retry shortly".into())
                }
            }
        } else {
            Err(pre_fallback.unwrap_or_else(|| "AI provider unavailable".into()))
        };

        let mut s = session.lock().unwrap();
        match ai_attempt {
            Ok(out) => {
                let cls = out.value;
                if !cls.supported {
                    s.event("ai_call", json!(out.meta));
                    s.event(
                        "command_rejected",
                        json!({"prompt": prompt, "mode": "live-ai", "reason": cls.reject_reason}),
                    );
                    return Json(json!({
                        "supported": false,
                        "reasoning": "live-ai",
                        "classification": cls,
                    }))
                    .into_response();
                }
                let domain = if cls.domain == "finance" {
                    crate::workflow::Domain::Finance
                } else {
                    crate::workflow::Domain::Education
                };
                let workflow = Workflow {
                    domain,
                    case: cls.case.clone(),
                };
                let leader = workflow.leader();
                if !s.members.get(leader).is_some_and(|m| m.p.available) {
                    return deny("required worker offline").into_response();
                }
                let enforced_order = match domain {
                    crate::workflow::Domain::Finance => {
                        if cls.first_task == "receipt" {
                            ["receipt", "po"]
                        } else {
                            ["po", "receipt"]
                        }
                    }
                    crate::workflow::Domain::Education => ["assessment", "curriculum"],
                };
                let note = if domain == crate::workflow::Domain::Education
                    && cls.first_task == "curriculum"
                {
                    "Model requested curriculum first; server enforced assessment-first prerequisite."
                } else {
                    ""
                };
                let mut meta_struct = out.meta;
                meta_struct.actor = leader.into();
                meta_struct.verified_summary = format!(
                    "Classified {} / {} · Plan order: {} (requested first: {}).{}",
                    cls.domain,
                    cls.case,
                    enforced_order.join(" → "),
                    cls.first_task,
                    if note.is_empty() {
                        String::new()
                    } else {
                        format!(" {note}")
                    }
                );
                let mut meta = json!(meta_struct);
                meta["enforced_order"] = json!(enforced_order);
                meta["requested_first_task"] = json!(cls.first_task);
                let mut started = match s.start(workflow, None, true, wait_secs) {
                    Ok(v) => v,
                    Err(Invalid(m)) => return deny(m).into_response(),
                    Err(_) => return deny("internal error").into_response(),
                };
                s.event("ai_call", meta);
                if let Some(a) = s.active.as_mut() {
                    a.task_order = enforced_order.to_vec();
                    a.ai_plan = Some(json!({
                        "requested_first_task": cls.first_task,
                        "enforced_order": enforced_order,
                        "required_capabilities": cls.required_capabilities,
                        "rationale": cls.rationale,
                        "note": note,
                    }));
                    a.ai_pending = false;
                    a.ai_dispatched = false;
                    a.deadline = deadline();
                }
                let _ = s.advance();
                started["supported"] = json!(true);
                started["classification"] = json!(cls);
                return Json(started).into_response();
            }
            Err(reason) => {
                // Automatic safe fallback to deterministic offline classifier/planner.
                s.event(
                    "ai_fallback",
                    json!({"actor":"coordinator","stage":"coordinator-classify-plan","reason":reason,"fallback_mode":"offline"}),
                );
                let cls = match crate::reasoning::classify_offline(&prompt) {
                    Ok(c) => c,
                    Err(Invalid(m)) => return deny(m).into_response(),
                    Err(_) => return deny("classification failed").into_response(),
                };
                if !cls.supported {
                    s.event(
                        "command_rejected",
                        json!({"prompt": prompt, "mode": "offline-fallback", "fallback_reason": reason, "reason": cls.reject_reason}),
                    );
                    return Json(json!({
                        "supported": false,
                        "reasoning": "offline-fallback",
                        "fallback_reason": reason,
                        "classification": cls,
                    }))
                    .into_response();
                }
                let domain = if cls.domain == "finance" {
                    crate::workflow::Domain::Finance
                } else {
                    crate::workflow::Domain::Education
                };
                let workflow = Workflow {
                    domain,
                    case: cls.case.clone(),
                };
                let mut started = match s.start(workflow, None, false, wait_secs) {
                    Ok(v) => v,
                    Err(Invalid(m)) => return deny(m).into_response(),
                    Err(_) => return deny("internal error").into_response(),
                };
                if let Some(a) = s.active.as_mut() {
                    a.fallback_reason = Some(reason.clone());
                }
                started["supported"] = json!(true);
                started["reasoning"] = json!("offline-fallback");
                started["fallback_reason"] = json!(reason);
                started["classification"] = json!(cls);
                return Json(started).into_response();
            }
        }
    }
    let mut s = session.lock().unwrap();
    if s.expired() {
        return deny("session expired").into_response();
    }
    let authorized = match op.as_str() {
        "control" => control_auth(&s),
        "enroll" => bearer
            .as_deref()
            .is_some_and(|t| s.tickets.contains_key(t) || s.open_tickets.contains_key(t)),
        "message" => bearer
            .as_deref()
            .is_some_and(|t| s.members.values().any(|m| ct_eq(&m.token, t))),
        _ => false,
    };
    if !authorized {
        return deny("unauthorized").into_response();
    }
    if !s.rate.allow(80, 1) {
        return limited().into_response();
    }
    if op == "control" {
        s.last_control = Instant::now()
    }
    s.budget -= 1;
    if s.tick().is_err() {
        return deny("storage failure").into_response();
    }
    let bad = || deny("invalid request");
    let token_str = bearer.as_deref().unwrap_or("");
    let outcome = match op.as_str() {
        "control" => match serde_json::from_value(data) {
            Ok(ctrl) => s.control(ctrl),
            Err(_) => return bad().into_response(),
        },
        "enroll" => match serde_json::from_value(data) {
            Ok(msg) => s.enroll(token_str, msg),
            Err(_) => return bad().into_response(),
        },
        _ => {
            let msg: Message = match serde_json::from_value(data) {
                Ok(m) => m,
                Err(_) => return bad().into_response(),
            };
            if s.log.len() >= 2048 && msg.header.action != "disconnect" {
                return deny("event limit reached").into_response();
            }
            s.message(token_str, msg)
        }
    };
    let pending_ai = s.take_pending_ai();
    drop(s);
    if let (Some(task), Some(cfg)) = (pending_ai, h.ai_cfg.clone()) {
        spawn_ai_step(
            session.clone(),
            cfg,
            h.ai_sem.clone(),
            h.ai_global_used.clone(),
            task,
        );
    }
    let mut resp = match outcome {
        Ok(v) => Json(v).into_response(),
        Err(Invalid(msg)) => deny(msg).into_response(),
        Err(_) => deny("internal error").into_response(),
    };
    if is_close {
        resp.headers_mut()
            .append(header::SET_COOKIE, clear_cookie_header(secure));
    }
    resp
}

enum PendingAi {
    Observations {
        run_id: String,
        task: crate::series::Series,
        registry: Value,
    },
    Plan {
        run_id: String,
        workflow: Workflow,
        leader: String,
    },
    Specialist {
        run_id: String,
        actor: String,
        task: String,
        input: Value,
    },
    Synthesis {
        run_id: String,
        leader: String,
        workflow: Workflow,
        evidence: Value,
        input: Value,
    },
}

impl Session {
    fn take_pending_ai(&mut self) -> Option<PendingAi> {
        let a = self.active.as_mut()?;
        if let Mission::Observations(task) = &a.workflow {
            if !a.ai_pending || a.ai_dispatched {
                return None;
            }
            a.ai_dispatched = true;
            let registry=self.members.values().map(|m|json!({"id":m.p.id,"online":m.p.available,"verified":m.p.verified_capabilities,"grants":m.p.permissions})).collect();
            return Some(PendingAi::Observations {
                run_id: a.id.clone(),
                task: task.clone(),
                registry: Value::Array(registry),
            });
        }
        if !a.use_ai || !a.ai_pending || a.ai_dispatched {
            return None;
        }
        // Only spawn once per pending gate.
        if a.jobs.is_empty() && a.ai_plan.is_none() && a.step == 0 {
            a.ai_dispatched = true;
            return Some(PendingAi::Plan {
                run_id: a.id.clone(),
                workflow: a.workflow.example().ok()?.clone(),
                leader: a.workflow.example().ok()?.leader().into(),
            });
        }
        let (actor, job) = {
            let (k, v) = a.jobs.iter().next()?;
            (k.clone(), v.clone())
        };
        if job.action.starts_with("read:") {
            a.ai_dispatched = true;
            return Some(PendingAi::Specialist {
                run_id: a.id.clone(),
                actor,
                task: job.task,
                input: job.input,
            });
        }
        if job.action == "result" && a.ai_synthesis.is_none() {
            a.ai_dispatched = true;
            return Some(PendingAi::Synthesis {
                run_id: a.id.clone(),
                leader: actor,
                workflow: a.workflow.example().ok()?.clone(),
                evidence: a.evidence.clone(),
                input: job.input,
            });
        }
        None
    }
}

fn reserve_call(used: &AtomicU32, limit: u32) -> bool {
    let mut n = used.load(Ordering::Relaxed);
    while n < limit {
        match used.compare_exchange_weak(n, n + 1, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return true,
            Err(actual) => n = actual,
        }
    }
    false
}

fn spawn_ai_step(
    session: Arc<Mutex<Session>>,
    cfg: Arc<crate::reasoning::ProviderConfig>,
    sem: Arc<Semaphore>,
    _global_used: Arc<AtomicU32>,
    task: PendingAi,
) {
    tokio::spawn(async move {
        let Ok(_permit) = sem.try_acquire_owned() else {
            let mut s = session.lock().unwrap();
            let reason = "AI concurrency limit reached; switched to offline deterministic planner";
            match task {
                PendingAi::Observations { .. } => fallback_observations(&mut s, &cfg, reason),
                PendingAi::Plan {
                    workflow, leader, ..
                } => fallback_plan(&mut s, &leader, &workflow, &cfg, reason),
                PendingAi::Specialist { actor, task, .. } => {
                    fallback_midrun(&mut s, &actor, &format!("specialist-{task}"), &cfg, reason)
                }
                PendingAi::Synthesis { leader, .. } => {
                    fallback_midrun(&mut s, &leader, "coordinator-synthesis", &cfg, reason)
                }
            }
            return;
        };
        match task {
            PendingAi::Observations {
                run_id,
                task,
                registry,
            } => {
                {
                    let mut s = session.lock().unwrap();
                    if s.expired()
                        || s.active.as_ref().is_none_or(|a| {
                            a.id != run_id || !a.ai_pending || Instant::now() > a.deadline
                        })
                    {
                        return;
                    }
                    if let Err(reason) = s.reserve_ai_call(&cfg) {
                        fallback_observations(&mut s, &cfg, &reason);
                        return;
                    }
                }
                let response = cfg.observation_plan(&task, &registry).await;
                let mut s = session.lock().unwrap();
                s.ai_in_flight = false;
                if s.expired()
                    || s.tick().is_err()
                    || s.active
                        .as_ref()
                        .is_none_or(|a| a.id != run_id || !a.ai_pending)
                {
                    return;
                }
                match response {
                    Ok(crate::reasoning::ObservationPlanResult::Planned { steps, meta }) => {
                        let a = s.active.as_mut().unwrap();
                        a.ai_pending = false;
                        a.use_ai = true;
                        a.ai_plan = Some(json!(steps));
                        a.ai_provider = Some(meta.provider.clone());
                        a.ai_model = Some(meta.model.clone());
                        if let Mission::Observations(w) = &mut a.workflow {
                            w.steps = steps;
                        }
                        s.event("ai_call", json!(meta));
                        if let Err(e) = s.dispatch_observations() {
                            let msg = match e {
                                Invalid(m) => m,
                                _ => "dispatch failed",
                            };
                            fallback_observations(&mut s, &cfg, msg);
                        }
                    }
                    Ok(crate::reasoning::ObservationPlanResult::Abstained { reason, meta }) => {
                        if let Some(a) = s.active.as_mut() {
                            a.ai_pending = false;
                            a.use_ai = true;
                            a.ai_provider = Some(meta.provider.clone());
                            a.ai_model = Some(meta.model.clone());
                        }
                        s.event("ai_call", json!(meta));
                        let _ = s.finish(
                            "halted",
                            json!({"reason": reason, "needs_clarification": true}),
                        );
                    }
                    Err(e) => {
                        let reason = match e {
                            Invalid(msg) => msg,
                            _ => "AI provider failure",
                        };
                        fallback_observations(&mut s, &cfg, reason);
                    }
                }
            }
            PendingAi::Plan {
                run_id,
                workflow,
                leader,
            } => {
                // Guard against duplicate spawn and reserve budget atomically.
                {
                    let mut s = session.lock().unwrap();
                    if s.active
                        .as_ref()
                        .is_none_or(|a| a.id != run_id || !a.ai_pending || a.ai_plan.is_some())
                    {
                        return;
                    }
                    if let Err(reason) = s.reserve_ai_call(&cfg) {
                        fallback_plan(&mut s, &leader, &workflow, &cfg, &reason);
                        return;
                    }
                }
                let allowed = workflow.tasks();
                let domain_name = match workflow.domain {
                    crate::workflow::Domain::Education => "education",
                    crate::workflow::Domain::Finance => "finance",
                };
                let ctx = format!(
                    "case={} leader={leader} (Note: curriculum depends on verified assessment gaps)",
                    workflow.case
                );
                let res = cfg
                    .coordinate_plan(&leader, domain_name, &allowed, &ctx)
                    .await;
                let mut s = session.lock().unwrap();
                s.ai_in_flight = false;
                if s.active.as_ref().is_none_or(|a| a.id != run_id) {
                    return;
                }
                match res {
                    Ok(out) => {
                        let first = out.value.first_task.clone();
                        let enforced_order = match workflow.domain {
                            crate::workflow::Domain::Finance => {
                                if first == "receipt" {
                                    ["receipt", "po"]
                                } else {
                                    ["po", "receipt"]
                                }
                            }
                            // Education curriculum strictly requires verified assessment gaps first.
                            crate::workflow::Domain::Education => ["assessment", "curriculum"],
                        };
                        let note = if workflow.domain == crate::workflow::Domain::Education
                            && first == "curriculum"
                        {
                            "Model requested curriculum first; server enforced assessment-first prerequisite."
                        } else {
                            ""
                        };
                        let plan_json = json!({
                            "requested_first_task": first,
                            "enforced_order": enforced_order,
                            "required_capabilities": out.value.required_capabilities,
                            "rationale": out.value.rationale,
                            "note": note,
                        });
                        let mut meta_struct = out.meta;
                        meta_struct.verified_summary = format!(
                            "Plan order: {} (requested first: {}).{}",
                            enforced_order.join(" → "),
                            first,
                            if note.is_empty() {
                                String::new()
                            } else {
                                format!(" {note}")
                            }
                        );
                        let mut meta = json!(meta_struct);
                        meta["enforced_order"] = json!(enforced_order);
                        meta["requested_first_task"] = json!(first);
                        s.event("ai_call", meta);
                        if let Some(a) = s.active.as_mut() {
                            a.task_order = enforced_order.to_vec();
                            a.ai_plan = Some(plan_json);
                            a.ai_pending = false;
                            a.ai_dispatched = false;
                            a.deadline = deadline();
                        }
                        if let Some((run_id, graph)) = s.active.as_ref().map(|a| {
                            (
                                a.id.clone(),
                                crate::team::build_dependency_graph(&workflow, &enforced_order),
                            )
                        }) {
                            s.event(
                                "team_plan",
                                json!({"run": run_id, "dependency_graph": graph, "source": "ai-plan-validated"}),
                            );
                        }
                        let _ = s.advance();
                    }
                    Err(e) => {
                        let reason = match e {
                            Invalid(msg) => msg,
                            _ => "AI provider failure",
                        };
                        fallback_plan(&mut s, &leader, &workflow, &cfg, reason);
                    }
                }
            }
            PendingAi::Specialist {
                run_id,
                actor,
                task,
                input,
            } => {
                // Skip if already resolved or cancelled; reserve budget atomically.
                {
                    let mut s = session.lock().unwrap();
                    if s.active
                        .as_ref()
                        .is_none_or(|a| a.id != run_id || !a.ai_pending)
                    {
                        return;
                    }
                    if let Err(reason) = s.reserve_ai_call(&cfg) {
                        fallback_midrun(
                            &mut s,
                            &actor,
                            &format!("specialist-{task}"),
                            &cfg,
                            &reason,
                        );
                        return;
                    }
                }
                let result: Result<(crate::reasoning::AiCallMeta, bool, Value)> = match task
                    .as_str()
                {
                    "assessment" => cfg
                        .analyze_assessment(&actor, &input["rubric"], &input["answers"])
                        .await
                        .and_then(|mut out| {
                            let expected = crate::workflow::solve("assessment", &input)?;
                            let exp_score = expected["score"].as_u64().unwrap_or(99);
                            let exp_total = expected["total"].as_u64().unwrap_or(99);
                            let exp_gaps: Vec<String> = expected["gaps"]
                                .as_array()
                                .map(|arr| {
                                    arr.iter()
                                        .filter_map(|g| g["question"].as_str().map(String::from))
                                        .collect()
                                })
                                .unwrap_or_default();
                            let ok = out.value.score == exp_score
                                && out.value.total == exp_total
                                && out.value.gap_questions == exp_gaps;
                            out.meta.verified_summary = if ok {
                                format!(
                                    "Verified assessment: {}/{} correct; gaps: {}.",
                                    exp_score,
                                    exp_total,
                                    if exp_gaps.is_empty() {
                                        "none".into()
                                    } else {
                                        exp_gaps.join(", ")
                                    }
                                )
                            } else {
                                format!(
                                    "Rejected assessment: model returned {}/{}; expected {}/{}.",
                                    out.value.score, out.value.total, exp_score, exp_total
                                )
                            };
                            Ok((out.meta, ok, json!(out.value)))
                        }),
                    "curriculum" => cfg
                        .select_curriculum(&actor, &input["catalog"], &input["assessment"]["gaps"])
                        .await
                        .and_then(|mut out| {
                            let expected = crate::workflow::solve("curriculum", &input)?;
                            let exp_ids: Vec<String> = expected
                                .as_array()
                                .map(|arr| {
                                    arr.iter()
                                        .filter_map(|s| s["resource"].as_str().map(String::from))
                                        .collect()
                                })
                                .unwrap_or_default();
                            let ok = out.value.resource_ids == exp_ids;
                            out.meta.verified_summary = if ok {
                                format!(
                                    "Verified approved resources: {}.",
                                    if exp_ids.is_empty() {
                                        "none".into()
                                    } else {
                                        exp_ids.join(", ")
                                    }
                                )
                            } else {
                                format!(
                                    "Rejected resources: model cited [{}]; expected [{}].",
                                    out.value.resource_ids.join(", "),
                                    exp_ids.join(", ")
                                )
                            };
                            Ok((out.meta, ok, json!(out.value)))
                        }),
                    "po" => cfg.extract_po(&actor, &input).await.map(|mut out| {
                        let exp_order = input["order"].as_str().unwrap_or("");
                        let exp_units = input["units"].as_u64().unwrap_or(u64::MAX);
                        let exp_price = input["price_cents"].as_u64().unwrap_or(u64::MAX);
                        let fields_ok = out.value.order == exp_order
                            && out.value.units == exp_units
                            && out.value.price_cents == exp_price;
                        let prose_warn = crate::reasoning::check_po_prose_contradiction(
                            out.value.units,
                            out.value.price_cents,
                            &out.value.rationale,
                        );
                        if let Some(w) = prose_warn {
                            out.meta.prose_warning = Some(w.into());
                        }
                        let ok = fields_ok && prose_warn.is_none();
                        out.meta.verified_summary = if !fields_ok {
                            format!(
                                "Rejected PO fields: model returned {} ({} × {}¢).",
                                out.value.order, out.value.units, out.value.price_cents
                            )
                        } else if let Some(w) = prose_warn {
                            format!(
                                "Structured PO matched ({}: {} units at ${:.2}/unit), but rejected: {}",
                                exp_order,
                                exp_units,
                                (exp_price as f64) / 100.0,
                                w
                            )
                        } else {
                            format!(
                                "Verified PO {}: {} units at ${:.2}/unit ({} cents each; total ${:.2}).",
                                exp_order,
                                exp_units,
                                (exp_price as f64) / 100.0,
                                exp_price,
                                (exp_units.saturating_mul(exp_price) as f64) / 100.0
                            )
                        };
                        (out.meta, ok, json!(out.value))
                    }),
                    "receipt" => cfg.extract_receipt(&actor, &input).await.map(|mut out| {
                        let exp_order = input["order"].as_str().unwrap_or("");
                        let exp_units = input["units"].as_u64().unwrap_or(u64::MAX);
                        let ok =
                            out.value.order == exp_order && out.value.delivered_units == exp_units;
                        out.meta.verified_summary = if ok {
                            format!(
                                "Verified receipt {}: {} units delivered.",
                                exp_order, exp_units
                            )
                        } else {
                            format!(
                                "Rejected receipt fields: model returned {} ({} units).",
                                out.value.order, out.value.delivered_units
                            )
                        };
                        (out.meta, ok, json!(out.value))
                    }),
                    _ => Err(Invalid("unsupported AI specialist task")),
                };
                let mut s = session.lock().unwrap();
                s.ai_in_flight = false;
                if s.active.as_ref().is_none_or(|a| a.id != run_id) {
                    return;
                }
                match result {
                    Ok((mut meta, ok, payload)) => {
                        meta.verified = ok;
                        let mut ev = json!(meta);
                        ev["output"] = payload;
                        s.event("ai_call", ev);
                        if ok {
                            if let Some(a) = s.active.as_mut() {
                                a.ai_pending = false;
                                a.ai_dispatched = false;
                                a.deadline = deadline();
                            }
                        } else {
                            s.event(
                                "ai_error",
                                json!({"actor":actor,"stage":meta.stage,"reason":"Model output failed independent verification against source evidence."}),
                            );
                            let _ = s.finish(
                                "halted",
                                json!({"reason":"AI specialist output rejected by independent verifier. Retry in Offline deterministic mode."}),
                            );
                        }
                    }
                    Err(e) => {
                        let reason = match e {
                            Invalid(msg) => msg,
                            _ => "AI provider failure",
                        };
                        fallback_midrun(
                            &mut s,
                            &actor,
                            &format!("specialist-{task}"),
                            &cfg,
                            reason,
                        );
                    }
                }
            }
            PendingAi::Synthesis {
                run_id,
                leader,
                workflow,
                evidence,
                input,
            } => {
                {
                    let mut s = session.lock().unwrap();
                    if s.active
                        .as_ref()
                        .is_none_or(|a| a.id != run_id || !a.ai_pending || a.ai_synthesis.is_some())
                    {
                        return;
                    }
                    if let Err(reason) = s.reserve_ai_call(&cfg) {
                        fallback_midrun(&mut s, &leader, "coordinator-synthesis", &cfg, &reason);
                        return;
                    }
                }
                let res: Result<(crate::reasoning::AiCallMeta, bool, Value)> = match workflow.domain
                {
                    crate::workflow::Domain::Education => cfg
                        .synthesize_education(
                            &leader,
                            &evidence["assessment"],
                            &evidence["curriculum"],
                        )
                        .await
                        .map(|mut out| {
                            let valid_gaps: Vec<&str> = evidence["assessment"]["gaps"]
                                .as_array()
                                .map(|arr| {
                                    arr.iter().filter_map(|g| g["question"].as_str()).collect()
                                })
                                .unwrap_or_default();
                            let ok = if valid_gaps.is_empty() {
                                out.value.priority_gap == "none"
                            } else {
                                valid_gaps.contains(&out.value.priority_gap.as_str())
                            };
                            out.meta.verified_summary = if ok {
                                format!(
                                    "Verified priority gap: {} (from validated assessment gaps: {}).",
                                    out.value.priority_gap,
                                    if valid_gaps.is_empty() {
                                        "none".into()
                                    } else {
                                        valid_gaps.join(", ")
                                    }
                                )
                            } else {
                                format!(
                                    "Rejected priority gap: '{}' is not in verified gaps.",
                                    out.value.priority_gap
                                )
                            };
                            (out.meta, ok, json!(out.value))
                        }),
                    crate::workflow::Domain::Finance => cfg
                        .synthesize_finance(
                            &leader,
                            &input["invoice"],
                            &evidence["po"],
                            &evidence["receipt"],
                        )
                        .await
                        .and_then(|mut out| {
                            let expected = crate::workflow::solve("result", &input)?;
                            let exp_dec = expected["decision"].as_str().unwrap_or("");
                            let exp_disc = expected["discrepancy_cents"].as_i64();
                            let ok = out.value.decision == exp_dec
                                && out.value.discrepancy_cents == exp_disc;
                            out.meta.verified_summary = if ok {
                                match exp_disc {
                                    Some(c) => format!(
                                        "Verified reconciliation: {exp_dec}, discrepancy ${:.2} ({c} cents).",
                                        (c as f64) / 100.0
                                    ),
                                    None => format!(
                                        "Verified reconciliation: {exp_dec}, no supported discrepancy amount."
                                    ),
                                }
                            } else {
                                format!(
                                    "Rejected synthesis: model returned {} ({:?}); expected {} ({:?}).",
                                    out.value.decision, out.value.discrepancy_cents, exp_dec, exp_disc
                                )
                            };
                            Ok((out.meta, ok, json!(out.value)))
                        }),
                };
                let mut s = session.lock().unwrap();
                s.ai_in_flight = false;
                if s.active.as_ref().is_none_or(|a| a.id != run_id) {
                    return;
                }
                match res {
                    Ok((mut meta, ok, payload)) => {
                        meta.verified = ok;
                        let mut ev = json!(meta);
                        ev["output"] = payload.clone();
                        s.event("ai_call", ev);
                        if ok {
                            if let Some(a) = s.active.as_mut() {
                                a.ai_synthesis = Some(payload);
                                a.ai_pending = false;
                                a.ai_dispatched = false;
                                a.deadline = deadline();
                            }
                        } else {
                            s.event(
                                "ai_error",
                                json!({"actor":leader,"stage":"coordinator-synthesis","reason":"Model synthesis contradicted verified evidence."}),
                            );
                            let _ = s.finish(
                                "halted",
                                json!({"reason":"AI synthesis rejected by independent verifier. Retry in Offline deterministic mode."}),
                            );
                        }
                    }
                    Err(e) => {
                        let reason = match e {
                            Invalid(msg) => msg,
                            _ => "AI provider failure",
                        };
                        fallback_midrun(&mut s, &leader, "coordinator-synthesis", &cfg, reason);
                    }
                }
            }
        }
    });
}

fn fallback_observations(s: &mut Session, cfg: &crate::reasoning::ProviderConfig, reason: &str) {
    s.event(
        "ai_error",
        json!({"actor":"coordinator","stage":"observation-plan","provider":cfg.provider_name,"model":cfg.model,"reason":reason}),
    );
    s.event(
        "ai_fallback",
        json!({"actor":"coordinator","stage":"observation-plan","provider":cfg.provider_name,"model":cfg.model,"reason":reason,"fallback_mode":"offline"}),
    );
    let supported = {
        let Some(a) = s.active.as_mut() else {
            return;
        };
        a.ai_pending = false;
        a.ai_dispatched = false;
        a.use_ai = false;
        a.fallback_reason = Some(reason.to_string());
        a.deadline = deadline();
        matches!(&a.workflow, Mission::Observations(w) if !w.steps.is_empty())
    };
    if supported {
        // Mirror offline start_observations: fuse unique+count into distinct-count when an eligible specialist is online.
        let fused_opt = s.active.as_ref().and_then(|a| {
            let Mission::Observations(w) = &a.workflow else {
                return None;
            };
            let fused = w.fused()?;
            s.probe_target(&fused[0].capability, false).ok()?;
            Some(fused)
        });
        if let (Some(fused), Some(a)) = (fused_opt, s.active.as_mut())
            && let Mission::Observations(w) = &mut a.workflow
        {
            w.steps = fused;
        }
        if let Err(e) = s.dispatch_observations() {
            let msg = match e {
                Invalid(m) => m,
                _ => "observation dispatch failed",
            };
            let _ = s.finish("halted", json!({"reason": msg}));
        }
    } else {
        let _ = s.finish(
            "halted",
            json!({"reason":"Human review required. Please clarify using supported operations: sort, deduplicate, count, distinct count, sum, min, or max. No reputation awarded.","needs_clarification":true}),
        );
    }
}

fn fallback_plan(
    s: &mut Session,
    leader: &str,
    workflow: &Workflow,
    cfg: &crate::reasoning::ProviderConfig,
    reason: &str,
) {
    s.event(
        "ai_error",
        json!({"actor":leader,"stage":"coordinator-plan","provider":cfg.provider_name,"model":cfg.model,"reason":reason}),
    );
    s.event(
        "ai_fallback",
        json!({"actor":leader,"stage":"coordinator-plan","provider":cfg.provider_name,"model":cfg.model,"reason":reason,"fallback_mode":"offline"}),
    );
    let order = workflow.tasks();
    let run_id = {
        let Some(a) = s.active.as_mut() else {
            return;
        };
        a.use_ai = false;
        a.ai_pending = false;
        a.ai_dispatched = false;
        a.task_order = order.to_vec();
        a.fallback_reason = Some(reason.to_string());
        a.deadline = deadline();
        a.id.clone()
    };
    let graph = crate::team::build_dependency_graph(workflow, &order);
    if let Ok(team_inputs) = s.team_inputs(false) {
        let report = crate::team::compose(&team_inputs, &order, &BTreeSet::new());
        s.event(
            "team_plan",
            json!({"run": run_id, "dependency_graph": graph, "source": "offline-fallback"}),
        );
        s.event(
            "team_composed",
            json!({"run": run_id, "stage": "initial", "report": report}),
        );
    }
    let _ = s.advance();
}

fn fallback_midrun(
    s: &mut Session,
    actor: &str,
    stage: &str,
    cfg: &crate::reasoning::ProviderConfig,
    reason: &str,
) {
    s.event(
        "ai_error",
        json!({"actor":actor,"stage":stage,"provider":cfg.provider_name,"model":cfg.model,"reason":reason}),
    );
    s.event(
        "ai_fallback",
        json!({"actor":actor,"stage":stage,"provider":cfg.provider_name,"model":cfg.model,"reason":reason,"fallback_mode":"offline"}),
    );
    if let Some(a) = s.active.as_mut() {
        a.use_ai = false;
        a.ai_pending = false;
        a.ai_dispatched = false;
        a.fallback_reason = Some(reason.to_string());
        a.deadline = deadline();
    }
}
async fn limit(req: axum::extract::Request, next: Next) -> Response {
    let mut r = tokio::time::timeout(Duration::from_secs(16), next.run(req))
        .await
        .unwrap_or_else(|_| StatusCode::REQUEST_TIMEOUT.into_response());
    r.headers_mut()
        .insert("cache-control", "no-store".parse().unwrap());
    r
}
pub fn router(key: Arc<Passport>, port: u16) -> Router {
    let ai_cfg = crate::reasoning::ProviderConfig::from_env().map(Arc::new);
    router_with_ai(key, port, ai_cfg)
}

pub fn router_with_ai(
    key: Arc<Passport>,
    port: u16,
    ai_cfg: Option<Arc<crate::reasoning::ProviderConfig>>,
) -> Router {
    let max_conc = ai_cfg.as_ref().map(|c| c.max_concurrent).unwrap_or(1);
    let hub = Hub {
        sessions: Default::default(),
        key,
        port,
        pool: Arc::new(Semaphore::new(32)),
        creation: Default::default(),
        requests: Default::default(),
        ai_cfg,
        ai_sem: Arc::new(Semaphore::new(max_conc)),
        ai_global_used: Arc::new(AtomicU32::new(0)),
        ai_ip_budget: Default::default(),
    };
    if port != 0 {
        let sessions = Arc::downgrade(&hub.sessions);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(2)).await;
                let Some(map) = sessions.upgrade() else { break };
                map.lock().unwrap().retain(|_, s| {
                    let mut s = s.lock().unwrap();
                    if s.expired() {
                        return false;
                    }
                    s.tick().is_ok()
                });
            }
        });
    }

    Router::new()
        .route("/live", post(create))
        .route("/live/resume", post(resume))
        .route("/live/{sid}/{op}", post(route))
        .layer(DefaultBodyLimit::max(16384))
        .layer(middleware::from_fn(limit))
        .with_state(hub)
}

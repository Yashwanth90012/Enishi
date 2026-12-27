use crate::{
    Error, Invalid, Result, agents, discovery,
    identity::*,
    reasoning::Reasoner,
    receipts::{Event, Receipt},
    registry::Registry,
    reputation::Ledger,
    scenarios::{Options, Scenario},
    verifier,
};
use ed25519_dalek::SigningKey;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio_util::sync::CancellationToken;

pub struct Core {
    pub id: String,
    opt: Options,
    registry: Registry,
    ledger: Ledger,
    state: &'static str,
    result: Value,
    mode: &'static str,
    events: Vec<Event>,
    attempts: Vec<Value>,
    assignments: BTreeMap<String, String>,
    verified: BTreeMap<String, Value>,
}
impl Core {
    fn active(&self) -> Result<()> {
        if self.state != "running" {
            return Err(Invalid("run authorization revoked"));
        }
        Ok(())
    }
    fn log(&mut self, kind: &str, data: Value) {
        Event::append(&mut self.events, kind, data)
    }
    fn finish(&mut self, state: &'static str, result: Value) {
        self.state = state;
        self.result = result;
        self.log("terminal", json!({"state":state,"result":self.result}));
    }
    fn profiles(&self) -> Result<Vec<Value>> {
        self.registry
            .profiles
            .values()
            .map(|p| {
                let history: Vec<_> = self
                    .events
                    .iter()
                    .filter(|e| e.kind == "verification" && e.detail["agent"] == p.id)
                    .map(|e| &e.detail)
                    .collect();
                Ok(json!({"profile":p,"reputation":self.ledger.get(&p.id)?,"history":history}))
            })
            .collect()
    }
    fn summary(&self) -> Result<Value> {
        let explanation = match self.result["decision"].as_str() {
            Some("match") => "Invoice, purchase order and receipt agree. No payment initiated.",
            Some("flag") => {
                "Billed amount exceeds the value supported by ordered and delivered units. Hold for human review."
            }
            Some("missing-evidence") => {
                "No receipt on file. Reconciliation requires human follow-up."
            }
            _ => self.result["reason"]
                .as_str()
                .unwrap_or("Collecting verified evidence."),
        };
        Ok(json!({
            "id":self.id, "options":self.opt, "mode":self.mode, "state":self.state,
            "result":self.result, "explanation":explanation,"attempts":self.attempts,
            "sources":agents::hashes(self.opt.case),"agents":self.profiles()?
        }))
    }

    // All actor traffic, including attack traffic, crosses this boundary.
    fn receive(&mut self, m: &Message) -> Result<bool> {
        self.active()?;
        self.registry.authorize(m, &self.id)?;
        let h = &m.header;
        self.ledger.consume(&h.sender, &h.nonce)?;
        match h.action.as_str() {
            "request" => {
                let task = m.payload.as_str().ok_or(Invalid("invalid task"))?;
                let p = self.registry.get(&h.recipient)?;
                if h.sender != "fin"
                    || !matches!(task, "po" | "receipt")
                    || !p.capabilities.iter().any(|s| s == task)
                    || !p.permissions.contains(&format!("read:{task}"))
                    || self.assignments.contains_key(task)
                    || self.verified.contains_key(task)
                {
                    return Err(Invalid("unauthorized assignment"));
                }
                self.assignments.insert(task.into(), h.recipient.clone());
                Ok(true)
            }
            "review" => Err(Invalid(
                "no verified assignment receipt; reviews cannot award trust",
            )),
            "read:po" | "read:receipt" | "result" => {
                let task = h.action.strip_prefix("read:").unwrap_or("result");
                if h.recipient != "fin" || self.assignments.get(task) != Some(&h.sender) {
                    return Err(Invalid("not assigned"));
                }
                if task == "result" && self.verified.len() != 2 {
                    return Err(Invalid("incomplete evidence"));
                }
                let ok = verifier::valid(self.opt.case, task, &m.payload);
                let change = self.ledger.record(&h.sender, task, ok)?;
                self.log("verification", json!(change));
                if ok {
                    self.verified.insert(task.into(), m.payload.clone());
                } else {
                    self.assignments.remove(task);
                }
                Ok(ok)
            }
            _ => Err(Invalid("unknown action")),
        }
    }
    fn deliver(&mut self, m: Message, attack: Option<(&str, &str)>) -> Result<bool> {
        self.active()?;
        let target = attack.map(|(_, t)| t).unwrap_or(&m.header.sender);
        let before = self.ledger.get(target)?;
        let outcome = self.receive(&m);
        let response = match &outcome {
            Ok(true) => "accepted",
            Ok(false) => "rejected: fixture mismatch",
            Err(Error::Invalid(reason)) => reason,
            Err(_) => "internal error",
        };
        let entry = json!({
            "attempt":attack.map(|(label,_)|label),"message":m,"response":response,
            "target":target,"before":before,"after":self.ledger.get(target)?
        });
        if attack.is_some() {
            self.attempts.push(entry.clone())
        }
        self.log("network", entry);
        outcome
    }
    fn reject_probe(
        &mut self,
        m: Message,
        label: &str,
        target: &str,
        expected: &str,
    ) -> Result<()> {
        let before = self.ledger.get(target)?;
        match self.deliver(m, Some((label, target))) {
            Err(Error::Invalid(reason))
                if reason == expected && self.ledger.get(target)?.score == before.score =>
            {
                Ok(())
            }
            Err(e) => Err(e),
            Ok(_) => Err(Invalid("adversarial probe unexpectedly accepted")),
        }
    }
    fn assign(&mut self, task: &str, excluded: &BTreeSet<String>) -> Result<String> {
        let (selected, rationale) =
            discovery::select(&self.registry, &self.ledger, task, excluded)?;
        self.log("discovery", rationale);
        let worker = selected.ok_or(Invalid("no eligible replacement or partner"))?;
        if task == "po" && self.opt.scenario == Scenario::Impersonation {
            let forged = Message::new(
                &SigningKey::from_bytes(&random()),
                &worker,
                "fin",
                &self.id,
                "read:po",
                json!({"units":999}),
            );
            self.reject_probe(
                forged,
                "rogue key / unverified sender",
                &worker,
                "invalid authentication",
            )?;
        }
        let request = self
            .registry
            .message("fin", &worker, &self.id, "request", json!(task));
        self.deliver(request, None)?;
        Ok(worker)
    }
    fn submit(&mut self, task: &str, worker: &str) -> Result<bool> {
        if self.assignments.get(task).map(String::as_str) != Some(worker) {
            return Err(Invalid("no active tool grant"));
        }
        let malicious = self.opt.scenario == Scenario::BadWork && worker == "alpha";
        let evidence = agents::retrieve(self.opt.case, task, malicious);
        let action = format!("read:{task}");
        let m = self
            .registry
            .message(worker, "fin", &self.id, &action, evidence.clone());
        let accepted = self.deliver(
            m.clone(),
            malicious.then_some(("signed false evidence", worker)),
        )?;
        if task == "po" && self.opt.scenario == Scenario::FakeReviews {
            for fan in ["fan1", "fan2"] {
                let review = self.registry.message(
                    fan,
                    worker,
                    &self.id,
                    "review",
                    json!({"stars":5,"receipt":null}),
                );
                self.reject_probe(
                    review,
                    "unearned review",
                    worker,
                    "no verified assignment receipt; reviews cannot award trust",
                )?;
            }
            let duplicate = self
                .registry
                .message(worker, "fin", &self.id, &action, evidence);
            self.reject_probe(
                duplicate,
                "duplicate verified assignment",
                worker,
                "duplicate assignment",
            )?;
            self.reject_probe(m, "replayed signed evidence", worker, "nonce replay")?;
        }
        Ok(accepted)
    }
    fn reconcile(&mut self) -> Result<()> {
        let result = agents::reconcile(
            &agents::source(self.opt.case)["invoice"],
            &self.verified["po"],
            &self.verified["receipt"],
        );
        let msg = self
            .registry
            .message("fin", "fin", &self.id, "result", result.clone());
        if !self.deliver(msg, None)? {
            return Err(Invalid("incorrect reconciliation"));
        }
        self.finish("completed", result);
        Ok(())
    }
}

// One serialization point for cancellation, message admission and SQLite commits.
// No guard is held across an await.
#[derive(Clone)]
pub struct Run {
    core: Arc<Mutex<Core>>,
    token: CancellationToken,
}
impl Run {
    pub fn new(opt: Options) -> Result<Self> {
        let mut c = Core {
            id: id(),
            opt,
            registry: Registry::new(opt),
            ledger: Ledger::new()?,
            state: "running",
            result: Value::Null,
            mode: "pending",
            events: vec![],
            attempts: vec![],
            assignments: BTreeMap::from([("result".into(), "fin".into())]),
            verified: BTreeMap::new(),
        };
        c.log(
            "enrollment",
            json!({"profiles":c.registry.profiles,"sources":agents::hashes(opt.case)}),
        );
        Ok(Self {
            core: Arc::new(Mutex::new(c)),
            token: CancellationToken::new(),
        })
    }
    fn lock(&self) -> std::sync::MutexGuard<'_, Core> {
        self.core.lock().expect("run lock poisoned")
    }
    pub fn id(&self) -> String {
        self.lock().id.clone()
    }
    pub fn status(&self) -> Result<Value> {
        self.lock().summary()
    }
    pub fn events(&self) -> Vec<Event> {
        self.lock().events.clone()
    }
    pub fn agents(&self) -> Result<Vec<Value>> {
        self.lock().profiles()
    }
    pub fn export(&self, key: &SigningKey) -> Result<Receipt> {
        let c = self.lock();
        if c.state == "running" {
            return Err(Invalid("still running"));
        }
        Ok(Receipt::issue(key, c.summary()?, c.events.clone()))
    }
    pub fn stop(&self) -> bool {
        let mut c = self.lock();
        if c.active().is_err() {
            return false;
        }
        c.finish(
            "cancelled",
            json!({"reason":"operator revoked authorization"}),
        );
        self.token.cancel();
        true
    }
    fn step<T>(&self, f: impl FnOnce(&mut Core) -> Result<T>) -> Result<T> {
        let mut c = self.lock();
        c.active()?;
        f(&mut c)
    }
    async fn pause(&self, delay: Duration) -> Result<()> {
        tokio::select! {_ = self.token.cancelled()=>Err(Invalid("cancelled")),_=tokio::time::sleep(delay)=>Ok(())}
    }
    async fn work(&self, reasoner: &impl Reasoner, delay: Duration) -> Result<()> {
        let plan = tokio::select! {_ = self.token.cancelled()=>return Err(Invalid("cancelled")),p=reasoner.plan()=>p?};
        self.step(|c| {
            c.log("plan", json!(plan));
            Ok(())
        })?;
        for task in plan.tasks() {
            let mut excluded = BTreeSet::new();
            loop {
                if excluded.len() >= 2 {
                    return Err(Invalid("retry limit reached"));
                }
                let worker = self.step(|c| c.assign(task, &excluded))?;
                self.pause(delay).await?;
                if self.step(|c| c.submit(task, &worker))? {
                    break;
                }
                excluded.insert(worker);
            }
        }
        self.pause(delay).await?;
        self.step(Core::reconcile)
    }
    pub async fn execute(&self, reasoner: &impl Reasoner, delay: Duration) {
        if self
            .step(|c| {
                if c.mode != "pending" {
                    return Err(Invalid("already started"));
                }
                c.mode = reasoner.mode();
                Ok(())
            })
            .is_err()
        {
            return;
        }
        if let Err(e) = self.work(reasoner, delay).await {
            let mut c = self.lock();
            if c.active().is_ok() {
                c.finish("halted", json!({"reason":e.to_string()}))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reasoning::Offline;
    fn fresh() -> Run {
        Run::new(Options::demo(Scenario::Baseline)).unwrap()
    }
    #[test]
    fn signature_scope_and_replay() {
        let r = fresh();
        let mut c = r.lock();
        let m = c
            .registry
            .message("fin", "supply", &c.id, "request", json!("po"));
        let mut changed = m.clone();
        changed.header.recipient = "dock".into();
        assert!(matches!(
            c.receive(&changed),
            Err(Invalid("invalid authentication"))
        ));
        changed = m.clone();
        changed.payload = json!("receipt");
        assert!(matches!(
            c.receive(&changed),
            Err(Invalid("payload modified"))
        ));
        assert!(
            m.authenticate(&c.registry.profiles["fin"].public_key, "other")
                .is_err()
        );
        assert!(c.receive(&m).unwrap());
        assert!(matches!(c.receive(&m), Err(Invalid("nonce replay"))));
    }
    #[test]
    fn unauthorized_and_unassigned() {
        let r = fresh();
        let mut c = r.lock();
        let m = c
            .registry
            .message("dock", "fin", &c.id, "read:po", json!({}));
        assert!(matches!(c.receive(&m), Err(Invalid("permission denied"))));
        let m = c
            .registry
            .message("supply", "fin", &c.id, "read:po", json!({}));
        assert!(matches!(c.receive(&m), Err(Invalid("not assigned"))));
        let m = c
            .registry
            .message("fin", "dock", &c.id, "request", json!("po"));
        assert!(matches!(
            c.receive(&m),
            Err(Invalid("unauthorized assignment"))
        ));
        assert_eq!(c.ledger.get("supply").unwrap().score, 50.);
    }
    #[test]
    fn discovery_filters_and_ranks() {
        let r = Run::new(Options::demo(Scenario::BadWork)).unwrap();
        let mut c = r.lock();
        let pick = |c: &Core| {
            discovery::select(&c.registry, &c.ledger, "po", &BTreeSet::new())
                .unwrap()
                .0
        };
        assert_eq!(pick(&c).as_deref(), Some("alpha"));
        c.ledger.record("supply", "prior", true).unwrap();
        assert_eq!(pick(&c).as_deref(), Some("supply"));
        c.registry
            .profiles
            .get_mut("supply")
            .unwrap()
            .permissions
            .clear();
        assert_eq!(pick(&c).as_deref(), Some("alpha"));
        c.registry.profiles.get_mut("alpha").unwrap().available = false;
        assert!(pick(&c).is_none());
    }
    #[tokio::test]
    async fn stop_mid_assignment() {
        let r = fresh();
        let worker = r.clone();
        let handle =
            tokio::spawn(async move { worker.execute(&Offline, Duration::from_secs(60)).await });
        tokio::time::timeout(Duration::from_secs(3), async {
            while !r.lock().assignments.contains_key("po") {
                tokio::task::yield_now().await
            }
        })
        .await
        .unwrap();
        let late = {
            let c = r.lock();
            c.registry.message(
                "supply",
                "fin",
                &c.id,
                "read:po",
                agents::source(c.opt.case)["po"].clone(),
            )
        };
        assert!(r.stop());
        let snapshot = r.status().unwrap();
        assert!(matches!(
            r.lock().deliver(late, None),
            Err(Invalid("run authorization revoked"))
        ));
        tokio::time::timeout(Duration::from_secs(2), handle)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(r.status().unwrap(), snapshot);
        assert!(!r.stop());
        assert_eq!(r.lock().ledger.get("supply").unwrap().score, 50.);
    }
}

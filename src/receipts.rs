use crate::passport::Passport;
use crate::passport::{MESSAGE, Proof, RECEIPT, verify};
use crate::{
    Invalid, Result, agents, identity::*, reputation::Ledger, scenarios::Options, verifier,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub index: usize,
    pub previous: String,
    pub kind: String,
    pub detail: Value,
    pub hash: String,
}
impl Event {
    pub fn append(log: &mut Vec<Self>, kind: &str, detail: Value) {
        let index = log.len();
        let previous = log
            .last()
            .map(|e| e.hash.clone())
            .unwrap_or_else(|| "genesis".into());
        let hash = hash(&(index, &previous, kind, &detail));
        log.push(Self {
            index,
            previous,
            kind: kind.into(),
            detail,
            hash,
        });
    }
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub summary: Value,
    pub events: Vec<Event>,
    pub signature: Proof,
}
impl Receipt {
    fn verify_live(&self) -> Result<()> {
        use crate::{reputation::Stats, workflow::Workflow};
        use std::collections::BTreeSet;
        let summary = &self.summary;
        let mut verified = json!({});
        let mut index = 0;
        let (example, series, sources) = if summary["workflow"]["domain"] == "observations" {
            let task: crate::series::Series = serde_json::from_value(summary["workflow"].clone())?;
            task.check()?;
            let sources = task.sources();
            (None, Some(task), sources)
        } else {
            let w: Workflow = serde_json::from_value(summary["workflow"].clone())?;
            w.validate()?;
            let sources = w.sources();
            (Some(w), None, sources)
        };
        let mut agents = summary["initial"].clone();
        if sources != summary["sources"]
            || self.events.first().is_none_or(|e| {
                e.kind != "started"
                    || e.detail["agents"] != agents
                    || e.detail["id"] != summary["id"]
            })
        {
            return Err(Invalid("invalid live sources or enrollment"));
        }
        let mut prev = "genesis";
        let mut seen = BTreeSet::new();
        let mut credited = BTreeSet::new();
        let mut result = None;
        for (i, e) in self.events.iter().enumerate() {
            if e.index != i || e.previous != prev || hash(&(i, prev, &e.kind, &e.detail)) != e.hash
            {
                return Err(Invalid("broken chain"));
            }
            prev = &e.hash;
            if e.kind == "registration" {
                let d = &e.detail;
                let p = &d["profile"];
                let pid = p["id"].as_str().ok_or(Invalid("invalid registration id"))?;
                let key = p["public_key"]
                    .as_str()
                    .ok_or(Invalid("invalid registration key"))?;
                let msg: Message = serde_json::from_value(d["message"].clone())?;
                if agents.get(pid).is_some()
                    || msg.header.sender != pid
                    || msg.header.action != "enroll"
                    || msg.header.recipient != "network"
                    || hash(&msg.payload) != msg.header.payload_hash
                    || p["fingerprint"] != hash(&key)
                {
                    return Err(Invalid("invalid registration event"));
                }
                verify(key, MESSAGE, &msg.header, &msg.signature)?;
                agents[pid] = json!({
                    "profile": p,
                    "reputation": Stats::new(0, 0),
                });
                continue;
            }
            if e.kind != "network" {
                continue;
            }
            let d = &e.detail;
            let msg: Message = serde_json::from_value(d["message"].clone())?;
            let h = &msg.header;
            if d["response"] == "unknown identity" && agents.get(&h.sender).is_none() {
                continue;
            }
            let key = agents[&h.sender]["profile"]["public_key"]
                .as_str()
                .ok_or(Invalid("unknown signer"))?;
            let response = &d["response"];
            if response == "invalid authentication" {
                if verify(key, MESSAGE, h, &msg.signature).is_ok() {
                    return Err(Invalid("misclassified forgery"));
                }
                continue;
            }
            if response != "accepted"
                && response != "evidence failed verification"
                && response != "no verified assignment receipt"
            {
                continue;
            }
            verify(key, MESSAGE, h, &msg.signature)?;
            if h.run != summary["id"]
                || h.sender != d["actor"]
                || hash(&msg.payload) != h.payload_hash
                || !seen.insert((h.sender.clone(), h.nonce.clone()))
            {
                return Err(Invalid("live signature scope"));
            }
            if h.action == "discover" || h.action == "review" {
                continue;
            }
            let task = h.action.strip_prefix("read:").unwrap_or("result");
            let valid = if let Some(w) = &series {
                let node = w.steps.get(index).ok_or(Invalid("unexpected operation"))?;
                if node.capability != task || h.recipient != "network" {
                    return Err(Invalid("unexpected dependency"));
                }
                let input = if index == 0 {
                    &w.evidence
                } else {
                    &verified[&node.source]["value"]
                };
                let ok = crate::series::valid(task, input, &msg.payload);
                if ok {
                    verified[task] = msg.payload.clone();
                    index += 1;
                    if index == w.steps.len() {
                        result = Some(w.output(&verified))
                    }
                }
                ok
            } else {
                example
                    .as_ref()
                    .ok_or(Invalid("invalid workflow"))?
                    .valid(task, &msg.payload)
            };
            let before = &agents[&h.sender]["reputation"];
            let s = before["successes"]
                .as_u64()
                .ok_or(Invalid("missing successes"))? as u32;
            let f = before["failures"]
                .as_u64()
                .ok_or(Invalid("missing failures"))? as u32;
            let after = Stats::new(s + u32::from(valid), f + u32::from(!valid));
            let expected = json!({"agent":h.sender,"task":format!("{}/{}",h.run,task),"accepted":valid,"before":before,"after":after});
            if !credited.insert((h.sender.clone(), task.to_string()))
                || valid != (response == "accepted")
                || i == 0
                || self.events[i - 1].kind != "verification"
                || self.events[i - 1].detail != expected
                || d["before"] != *before
                || d["after"] != json!(after)
            {
                return Err(Invalid("incorrect live verification"));
            }
            agents[&h.sender]["reputation"] = json!(after);
            if valid && task == "result" {
                result = Some(msg.payload)
            }
        }
        for (id, member) in agents.as_object().ok_or(Invalid("invalid agents"))? {
            if summary["agents"][id]["reputation"] != member["reputation"] {
                return Err(Invalid("incorrect final score"));
            }
        }
        if (summary["state"] == "completed" && result.as_ref() != Some(&summary["result"]))
            || self.events.last().is_none_or(|e| {
                e.kind != "terminal"
                    || e.detail != json!({"state":summary["state"],"result":summary["result"]})
            })
        {
            return Err(Invalid("invalid live result"));
        }
        Ok(())
    }
    pub fn issue(key: &Passport, summary: Value, events: Vec<Event>) -> Self {
        let signature = key.sign(RECEIPT, &(&summary, &events));
        Self {
            summary,
            events,
            signature,
        }
    }
    pub fn verify(&self, pinned: &str) -> Result<()> {
        verify(
            pinned,
            RECEIPT,
            &(&self.summary, &self.events),
            &self.signature,
        )?;
        if self.summary["runtime"] == "live-http" {
            return self.verify_live();
        }
        let opt: Options = serde_json::from_value(self.summary["options"].clone())?;
        if self.summary["sources"] != agents::hashes(opt.case) {
            return Err(Invalid("fixture mismatch"));
        }
        let enrollment = self
            .events
            .first()
            .filter(|e| e.kind == "enrollment")
            .ok_or(Invalid("missing enrollments"))?;
        let profiles = &enrollment.detail["profiles"];
        let ledger = &mut Ledger::new()?;
        let mut prev = "genesis";
        for (i, e) in self.events.iter().enumerate() {
            if e.index != i || prev != e.previous || hash(&(i, prev, &e.kind, &e.detail)) != e.hash
            {
                return Err(Invalid("broken chain"));
            }
            prev = &e.hash;
            if e.kind != "network" {
                continue;
            }
            let m: Message = serde_json::from_value(e.detail["message"].clone())?;
            let h = &m.header;
            let sender = &profiles[&h.sender];
            let key = sender["public_key"]
                .as_str()
                .ok_or(Invalid("unknown signer"))?;
            let response = &e.detail["response"];
            if self.summary["id"] != h.run
                || hash(&m.payload) != h.payload_hash
                || sender["fingerprint"] != hash(&key)
            {
                return Err(Invalid("message binding failed"));
            }
            // A forged attempt belongs in the log only as an authentication rejection.
            // Historical messages may have expired since the online check.
            let authentic = verify(key, MESSAGE, h, &m.signature).is_ok();
            if authentic == (response == "invalid authentication") {
                return Err(Invalid("signature outcome inconsistent"));
            }
            if !authentic {
                continue;
            }
            let fresh = ledger.consume(&h.sender, &h.nonce).is_ok();
            if fresh == (response == "nonce replay") {
                return Err(Invalid("replay outcome inconsistent"));
            }
            if !fresh || (response != "accepted" && response != "rejected: fixture mismatch") {
                continue;
            }
            if h.action == "request" {
                continue;
            }
            let task = h.action.strip_prefix("read:").unwrap_or("result");
            let ok = verifier::valid(opt.case, task, &m.payload);
            let transition = ledger.record(&h.sender, task, ok)?;
            if ok != (response == "accepted")
                || i == 0
                || self.events[i - 1].kind != "verification"
                || self.events[i - 1].detail != json!(transition)
            {
                return Err(Invalid("verification outcome inconsistent"));
            }
        }
        if self.summary["state"] == "completed"
            && !verifier::valid(opt.case, "result", &self.summary["result"])
        {
            return Err(Invalid("incorrect final result"));
        }
        if self.events.last().map(|e| &e.detail)
            != Some(&json!({"state":self.summary["state"],"result":self.summary["result"]}))
        {
            return Err(Invalid("missing terminal event"));
        }
        Ok(())
    }
}

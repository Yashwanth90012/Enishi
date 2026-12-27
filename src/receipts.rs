use crate::{
    Invalid, Result, agents, identity::*, reputation::Ledger, scenarios::Options, verifier,
};
use ed25519_dalek::SigningKey;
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
    pub signature: String,
}
impl Receipt {
    pub fn issue(key: &SigningKey, summary: Value, events: Vec<Event>) -> Self {
        let signature = sign(key, &("enishi/v1", &summary, &events));
        Self {
            summary,
            events,
            signature,
        }
    }
    pub fn verify(&self, pinned: &str) -> Result<()> {
        check(
            pinned,
            &("enishi/v1", &self.summary, &self.events),
            &self.signature,
        )?;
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
            let authentic = check(key, h, &m.signature).is_ok();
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

use crate::passport::Passport;
use crate::{Invalid, Result, identity::*, scenarios::*};
use serde::Serialize;
use std::collections::BTreeMap;
#[derive(Clone, Debug, Serialize, serde::Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub owner: String,
    pub public_key: String,
    pub fingerprint: String,
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub verified_capabilities: Vec<String>,
    pub permissions: Vec<String>,
    pub available: bool,
}
pub struct Registry {
    pub profiles: BTreeMap<String, Profile>,
    keys: BTreeMap<String, Passport>,
}
impl Registry {
    pub fn new(opt: Options) -> Self {
        let mut r = Self {
            profiles: BTreeMap::new(),
            keys: BTreeMap::new(),
        };
        r.add(
            "fin",
            "Finance Agent",
            "reconcile",
            &["request", "result"],
            true,
        );
        r.add(
            "supply",
            "Procurement Agent",
            "po",
            &["read:po"],
            !opt.no_backup || opt.scenario != Scenario::BadWork,
        );
        r.add(
            "dock",
            "Receiving Agent",
            "receipt",
            &["read:receipt"],
            true,
        );
        if opt.scenario == Scenario::BadWork {
            r.add("alpha", "Trial Procurement", "po", &["read:po"], true)
        }
        if opt.scenario == Scenario::FakeReviews {
            for id in ["fan1", "fan2"] {
                r.add(id, "Test Reviewer", "feedback", &["review"], true)
            }
        }
        r
    }
    fn add(&mut self, id: &str, name: &str, skill: &str, perms: &[&str], available: bool) {
        let key = Passport::generate();
        let public_key = key.public().to_owned();
        self.profiles.insert(
            id.into(),
            Profile {
                id: id.into(),
                name: name.into(),
                owner: format!("test-owner-{id}"),
                fingerprint: hash(&public_key),
                public_key,
                capabilities: vec![skill.into()],
                verified_capabilities: vec![skill.into()],
                permissions: perms.iter().map(|s| s.to_string()).collect(),
                available,
            },
        );
        self.keys.insert(id.into(), key);
    }
    pub fn get(&self, id: &str) -> Result<&Profile> {
        self.profiles.get(id).ok_or(Invalid("not enrolled"))
    }
    pub fn message(
        &self,
        from: &str,
        to: &str,
        run: &str,
        action: &str,
        payload: serde_json::Value,
    ) -> Message {
        Message::new(&self.keys[from], from, to, run, action, payload)
    }
    pub fn authorize(&self, msg: &Message, run: &str) -> Result<()> {
        let h = &msg.header;
        let sender = self.get(&h.sender)?;
        msg.authenticate(&sender.public_key, run)?;
        let recipient = self.get(&h.recipient)?;
        if !sender.available || !recipient.available || !sender.permissions.contains(&h.action) {
            return Err(Invalid("permission denied"));
        }
        Ok(())
    }
}

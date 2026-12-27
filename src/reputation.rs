use crate::{Invalid, Result};
use rusqlite::{Connection, params};
use serde::Serialize;
use std::collections::BTreeMap;
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Stats {
    pub successes: u32,
    pub failures: u32,
    pub score: f64,
}
impl Stats {
    pub(crate) fn new(s: u32, f: u32) -> Self {
        Self {
            successes: s,
            failures: f,
            score: 100.0 * (2 + s) as f64 / (4 + s + 2 * f) as f64,
        }
    }
    pub fn samples(self) -> u32 {
        self.successes + self.failures
    }
}
#[derive(Serialize, Debug)]
pub struct Transition {
    pub task: String,
    pub agent: String,
    pub accepted: bool,
    pub before: Stats,
    pub after: Stats,
}
pub struct Ledger(Connection);
impl Ledger {
    pub fn new() -> Result<Self> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(
            "CREATE TABLE work(agent TEXT,task TEXT,ok INTEGER,capability TEXT NOT NULL DEFAULT '',PRIMARY KEY(agent,task));
 CREATE TABLE seen(agent TEXT,nonce TEXT,PRIMARY KEY(agent,nonce));",
        )?;
        Ok(Self(db))
    }
    pub fn consume(&self, id: &str, nonce: &str) -> Result<()> {
        if self.0.execute(
            "INSERT OR IGNORE INTO seen VALUES(?1,?2)",
            params![id, nonce],
        )? == 0
        {
            return Err(Invalid("nonce replay"));
        }
        Ok(())
    }
    fn stats(db: &Connection, id: &str) -> Result<Stats> {
        Ok(db.query_row("SELECT count(*) FILTER(WHERE ok=1),count(*) FILTER(WHERE ok=0) FROM work WHERE agent=?1",[id],|r|Ok(Stats::new(r.get(0)?,r.get(1)?)))?)
    }
    pub fn get(&self, id: &str) -> Result<Stats> {
        Self::stats(&self.0, id)
    }
    pub fn get_capability(&self, id: &str, capability: &str) -> Result<Stats> {
        Ok(self.0.query_row(
            "SELECT count(*) FILTER(WHERE ok=1),count(*) FILTER(WHERE ok=0) FROM work WHERE agent=?1 AND capability=?2",
            params![id, capability],
            |r| Ok(Stats::new(r.get(0)?, r.get(1)?)),
        )?)
    }
    pub fn capability_map(&self, id: &str) -> Result<BTreeMap<String, Stats>> {
        let mut stmt = self.0.prepare(
            "SELECT capability, count(*) FILTER(WHERE ok=1), count(*) FILTER(WHERE ok=0) FROM work WHERE agent=?1 AND capability!='' GROUP BY capability ORDER BY capability",
        )?;
        let rows = stmt.query_map([id], |r| {
            Ok((r.get::<_, String>(0)?, Stats::new(r.get(1)?, r.get(2)?)))
        })?;
        let mut map = BTreeMap::new();
        for row in rows {
            let (cap, stats) = row?;
            map.insert(cap, stats);
        }
        Ok(map)
    }
    pub(crate) fn record(&mut self, id: &str, task: &str, ok: bool) -> Result<Transition> {
        self.record_with_cap(id, task, "", ok)
    }
    pub(crate) fn record_with_cap(
        &mut self,
        id: &str,
        task: &str,
        capability: &str,
        ok: bool,
    ) -> Result<Transition> {
        let tx = self.0.transaction()?;
        let before = Self::stats(&tx, id)?;
        if tx.execute(
            "INSERT OR IGNORE INTO work VALUES(?1,?2,?3,?4)",
            params![id, task, ok, capability],
        )? == 0
        {
            return Err(Invalid("duplicate assignment"));
        }
        let after = Self::stats(&tx, id)?;
        tx.commit()?;
        Ok(Transition {
            agent: id.into(),
            task: task.into(),
            accepted: ok,
            before,
            after,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn idempotent() {
        let mut l = Ledger::new().unwrap();
        let t = l.record("a", "1", true).unwrap();
        assert_eq!(t.before.score, 50.);
        assert_eq!(t.after.score, 60.);
        assert!(l.record("a", "1", false).is_err());
        assert_eq!(l.get("a").unwrap().failures, 0);
    }
    #[test]
    fn capability_scores_use_same_formula_with_neutral_prior() {
        let mut l = Ledger::new().unwrap();
        let neutral = l.get_capability("a", "assessment").unwrap();
        assert_eq!(neutral.score, 50.0);
        assert_eq!(neutral.samples(), 0);
        l.record_with_cap("a", "r1/curriculum", "curriculum", true)
            .unwrap();
        l.record_with_cap("a", "r2/curriculum", "curriculum", true)
            .unwrap();
        // Global score reflects curriculum successes, while assessment stays neutral prior.
        assert_eq!(l.get("a").unwrap().score, 100.0 * 4.0 / 6.0);
        assert_eq!(l.get_capability("a", "assessment").unwrap().score, 50.0);
        assert_eq!(l.get_capability("a", "assessment").unwrap().samples(), 0);
        assert_eq!(
            l.get_capability("a", "curriculum").unwrap().score,
            100.0 * 4.0 / 6.0
        );
        assert_eq!(l.get_capability("a", "curriculum").unwrap().samples(), 2);
        let map = l.capability_map("a").unwrap();
        assert_eq!(map.len(), 1);
        assert!(map.contains_key("curriculum"));
    }
}

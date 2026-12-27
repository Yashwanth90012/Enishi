use crate::{Invalid, Result};
use rusqlite::{Connection, params};
use serde::Serialize;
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
            "CREATE TABLE work(agent TEXT,task TEXT,ok INTEGER,PRIMARY KEY(agent,task));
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
    pub(crate) fn record(&mut self, id: &str, task: &str, ok: bool) -> Result<Transition> {
        let tx = self.0.transaction()?;
        let before = Self::stats(&tx, id)?;
        if tx.execute(
            "INSERT OR IGNORE INTO work VALUES(?1,?2,?3)",
            params![id, task, ok],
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
}

use crate::{Result, registry::Registry, reputation::Ledger};
use serde_json::{Value, json};
use std::collections::BTreeSet;
pub fn select(
    reg: &Registry,
    ledger: &Ledger,
    task: &str,
    excluded: &BTreeSet<String>,
) -> Result<(Option<String>, Value)> {
    let candidates = reg
        .profiles
        .values()
        .map(|p| Ok((p.clone(), ledger.get(&p.id)?.score)))
        .collect::<Result<Vec<_>>>()?;
    Ok(rank(&candidates, task, excluded))
}
pub fn rank(
    candidates: &[(crate::registry::Profile, f64)],
    task: &str,
    excluded: &BTreeSet<String>,
) -> (Option<String>, Value) {
    let mut best: Option<(String, f64)> = None;
    let mut rows = vec![];
    for (p, score) in candidates {
        let score = *score;
        let attested = p.verified_capabilities.iter().any(|x| x == task);
        let claimed = p.capabilities.iter().any(|x| x == task);
        let reason = if excluded.contains(&p.id) {
            "failed verification; excluded"
        } else if !claimed {
            "missing capability"
        } else if !attested {
            "capability unverified"
        } else if !p.permissions.contains(&format!("read:{task}")) {
            "tool not authorized"
        } else if !p.available {
            "unavailable"
        } else if score < 40.0 {
            "below reputation floor"
        } else {
            if best.as_ref().is_none_or(|(_, s)| score > *s) {
                best = Some((p.id.clone(), score))
            }
            "eligible"
        };
        rows.push(json!({
            "id": p.id,
            "name": p.name,
            "score": score,
            "available": p.available,
            "attested": attested,
            "permissions": p.permissions,
            "reason": reason
        }));
    }
    let winner = best.map(|(id, _)| id);
    for row in &mut rows {
        if row["reason"] == "eligible" {
            row["reason"] = json!(if row["id"].as_str() == winner.as_deref() {
                "selected"
            } else {
                "outranked by score or ID tie-break"
            })
        }
    }
    (
        winner.clone(),
        json!({"task":task,"selected":winner,"rule":"highest score >= 40, then ascending enrollment ID","candidates":rows}),
    )
}

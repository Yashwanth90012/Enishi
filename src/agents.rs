use crate::{identity::hash, scenarios::Case};
use serde_json::{Value, json};
pub fn source(case: Case) -> Value {
    let data: Value = serde_json::from_str(include_str!("../fixtures/orders.json")).unwrap();
    data[json!(case).as_str().unwrap()].clone()
}
pub fn hashes(case: Case) -> Value {
    let s = source(case);
    json!({"invoice":hash(&s["invoice"]),"po":hash(&s["po"]),"receipt":hash(&s["receipt"])})
}
// Dispatch only after the signed request and tool scope have been checked.
pub(crate) fn retrieve(case: Case, task: &str, dishonest: bool) -> Value {
    let mut evidence = source(case)[task].clone();
    if dishonest {
        evidence["units"] = json!(999)
    }
    evidence
}
pub fn reconcile(invoice: &Value, po: &Value, receipt: &Value) -> Value {
    if po.is_null() || receipt.is_null() {
        return json!({"decision":"missing-evidence","discrepancy_cents":null});
    }
    let qty = |v: &Value| v["units"].as_u64().unwrap();
    let price = |v: &Value| v["price_cents"].as_u64().unwrap();
    let billed = qty(invoice) * price(invoice);
    let supported = qty(po).min(qty(receipt)) * price(po);
    let matched = invoice == po && po["order"] == receipt["order"] && qty(receipt) == qty(po);
    json!({"decision":if matched{"match"}else{"flag"},"billed_cents":billed,"supported_cents":supported,"discrepancy_cents":billed.abs_diff(supported)})
}

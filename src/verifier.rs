use crate::{agents::source, scenarios::Case};
use serde_json::{Value, json};
// This verifier receives a submission, never the worker's acceptance flag.
pub fn valid(case: Case, task: &str, submitted: &Value) -> bool {
    let input = source(case);
    match task {
        "po" | "receipt" => submitted == &input[task],
        "result" => {
            let (i, p, r) = (&input["invoice"], &input["po"], &input["receipt"]);
            if p.is_null() || r.is_null() {
                return submitted
                    == &json!({"decision":"missing-evidence","discrepancy_cents":null});
            }
            let billed = i["units"].as_u64().unwrap() * i["price_cents"].as_u64().unwrap();
            let supported = r["units"]
                .as_u64()
                .unwrap()
                .min(p["units"].as_u64().unwrap())
                * p["price_cents"].as_u64().unwrap();
            let same = i["order"] == p["order"]
                && r["order"] == p["order"]
                && i["units"] == p["units"]
                && r["units"] == p["units"]
                && i["price_cents"] == p["price_cents"];
            submitted
                == &json!({"decision":if same{"match"}else{"flag"},"billed_cents":billed,"supported_cents":supported,"discrepancy_cents":supported.abs_diff(billed)})
        }
        _ => false,
    }
}

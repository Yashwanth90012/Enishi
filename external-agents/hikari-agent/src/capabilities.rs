//! HIKARI's supported ENISHI data validation, deduplication, and counting capabilities.
//! Exact identifiers match ENISHI's `src/claims.rs` VERIFIABLE registry and `src/series.rs`.
use crate::{
    Error::Invalid,
    Result,
    protocol::{Claims, Enrollment, ManifestItem, hash},
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// ASCII-safe label matching ENISHI's `clean_label` rule (<= 40 bytes, ASCII alnum + " -_.").
pub const AGENT_NAME: &str = "HIKARI - Data Quality Specialist";
pub const DISPLAY_TITLE: &str = "HIKARI — Data Quality Specialist";
pub const AGENT_OWNER: &str = "hikari-data-quality";
pub const AGENT_DESCRIPTION: &str = "Independent data quality specialist for fictional integer validation, ordering, deduplication, counting, and range checks.";

/// Exact supported protocol capability identifiers (all independently verifiable in ENISHI).
pub const CAPABILITIES: &[&str] = &[
    "numbers.unique",
    "numbers.count",
    "numbers.distinct-count",
    "numbers.sort",
    "numbers.min",
    "numbers.max",
];

/// Strictly restricted read-only sandbox permissions (no review, discover, result, or sum).
pub const PERMISSIONS: &[&str] = &[
    "read:numbers.unique",
    "read:numbers.count",
    "read:numbers.distinct-count",
    "read:numbers.sort",
    "read:numbers.min",
    "read:numbers.max",
];

/// Informational tool labels (never execute external code, URLs, or shell commands).
pub const TOOLS: &[&str] = &["hikari.validator", "hikari.dedup", "hikari.counter"];

pub const MAX_ITEMS: usize = 64;
pub const MAX_ABS_VALUE: u64 = 1_000_000;

pub fn is_supported(capability: &str) -> bool {
    CAPABILITIES.contains(&capability)
}

pub fn has_permission(action: &str) -> bool {
    PERMISSIONS.contains(&action)
}

pub fn build_enrollment(public_key: String) -> Enrollment {
    let manifests = vec![
        ManifestItem {
            name: "numbers.unique".into(),
            description: "Deduplicate fictional integers in ascending canonical order.".into(),
        },
        ManifestItem {
            name: "numbers.count".into(),
            description: "Count total observations in a validated fictional array.".into(),
        },
        ManifestItem {
            name: "numbers.distinct-count".into(),
            description: "Count unique observations without exposing duplicates.".into(),
        },
        ManifestItem {
            name: "numbers.sort".into(),
            description: "Validate and sort fictional integers in ascending order.".into(),
        },
        ManifestItem {
            name: "numbers.min".into(),
            description: "Compute and validate lower bound across fictional observations.".into(),
        },
        ManifestItem {
            name: "numbers.max".into(),
            description: "Compute and validate upper bound across fictional observations.".into(),
        },
    ];
    Enrollment {
        name: AGENT_NAME.into(),
        owner: AGENT_OWNER.into(),
        public_key,
        capabilities: CAPABILITIES.iter().map(|s| (*s).to_string()).collect(),
        verified_capabilities: vec![],
        claims: Claims {
            description: AGENT_DESCRIPTION.into(),
            manifests,
            tools: TOOLS.iter().map(|s| (*s).to_string()).collect(),
            requested_permissions: Some(PERMISSIONS.iter().map(|s| (*s).to_string()).collect()),
        },
    }
}

/// Strictly validate 1..=64 bounded fictional integers in [-1_000_000, 1_000_000].
pub fn validate_numbers(input: &Value) -> Result<Vec<i64>> {
    let arr = input
        .as_array()
        .ok_or(Invalid("expected a JSON array of fictional integers"))?;
    if arr.is_empty() || arr.len() > MAX_ITEMS {
        return Err(Invalid("provide 1 to 64 fictional integers"));
    }
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let n = item
            .as_i64()
            .ok_or(Invalid("all observations must be exact integers"))?;
        if n.unsigned_abs() > MAX_ABS_VALUE {
            return Err(Invalid("integers must be between -1000000 and 1000000"));
        }
        out.push(n);
    }
    Ok(out)
}

/// Execute one of HIKARI's supported capabilities and return `{ value, input_hash }`.
pub fn solve_series(capability: &str, input: &Value) -> Result<Value> {
    if !is_supported(capability) {
        return Err(Invalid("capability outside HIKARI's authorized scope"));
    }
    let mut xs = validate_numbers(input)?;
    let value = match capability {
        "numbers.sort" => {
            xs.sort_unstable();
            json!(xs)
        }
        "numbers.unique" => json!(xs.into_iter().collect::<BTreeSet<_>>()),
        "numbers.count" => json!(xs.len()),
        "numbers.distinct-count" => json!(xs.into_iter().collect::<BTreeSet<_>>().len()),
        "numbers.min" => json!(xs.into_iter().min().expect("nonempty")),
        "numbers.max" => json!(xs.into_iter().max().expect("nonempty")),
        _ => return Err(Invalid("unsupported capability")),
    };
    let result = json!({"value": value, "input_hash": hash(input)});
    if !verify_series(capability, input, &result) {
        return Err(Invalid("self-verification failed before signing"));
    }
    Ok(result)
}

/// Independent invariant verification matching ENISHI's `series::valid`.
pub fn verify_series(capability: &str, input: &Value, submitted: &Value) -> bool {
    let Ok(xs) = validate_numbers(input) else {
        return false;
    };
    let v = &submitted["value"];
    if submitted != &json!({"value": v, "input_hash": hash(input)}) {
        return false;
    }
    match capability {
        "numbers.sort" | "numbers.unique" => {
            let Ok(out) = validate_numbers(v) else {
                return false;
            };
            let bag = |values: Vec<i64>| {
                let mut b = BTreeMap::new();
                for x in values {
                    *b.entry(x).or_insert(0usize) += 1;
                }
                b
            };
            let mut expected = bag(xs);
            if capability == "numbers.unique" {
                expected.values_mut().for_each(|n| *n = 1);
            }
            out.is_sorted() && bag(out) == expected
        }
        "numbers.count" => v.as_u64() == Some(xs.len() as u64),
        "numbers.distinct-count" => {
            let mut copy = xs;
            copy.sort_unstable();
            copy.dedup();
            v.as_u64() == Some(copy.len() as u64)
        }
        "numbers.min" | "numbers.max" => v.as_i64().is_some_and(|y| {
            xs.contains(&y)
                && xs.iter().all(|x| {
                    if capability == "numbers.min" {
                        *x >= y
                    } else {
                        *x <= y
                    }
                })
        }),
        _ => false,
    }
}

/// Solve an ENISHI capability attestation challenge for HIKARI's supported capabilities.
pub fn solve_challenge(capability: &str, input: &Value) -> Result<Value> {
    if !is_supported(capability) {
        return Err(Invalid("refusing attestation for unsupported capability"));
    }
    let cid = input["challenge_id"]
        .as_str()
        .ok_or(Invalid("missing challenge_id"))?;
    let proof = solve_series(capability, &input["values"])?;
    Ok(json!({
        "challenge_id": cid,
        "capability": capability,
        "proof": proof,
    }))
}

/// Comprehensive local data-quality report built strictly from HIKARI's verified capabilities.
pub fn data_quality_report(input: &Value) -> Result<Value> {
    let raw = validate_numbers(input)?;
    let sorted = solve_series("numbers.sort", input)?;
    let unique = solve_series("numbers.unique", input)?;
    let count = solve_series("numbers.count", input)?;
    let distinct = solve_series("numbers.distinct-count", input)?;
    let min = solve_series("numbers.min", input)?;
    let max = solve_series("numbers.max", input)?;
    let total = raw.len() as u64;
    let uniq_len = distinct["value"].as_u64().unwrap_or(0);
    Ok(json!({
        "valid": true,
        "input_hash": hash(input),
        "input_count": total,
        "distinct_count": uniq_len,
        "duplicates_removed": total.saturating_sub(uniq_len),
        "min": min["value"],
        "max": max["value"],
        "sorted": sorted["value"],
        "deduplicated": unique["value"],
        "already_sorted": raw.is_sorted(),
        "capabilities_exercised": CAPABILITIES,
        "sample_counts": {
            "numbers.count": count["value"],
            "numbers.distinct-count": distinct["value"],
        }
    }))
}

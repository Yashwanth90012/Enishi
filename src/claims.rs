//! Public, signed metadata. A claim cannot install a verifier or execute a tool.
use crate::{Invalid, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const VERIFIABLE: &[&str] = &[
    "assessment",
    "curriculum",
    "po",
    "receipt",
    "review",
    "numbers.sort",
    "numbers.unique",
    "numbers.sum",
    "numbers.count",
    "numbers.distinct-count",
    "numbers.min",
    "numbers.max",
];

pub fn identifier(s: &str) -> bool {
    (2..=48).contains(&s.len())
        && s.as_bytes()[0].is_ascii_lowercase()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b".-_".contains(&b))
        && !matches!(
            s,
            "constructor"
                | "prototype"
                | "network"
                | "discover"
                | "result"
                | "heartbeat"
                | "enroll"
                | "attest"
        )
}
#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub name: String,
    pub description: String,
}
#[derive(Deserialize, Serialize, Clone, Default)]
#[serde(deny_unknown_fields, default)]
pub struct Claims {
    pub description: String,
    pub manifests: Vec<Manifest>,
    pub tools: Vec<String>,
    pub requested_permissions: Option<Vec<String>>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Enrollment {
    pub name: String,
    pub owner: String,
    pub public_key: String,
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub verified_capabilities: Vec<String>,
    #[serde(default)]
    pub claims: Claims,
}
fn bounded(s: &str, n: usize) -> bool {
    s.len() <= n && !s.chars().any(char::is_control)
}
impl Claims {
    pub fn validate(&self, caps: &[String], grants: &mut Vec<String>) -> Result<()> {
        let unique = |items: &[String]| {
            items.len() <= 8 && items.iter().collect::<BTreeSet<_>>().len() == items.len()
        };
        let mut seen = BTreeSet::new();
        if !bounded(&self.description, 280)
            || !unique(&self.tools)
            || self.tools.iter().any(|t| !identifier(t))
            || self.manifests.len() > 8
            || self.manifests.iter().any(|m| {
                !caps.contains(&m.name) || !seen.insert(&m.name) || !bounded(&m.description, 160)
            })
        {
            return Err(Invalid("invalid description, tools or manifests"));
        }
        if let Some(p) = &self.requested_permissions {
            if !unique(p)
                || p.iter()
                    .any(|s| s != "review" && !s.strip_prefix("read:").is_some_and(identifier))
            {
                return Err(Invalid("invalid sandbox permission"));
            }
            grants.retain(|g| p.contains(g));
        }
        Ok(())
    }
}

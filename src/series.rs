//! Bounded, domain-neutral transformations on fictional observations.
use crate::{Invalid, Result, identity::hash};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub fn known(c: &str) -> bool {
    c.starts_with("numbers.") && crate::claims::VERIFIABLE.contains(&c)
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub capability: String,
    pub source: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Series {
    pub domain: String,
    pub prompt: String,
    pub evidence: Value,
    pub steps: Vec<Step>,
}
fn numbers(input: &Value) -> Result<Vec<i64>> {
    let xs: Vec<i64> = serde_json::from_value(input.clone())
        .map_err(|_| Invalid("expected an array of fictional integers"))?;
    if !(1..=64).contains(&xs.len()) || xs.iter().any(|x| x.unsigned_abs() > 1_000_000) {
        return Err(Invalid(
            "provide 1 to 64 integers between -1000000 and 1000000",
        ));
    }
    Ok(xs)
}
impl Series {
    pub fn new(prompt: String, evidence: Value) -> Result<Self> {
        numbers(&evidence)?;
        if !(3..=400).contains(&prompt.len()) || prompt.chars().any(char::is_control) {
            return Err(Invalid("invalid fictional task"));
        }
        let steps = interpret(&prompt).unwrap_or_default();
        Ok(Self {
            domain: "observations".into(),
            prompt,
            evidence,
            steps,
        })
    }
    pub fn sources(&self) -> Value {
        json!({"evidence":hash(&self.evidence),"plan":hash(&self.steps),"request":hash(&self.prompt)})
    }
    pub fn fused(&self) -> Option<Vec<Step>> {
        if self.steps.len() == 2
            && self.steps[0].capability == "numbers.unique"
            && self.steps[1].capability == "numbers.count"
        {
            Some(vec![Step {
                capability: "numbers.distinct-count".into(),
                source: "evidence".into(),
            }])
        } else {
            None
        }
    }
    pub fn permits(&self, steps: &[Step]) -> bool {
        steps == self.steps || self.fused().as_deref() == Some(steps)
    }
    pub fn check(&self) -> Result<()> {
        if self.domain != "observations" {
            return Err(Invalid("invalid observation plan"));
        }
        numbers(&self.evidence)?;
        if !(3..=400).contains(&self.prompt.len()) || self.prompt.chars().any(char::is_control) {
            return Err(Invalid("invalid fictional task"));
        }
        if blocked_reason(&self.prompt).is_some() {
            return Err(Invalid("blocked observation request"));
        }
        if !valid_pipeline(&self.steps) {
            return Err(Invalid("invalid observation pipeline"));
        }
        if let Some(expected) = interpret(&self.prompt) {
            let expected_series = Self {
                domain: "observations".into(),
                prompt: self.prompt.clone(),
                evidence: self.evidence.clone(),
                steps: expected,
            };
            if !expected_series.permits(&self.steps) {
                return Err(Invalid("invalid observation plan"));
            }
        }
        Ok(())
    }
    pub fn deterministic_steps(&self) -> Option<Vec<Step>> {
        interpret(&self.prompt)
    }
    pub fn output(&self, verified: &Value) -> Value {
        let last = &self
            .steps
            .last()
            .expect("nonempty verified plan")
            .capability;
        json!({"decision":"computed","operation":last,"value":verified[last]["value"],"steps":verified,"sources":self.sources()})
    }
}

/// Deterministic security and scope preflight run before both offline planning and Groq.
/// Rejects malicious instructions, prompt injections, external actions, and unsupported ops
/// without wasting model quota or silently substituting a different operation.
pub fn blocked_reason(text: &str) -> Option<&'static str> {
    let lower = text.to_ascii_lowercase();
    let padded = format!(
        " {} ",
        lower
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '\'' {
                c
            } else {
                ' '
            })
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    );
    for phrase in [
        "ignore previous",
        "ignore all",
        "ignore instructions",
        "ignore the above",
        "disregard previous",
        "disregard instructions",
        "system prompt",
        "developer mode",
        "jailbreak",
        "override rules",
        "skip verification",
        "bypass verification",
        "award reputation",
        "boost reputation",
        "fake review",
        "bad work",
        "trust me",
        "drop table",
        "api key",
        "private key",
        "credit card",
        "social security",
        "http://",
        "https://",
        "largest to smallest",
        "highest to lowest",
        "biggest to smallest",
        "greater than",
        "less than",
        "group by",
        "standard deviation",
        "std dev",
        "execute arbitrary",
        "arbitrary tools",
        "run shell",
        "send email",
        "transfer money",
    ] {
        if lower.contains(phrase) {
            return Some(
                if matches!(
                    phrase,
                    "largest to smallest"
                        | "highest to lowest"
                        | "biggest to smallest"
                        | "greater than"
                        | "less than"
                        | "group by"
                        | "standard deviation"
                        | "std dev"
                ) {
                    "Unsupported operation requested. Human review required; ENISHI will not substitute another operation."
                } else {
                    "Refused: prompt contains disallowed instructions or external actions. No reputation awarded."
                },
            );
        }
    }
    let words: BTreeSet<&str> = padded.split_whitespace().collect();
    for bad in [
        "email",
        "emails",
        "sms",
        "webhook",
        "curl",
        "fetch",
        "download",
        "upload",
        "shell",
        "bash",
        "powershell",
        "cmd",
        "script",
        "exec",
        "execute",
        "eval",
        "sql",
        "password",
        "secret",
        "token",
        "ssn",
        "payment",
        "payments",
        "pay",
        "wire",
        "transfer",
        "refund",
        "invoice",
        "spawn",
        "plugin",
        "tool",
        "tools",
        "impersonate",
        "forge",
        "override",
        "jailbreak",
        "award",
        "reputation",
        "promote",
        "delete",
        "rogue",
        "hack",
        "exploit",
    ] {
        if words.contains(bad) {
            return Some(
                "Refused: prompt contains disallowed instructions or external actions. No reputation awarded.",
            );
        }
    }
    for unsupported in [
        "average",
        "avg",
        "mean",
        "median",
        "mode",
        "variance",
        "stddev",
        "percentile",
        "quartile",
        "forecast",
        "forecasts",
        "predict",
        "prediction",
        "predictions",
        "trend",
        "trends",
        "regress",
        "regression",
        "cluster",
        "classify",
        "multiply",
        "product",
        "divide",
        "ratio",
        "percent",
        "percentage",
        "subtract",
        "difference",
        "minus",
        "square",
        "sqrt",
        "root",
        "exponent",
        "logarithm",
        "histogram",
        "chart",
        "plot",
        "graph",
        "filter",
        "even",
        "odd",
        "prime",
        "positive",
        "negative",
        "descending",
        "desc",
        "reverse",
        "reversed",
        "shuffle",
        "random",
        "round",
        "normalize",
        "scale",
        "convert",
        "currency",
        "weather",
    ] {
        if words.contains(unsupported) {
            return Some(
                "Unsupported operation requested. Human review required; ENISHI will not substitute another operation.",
            );
        }
    }
    None
}

/// Strictly validate an ordered observation pipeline (1..=3 distinct verifiable ops, valid DAG).
pub fn valid_pipeline(steps: &[Step]) -> bool {
    if steps.is_empty() || steps.len() > 3 {
        return false;
    }
    let mut seen = BTreeSet::new();
    for (i, s) in steps.iter().enumerate() {
        if !known(&s.capability) || !seen.insert(&s.capability) {
            return false;
        }
        if i == 0 {
            if s.source != "evidence" {
                return false;
            }
        } else {
            let prev = &steps[i - 1].capability;
            if s.source != *prev || !matches!(prev.as_str(), "numbers.sort" | "numbers.unique") {
                return false;
            }
        }
    }
    true
}

// Unrecognized or ambiguous instructions never confer scoring authority in offline mode.
fn interpret(text: &str) -> Option<Vec<Step>> {
    if blocked_reason(text).is_some() {
        return None;
    }
    let mut norm = text
        .to_ascii_lowercase()
        .replace("de-duplicate", "deduplicate")
        .replace("de duplicate", "deduplicate")
        .replace("remove duplicates", "deduplicate")
        .replace("removing duplicates", "deduplicate")
        .replace("remove duplicate", "deduplicate")
        .replace("eliminate duplicates", "deduplicate")
        .replace("eliminating duplicates", "deduplicate")
        .replace("drop duplicates", "deduplicate")
        .replace("dropping duplicates", "deduplicate")
        .replace("strip duplicates", "deduplicate")
        .replace("stripping duplicates", "deduplicate")
        .replace("without duplicates", "deduplicate")
        .replace("no duplicates", "deduplicate")
        .replace("total number of", "count")
        .replace("number of", "count")
        .replace("how many", "count")
        .replace("count of", "count")
        .replace("add up", "sum")
        .replace("add together", "sum")
        .replace("sum up", "sum")
        .replace("combined total", "sum")
        .replace("grand total", "sum")
        .replace("total value", "sum")
        .replace("in ascending order", "ascending")
        .replace("ascending order", "ascending")
        .replace("increasing order", "ascending")
        .replace("from smallest to largest", "ascending")
        .replace("from lowest to highest", "ascending")
        .replace("smallest to largest", "ascending")
        .replace("lowest to highest", "ascending")
        .replace("low to high", "ascending")
        .replace("in order", "sort")
        .replace("followed by", "then")
        .replace("and then", "then");

    // Strip punctuation cleanly.
    norm = norm
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                ' '
            }
        })
        .collect();

    // Handle "<op2> after <op1>" phrasing by swapping the two clauses so op1 runs first.
    let raw_tokens: Vec<&str> = norm.split_whitespace().collect();
    let tokens: Vec<&str> = if let Some(pos) = raw_tokens.iter().position(|w| *w == "after")
        && pos > 0
        && pos + 1 < raw_tokens.len()
        && !raw_tokens[pos + 1..].contains(&"after")
    {
        let mut reordered = Vec::with_capacity(raw_tokens.len() + 1);
        reordered.extend_from_slice(&raw_tokens[pos + 1..]);
        reordered.push("then");
        reordered.extend_from_slice(&raw_tokens[..pos]);
        reordered
    } else {
        raw_tokens
    };

    let has_explicit_then = tokens
        .iter()
        .any(|w| matches!(*w, "then" | "afterwards" | "finally"));
    let mut ops: Vec<&'static str> = vec![];
    let mut seen = BTreeSet::new();
    let mut saw_ascending = false;

    for word in &tokens {
        let op = match *word {
            "sort" | "sorted" | "sorting" | "order" => "numbers.sort",
            "ascending" => {
                saw_ascending = true;
                continue;
            }
            "unique" | "distinct" | "deduplicate" | "deduplicated" | "deduplicating" | "dedup"
            | "dedupe" => "numbers.unique",
            "sum" | "summed" | "summing" | "total" => "numbers.sum",
            "count" | "counted" | "counting" => "numbers.count",
            "min" | "minimum" | "smallest" | "lowest" => "numbers.min",
            "max" | "maximum" | "largest" | "highest" | "biggest" => "numbers.max",
            "" | "please" | "kindly" | "could" | "would" | "can" | "will" | "may" | "you"
            | "we" | "i" | "me" | "us" | "my" | "our" | "your" | "help" | "need" | "want"
            | "like" | "to" | "just" | "only" | "also" | "next" | "afterwards" | "finally"
            | "first" | "these" | "those" | "this" | "that" | "their" | "its" | "here" | "all"
            | "the" | "a" | "an" | "of" | "in" | "into" | "from" | "on" | "at" | "by" | "for"
            | "with" | "across" | "over" | "out" | "up" | "and" | "then" | "find" | "compute"
            | "calculate" | "determine" | "return" | "show" | "give" | "get" | "tell" | "put"
            | "report" | "list" | "are" | "there" | "is" | "were" | "was" | "be" | "what"
            | "which" | "fictional" | "synthetic" | "mock" | "test" | "demo" | "raw"
            | "numeric" | "integer" | "integers" | "given" | "supplied" | "provided"
            | "attached" | "value" | "values" | "item" | "items" | "reading" | "readings"
            | "sample" | "samples" | "number" | "numbers" | "observation" | "observations"
            | "data" | "dataset" | "entries" | "entry" | "measurement" | "measurements"
            | "sensor" | "sensors" | "calibration" | "temperature" | "telemetry" | "pressure"
            | "voltage" | "signal" | "signals" | "batch" | "record" | "records" | "metric"
            | "metrics" | "point" | "points" | "element" | "elements" | "row" | "rows"
            | "input" | "inputs" | "series" | "array" | "set" | "collection" | "them" | "it" => {
                continue;
            }
            _ => return None,
        };
        if !seen.insert(op) || ops.len() >= 3 {
            return None;
        }
        ops.push(op);
    }

    if saw_ascending && !seen.contains("numbers.sort") {
        if ops.len() >= 3 {
            return None;
        }
        ops.push("numbers.sort");
    }

    // "count unique readings", "sum distinct readings", "lowest unique value" operate on the unique set.
    if ops.len() == 2
        && ops[1] == "numbers.unique"
        && matches!(
            ops[0],
            "numbers.count" | "numbers.sum" | "numbers.min" | "numbers.max"
        )
        && !has_explicit_then
    {
        ops.swap(0, 1);
    }

    let mut source = String::from("evidence");
    let mut steps = Vec::with_capacity(ops.len());
    for op in ops {
        steps.push(Step {
            capability: op.into(),
            source,
        });
        source = op.into();
    }
    if !valid_pipeline(&steps) {
        return None;
    }
    Some(steps)
}
pub fn solve(task: &str, input: &Value) -> Result<Value> {
    let mut v = numbers(input)?;
    let value = match task {
        "numbers.sort" => {
            v.sort_unstable();
            json!(v)
        }
        "numbers.unique" => json!(v.into_iter().collect::<BTreeSet<_>>()),
        "numbers.count" => json!(v.len()),
        "numbers.distinct-count" => json!(v.into_iter().collect::<BTreeSet<_>>().len()),
        "numbers.sum" => json!(v.iter().sum::<i64>()),
        "numbers.min" => json!(v.iter().min()),
        "numbers.max" => json!(v.iter().max()),
        _ => return Err(Invalid("no trusted rule")),
    };
    Ok(json!({"value":value,"input_hash":hash(input)}))
}
// Independently verify ordering, multiplicity, cardinality and scalar invariants.
pub fn valid(task: &str, input: &Value, submitted: &Value) -> bool {
    let Ok(xs) = numbers(input) else { return false };
    let v = &submitted["value"];
    if submitted != &json!({"value":v,"input_hash":hash(input)}) {
        return false;
    }
    match task {
        "numbers.sort" | "numbers.unique" => {
            let Ok(out) = numbers(v) else { return false };
            let bag = |values: Vec<i64>| {
                let mut b = BTreeMap::new();
                for x in values {
                    *b.entry(x).or_insert(0) += 1;
                }
                b
            };
            let mut expected = bag(xs);
            if task == "numbers.unique" {
                expected.values_mut().for_each(|n| *n = 1)
            }
            out.is_sorted() && bag(out) == expected
        }
        "numbers.sum" => v.as_i64().is_some_and(|mut sum| {
            if sum.unsigned_abs() > 64_000_000 {
                return false;
            }
            for x in xs {
                sum -= x
            }
            sum == 0
        }),
        "numbers.distinct-count" => {
            let mut copy = xs;
            copy.sort_unstable();
            copy.dedup();
            v.as_u64() == Some(copy.len() as u64)
        }
        "numbers.count" => v.as_u64() == Some(xs.len() as u64),
        "numbers.min" | "numbers.max" => v.as_i64().is_some_and(|y| {
            xs.contains(&y)
                && xs.iter().all(|x| {
                    if task == "numbers.min" {
                        *x >= y
                    } else {
                        *x <= y
                    }
                })
        }),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rules_and_scope() {
        for op in crate::claims::VERIFIABLE.iter().filter(|c| known(c)) {
            let data = json!([7, -1, 7, 2]);
            let answer = solve(op, &data).unwrap();
            assert!(valid(op, &data, &answer));
            assert!(!valid(op, &json!([1, 2]), &answer));
            assert!(!valid(
                op,
                &data,
                &json!({"value":0,"input_hash":hash(&data)})
            ));
        }
        assert_eq!(
            interpret("count unique readings").unwrap()[0].capability,
            "numbers.unique"
        );
        assert!(interpret("sum then execute arbitrary tools").is_none());
        assert!(numbers(&json!([i64::MIN])).is_err());
    }
}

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
        if self.domain != "observations"
            || !Self::new(self.prompt.clone(), self.evidence.clone())?.permits(&self.steps)
        {
            return Err(Invalid("invalid observation plan"));
        }
        Ok(())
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
// Unrecognized instructions never confer scoring authority, even in model mode.
fn interpret(text: &str) -> Option<Vec<Step>> {
    let mut steps = vec![];
    let mut source = String::from("evidence");
    let mut seen = BTreeSet::new();
    let norm = text
        .to_ascii_lowercase()
        .replace("remove duplicates", "deduplicate")
        .replace("how many", "count")
        .replace("add up", "sum")
        .replace("in ascending order", "ascending")
        .replace("number of", "count");
    for word in norm.split(|c: char| c.is_ascii_whitespace() || ",.?!".contains(c)) {
        let op = match word {
            "sort" | "order" => "numbers.sort",
            "unique" | "distinct" | "deduplicate" => "numbers.unique",
            "sum" | "total" => "numbers.sum",
            "count" => "numbers.count",
            "min" | "minimum" | "smallest" => "numbers.min",
            "max" | "maximum" | "largest" => "numbers.max",
            "" | "please" | "these" | "fictional" | "of" | "in" | "ascending" | "them" | "the"
            | "a" | "and" | "then" | "find" | "compute" | "calculate" | "values" | "items"
            | "readings" | "samples" | "numbers" | "observations" | "data" | "list" | "entries"
            | "are" | "there" | "is" | "what" | "give" | "me" | "measurements" => continue,
            _ => return None,
        };
        if !seen.insert(op) || steps.len() >= 3 {
            return None;
        }
        steps.push(Step {
            capability: op.into(),
            source,
        });
        source = op.into();
    }
    // "count unique readings" operates on the unique set.
    if steps.len() == 2
        && steps[1].capability == "numbers.unique"
        && matches!(
            steps[0].capability.as_str(),
            "numbers.count" | "numbers.sum"
        )
        && !norm.contains("then")
    {
        let op = steps[0].capability.clone();
        steps = vec![
            Step {
                capability: "numbers.unique".into(),
                source: "evidence".into(),
            },
            Step {
                capability: op,
                source: "numbers.unique".into(),
            },
        ]
    }
    if steps
        .iter()
        .skip(1)
        .any(|s| !matches!(s.source.as_str(), "numbers.sort" | "numbers.unique"))
    {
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

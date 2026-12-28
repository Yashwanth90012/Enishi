use crate::{Invalid, Result, agents, identity::hash, scenarios::Case, verifier};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Domain {
    Education,
    Finance,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Workflow {
    pub domain: Domain,
    pub case: String,
}
impl Workflow {
    pub fn validate(&self) -> Result<()> {
        if matches!(
            (self.domain, self.case.as_str()),
            (Domain::Education, "standard" | "missing" | "conflict")
                | (Domain::Finance, "matching" | "missing" | "mismatch")
        ) {
            Ok(())
        } else {
            Err(Invalid("unknown fixture"))
        }
    }
    pub fn leader(&self) -> &'static str {
        match self.domain {
            Domain::Education => "coach",
            Domain::Finance => "fin",
        }
    }
    pub fn tasks(&self) -> [&'static str; 2] {
        match self.domain {
            Domain::Education => ["assessment", "curriculum"],
            Domain::Finance => ["po", "receipt"],
        }
    }
    fn finance(&self) -> Case {
        match self.case.as_str() {
            "matching" => Case::Matching,
            "missing" => Case::Missing,
            _ => Case::Mismatch,
        }
    }
    pub fn sources(&self) -> Value {
        if self.domain == Domain::Finance {
            return agents::hashes(self.finance());
        }
        let f = school();
        json!({"rubric":hash(&f["rubric"]),"answers":hash(&f["answers"][&self.case]),"catalog":hash(&f["catalog"])})
    }
    // Only the assigned tool receives its input, with verified upstream evidence.
    pub fn input(&self, task: &str, evidence: &Value) -> Value {
        match task {
            "assessment" => {
                let f = school();
                json!({"rubric":f["rubric"],"answers":f["answers"][&self.case]})
            }
            "curriculum" => {
                json!({"catalog":school()["catalog"],"assessment":evidence["assessment"]})
            }
            "po" | "receipt" => agents::source(self.finance())[task].clone(),
            _ if self.domain == Domain::Finance => {
                json!({"invoice":agents::source(self.finance())["invoice"],"evidence":evidence})
            }
            _ => json!({"learner":school()["learner"],"evidence":evidence}),
        }
    }
    // Derive the answer key independently of the worker's forward mapping.
    pub fn valid(&self, task: &str, v: &Value) -> bool {
        if self.domain == Domain::Finance {
            return verifier::valid(self.finance(), task, v);
        }
        let f = school();
        let Some(answers) = f["answers"][&self.case].as_array() else {
            return false;
        };
        let rubric = f["rubric"].as_array().expect("compiled rubric");
        if answers.len() != rubric.len() {
            return false;
        }
        let mut score = 0;
        let mut gaps = Vec::new();
        let mut plan = Vec::new();
        for (responses, question) in answers.iter().zip(rubric) {
            let Some(items) = responses.as_array() else {
                return false;
            };
            if items.len() != 1 {
                let reason = if items.is_empty() {
                    "missing answer"
                } else {
                    "conflicting answers"
                };
                let evidence = json!({"question":question["id"],"abstain":reason});
                return match task {
                    "assessment" => v == &evidence,
                    "result" => v == &json!({"decision":"abstain","evidence":evidence}),
                    _ => false,
                };
            }
            if items[0] == question["answer"] {
                score += 1;
                continue;
            }
            if items[0] != question["trap"] {
                return false;
            }
            let Some(resource) = f["catalog"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["skill"] == question["skill"])
            else {
                return false;
            };
            gaps.push(json!({
                "question":question["id"],"skill":question["skill"],
                "misconception":question["diagnosis"]
            }));
            plan.push(json!({
                "question":question["id"],"skill":question["skill"],
                "resource":resource["resource"],"activity":resource["activity"]
            }));
        }
        let assessment = json!({"score":score,"total":rubric.len(),"gaps":gaps});
        let plan = json!(plan);
        match task {
            "assessment" => v == &assessment,
            "curriculum" => v == &plan,
            "result" => {
                v == &json!({"decision":"learning-plan","learner":f["learner"],"assessment":assessment,"steps":plan,"assessment_hash":hash(&assessment),"curriculum_hash":hash(&plan)})
            }
            _ => false,
        }
    }
}
fn school() -> Value {
    serde_json::from_str(include_str!("../fixtures/education.json"))
        .expect("compiled teaching fixture")
}

pub fn solve(task: &str, input: &Value) -> Result<Value> {
    if crate::series::known(task) {
        return crate::series::solve(task, input);
    }
    let evidence = &input["evidence"];
    match task {
        "assessment" => {
            let rubric = input["rubric"]
                .as_array()
                .ok_or(Invalid("missing rubric"))?;
            let mut gaps = vec![];
            for (i, row) in rubric.iter().enumerate() {
                let answers = input["answers"][i]
                    .as_array()
                    .ok_or(Invalid("missing answers"))?;
                if answers.len() != 1 {
                    return Ok(
                        json!({"abstain":if answers.is_empty(){"missing answer"}else{"conflicting answers"},"question":row["id"]}),
                    );
                }
                if answers[0] != row["answer"] {
                    if answers[0] != row["trap"] {
                        return Err(Invalid("unmapped answer"));
                    }
                    gaps.push(json!({"question":row["id"],"skill":row["skill"],"misconception":row["diagnosis"]}));
                }
            }
            Ok(json!({"score":rubric.len()-gaps.len(),"total":rubric.len(),"gaps":gaps}))
        }
        "curriculum" => {
            let catalog = input["catalog"]
                .as_array()
                .ok_or(Invalid("missing catalog"))?;
            let mut steps = vec![];
            for gap in input["assessment"]["gaps"]
                .as_array()
                .ok_or(Invalid("missing assessment"))?
            {
                let mut step = catalog
                    .iter()
                    .find(|item| item["skill"] == gap["skill"])
                    .ok_or(Invalid("no approved resource"))?
                    .clone();
                step["question"] = gap["question"].clone();
                steps.push(step)
            }
            Ok(json!(steps))
        }
        "po" | "receipt" => Ok(input.clone()),
        "result" if !input["invoice"].is_null() => Ok(agents::reconcile(
            &input["invoice"],
            &evidence["po"],
            &evidence["receipt"],
        )),
        "result" => {
            let a = &evidence["assessment"];
            let skills = &evidence["curriculum"];
            if a.get("abstain").is_some() {
                return Ok(json!({"decision":"abstain","evidence":a}));
            }
            Ok(
                json!({"decision":"learning-plan","learner":input["learner"],"assessment":a,"steps":skills,"assessment_hash":hash(a),"curriculum_hash":hash(skills)}),
            )
        }
        _ => Err(Invalid("unknown tool")),
    }
}

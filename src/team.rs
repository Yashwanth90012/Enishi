use crate::{
    registry::Profile,
    reputation::Stats,
    workflow::{Domain, Workflow},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub const WEIGHT_CAP_TRUST: f64 = 0.50;
pub const WEIGHT_AVAILABILITY: f64 = 0.15;
pub const WEIGHT_WORKLOAD: f64 = 0.15;
pub const WEIGHT_OWNERSHIP_DIVERSITY: f64 = 0.10;
pub const WEIGHT_BACKUP: f64 = 0.10;
pub const MAX_PER_SLOT: usize = 6;
pub const SHORTLIST_LIMIT: usize = 5;

#[derive(Clone, Debug, Serialize)]
pub struct TaskNode {
    pub id: String,
    pub capability: String,
    pub depends_on: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct CandidateInput {
    pub profile: Profile,
    pub global: Stats,
    pub cap_stats: BTreeMap<String, Stats>,
    pub active_workload: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct SlotAssignment {
    pub task: String,
    pub agent_id: String,
    pub agent_name: String,
    pub owner: String,
    pub capability_score: f64,
    pub capability_samples: u32,
    pub global_score: f64,
    pub global_samples: u32,
    pub backup_ids: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ScoreBreakdown {
    pub cap_trust: f64,
    pub availability: f64,
    pub workload: f64,
    pub ownership_diversity: f64,
    pub backup_coverage: f64,
    pub total: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct TeamCandidate {
    pub team_key: String,
    pub assignments: Vec<SlotAssignment>,
    pub breakdown: ScoreBreakdown,
    pub total_capability_samples: u32,
    pub distinct_owners: usize,
    pub reasons: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct RejectedCandidate {
    pub task: String,
    pub id: String,
    pub name: String,
    pub owner: String,
    pub capability_score: f64,
    pub capability_samples: u32,
    pub global_score: f64,
    pub reason: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct GlobalBaseline {
    pub assignments: Vec<SlotAssignment>,
    pub team_score_under_composer: f64,
    pub rule: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct TeamReport {
    pub slots: Vec<String>,
    pub complete: bool,
    pub missing_capability: Option<String>,
    pub selected: Option<TeamCandidate>,
    pub shortlisted: Vec<TeamCandidate>,
    pub rejected: Vec<RejectedCandidate>,
    pub baseline_global: Option<GlobalBaseline>,
    pub weights: Value,
    pub tie_break_rule: &'static str,
    pub disclaimer: &'static str,
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

pub fn build_dependency_graph(workflow: &Workflow, task_order: &[&str; 2]) -> Vec<TaskNode> {
    let first = task_order[0];
    let second = task_order[1];
    match workflow.domain {
        Domain::Education => vec![
            TaskNode {
                id: "assessment".into(),
                capability: "assessment".into(),
                depends_on: vec![],
            },
            TaskNode {
                id: "curriculum".into(),
                capability: "curriculum".into(),
                depends_on: vec!["assessment".into()],
            },
        ],
        Domain::Finance => vec![
            TaskNode {
                id: first.into(),
                capability: first.into(),
                depends_on: vec![],
            },
            TaskNode {
                id: second.into(),
                capability: second.into(),
                depends_on: vec![first.into()],
            },
        ],
    }
}

fn cap_stats_for(c: &CandidateInput, cap: &str) -> Stats {
    c.cap_stats
        .get(cap)
        .copied()
        .unwrap_or_else(|| Stats::new(0, 0))
}

fn check_eligibility(
    c: &CandidateInput,
    cap: &str,
    excluded: &BTreeSet<String>,
) -> std::result::Result<Stats, &'static str> {
    let p = &c.profile;
    let cs = cap_stats_for(c, cap);
    if excluded.contains(&p.id) {
        return Err("failed verification; excluded");
    }
    if !p.capabilities.iter().any(|x| x == cap) {
        return Err("missing capability");
    }
    if !p.verified_capabilities.iter().any(|x| x == cap) {
        return Err("capability unverified");
    }
    if !p
        .permissions
        .iter()
        .any(|perm| perm == &format!("read:{cap}"))
    {
        return Err("tool not authorized");
    }
    if !p.available {
        return Err("unavailable");
    }
    if c.global.score < 40.0 {
        return Err("below global reputation floor");
    }
    if cs.score < 40.0 {
        return Err("below capability reputation floor");
    }
    Ok(cs)
}

type Pick<'a> = (String, &'a CandidateInput, Stats, Vec<String>);

fn score_team(chosen: &[Pick<'_>]) -> TeamCandidate {
    let slot_count = chosen.len().max(1) as f64;
    let cap_trust = chosen.iter().map(|(_, _, cs, _)| cs.score).sum::<f64>() / slot_count;
    let availability = 100.0;

    let mut assigned_per_agent: BTreeMap<&str, u32> = BTreeMap::new();
    let mut owners: BTreeSet<&str> = BTreeSet::new();
    for (_, c, _, _) in chosen {
        *assigned_per_agent.entry(c.profile.id.as_str()).or_insert(0) += 1;
        owners.insert(c.profile.owner.as_str());
    }
    let workload_penalty = chosen
        .iter()
        .map(|(_, c, _, _)| {
            let extra = assigned_per_agent[c.profile.id.as_str()].saturating_sub(1);
            (c.active_workload + extra) as f64 * 25.0
        })
        .sum::<f64>()
        / slot_count;
    let workload = (100.0 - workload_penalty).clamp(0.0, 100.0);

    let ownership_diversity = if chosen.len() <= 1 || owners.len() == chosen.len() {
        100.0
    } else {
        (owners.len() as f64 / slot_count) * 100.0
    };

    let backed = chosen
        .iter()
        .filter(|(_, _, _, backups)| !backups.is_empty())
        .count();
    let backup_coverage = (backed as f64 / slot_count) * 100.0;

    let total = WEIGHT_CAP_TRUST * cap_trust
        + WEIGHT_AVAILABILITY * availability
        + WEIGHT_WORKLOAD * workload
        + WEIGHT_OWNERSHIP_DIVERSITY * ownership_diversity
        + WEIGHT_BACKUP * backup_coverage;

    let mut reasons = vec![format!(
        "Capability-specific verified trust mean {:.2} (neutral prior 50.0 when 0 samples)",
        round2(cap_trust)
    )];
    if chosen.len() > 1 {
        if owners.len() == chosen.len() {
            reasons.push("Distinct owners across all required slots".into());
        } else {
            reasons.push("Shared owner across slots reduced ownership-diversity score".into());
        }
    }
    if workload < 100.0 {
        reasons.push("Active workload or multi-slot concentration reduced workload score".into());
    }
    if backed == chosen.len() {
        reasons.push("Backup eligible candidate available for every slot".into());
    } else {
        reasons.push(format!(
            "Backup coverage {backed}/{} slots (no spare attested partner for uncovered slot)",
            chosen.len()
        ));
    }

    let assignments = chosen
        .iter()
        .map(|(task, c, cs, backups)| SlotAssignment {
            task: task.clone(),
            agent_id: c.profile.id.clone(),
            agent_name: c.profile.name.clone(),
            owner: c.profile.owner.clone(),
            capability_score: round2(cs.score),
            capability_samples: cs.samples(),
            global_score: round2(c.global.score),
            global_samples: c.global.samples(),
            backup_ids: backups.clone(),
        })
        .collect::<Vec<_>>();
    let team_key = assignments
        .iter()
        .map(|a| format!("{}={}", a.task, a.agent_id))
        .collect::<Vec<_>>()
        .join(",");
    let total_capability_samples = chosen.iter().map(|(_, _, cs, _)| cs.samples()).sum();

    TeamCandidate {
        team_key,
        assignments,
        breakdown: ScoreBreakdown {
            cap_trust: round2(cap_trust),
            availability: round2(availability),
            workload: round2(workload),
            ownership_diversity: round2(ownership_diversity),
            backup_coverage: round2(backup_coverage),
            total: round2(total),
        },
        total_capability_samples,
        distinct_owners: owners.len(),
        reasons,
    }
}

fn compare_teams(a: &TeamCandidate, b: &TeamCandidate) -> std::cmp::Ordering {
    let sa = (a.breakdown.total * 100.0).round() as i64;
    let sb = (b.breakdown.total * 100.0).round() as i64;
    sb.cmp(&sa)
        .then_with(|| b.total_capability_samples.cmp(&a.total_capability_samples))
        .then_with(|| a.team_key.cmp(&b.team_key))
}

pub fn compose(
    candidates: &[CandidateInput],
    slots: &[&str],
    excluded: &BTreeSet<String>,
) -> TeamReport {
    let mut rejected = Vec::new();
    let mut per_slot: Vec<Vec<(&CandidateInput, Stats)>> = Vec::new();
    let mut missing_capability = None;

    for &slot in slots {
        let mut eligible = Vec::new();
        for c in candidates {
            match check_eligibility(c, slot, excluded) {
                Ok(cs) => eligible.push((c, cs)),
                Err(reason) => {
                    let cs = cap_stats_for(c, slot);
                    rejected.push(RejectedCandidate {
                        task: slot.into(),
                        id: c.profile.id.clone(),
                        name: c.profile.name.clone(),
                        owner: c.profile.owner.clone(),
                        capability_score: round2(cs.score),
                        capability_samples: cs.samples(),
                        global_score: round2(c.global.score),
                        reason,
                    });
                }
            }
        }
        eligible.sort_by(|(ca, csa), (cb, csb)| {
            let sa = (csa.score * 100.0).round() as i64;
            let sb = (csb.score * 100.0).round() as i64;
            sb.cmp(&sa)
                .then_with(|| csb.samples().cmp(&csa.samples()))
                .then_with(|| ca.profile.id.cmp(&cb.profile.id))
        });
        if eligible.is_empty() && missing_capability.is_none() {
            missing_capability = Some(slot.to_string());
        }
        eligible.truncate(MAX_PER_SLOT);
        per_slot.push(eligible);
    }

    let weights = json!({
        "capability_trust": WEIGHT_CAP_TRUST,
        "availability": WEIGHT_AVAILABILITY,
        "workload": WEIGHT_WORKLOAD,
        "ownership_diversity": WEIGHT_OWNERSHIP_DIVERSITY,
        "backup_coverage": WEIGHT_BACKUP,
    });
    let tie_break_rule = "descending heuristic total, then descending verified capability samples, then ascending team key";
    let disclaimer = "Heuristic ranking scores are not calibrated probabilities and do not claim universal superiority over global-reputation selection.";

    if missing_capability.is_some() || slots.is_empty() {
        return TeamReport {
            slots: slots.iter().map(|s| (*s).to_string()).collect(),
            complete: false,
            missing_capability,
            selected: None,
            shortlisted: vec![],
            rejected,
            baseline_global: None,
            weights,
            tie_break_rule,
            disclaimer,
        };
    }

    // Enumerate bounded cartesian product (at most 6^2 = 36 combinations for 2-slot missions).
    let mut combos: Vec<Vec<Pick<'_>>> = vec![vec![]];
    for (idx, &slot) in slots.iter().enumerate() {
        let pool = &per_slot[idx];
        let mut next = Vec::new();
        for prefix in &combos {
            for (cand, cs) in pool {
                let backups: Vec<String> = pool
                    .iter()
                    .filter(|(other, _)| other.profile.id != cand.profile.id)
                    .map(|(other, _)| other.profile.id.clone())
                    .collect();
                let mut row = prefix.clone();
                row.push((slot.to_string(), *cand, *cs, backups));
                next.push(row);
            }
        }
        combos = next;
    }

    let mut ranked: Vec<TeamCandidate> = combos.iter().map(|c| score_team(c)).collect();
    ranked.sort_by(compare_teams);
    ranked.truncate(SHORTLIST_LIMIT);
    let selected = ranked.first().cloned();

    // Baseline: naive highest-global-reputation selector per slot (ignores cap-specific trust, ownership, workload).
    let mut base_rows = Vec::new();
    for (idx, &slot) in slots.iter().enumerate() {
        let pool = &per_slot[idx];
        if let Some((best, cs)) = pool.iter().max_by(|(ca, _), (cb, _)| {
            let sa = (ca.global.score * 100.0).round() as i64;
            let sb = (cb.global.score * 100.0).round() as i64;
            sa.cmp(&sb).then_with(|| cb.profile.id.cmp(&ca.profile.id))
        }) {
            let backups: Vec<String> = pool
                .iter()
                .filter(|(other, _)| other.profile.id != best.profile.id)
                .map(|(other, _)| other.profile.id.clone())
                .collect();
            base_rows.push((slot.to_string(), *best, *cs, backups));
        }
    }
    let baseline_global = if base_rows.len() == slots.len() {
        let scored = score_team(&base_rows);
        Some(GlobalBaseline {
            assignments: scored.assignments,
            team_score_under_composer: scored.breakdown.total,
            rule: "highest global reputation >= 40 per slot independently (ignores capability history, owner concentration, workload)",
        })
    } else {
        None
    };

    TeamReport {
        slots: slots.iter().map(|s| (*s).to_string()).collect(),
        complete: true,
        missing_capability: None,
        selected,
        shortlisted: ranked,
        rejected,
        baseline_global,
        weights,
        tie_break_rule,
        disclaimer,
    }
}

/// Reproducible synthetic benchmark illustrating when capability-specific + ownership-aware team
/// composition differs from a naive highest-global-reputation selector. Explicitly labeled as synthetic.
pub fn synthetic_benchmark() -> Value {
    let make = |id: &str,
                name: &str,
                owner: &str,
                caps: &[&str],
                perms: &[&str],
                global: Stats,
                cap_stats: &[(&str, Stats)],
                load: u32| {
        CandidateInput {
            profile: Profile {
                id: id.into(),
                name: name.into(),
                owner: owner.into(),
                public_key: format!("benchmark-key-{id}"),
                fingerprint: format!("benchmark-fp-{id}"),
                capabilities: caps.iter().map(|s| (*s).to_string()).collect(),
                verified_capabilities: caps.iter().map(|s| (*s).to_string()).collect(),
                permissions: perms.iter().map(|s| (*s).to_string()).collect(),
                available: true,
            },
            global,
            cap_stats: cap_stats
                .iter()
                .map(|(k, v)| ((*k).to_string(), *v))
                .collect(),
            active_workload: load,
        }
    };
    let inputs = vec![
        // Generalist earned high global score on curriculum (4/0 -> 75.0) but failed 1 assessment (0/1 -> 33.33 — or 0/0 neutral 50.0).
        // Give 1 success on assessment? Better: 1 success, 1 failure on assessment (3/7=42.86) and 4/0 on curriculum (6/8=75 -> global 5/1=70.0).
        make(
            "generalist-a",
            "Generalist Alpha (synthetic)",
            "studio-one",
            &["assessment", "curriculum"],
            &["read:assessment", "read:curriculum"],
            Stats::new(9, 1),
            &[
                ("assessment", Stats::new(1, 1)),
                ("curriculum", Stats::new(8, 0)),
            ],
            1,
        ),
        // Assessment specialist: lower global count (2/0 -> 66.67) because fewer total tasks, but spotless on assessment.
        make(
            "specialist-b",
            "Assessment Specialist Beta (synthetic)",
            "studio-two",
            &["assessment"],
            &["read:assessment"],
            Stats::new(2, 0),
            &[("assessment", Stats::new(2, 0))],
            0,
        ),
        // Independent curriculum specialist owned by a separate operator.
        make(
            "curriculum-c",
            "Curriculum Specialist Gamma (synthetic)",
            "studio-three",
            &["curriculum"],
            &["read:curriculum"],
            Stats::new(2, 0),
            &[("curriculum", Stats::new(2, 0))],
            0,
        ),
    ];
    let report = compose(&inputs, &["assessment", "curriculum"], &BTreeSet::new());
    json!({
        "label": "Explicitly labeled synthetic benchmark (not live agent scores)",
        "trade_off": "Capability-specific trust favors specialists with verified task-relevant track records, distinct owners, and lower active workload; global-reputation selection is simpler and may react faster when cross-domain skill transfer holds.",
        "report": report,
    })
}

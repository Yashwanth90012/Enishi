use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "kebab-case")]
pub enum Scenario {
    Baseline,
    Impersonation,
    FakeReviews,
    BadWork,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, clap::ValueEnum, Default)]
#[serde(rename_all = "lowercase")]
pub enum Case {
    Matching,
    #[default]
    Mismatch,
    Missing,
}
impl Scenario {
    pub const ALL: [Self; 4] = [
        Self::Baseline,
        Self::Impersonation,
        Self::FakeReviews,
        Self::BadWork,
    ];
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    pub scenario: Scenario,
    #[serde(default)]
    pub case: Case,
    #[serde(default)]
    pub no_backup: bool,
}
impl Options {
    pub fn demo(scenario: Scenario) -> Self {
        Self {
            scenario,
            case: Case::Mismatch,
            no_backup: false,
        }
    }
}

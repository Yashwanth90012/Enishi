use crate::{Invalid, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{future::Future, time::Duration};

#[derive(Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub first: First,
    pub explanation: String,
}
#[derive(Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum First {
    Po,
    Receipt,
}
impl Plan {
    pub fn tasks(&self) -> [&'static str; 2] {
        match self.first {
            First::Po => ["po", "receipt"],
            First::Receipt => ["receipt", "po"],
        }
    }
    pub fn parse(s: &str) -> Result<Self> {
        let p: Self = serde_json::from_str(s).map_err(|_| Invalid("invalid reasoning JSON"))?;
        if p.explanation.trim().is_empty()
            || p.explanation.len() > 300
            || p.explanation.chars().any(char::is_control)
        {
            return Err(Invalid("invalid explanation"));
        }
        Ok(p)
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct ReasoningStatus {
    pub mode: &'static str,
    pub provider_configured: bool,
    pub hosted_ai_enabled: bool,
    pub model: Option<String>,
    pub calls_used: u32,
    pub calls_budget: u32,
}

#[derive(Clone, Debug)]
pub struct ProviderConfig {
    api_key: String,
    pub model: String,
    pub base_url: String,
    pub hosted_enabled: bool,
    pub budget_per_session: u32,
}

impl ProviderConfig {
    /// Reads optional server-side LLM configuration. Never falls back to paid calls automatically.
    pub fn from_env() -> Option<Self> {
        let api_key = std::env::var("ENISHI_LLM_API_KEY")
            .or_else(|_| std::env::var("DEEPSEEK_API_KEY"))
            .ok()
            .filter(|s| !s.trim().is_empty())?;
        let model = std::env::var("ENISHI_LLM_MODEL")
            .or_else(|_| std::env::var("DEEPSEEK_MODEL"))
            .ok()
            .filter(|s| !s.trim().is_empty())?;
        let base_url = std::env::var("ENISHI_LLM_BASE_URL")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "https://api.deepseek.com".into());
        if !base_url.starts_with("https://") {
            return None;
        }
        let hosted_enabled = std::env::var("ENISHI_ENABLE_HOSTED_AI").as_deref() == Ok("1");
        let budget_per_session = std::env::var("ENISHI_AI_BUDGET_PER_SESSION")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .map(|n| n.min(12))
            .unwrap_or(if hosted_enabled { 6 } else { 0 });
        Some(Self {
            api_key,
            model,
            base_url: base_url.trim_end_matches('/').to_string(),
            hosted_enabled,
            budget_per_session,
        })
    }
    pub fn status(calls_used: u32) -> ReasoningStatus {
        match Self::from_env() {
            Some(cfg) if cfg.hosted_enabled && cfg.budget_per_session > 0 => ReasoningStatus {
                mode: "offline",
                provider_configured: true,
                hosted_ai_enabled: true,
                model: Some(cfg.model),
                calls_used,
                calls_budget: cfg.budget_per_session,
            },
            Some(cfg) => ReasoningStatus {
                mode: "offline",
                provider_configured: true,
                hosted_ai_enabled: false,
                model: Some(cfg.model),
                calls_used,
                calls_budget: 0,
            },
            None => ReasoningStatus {
                mode: "offline",
                provider_configured: false,
                hosted_ai_enabled: false,
                model: None,
                calls_used: 0,
                calls_budget: 0,
            },
        }
    }
    async fn complete_json(&self, system: &str, user: &str, max_tokens: u32) -> Result<String> {
        let failed = |_: reqwest::Error| Invalid("AI provider request failed");
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(12))
            .build()
            .map_err(failed)?;
        let url = format!("{}/chat/completions", self.base_url);
        let reply: Value = client
            .post(url)
            .bearer_auth(&self.api_key)
            .json(&json!({
                "model": self.model,
                "messages": [
                    {"role": "system", "content": system},
                    {"role": "user", "content": user}
                ],
                "response_format": {"type": "json_object"},
                "max_tokens": max_tokens.clamp(64, 512)
            }))
            .send()
            .await
            .map_err(failed)?
            .error_for_status()
            .map_err(failed)?
            .json()
            .await
            .map_err(failed)?;
        let choice = &reply["choices"][0];
        if choice["finish_reason"] != "stop" {
            return Err(Invalid("incomplete AI reasoning"));
        }
        choice["message"]["content"]
            .as_str()
            .map(ToOwned::to_owned)
            .ok_or(Invalid("missing AI content"))
    }
    pub async fn coordinate(
        &self,
        domain: &str,
        allowed_tasks: &[&str],
    ) -> Result<CoordinatorPlan> {
        let prompt = format!(
            "Domain: {domain}. Allowed tasks: {}. Return JSON with exactly first_task and rationale (one short sentence, under 220 chars).",
            allowed_tasks.join(", ")
        );
        let raw = self
            .complete_json(
                "You are an ENISHI coordinator planning deterministic evidence checks. Output strict JSON only.",
                &prompt,
                256,
            )
            .await?;
        CoordinatorPlan::parse(&raw, allowed_tasks)
    }
    pub async fn synthesize(&self, domain: &str, verified_summary: &str) -> Result<SynthesisNote> {
        let prompt = format!(
            "Domain: {domain}. Verified evidence (immutable facts): {verified_summary}. Return JSON with exactly plan_summary (under 240 chars) and key_risk (under 180 chars). Do not invent numbers."
        );
        let raw = self
            .complete_json(
                "You summarize already-verified multi-agent evidence concisely. Never alter verified calculations. Output strict JSON only.",
                &prompt,
                320,
            )
            .await?;
        SynthesisNote::parse(&raw)
    }
}

fn check_text(s: &str, max_len: usize, label: &'static str) -> Result<()> {
    if s.trim().is_empty() || s.len() > max_len || s.chars().any(char::is_control) {
        return Err(Invalid(label));
    }
    Ok(())
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct CoordinatorPlan {
    pub first_task: String,
    pub rationale: String,
}
impl CoordinatorPlan {
    pub fn parse(s: &str, allowed_tasks: &[&str]) -> Result<Self> {
        let p: Self = serde_json::from_str(s).map_err(|_| Invalid("invalid coordinator JSON"))?;
        if !allowed_tasks.contains(&p.first_task.as_str()) {
            return Err(Invalid("disallowed task in AI plan"));
        }
        check_text(&p.rationale, 260, "invalid coordinator rationale")?;
        Ok(p)
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct SpecialistNote {
    pub summary: String,
    pub confidence: String,
}
impl SpecialistNote {
    pub fn parse(s: &str) -> Result<Self> {
        let n: Self = serde_json::from_str(s).map_err(|_| Invalid("invalid specialist JSON"))?;
        check_text(&n.summary, 240, "invalid specialist summary")?;
        if !matches!(n.confidence.as_str(), "high" | "medium" | "low") {
            return Err(Invalid("invalid confidence level"));
        }
        Ok(n)
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct SynthesisNote {
    pub plan_summary: String,
    pub key_risk: String,
}
impl SynthesisNote {
    pub fn parse(s: &str) -> Result<Self> {
        let n: Self = serde_json::from_str(s).map_err(|_| Invalid("invalid synthesis JSON"))?;
        check_text(&n.plan_summary, 280, "invalid synthesis summary")?;
        check_text(&n.key_risk, 200, "invalid synthesis risk")?;
        Ok(n)
    }
}

pub trait Reasoner: Send + Sync {
    fn mode(&self) -> &'static str;
    fn plan(&self) -> impl Future<Output = Result<Plan>> + Send;
}
pub struct Offline;
impl Reasoner for Offline {
    fn mode(&self) -> &'static str {
        "offline"
    }
    async fn plan(&self) -> Result<Plan> {
        Ok(Plan{first:First::Po,explanation:"Check ordered price and quantity first, then compare delivered units with the invoice.".into()})
    }
}
pub struct DeepSeek;
impl Reasoner for DeepSeek {
    fn mode(&self) -> &'static str {
        "deepseek"
    }
    async fn plan(&self) -> Result<Plan> {
        let key = std::env::var("DEEPSEEK_API_KEY")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .ok_or(Invalid("missing DEEPSEEK_API_KEY"))?;
        let model =
            std::env::var("DEEPSEEK_MODEL").map_err(|_| Invalid("missing DEEPSEEK_MODEL"))?;
        let failed = |_: reqwest::Error| Invalid("DeepSeek request failed");
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(failed)?;
        let reply:Value=client.post("https://api.deepseek.com/chat/completions").bearer_auth(&key)
 .json(&json!({"model":model,"messages":[{"role":"user","content":"Plan a synthetic invoice reconciliation. Return JSON only with exactly first (po or receipt) and explanation (one short sentence under 200 characters). Both documents will be checked. Choose an order."}],"response_format":{"type":"json_object"},"max_tokens":1024}))
 .send().await.map_err(failed)?.error_for_status().map_err(failed)?.json().await.map_err(failed)?;
        let choice = &reply["choices"][0];
        if choice["finish_reason"] != "stop" {
            return Err(Invalid("incomplete reasoning"));
        }
        Plan::parse(
            choice["message"]["content"]
                .as_str()
                .ok_or(Invalid("no plan"))?,
        )
    }
}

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

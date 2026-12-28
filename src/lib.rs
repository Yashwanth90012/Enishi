pub mod agents;
pub mod api;
pub mod coordinator;
pub mod discovery;
pub mod identity;
mod launcher;
pub mod live;
pub mod passport;
pub mod reasoning;
pub mod receipts;
pub mod registry;
pub mod reputation;
pub mod scenarios;
pub mod team;
pub mod verifier;
pub mod wire;
pub mod worker;
pub mod workflow;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(&'static str),
    #[error("database: {0}")]
    Storage(#[from] rusqlite::Error),
    #[error("file: {0}")]
    File(#[from] std::io::Error),
    #[error("invalid JSON: {0}")]
    Json(#[from] serde_json::Error),
}
pub type Result<T> = std::result::Result<T, Error>;
pub use Error::Invalid;

pub mod claims;
pub mod series;

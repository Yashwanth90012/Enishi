use crate::passport::{self, MESSAGE, Passport, Proof};
use crate::{Invalid, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
pub fn hash(x: &impl Serialize) -> String {
    hex::encode(Sha256::digest(
        serde_json::to_vec(x).expect("serializable domain value"),
    ))
}
pub fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("OS randomness unavailable");
    bytes
}
pub fn id() -> String {
    hex::encode(random::<16>())
}
pub fn now() -> u64 {
    std::time::UNIX_EPOCH
        .elapsed()
        .unwrap_or_default()
        .as_secs()
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Header {
    pub sender: String,
    pub recipient: String,
    pub run: String,
    pub action: String,
    pub nonce: String,
    pub expires: u64,
    pub payload_hash: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Message {
    pub header: Header,
    pub payload: Value,
    pub signature: Proof,
}
impl Message {
    pub fn new(
        key: &Passport,
        sender: &str,
        recipient: &str,
        run: &str,
        action: &str,
        payload: Value,
    ) -> Self {
        let header = Header {
            sender: sender.into(),
            recipient: recipient.into(),
            run: run.into(),
            action: action.into(),
            nonce: id(),
            expires: now() + 60,
            payload_hash: hash(&payload),
        };
        Self {
            signature: key.sign(MESSAGE, &header),
            header,
            payload,
        }
    }
    pub fn authenticate(&self, key: &str, run: &str) -> Result<()> {
        passport::verify(key, MESSAGE, &self.header, &self.signature)?;
        if self.header.payload_hash != hash(&self.payload) {
            return Err(Invalid("payload modified"));
        }
        if self.header.nonce.len() != 32
            || !self
                .header
                .nonce
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            return Err(Invalid("invalid nonce"));
        }
        if self.header.run != run || self.header.expires <= now() {
            return Err(Invalid("expired or wrong run"));
        }
        Ok(())
    }
}

#[test]
fn valid_signature_cannot_override_expiry() {
    let key = Passport::generate();
    let public = key.public().to_owned();
    let mut message = Message::new(&key, "a", "b", "demo", "request", Value::Null);
    message.header.expires = now();
    message.signature = key.sign(MESSAGE, &message.header);
    assert!(matches!(
        message.authenticate(&public, "demo"),
        Err(Invalid("expired or wrong run"))
    ));
}

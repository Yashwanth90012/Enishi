//! ENISHI agent protocol & Quantum Trust Passport (enishi-v2:ed25519+ml-dsa-65).
//! Matches ENISHI's wire format, domain separation, and mandatory dual signatures.
use crate::{Error::Invalid, Result};
use curve25519_dalek::edwards::CompressedEdwardsY;
use ed25519_dalek::{Signer, VerifyingKey};
use libcrux_ml_dsa::ml_dsa_65 as pq;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use zeroize::Zeroize;

pub const PROTOCOL_VERSION: &str = "enishi-agent-v1";
pub const POLICY: &str = "enishi-v2:ed25519+ml-dsa-65";
pub const MESSAGE_DOMAIN: &str = "enishi/agent-message/v2";
pub const MAX_BODY_BYTES: usize = 16_384;

pub fn hash(x: &impl Serialize) -> String {
    hex::encode(Sha256::digest(
        serde_json::to_vec(x).expect("serializable protocol value"),
    ))
}

pub fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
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

pub fn open_agent_id(public_key: &str) -> String {
    format!("ext-{}", &hash(&public_key)[..10])
}

pub fn valid_identifier(s: &str) -> bool {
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

pub fn valid_label(s: &str, max_len: usize) -> bool {
    let t = s.trim();
    t.len() >= 2
        && t.len() <= max_len
        && !t
            .chars()
            .any(|c| c.is_control() || !(c.is_ascii_alphanumeric() || " -_.".contains(c)))
}

fn bounded_text(s: &str, max_len: usize) -> bool {
    s.len() <= max_len && !s.chars().any(char::is_control)
}

fn decode_hex<const N: usize>(s: &str) -> Result<[u8; N]> {
    if s.len() != N * 2 || s.bytes().any(|b| b.is_ascii_uppercase()) {
        return Err(Invalid("invalid authentication encoding"));
    }
    let mut bytes = [0u8; N];
    hex::decode_to_slice(s, &mut bytes).map_err(|_| Invalid("invalid authentication hex"))?;
    Ok(bytes)
}

fn split_pin(pin: &str) -> Result<(&str, &str)> {
    let (ed, pq_hex) = pin
        .strip_prefix(POLICY)
        .and_then(|s| s.strip_prefix('.'))
        .and_then(|s| s.split_once('.'))
        .ok_or(Invalid("invalid public key policy"))?;
    if ed.len() != 64 || pq_hex.len() != 3904 {
        return Err(Invalid("invalid public key length"));
    }
    Ok((ed, pq_hex))
}

pub fn canonical(domain: &str, pin: &str, data: &impl Serialize) -> Vec<u8> {
    serde_json::to_vec(&(domain, POLICY, hash(&pin), data)).expect("serializable protocol object")
}

/// Hybrid Ed25519 + ML-DSA-65 identity held strictly inside HIKARI's process.
/// ML-DSA private key bytes are zeroized on drop.
pub struct Passport {
    ed: ed25519_dalek::SigningKey,
    pq: Box<pq::MLDSA65KeyPair>,
    public: String,
    agent_id: String,
    fingerprint: String,
}

impl Drop for Passport {
    fn drop(&mut self) {
        self.pq.signing_key.as_mut_slice().zeroize();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Proof {
    pub policy: String,
    pub ed25519: String,
    pub ml_dsa_65: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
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

impl Passport {
    pub fn generate() -> Self {
        let ed = ed25519_dalek::SigningKey::from_bytes(&random());
        let pq = Box::new(pq::generate_key_pair(random()));
        let public = format!(
            "{POLICY}.{}.{}",
            hex::encode(ed.verifying_key().as_bytes()),
            hex::encode(pq.verification_key.as_slice())
        );
        let agent_id = open_agent_id(&public);
        let fingerprint = hash(&public);
        Self {
            ed,
            pq,
            public,
            agent_id,
            fingerprint,
        }
    }

    pub fn public_key(&self) -> &str {
        &self.public
    }

    pub fn agent_id(&self) -> &str {
        &self.agent_id
    }

    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    pub fn sign(&self, domain: &str, data: &impl Serialize) -> Proof {
        let bytes = canonical(domain, &self.public, data);
        let classical = self.ed.sign(&bytes);
        let quantum =
            pq::sign(&self.pq.signing_key, &bytes, b"", random()).expect("ML-DSA signing failed");
        Proof {
            policy: POLICY.into(),
            ed25519: hex::encode(classical.to_bytes()),
            ml_dsa_65: hex::encode(quantum.as_slice()),
        }
    }

    /// Sign a message with a fresh Ed25519 signature over modified data while keeping the
    /// original ML-DSA-65 signature (used strictly for local offline self-testing).
    pub fn local_classical_compromise_selftest(&self) -> Result<Value> {
        let mut m = Message::new(
            self,
            self.agent_id(),
            "network",
            &"0".repeat(32),
            "read:numbers.count",
            json!({"value": 1, "input_hash": hash(&json!([1]))}),
        );
        m.payload = json!({"value": 999, "input_hash": hash(&json!([1]))});
        m.header.payload_hash = hash(&m.payload);
        let bytes = canonical(MESSAGE_DOMAIN, &self.public, &m.header);
        m.signature.ed25519 = hex::encode(self.ed.sign(&bytes).to_bytes());
        let (ed_ok, pq_ok) = verify_checks(&self.public, MESSAGE_DOMAIN, &m.header, &m.signature)?;
        let accepted = m.authenticate(&self.public, &"0".repeat(32)).is_ok();
        Ok(json!({
            "ed25519": ed_ok,
            "ml_dsa_65": pq_ok,
            "accepted": accepted,
            "note": "Simulated single-key compromise (local offline self-test); not a real quantum attack."
        }))
    }
}

pub fn verify_checks(
    pin: &str,
    domain: &str,
    data: &impl Serialize,
    proof: &Proof,
) -> Result<(bool, bool)> {
    if proof.policy != POLICY {
        return Err(Invalid("incompatible signature policy"));
    }
    let (ed_hex, pq_hex) = split_pin(pin)?;
    let raw = decode_hex::<32>(ed_hex)?;
    let point = CompressedEdwardsY(raw)
        .decompress()
        .ok_or(Invalid("invalid Ed25519 public key"))?;
    if point.compress().to_bytes() != raw || !point.is_torsion_free() {
        return Err(Invalid("non-canonical or torsion Ed25519 key"));
    }
    let ed = VerifyingKey::from_bytes(&raw).map_err(|_| Invalid("invalid Ed25519 key"))?;
    let key = pq::MLDSA65VerificationKey::new(decode_hex(pq_hex)?);
    let classical = ed25519_dalek::Signature::from_bytes(&decode_hex(&proof.ed25519)?);
    let quantum = pq::MLDSA65Signature::new(decode_hex(&proof.ml_dsa_65)?);
    let bytes = canonical(domain, pin, data);
    Ok((
        ed.verify_strict(&bytes, &classical).is_ok(),
        pq::verify(&key, &bytes, b"", &quantum).is_ok(),
    ))
}

pub fn verify(pin: &str, domain: &str, data: &impl Serialize, proof: &Proof) -> Result<()> {
    match verify_checks(pin, domain, data, proof)? {
        (true, true) => Ok(()),
        _ => Err(Invalid("hybrid signature verification failed")),
    }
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
            signature: key.sign(MESSAGE_DOMAIN, &header),
            header,
            payload,
        }
    }

    pub fn authenticate(&self, pin: &str, run: &str) -> Result<()> {
        verify(pin, MESSAGE_DOMAIN, &self.header, &self.signature)?;
        if self.header.payload_hash != hash(&self.payload) {
            return Err(Invalid("payload hash mismatch"));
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestItem {
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
pub struct Claims {
    pub description: String,
    pub manifests: Vec<ManifestItem>,
    pub tools: Vec<String>,
    pub requested_permissions: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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

impl Enrollment {
    /// Mirror ENISHI's server-side open enrollment checks before ever sending a request.
    pub fn validate(&self) -> Result<()> {
        if !valid_label(&self.name, 40) || !valid_label(&self.owner, 40) {
            return Err(Invalid("invalid agent name or owner label"));
        }
        if !self.verified_capabilities.is_empty() {
            return Err(Invalid("self-attestation is forbidden"));
        }
        let unique = |items: &[String]| items.iter().collect::<BTreeSet<_>>().len() == items.len();
        if self.capabilities.is_empty()
            || self.capabilities.len() > 8
            || !unique(&self.capabilities)
            || self.capabilities.iter().any(|c| !valid_identifier(c))
        {
            return Err(Invalid("invalid capability list"));
        }
        let c = &self.claims;
        if !bounded_text(&c.description, 280)
            || c.tools.len() > 8
            || !unique(&c.tools)
            || c.tools.iter().any(|t| !valid_identifier(t))
        {
            return Err(Invalid("invalid description or tool claims"));
        }
        let mut seen = BTreeSet::new();
        if c.manifests.len() > 8
            || c.manifests.iter().any(|m| {
                !self.capabilities.contains(&m.name)
                    || !seen.insert(&m.name)
                    || !bounded_text(&m.description, 160)
            })
        {
            return Err(Invalid("invalid capability manifests"));
        }
        if let Some(perms) = &c.requested_permissions
            && (perms.len() > 8
                || !unique(perms)
                || perms.iter().any(|p| {
                    p != "review" && !p.strip_prefix("read:").is_some_and(valid_identifier)
                }))
        {
            return Err(Invalid("invalid requested permissions"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Job {
    pub run: String,
    pub action: String,
    pub task: String,
    pub recipient: String,
    pub input: Value,
}

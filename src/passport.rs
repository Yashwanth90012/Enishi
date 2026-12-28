//! ENISHI Quantum Trust Passport. One suite, both signatures mandatory.
use crate::{
    Invalid, Result,
    identity::{hash, random},
};
use curve25519_dalek::edwards::CompressedEdwardsY;
use ed25519_dalek::{Signer, VerifyingKey};
use libcrux_ml_dsa::ml_dsa_65 as pq;
use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

pub const POLICY: &str = "enishi-v2:ed25519+ml-dsa-65";
pub(crate) const MESSAGE: &str = "enishi/agent-message/v2";
pub(crate) const RECEIPT: &str = "enishi/trust-receipt/v2";

pub struct Passport {
    ed: ed25519_dalek::SigningKey,
    pq: Box<pq::MLDSA65KeyPair>,
    public: String,
}
impl Drop for Passport {
    fn drop(&mut self) {
        self.pq.signing_key.as_mut_slice().zeroize()
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proof {
    pub policy: String,
    pub ed25519: String,
    pub ml_dsa_65: String,
}

fn bad() -> crate::Error {
    Invalid("invalid authentication")
}

fn decode<const N: usize>(s: &str) -> Result<[u8; N]> {
    if s.len() != N * 2 || s.bytes().any(|b| b.is_ascii_uppercase()) {
        return Err(bad());
    }
    let mut bytes = [0; N];
    hex::decode_to_slice(s, &mut bytes).map_err(|_| bad())?;
    Ok(bytes)
}

fn components(pin: &str) -> Result<(&str, &str)> {
    let (ed, pq) = pin
        .strip_prefix(POLICY)
        .and_then(|s| s.strip_prefix('.'))
        .and_then(|s| s.split_once('.'))
        .ok_or_else(bad)?;
    if ed.len() != 64 || pq.len() != 3904 {
        return Err(bad());
    }
    Ok((ed, pq))
}
pub(crate) fn overlaps(a: &str, b: &str) -> bool {
    match (components(a), components(b)) {
        (Ok((a, b)), Ok((c, d))) => a == c || b == d,
        _ => true,
    }
}

// Typed domain and pinned key bundle are inside both signatures. The payload
// digest is in the signed header. No client-controlled algorithm selection.
fn canonical(domain: &str, pin: &str, data: &impl Serialize) -> Vec<u8> {
    serde_json::to_vec(&(domain, POLICY, hash(&pin), data)).expect("serializable protocol object")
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
        Self { ed, pq, public }
    }
    pub fn public(&self) -> &str {
        &self.public
    }
    pub(crate) fn sign(&self, domain: &str, data: &impl Serialize) -> Proof {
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
}
pub(crate) fn verify(pin: &str, domain: &str, data: &impl Serialize, proof: &Proof) -> Result<()> {
    match checks(pin, domain, data, proof)? {
        (true, true) => Ok(()),
        _ => Err(bad()),
    }
}
pub(crate) fn checks(
    pin: &str,
    domain: &str,
    data: &impl Serialize,
    proof: &Proof,
) -> Result<(bool, bool)> {
    if proof.policy != POLICY {
        return Err(bad());
    }
    let (ed, pub_pq) = components(pin)?;
    let raw = decode::<32>(ed)?;
    let point = CompressedEdwardsY(raw).decompress().ok_or_else(bad)?;
    if point.compress().to_bytes() != raw || !point.is_torsion_free() {
        return Err(bad());
    }
    let ed = VerifyingKey::from_bytes(&raw).map_err(|_| bad())?;
    let key = pq::MLDSA65VerificationKey::new(decode(pub_pq)?);
    let classical = ed25519_dalek::Signature::from_bytes(&decode(&proof.ed25519)?);
    let quantum = pq::MLDSA65Signature::new(decode(&proof.ml_dsa_65)?);
    let bytes = canonical(domain, pin, data);
    Ok((
        ed.verify_strict(&bytes, &classical).is_ok(),
        pq::verify(&key, &bytes, b"", &quantum).is_ok(),
    ))
}

// Isolated fixture only. Never sign caller-supplied data with an enrolled key.
pub(crate) fn classical_demo() -> Result<serde_json::Value> {
    let signer = Passport::generate();
    let mut m = crate::identity::Message::new(
        &signer,
        "test",
        "coach",
        "trial",
        "read:assessment",
        serde_json::json!({"score":1}),
    );
    m.payload = serde_json::json!({"score":3});
    m.header.payload_hash = hash(&m.payload);
    m.signature.ed25519 = hex::encode(
        signer
            .ed
            .sign(&canonical(MESSAGE, signer.public(), &m.header))
            .to_bytes(),
    );
    let (ed, pq) = checks(signer.public(), MESSAGE, &m.header, &m.signature)?;
    Ok(
        serde_json::json!({"ed25519":ed,"ml_dsa_65":pq,"accepted":m.authenticate(signer.public(),"trial").is_ok()}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{identity::Message, receipts::Receipt};
    use serde_json::json;
    fn envelope(k: &Passport) -> Message {
        Message::new(
            k,
            "analyst",
            "coach",
            "demo",
            "read:assessment",
            json!({"score":1}),
        )
    }
    #[test]
    fn authentic_and_domain_separated() {
        let k = Passport::generate();
        let m = envelope(&k);
        m.authenticate(k.public(), "demo").unwrap();
        assert!(verify(k.public(), RECEIPT, &m.header, &m.signature).is_err());
        let mut changed = m.clone();
        changed.header.action = "result".into();
        assert!(changed.authenticate(k.public(), "demo").is_err());
    }
    #[test]
    fn neither_key_can_be_replaced() {
        let a = Passport::generate();
        let b = Passport::generate();
        let m = envelope(&a);
        let (ed, pq) = components(a.public()).unwrap();
        let (other_ed, other_pq) = components(b.public()).unwrap();
        assert!(m.authenticate(b.public(), "demo").is_err());
        for mixed in [
            format!("{POLICY}.{ed}.{other_pq}"),
            format!("{POLICY}.{other_ed}.{pq}"),
        ] {
            assert!(overlaps(a.public(), &mixed));
            assert!(m.authenticate(&mixed, "demo").is_err());
        }
    }
    #[test]
    fn classical_key_only_cannot_change_message() {
        let k = Passport::generate();
        let mut m = envelope(&k);
        // Simulate access to this test actor's Ed25519 signer only.
        m.payload = json!({"score":3});
        m.header.payload_hash = hash(&m.payload);
        let bytes = canonical(MESSAGE, k.public(), &m.header);
        let sig = k.ed.sign(&bytes);
        k.ed.verifying_key().verify_strict(&bytes, &sig).unwrap();
        m.signature.ed25519 = hex::encode(sig.to_bytes());
        assert!(m.authenticate(k.public(), "demo").is_err());
    }
    #[test]
    fn both_fields_required_in_messages_and_receipts() {
        let k = Passport::generate();
        let msg = envelope(&k);
        let r = Receipt::issue(&k, json!({}), vec![]);
        for name in ["ed25519", "ml_dsa_65", "policy"] {
            let mut v = json!(msg);
            let mut receipt = json!(r);
            for obj in [&mut v, &mut receipt] {
                obj["signature"].as_object_mut().unwrap().remove(name);
            }
            assert!(serde_json::from_value::<Message>(v).is_err());
            assert!(serde_json::from_value::<Receipt>(receipt).is_err());
        }
        let mut legacy = json!(msg);
        legacy["signature"] = json!(msg.signature.ed25519);
        assert!(serde_json::from_value::<Message>(legacy).is_err());
    }
    #[test]
    fn reject_downgrade_and_noncanonical_encodings() {
        let k = Passport::generate();
        let m = envelope(&k);
        let mut downgrade = m.clone();
        downgrade.signature.policy = "ed25519".into();
        assert!(downgrade.authenticate(k.public(), "demo").is_err());
        for field in ["ed25519", "ml_dsa_65"] {
            let mut v = json!(m);
            let raw = v["signature"][field].as_str().unwrap().to_owned();
            for invalid in [
                raw.to_uppercase(),
                raw[2..].to_owned(),
                format!("{raw}00"),
                "zz".repeat(raw.len() / 2),
                "ff".repeat(raw.len() / 2),
            ] {
                v["signature"][field] = json!(invalid);
                let changed = serde_json::from_value::<Message>(v.clone()).unwrap();
                assert!(changed.authenticate(k.public(), "demo").is_err());
            }
        }
        let mut v = json!(m);
        v["signature"]["fallback"] = json!(true);
        assert!(serde_json::from_value::<Message>(v).is_err());
        for invalid in [
            k.public().to_uppercase(),
            format!("{}.", k.public()),
            "ed25519".into(),
        ] {
            assert!(m.authenticate(&invalid, "demo").is_err());
        }
    }
}

# Quantum Trust Passport v2

ENISHI requires **both Ed25519 and ML-DSA-65** for agent messages and Trust Receipts in the live and offline runtimes. It uses the signing and verification APIs of ed25519-dalek and libcrux-ml-dsa. No ENISHI implementation of either primitive is involved.

## Wire contract

The fixed policy string is `enishi-v2:ed25519+ml-dsa-65`. A public pin is a single ASCII string with three dot-separated fields in this order.

1. The exact policy string.
2. The 32-byte Ed25519 public key in 64 lowercase hex characters.
3. The 1,952-byte ML-DSA-65 verification key in 3,904 lowercase hex characters.

The profile public_key, /health authority, live session authority, CLI --key and .pub files use this encoding. For pin files the CLI accepts one trailing LF or CRLF. The profile fingerprint is the lowercase SHA-256 digest of the compact JSON string encoding of the complete pin. Treat it as an identifier. Trust comes from enrollment and an independently trusted authority pin.

A signature is a required object with exactly three properties.

| Field | Meaning |
|---|---|
| policy | Exact policy string |
| ed25519 | 64-byte signature in 128 lowercase hex characters |
| ml_dsa_65 | 3,309-byte signature in 6,618 lowercase hex characters |

The agent signs a compact UTF-8 JSON array of domain, fixed policy, fingerprint and typed header. The domain is `enishi/agent-message/v2`. The header uses declaration order sender, recipient, run, action, nonce, expires, payload_hash. The payload hash covers the compact JSON value. Trust Receipts use `enishi/trust-receipt/v2` and replace the header with the array [summary, events]. Both signing libraries receive the same serialized byte buffer. ML-DSA uses an empty optional context and fresh OS randomness. The domain is already part of the bytes.

This is ENISHI-specific canonicalization. It uses the locked Rust serde_json implementation, struct declaration order and sorted Value object keys, with float round-trip parsing. It is not RFC 8785. The CLI and live API reject duplicate JSON object keys before conversion to Value. Save response bytes directly. A future client should avoid parsing and re-emitting numeric values through a different serializer for verification.

## Admission and trust

- A one-use role invitation binds a test owner, capabilities and permissions. The worker proves possession of both private keys by signing the exact profile in that session. Enrollment rejects reuse of either public component in the session. All subsequent checks use the registered pin. There is no per-message key selection or algorithm negotiation.
- Strict Ed25519 verification follows library point decoding, canonical recompression and subgroup validation. The ML-DSA library checks the fixed-size proof. Any failed component rejects the message. Authentication precedes nonce consumption, work verification and reputation changes.
- Online freshness uses a signed deadline and a session-local unique sender/nonce record. The active run and tool grant constrain work. Receipt verification checks historical messages and replay outcomes without imposing today's clock on old events. Rechecking a receipt does not award trust.
- The receipt authority signs the complete summary and event chain with its own two keys. Download the public pin separately from a trusted session. The verifier distinguishes recorded rejected attempts from accepted evidence.
- **Compatibility change** — the v2 verifier rejects classical-only receipts and public pins. New runs must enroll fresh workers. For historical inspection only, the previous code is in local commit dfbb8d9. Old receipts cannot be upgraded into evidence of past hybrid signatures.

## Dependency review

Review date 2026-12-27 on the Windows development host. The crates.io sparse index showed [libcrux-ml-dsa 0.0.13](https://crates.io/crates/libcrux-ml-dsa/0.0.13) as the latest non-yanked stable version. Cargo.toml pins it exactly. Cargo.lock records the resolved packages and checksums. Cargo's feature tree showed only std and mldsa65. The optional SIMD features were not enabled.

| Advisory | Fixed starting at |
|---|---|
| [GHSA-2cgv-28vr-rv6j, aarch64](https://github.com/advisories/GHSA-2cgv-28vr-rv6j) | 0.0.4 |
| [RUSTSEC-2026-0076](https://rustsec.org/advisories/RUSTSEC-2026-0076.html) and [0077](https://rustsec.org/advisories/RUSTSEC-2026-0077.html), verification | 0.0.8 |
| [RUSTSEC-2026-0125](https://rustsec.org/advisories/RUSTSEC-2026-0125.html) and [0126](https://rustsec.org/advisories/RUSTSEC-2026-0126.html), AVX2 | 0.0.9 |

The original curve25519-dalek 4.1.4 matched [RUSTSEC-2026-0620](https://rustsec.org/advisories/RUSTSEC-2026-0620.html), which concerns the AVX-512 backend. Matching the affected version does not establish that this machine used that backend. The project moved to ed25519-dalek 3.0.0 and curve25519-dalek 5.1.1.

The OSV batch check covered 242 registry package/version pairs in Cargo.lock. No advisory matched the three selected releases. The remaining result was [RUSTSEC-2026-0173](https://rustsec.org/advisories/RUSTSEC-2026-0173.html), an informational unmaintained notice for proc-macro-error2 2.0.1. It was absent from the active Windows dependency tree. This is a point-in-time check against published data, not an independent cryptographic audit.

## Measurements

Run `cargo run --locked --release --example passport_bench`. The example warms up each operation 30 times and measures 500 independent timings using Instant. The recorded run used an Intel Core i5-10300H, Windows x64 MSVC and Rust 1.101.0. Timing varies by load, build and CPU.

| Operation | Median | p95 |
|---|---:|---:|
| Generate both keys and encode pin | 124.90 µs | 199.00 µs |
| Construct and sign assessment envelope | 269.10 µs | 649.30 µs |
| Authenticate envelope | 281.60 µs | 323.90 µs |

Signing includes nonce generation, hashing, canonicalization, both signatures and hex encoding. Authentication includes decoding, public key checks, both verifications, payload hashing and freshness checks on a previously created valid message. It excludes HTTP, database admission and nonce storage. These are local measurements, not throughput guarantees.

| Encoded item | Bytes |
|---|---:|
| Public pin | 3,997 |
| Signature JSON | 6,814 |
| Compact assessment message with score 1 and total 3 | 7,124 |
| Live Education receipt, 25 events with recovery | 209,018 |
| Live Finance receipt, 17 events | 181,095 |

The 16 KiB inbound live request cap remains. JSON hex adds overhead. Larger future datasets will need bounded evidence references or a revised transport.

## What the tests demonstrate

The classical-compromise test uses an authorized synthetic Ed25519 test signer to sign a changed header. It checks that this signature alone validates, then confirms the hybrid verifier rejects the unchanged ML-DSA signature. No actual quantum attack was performed. Tests also cover missing signatures, mixed keys, substituted proofs, malformed encodings, expiry, replay, message and receipt tampering, session isolation and live multi-process runs.

There is no claim of FIPS certification, universal quantum security or independent review of the composition. Both keys reside in the same process. A process compromise could expose both. The scheme does not provide confidentiality, protect bearer tokens over an untrusted network, secure a compromised registry or detect replacement of both an artifact and its trusted pin. Keep the demonstration on loopback.

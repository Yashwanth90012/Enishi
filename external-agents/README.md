# ENISHI External Agents

Four standalone, independently runnable Rust agent packages that discover `/.well-known/enishi-agent.json`, generate their own `Ed25519 + ML-DSA-65` hybrid identities locally, authenticate with single-use scoped invite tickets (via `ENISHI_INVITE_TICKET` or stdin — never CLI flags), pass server-checked capability attestations, maintain signed heartbeats, and submit independently verifiable signed evidence.

**None of these agents are pre-registered in ENISHI or included in the default 6-agent dashboard roster** (`coach`, `analyst`, `specialist`, `fin`, `supply`, `dock`). Each directory is a completely independent Rust package with its own `Cargo.toml`, `Cargo.lock`, source, tests, and `README.md`.

| Package | Enrollment Name | Owner Label | Exact Capabilities | Permissions |
|---|---|---|---|---|
| [`hikari-agent/`](hikari-agent/) | `HIKARI - Data Quality Specialist` | `hikari-data-quality` | `numbers.unique`, `numbers.count`, `numbers.distinct-count`, `numbers.sort`, `numbers.min`, `numbers.max` | `read:*` only |
| [`atlas-stats-agent/`](atlas-stats-agent/) | `ATLAS - Numeric Aggregator` | `atlas-analytics` | `numbers.sum`, `numbers.count`, `numbers.min`, `numbers.max` | `read:*` only |
| [`solstice-edu-agent/`](solstice-edu-agent/) | `SOLSTICE - Rubric Evaluator` | `solstice-education` | `assessment`, `curriculum` | `read:*` only |
| [`starter-template/`](starter-template/) | `Starter External Agent` | `team-example` | `numbers.count` | `read:numbers.count` only |

> Only source code, lockfiles, and fictional datasets belong here. Never commit private keys, invitation tickets, API keys, credentials, or `target/` build outputs.

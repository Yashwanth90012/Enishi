# ENISHI architecture

## Final Phase — Mission Intelligence (Team Composer, Waiting for Capability, Trust Replay)

- **Capability-specific reputation (`src/reputation.rs`)**: Stores `capability` per verified `work` row (`PRIMARY KEY(agent, task)`) in SQLite and computes capability scores with the exact same transparent formula `100 × (2 + s) / (4 + s + 2 × f)` (neutral prior `50.0` with `0` samples). Sample counts (`successes + failures`) are returned alongside every score.
- **ENISHI Team Composer (`src/team.rs`)**: Converts validated task order into a bounded dependency graph (`assessment → curriculum` for Education; `po → receipt` or `receipt → po` for Finance). Hard-filters excluded, unverified, unauthorized (`read:{cap}`), offline, and below-floor (`< 40.0` global OR capability) candidates. Scores bounded team combinations (top `6` per slot, at most `36` teams) with explicit weights (`0.50` capability trust, `0.15` availability, `0.15` workload, `0.10` ownership diversity, `0.10` backup coverage) and deterministic tie-breaking (descending score, descending capability samples, ascending team key). These heuristic rankings are **not calibrated probabilities** and are compared side-by-side against a highest-global-reputation baseline. On worker failure, only remaining unfinished slots are recomposed (`team_recomposed`), preserving verified upstream evidence.
- **Self-organizing recruitment (`src/live.rs`)**: When `wait_secs > 0` (`0..=120`, forced `0` on attack probes to preserve safe-halt semantics) and discovery finds no eligible attested partner, the mission transitions to `WAITING_FOR_CAPABILITY` with a private sandbox vacancy descriptor. Open enrollment is permitted during waiting while duplicate/expired/unauthorized claims remain blocked. Event-driven rediscovery (`check_waiting_rediscovery`) runs only on successful `attestation`, signed `heartbeat`, or operator re-enable—never busy-polling or repeating LLM calls. Deadline expiry halts safely; `STOP` cancels immediately so late arrivals cannot restart the mission.
- **Trust Replay & verification endpoint (`src/api.rs`, `src/receipts.rs`, `web/src/replay.tsx`)**: `POST /receipt/verify` enforces a `512 KB` body limit (receipt cap `480 KB`), rejects missing/empty pins, malformed JSON, tampered receipts, and wrong pins, and independently validates Ed25519 + ML-DSA-65 hybrid signatures plus the full hash chain and message signatures—including verifying and admitting mid-mission signed `registration` events that occurred during `WAITING_FOR_CAPABILITY` (without overwriting existing agents). Replay folds `events[0..=cursor]` over `summary.initial` strictly read-only with no agent reruns, LLM calls, or reputation mutations, and explicitly notes when earlier session enrollments lie outside the receipt's signed scope.

## Phase 2 live runtime

The [live protocol](LIVE.md) is mounted alongside the original routes. Each worker process generates a hybrid key pair and submits its signed public profile. The server retains public keys, checks one-use grants and issues only role-scoped work. The server signing key is separate from worker keys.

The session mutex protects job ownership, run state, SQLite commits and event recording. Role and task scopes are checked under this lock. A run identifier prefixes each scored task in the shared session ledger. The server accepts one workflow at a time. STOP freezes the active run under the same lock. Presence events can continue independently.

The leader signs a discovery decision based on a roster snapshot. The server reranks current candidates and asks for a new decision if the roster changed. Verified outputs pass into the next assignment. A first rejected evidence submission schedules rediscovery excluding the failed worker. A second failure, absent partner or job timeout halts. The verifier uses the immutable rubric and catalog independently of the worker's solution code. Finance uses the original fixture verifier.

Each live receipt contains a signed initial roster, source hashes, verified changes and final state. The CLI checks the signature against the pinned server key, verifies the event chain and signed submissions, and recomputes scored outcomes and final scores starting from the attested initial snapshot. The authority remains trusted for prior history, enrollment, timing and completeness. Keep the pin separate. A compromise of both the receipt and its pin defeats local verification.

## Phase 1 offline simulator

The following sections describe the original in-process mode only.

## Execution

The CLI and Axum server both use the same coordinator. A run owns a registry, a SQLite in-memory ledger, active tool assignments, verified evidence, an ordered log and a cancellation token. Actors communicate through the in-process signed message dispatcher. No public endpoint accepts arbitrary tool calls.

1. Enrollment creates independent Ed25519 and ML-DSA-65 keys and test owners. Registry lookup uses enrollment ID. Display names may collide. Fingerprints are SHA-256 of the JSON-encoded hybrid public pin.
2. Finance takes a constrained plan. The offline planner checks PO first. A DeepSeek plan can reverse that order. The coordinator always requires both checks.
3. Discovery filters by exclusion list, capability, exact tool grant, availability and minimum score of 40. Highest score wins, then lowest enrollment ID. Bad-work enrolls an additional worker that wins the initial tie. Discovery has no malicious-worker exception.
4. Finance signs a task request. The recipient gets a run-scoped assignment only after validation. The worker returns signed evidence. Finance reconciles only verified values and submits its signed result to its own inbox for independent checking.
5. The verifier reads the compiled synthetic fixtures separately. A missing receipt is a verified report of absence and yields no amount. A false report is a failed assignment. TrustGuard excludes the failed worker and allows one replacement per evidence task.
6. Terminal states freeze further admission. A correctly flagged invoice counts as successful work. Nothing can authorize a payment.

## Authentication and accounting

Headers contain sender, recipient, run, action, nonce, Unix expiration and SHA-256 payload hash. The signature covers Serde JSON bytes of the header. Values use the locked serde_json implementation with sorted object keys. This is a version-specific encoding. Changes to serialization require a protocol migration.

Online checks verify the pinned enrollment key, payload, run, expiry, permissions, recipient and task. Nonces are unique by sender in the run's database. The demo has one invoice per run and one assignment per agent and task. A new signed nonce cannot earn a second credit. No star review creates a verified assignment.

SQLite inserts one immutable outcome per (agent, task). A transaction calculates the previous score, inserts under the unique constraint and calculates the new score. The score is derived from outcomes, so there is no separate mutable score counter.

```text
score = 100 × (2 + successes) / (4 + successes + 2 × failures)
```

The initial value is 50. One success gives 60. One failure gives 33⅓. Each change has a verification event. Failed authentication never scores the claimed sender.

The run mutex serializes the status check, authentication, database write and event append. STOP takes that same mutex, revokes further admission and signals waiting tasks. Completed writes before STOP remain visible. No mutex is held during a network await or simulated work delay.

## Trust Receipt

Each event links to the prior SHA-256 digest, beginning with the literal genesis. The digest covers the serialized array of index, previous digest, kind and detail. The authority signs the summary and events with both keys using the [v2 receipt domain](PASSPORT.md). The signed summary includes source hashes, results, attempts and reputation history.

The offline verifier checks the externally pinned authority signature, source hashes, event chain and terminal result. It also checks historical message signatures, distinguishes the intentional forged attempt, replays nonce checks and recomputes scored transitions from fixture evidence. It does not reject a historical signature solely because its original deadline has since passed.

The authority, enrollment registry, local verifier, trusted clock and compiled fixtures are trusted components. The authority attests to enrollment, online authorization and timing. The log is **tamper-evident, not inherently tamper-proof**. Replacing both a receipt and its local pin can defeat local verification. Preserve the original public key in a separate trusted location. A signature cannot prove that a compromised authority recorded every event.

## Operational limits

- Keys are generated in memory. CLI signing keys last one run. The API signing key lasts one server process. The registry holds the demo agents' signing keys in the same process. This gives separate identities without OS-level isolation.
- The HTTP service retains at most 128 runs and has no user authentication. Use a trusted local machine. A restart discards all run state.
- Fixture arithmetic assumes the small positive quantities and prices in fixtures/orders.json. Untrusted invoice ingestion, multiple currencies, partial settlements and live ERP access are outside this demo.
- A durable multi-owner deployment would need independent key custody, authenticated enrollment, protected audit storage, operator access controls and a migration plan for reputation history.

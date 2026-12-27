# ENISHI offline simulation HTTP contract

Phase 3 dashboard work should use the [live session and worker routes](LIVE.md). The routes below preserve the Phase 1 offline simulation.

Base URL `http://127.0.0.1:8000`. Use JSON with Content-Type application/json for run creation. Use a same-origin development proxy for the future UI. No browser CORS permissions or user login are provided. Only expose this API to a trusted local operator.

| Method and path | Success | Meaning |
|---|---|---|
| GET /health | 200 | Object with status, mode and authority (server hybrid public pin). Pin it before collecting receipts. |
| POST /runs | 202 | Returns `{"id":"<32 hex characters>"}`. Starts a background run. |
| GET /agents?run={id} | 200 | Array of profile, reputation and history objects for this run. Missing run query returns 400. |
| GET /runs/{id} | 200 | Summary described below. |
| GET /runs/{id}/events | 200 | Complete ordered timeline array. |
| POST /runs/{id}/stop | 200 | Empty request body. Returns the cancelled summary. Already terminal returns 409. |
| GET /runs/{id}/receipt | 200 | JSON receipt with summary, events and signature. Running returns 409. |

Run creation example

```json
{"scenario":"bad-work","case":"mismatch","no_backup":false}
```

- Required scenario is one of `baseline`, `impersonation`, `fake-reviews`, `bad-work`.
- Optional case is `matching`, `mismatch` (default) or `missing`. Optional no_backup only affects bad-work.
- Unknown run IDs give 404. Domain errors use `{"error":"..."}`. Axum rejects invalid content types, malformed JSON and illegal enum or unknown fields with 415, 400 or 422 and may return plain text. The 129th run returns 503. Restarting clears all runs and changes the authority.

## Frontend data

Poll status and events every 250–500 ms until state is `completed`, `halted` or `cancelled`. If STOP returns 409, fetch current status. Cancellation preserves work committed before STOP and prevents further acceptance.

- Summary fields are id, options, mode (pending or offline), state (initially running), result, explanation, attempts, sources and agents.
- Result is null while running. Completed decisions are match, flag or missing-evidence. Amounts are integer USD cents. Missing evidence gives null discrepancy and omits billed and supported amounts. Halted and cancelled results contain a reason.
- Each agent has a profile with id, name, owner, public_key, fingerprint, capabilities, permissions and available. Reputation contains successes, failures and score. History entries include task, agent, accepted, before and after. Display scores rounded while retaining raw numbers.
- Each event has index, previous, kind, detail and hash. Kinds are enrollment, plan, discovery, verification, network and terminal. Discovery includes candidates with reasons. Network entries contain attempt, target, message, response, before and after. Attempts is the subset with attack labels. A signed header's sender is a claim until authenticated.
- Save receipts as the original response bytes for verification. Use the public key from the same server session. Render explanations as plain text.

For the default mismatch the completed result contains

```json
{"decision":"flag","billed_cents":100000,"supported_cents":80000,"discrepancy_cents":20000}
```

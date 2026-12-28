# Open claims and verifiable missions

## Audit

| Earlier behavior | Current source of truth |
|---|---|
| The portal, invite endpoint and registration code all restricted capability names to five choices. | Signed claims use validated identifiers. The verifier registry only limits grants and challenges. |
| The composer routed every supported prompt to a prepared example. | The mission endpoint accepts an observation array and task. The example router still supports the original catalog. |
| The selected team could be displayed without controlling assignments. | Observation jobs go to Team Composer's selected IDs. The legacy examples still use signed leader discovery. |
| The client duplicated a six-role launch list and treated special role names as threats. | The catalog supplies auto-start roles. Registration, status and rejected messages supply the graph identities and threat indications. Icons remain artwork for the example roles. |
| A failed verification and its network response could count as two incidents. | Blocked counts rejected network responses. Inspector and arena read the recorded submitted values, reference, key checks and ledger changes. |
| Static UI numbers duplicated ranking weights and timing data. | Team reports carry weights. Vite extracts the historical timing table from PASSPORT.md at build time. |

## Invite a worker

Use the same admin-authenticated control endpoint described in [LIVE.md](LIVE.md). Send `{"op":"open_invite"}` for a single-use, session-bound declaration ticket, or restrict the claim with `{"op":"open_invite","allowed_capabilities":["tides.predict","numbers.count"]}`. An empty list means the same as omission. Tickets last 120 seconds. Owners and tools are descriptive labels. They confer no account access.

In PowerShell 7, use the session ID from the generated command. Enter the invitation privately when prompted. A ticket is a secret. Keep it out of repository files, recordings and command history.

```powershell
$sessionId = Read-Host "Sandbox ID"
$ticket = Read-Host "One-time invitation" -MaskInput
$manifests = '[{"name":"tides.predict","description":"Fictional coastal patterns"}]'
$ticket | .\target\debug\enishi.exe join --url http://127.0.0.1:8000 --session $sessionId --name "Tidal Census" --owner test-estuary --description "Fictional buoy observations" --capabilities tides.predict,numbers.count --tools buoy.counter --permissions read:numbers.count,read:tides.predict --manifests $manifests
```

The hybrid-signed enrollment payload contains name, owner, public_key, capabilities, empty verified_capabilities and an optional claims object containing description, manifests, tools and requested_permissions. Names and test owners use 2–40 bytes of ASCII letters, digits, spaces, periods, underscores or hyphens. Each worker claims 1–8 distinct capability identifiers matching `[a-z][a-z0-9._-]{1,47}` excluding reserved protocol identifiers. Description limits are 280 bytes overall and 160 per manifest. A manifest names a claimed capability. Tool identifiers and permission requests each have an eight-item limit.

Only the intersection of requested and server-allowed permissions is granted. Omission requests the server defaults. No user tool, code, URL or shell command executes. A known capability needs a passing challenge, a grant, a signed heartbeat and sufficient trust before assignment. Adding a trusted verifier requires a reviewed server and worker change. Admission and challenge completion alone earn no reputation. Challenge checks are bounded demonstrations, and every scored output is checked again.

## Control protocol

```json
{"op":"mission","prompt":"Count distinct readings","evidence":[6,4,6,1],"use_ai":false,"wait_secs":60}
```

Use fictional integers only, 1–64 observations between −1,000,000 and 1,000,000. The bounded offline language supports ascending sort, deduplication, count, sum, minimum and maximum. A plan is an ordered chain of at most three different operations. A scalar ends a chain. Each step names its source and a required capability. For instance, “Deduplicate then sum the readings” requests numbers.unique followed by numbers.sum. A distinct count can also use a verified numbers.distinct-count specialist. No additional capability name alone creates a new validation rule.

The deterministic preflight rejects unsupported vocabulary, including forecasts. The terminal reason requests human review and no assignment is issued. A malformed input outside the schema is a request error. Set use_ai to true only with authorization. If configured, send demo_token privately in the control body. The server sends the prompt, fictional observations, trusted operations and registry snapshot to the provider. It checks the returned dependency graph against the task rules and verifies availability for the single-step alternative. A missing, inconsistent or malformed response halts without a fallback. This route uses one planning call and deterministic worker execution. No model can grant permissions, pick an identity outside Team Composer or award trust. A correct calculation does not prove a subjective interpretation of a prompt.

Team Composer considers up to six candidates per step. The plan, selection, rejected candidates, input hashes, signed responses and transitions are recorded. Each worker receives its assigned array. The verifier checks multiplicity and ordering, cardinality, totals or bounds against the source. Receipts bind the original request and input and the selected plan. Verification reconstructs each dependency from previously verified outputs. Keep the issuer pin separately.

An incomplete team waits for up to 120 seconds. The default is 60 seconds. A zero wait halts immediately. STOP revokes outstanding work. A fresh registration may join while waiting. The same endpoint accepts offline probes impersonation, fake-reviews and bad-work. Probe identities are controlled synthetic workers. The first two target an eligible worker for the first operation. Bad work restricts the initial candidate pool to the trial worker. On rejection the failed identity is excluded and remaining work is recomposed. Disable replacement only if you intend to pause eligible workers in that sandbox. Re-enable them in their passports or start a fresh sandbox.

## Reproduce

Run `cargo test --locked --test observations` for the signed-claim constraints and local HTTP model contract. Run `npm --prefix web test -- observations.spec.ts` after building the server and frontend. The browser test generates a previously unseen capability, launches a separate worker during a vacancy, checks its grants, runs several inputs, requests an unsupported forecast, compares trust, exercises each probe and checks receipt verification. It uses no provider credentials.

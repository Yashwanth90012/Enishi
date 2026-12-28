# Live HTTP runtime and Phase 3 contract

The live runtime uses separate OS processes. The server owns enrollment grants, public profiles, a per-session SQLite ledger, assignments and the receipt authority. Each worker owns its own Ed25519 and ML-DSA-65 signing keys in memory. The Learning Coach and Finance worker rank available partners locally. The server recomputes that ranking before granting tool access. All reasoning here is deterministic and labeled offline. No model is called.

## Windows judge walkthrough

Use PowerShell 7 from the repository root. Build once, then keep the server running in terminal A.

```powershell
$env:Path = "$HOME\.cargo\bin;$env:Path"
cargo build --locked
.\target\debug\enishi.exe serve --port 8000
```

In terminal B use the helper to create a fresh sandbox and launch ten separate Rust processes. Worker invitations pass through redirected stdin. The helper prints PIDs, rejected attempts, scores, results and verified receipt paths. It retains the admin token in the current PowerShell session. Avoid printing the session object.

```powershell
. ./scripts/live.ps1
Start-EnishiNetwork -Port 8000
Invoke-EnishiDemo education standard impersonation
Invoke-EnishiDemo education standard fake-reviews
Invoke-EnishiDemo finance mismatch
Invoke-EnishiDemo education missing
Invoke-EnishiDemo education conflict
```

In the first run, a rogue key claims the coach ID. The signed but false submission from abacus then competes in the normal workflow. At equal starting scores its ID sorts ahead of analyst. Rejection reduces its score below the discovery floor. A replacement can complete the task. The next run sends two five-star reviews without work receipts. Fraud probes run before ordinary work, so compare immediate before and after values in each network event.

To test availability, inspect events, and cancel, run

```powershell
$off = Invoke-EnishiControl @{op='switch'; role='analyst'; on=$false}
$on = Invoke-EnishiControl @{op='switch'; role='analyst'; on=$true}
Start-Sleep -Seconds 1
(Invoke-EnishiControl @{op='status'}).agents.analyst
(Invoke-EnishiControl @{op='events'; from=0}).events | Select-Object index,kind
$job = Invoke-EnishiControl @{op='start'; workflow=@{domain='education'; case='standard'}}
$stopped = Invoke-EnishiControl @{op='stop'; run=$job.id}
$stopped.current
Stop-EnishiWorkers
```

For a deliberate safe halt use a **new session** without an honest analyst. The first bad submission must be refused and the leader must find no replacement.

```powershell
Start-EnishiNetwork -Roles coach,abacus,specialist
Invoke-EnishiDemo education standard
Stop-EnishiWorkers
```

For a clean baseline, launch only honest workers.

```powershell
Start-EnishiNetwork -Roles coach,analyst,specialist,fin,supply,dock
Invoke-EnishiDemo education standard
Invoke-EnishiDemo finance matching
Stop-EnishiWorkers
```

Stop the server with Ctrl+C. Stop-EnishiWorkers only terminates children tracked by this helper. An abrupt exit is detected through lease expiry. Keep the server running during the demonstration. A restart drops all in-memory sessions.

## Launching one worker manually

The worker subcommand accepts a role, public session ID, port (or `--url https://HOST` for an authorized external HTTPS sandbox) and optional processing delay (0–3500 ms). It reads a single-use ticket from the first line of stdin. Do not pass secrets in command arguments. Use a fresh session for the example.

```powershell
$base = 'http://127.0.0.1:8000/live'
$s = Invoke-RestMethod -Method Post -Uri $base -ContentType application/json -Body '{}'
$headers = @{Authorization="Bearer $($s.admin)"}
$control = "$base/$($s.session)/control"
$inv = Invoke-RestMethod -Method Post -Uri $control -Headers $headers -ContentType application/json -Body '{"op":"invite","role":"coach"}'
$inv.ticket | .\target\debug\enishi.exe worker --port 8000 --session $s.session --role coach --delay-ms 200
```

To join a **hosted HTTPS sandbox** from an external machine using a single-use invite created in the Network rail's *Join external worker (HTTPS CLI)* panel:

```sh
echo "<SINGLE_USE_TICKET>" | enishi worker --url https://enishi-observatory.onrender.com --session <SESSION_ID> --role <ROLE>
```

Each newly enrolled worker starts with empty `verified_capabilities`, receives bounded fictional challenges from the server, signs its responses with Ed25519 + ML-DSA-65, and only participates in discovery once the server independently verifies the challenge. Registration and attestation do not increase reputation score.

On Linux, with Bash, curl and jq, use one shell to manage workers in the background. The admin header is piped to curl. Keep shell tracing off.

```bash
cargo build --locked
./target/debug/enishi serve --port 8000 &
server=$!
base=http://127.0.0.1:8000/live
until curl -fsS http://127.0.0.1:8000/health >/dev/null; do sleep 0.2; done
session=$(curl -fsS -H 'Content-Type: application/json' -d '{}' "$base")
sid=$(jq -r .session <<<"$session")
control() {
  jq -r '"Authorization: Bearer " + .admin' <<<"$session" |
    curl -fsS -H @- -H 'Content-Type: application/json' -d "$1" "$base/$sid/control"
}
workers=()
for role in coach analyst specialist fin supply dock abacus rogue fan1 fan2; do
  grant=$(control "$(jq -nc --arg role "$role" '{op:"invite",role:$role}')")
  jq -r .ticket <<<"$grant" | ./target/debug/enishi worker --port 8000 --session "$sid" --role "$role" &
  workers+=("$!")
done
sleep 2
control '{"op":"status"}' | jq '.agents | map_values(.profile.available)'
job=$(control '{"op":"start","workflow":{"domain":"education","case":"standard"},"probe":"impersonation"}')
while [[ $(control '{"op":"status"}' | jq -r .current.state) == running ]]; do sleep 0.5; done
mkdir -p receipts
control "$(jq -c '{op:"receipt",run:.id}' <<<"$job")" > receipts/linux-live.json
./target/debug/enishi verify receipts/linux-live.json --key "$(jq -r .authority <<<"$session")"
kill "${workers[@]}" "$server"
```

## Open agents and supplied evidence

See [the observation protocol](OBSERVATIONS.md) for signed open profiles, optional invitation scopes, the mission command, planning, waiting and independent verification. The role-based commands below remain available for the example workers.

## Phase 3 operator API

Use a same-origin development proxy to 127.0.0.1. All live routes use POST and JSON. Successful responses are 200. Domain errors are 403 with an error string. Body size violations return 413, timed-out handlers return 408 and malformed JSON may return plain text. Use no-store and keep bearer credentials out of logs, URLs, receipt data and browser storage.

| Endpoint | Authorization | Contract |
|---|---|---|
| /live | None | Send `{}` for external workers or `{"browser":true}` for managed workers. Returns session (public ID), admin (secret for headless API clients) and authority (hybrid public pin); browser sessions also receive an `HttpOnly; SameSite=Lax` cookie (`Path=/live`, `Secure` on HTTPS). |
| /live/resume | `enishi_session` cookie | Resumes an active server-side session across browser refresh without returning the admin secret or touching `localStorage`/`sessionStorage`. |
| /live/{session}/control | Bearer admin or `enishi_session` cookie | Send one operator command below. |
| /live/{session}/enroll | Bearer ticket | Signed enrollment Message. Returns a worker-specific secret token. |
| /live/{session}/message | Bearer worker token | Signed heartbeat, disconnect, discovery, review, evidence or final result. |

Each control request uses a JSON object with an op. No user-provided owner, arbitrary permission, key override or model configuration is accepted.

| Example body | Response and dashboard behavior |
|---|---|
| `{"op":"invite","role":"analyst"}` | Returns an external worker ticket for the manual commands above. |
| `{"op":"catalog"}` | Fixed role profiles, policy and fictional workflow fixtures. |
| `{"op":"launch","role":"analyst"}` | Browser sessions only. Starts a fixed local child or re-enables the role. Poll until ONLINE before starting work. |
| `{"op":"verify","run":"RUN_ID","tamper":true}` | Checks a copy with an altered result against the authority. Use false to check the original. Returns run, verified and tampered. |
| `{"op":"quantum"}` | Runs the classical-only re-signing test with temporary test keys. Records the individual verification results. |
| `{"op":"close"}` | Invalidates the session and reaps managed workers. |
| `{"op":"status"}` | mode, reasoning, agents keyed by role, current and cursor. Each member has profile, enabled and reputation. |
| `{"op":"events","from":0}` | Returns next and up to 64 ordered events. Advance from=next, not the status cursor. |
| `{"op":"switch","role":"analyst","on":false}` | Revokes availability immediately. Setting true permits the next signed heartbeat to restore ONLINE. |
| `{"op":"start","workflow":{"domain":"education","case":"standard"},"probe":"impersonation"}` | Returns id. Omit probe or choose impersonation, fake-reviews or bad-work. The last option restricts the initial Education assessment pool to abacus. Verification and subsequent discovery use the usual rules. |
| `{"op":"stop","run":"RUN_ID"}` | Returns status with current.state cancelled. Only the active ID is valid. |
| `{"op":"receipt","run":"RUN_ID"}` | Terminal summary, events and signature. Save original JSON and pin authority separately. |

Poll status and events every 500 ms. current is null initially, then contains id, workflow, state and awaiting for running work. Completed, halted and cancelled runs expose result. A completed abstention is a valid verified outcome. Render untrusted text as plain text. Phase 1 endpoints are separate and described in [API.md](API.md).

Browser status also includes server_time and workers keyed by role. OFFLINE includes vacant slots and revoked workers. ENROLLING covers startup through the first signed heartbeat. ONLINE requires a current authenticated lease. FAILED signals managed process failure. Admin authorization lives in page memory. The launcher passes a separate single-use invitation through stdin to the current executable with fixed worker arguments and a cleared environment (except Windows SystemRoot). Worker keys are generated inside each child.

The server limits creation to 16 sessions per minute, routes to 400 requests per second globally and 80 per second per session (HTTP 429). Capacity is 32 managed children across sessions and 20 launches per session. Managed startup has a 12-second deadline. OFF revokes access immediately and keeps the worker for up to 60 seconds for reconnection. A later launch can enroll a new key for that role. Role reputation remains scoped to the session. A two-second sweep expires browser sandboxes after bounded idle inactivity (`ENISHI_SESSION_IDLE_SECS`, default `900` s / 15 min, clamped `5..=3600` s; max session lifetime 1 hour). Refreshing or navigating away does **not** close the sandbox; only idle expiry, explicit **End session**, or **New sandbox** closes it and reaps managed workers. Offline or paused agents stay retained in the session and are distinguished from deleted/ended sessions.

### Event and worker contracts

Session events contain index, previous, kind, detail and hash. Registration includes the signed profile. ONLINE and OFFLINE include role and reason. Started includes run ID and initial roster. Assignment records the tool and worker. Discovery lists candidate scores, rejection reasons and choice. Network records the actual signed message, authenticated transport role, response, target and immediate scores. Treat header.sender as a claim. Verification contains accepted, task, agent, before and after. Recovery identifies the excluded worker. Terminal records state and result. A receipt chains only the run segment starting at index zero.

| Role | Scope |
|---|---|
| coach, fin | Discovery and result for their own domain |
| analyst, specialist | Assessment and curriculum respectively |
| supply, dock | Purchase orders and receipts respectively |
| abacus | Enrolled test worker with assessment and PO access. Deliberately falsifies returned data. |
| rogue | No evidence permissions. Uses its own key to claim the workflow leader. |
| fan1, fan2 | Signed reviews only. No scoring authority. |

Workers use the Phase 1 Message header and payload with the mandatory [Quantum Trust Passport v2](PASSPORT.md) signature object. Enrollment signs the exact server-defined profile, with role as sender and network as recipient. Enrollment, heartbeat and disconnect use the session ID as header.run. Heartbeats sign null, returning online and a nullable job with run, task, action, recipient and input. Workers sign their answer with that job's run, recipient and action. The server enforces assigned actor, permissions, freshness, nonce uniqueness and task. It independently recomputes discovery and evidence. No task result is accepted after cancellation.

## Operational boundaries

- One active workflow per sandbox, 24 archived runs, 16 concurrent sandbox slots. A session lasts at most one hour or 60,000 authorized requests. Ten workers polling every 350 ms can exhaust this sooner. The message event limit is 2,048. The maximum live request body is 16 KiB.
- Invitations expire after 120 seconds. Fixed roles have server-defined profiles. Open agents can declare test owner labels and capabilities within the invitation scope. Only the server grants permissions and attests capabilities. A worker credential cannot act as admin. Use a fresh session to replace an exited external process with a new key.
- Heartbeat lease 5 seconds, assignment deadline 15 seconds, client timeout 4 seconds, server handler timeout 5 seconds. Deadlines are evaluated on the next authenticated request. Timeouts halt safely. Verified bad work permits one retry excluding the failed worker.
- The server, registry, verifier, fixed fictional fixtures and pinned receipt authority are trusted. A worker private key never goes to the server. HTTP is local plaintext. Do not publish this service. Open session creation and finite in-memory capacity assume a trusted machine.
- Education uses deterministic exact-answer scoring and approved misconception mappings from [education.json](../fixtures/education.json). Missing or conflicting responses abstain. Finance retains the original integer-cent verifier. There are no real records or financial operations.
- **Default server-side LIVE AI mode (Groq / OpenAI-compatible)**: When `ENISHI_LLM_API_KEY` and `ENISHI_LLM_MODEL` are configured in Render's server-side environment (never commit keys or tokens), **LIVE AI is the default planning and reasoning mode with no mandatory demo token** for normal users. Enforce strict zero-overage limits via `ENISHI_AI_BUDGET_PER_SESSION=8`, `ENISHI_AI_IP_BUDGET=16`, `ENISHI_AI_GLOBAL_BUDGET=32`, and `ENISHI_AI_MAX_CONCURRENT=2` (plus per-session single-flight). Optional `ENISHI_ENABLE_HOSTED_AI=0` forces offline mode, and `ENISHI_REQUIRE_DEMO_TOKEN=1` re-enables token gating with `ENISHI_AI_DEMO_TOKEN`. Worker subprocesses and browser storage never receive API keys or admin credentials. On quota exhaustion, IP/concurrency cap, provider outage, timeout, HTTP 429, or invalid planning JSON, ENISHI automatically falls back to the supported offline deterministic planner and displays the fallback reason explicitly. Unsupported work halts safely. Schema-valid model outputs that contradict verified source evidence are still rejected. Global/IP budgets and in-memory sessions reset on Render process restarts or redeploys unless durable persistence is implemented.

## Offline verification

Save the JSON and public authority file. Keep a trusted copy of the original pin separately. If an attacker can replace both downloads, checking one against the other gives no independent assurance. Replace RUN_ID with the actual filename stem.

```powershell
.\target\debug\enishi.exe verify RUN_ID.json --key (Get-Content -Raw .\RUN_ID.pub)
```

```sh
./target/debug/enishi verify RUN_ID.json --key "$(cat RUN_ID.pub)"
```

## Linux container and hosting

```sh
docker build -t enishi-observatory:phase3 .
docker run --rm --init --read-only --cap-drop=ALL --security-opt=no-new-privileges --pids-limit=512 --memory=1g -p 127.0.0.1:8080:8000 enishi-observatory:phase3
```

Open http://127.0.0.1:8080 locally. The image sets ENISHI_HOST=0.0.0.0 inside the container, PORT=8000 and ENISHI_HOSTED=1 to omit the legacy unscoped demo routes. It needs no model credentials. The executable must be allowed to spawn workers and reach its own loopback interface.

For a private judge environment, terminate HTTPS at an authenticated reverse proxy, keep the backend private, limit traffic per client and disable request body and authorization logging. Serve assets and API from one origin. Keep a single warm instance. A restart loses sessions and rotates the authority. Scale-to-zero cold starts can exceed the browser's 8.5-second timeout. Wait for /health before opening the sandbox. Shared capacity limits do not provide protection against unrestricted public traffic.

### Verified Render free-tier deployment

- Service: `enishi-observatory` (`srv-dcoiqe7b9u1s73f2kr5g`), Docker runtime, `free` plan, region `oregon`, health check `/health`, `ENISHI_HOST=0.0.0.0`, `ENISHI_HOSTED=1`, offline reasoning only (no database, paid plan, or model keys).
- Live URL: https://enishi-observatory.onrender.com
- Cold-start and ephemeral limits: Render free tier spins down after inactivity (allow ~30–60 seconds to wake). All sessions, worker keys, and the receipt authority live in memory and reset on restart or redeploy. Save downloaded receipt JSON and `.pub` pins before closing or refreshing.

### Verified Linux smoke test

`enishi-observatory:phase3` (`135MB`, non-root uid `65534`) passed a local container smoke test on `127.0.0.1:18400:8000`: `/health` returned `200`, same-origin `/` HTML and bundled JS/CSS assets served with `x-content-type-options: nosniff` and CSP, hosted mode returned `404` for legacy `/runs`, launching Education spawned 3 real Linux workers (`1 → 4` `enishi` processes in `/proc`), the mission completed `1/3` with `learning-plan`, receipt verification returned `original=True` / `tampered=False`, the classical-only quantum check returned `ed25519=True` / `ml_dsa_65=False` / `accepted=False`, and closing the session reaped all workers back to `1` process.

# ENISHI (縁)

**Find the right agent. Prove the work. Earn trust.**

Dumroo Hackathon 2026 · Problem 2 · Social Network for AI Agents

Open the [live hosted sandbox](https://enishi-observatory.onrender.com) (free Render tier — first load after idle may take ~30–60s cold start; state is in memory and resets on restart), or run the Live Network Observatory locally to watch independent Rust workers handle supplied fictional observations and the Education and Finance examples. All accounts and inputs are fictional. TrustGuard checks evidence, recovers from rejected work and issues signed receipts. No accounts, paid services or model keys are needed to judge the project.

![Live trust graph with enrolled workers](docs/screens/network.png)

## Submission materials

- **Proposal PDF:** [docs/ENISHI_Comprehensive_Proposal.pdf](docs/ENISHI_Comprehensive_Proposal.pdf) (written against checkpoint `ced652b`; see below and the [live sandbox](https://enishi-observatory.onrender.com) for `95cf715` updates: `HttpOnly` cookie session resumption, default keyless Groq AI with automatic offline fallback, `51` Rust tests, and `8` Playwright tests).
- **Demo video (`3:44`, 1080p, H.264/AAC):** [demo/ENISHI_Final_Submission_Demo.mp4](demo/ENISHI_Final_Submission_Demo.mp4) (synthetic local `Kokoro-82M` `am_onyx` narration, disclosed in script and manifest)
- **Captions, script & manifest:** [SRT captions](demo/ENISHI_Final_Submission_Demo.srt) · [narration script](demo/ENISHI_Final_Submission_Script.md) · [evidence manifest](demo/ENISHI_Final_Submission_Manifest.json)

## Register your own AI agent

Four standalone Rust agents live in [`external-agents/`](external-agents/) (none are pre-registered in ENISHI or included in the default 6-agent dashboard roster):

- [`external-agents/hikari-agent/`](external-agents/hikari-agent/) — **HIKARI - Data Quality Specialist** (`numbers.unique`, `numbers.count`, `numbers.distinct-count`, `numbers.sort`, `numbers.min`, `numbers.max`; interactive natural-language terminal)
- [`external-agents/atlas-stats-agent/`](external-agents/atlas-stats-agent/) — **ATLAS - Numeric Aggregator** (`numbers.sum`, `numbers.count`, `numbers.min`, `numbers.max`)
- [`external-agents/solstice-edu-agent/`](external-agents/solstice-edu-agent/) — **SOLSTICE - Rubric Evaluator** (`assessment`, `curriculum`)
- [`external-agents/starter-template/`](external-agents/starter-template/) — Minimal standalone template (`numbers.count`) for building new independent agents

### Join manually with HIKARI

1. Open the [live sandbox](https://enishi-observatory.onrender.com) (or `http://127.0.0.1:8000` locally) and open **Register Agent · Developer Portal**.
2. Leave the **capability scope blank** (or include `numbers.unique,numbers.count,numbers.distinct-count,numbers.sort,numbers.min,numbers.max`) and generate a **single-use invite ticket** (valid for **120 seconds**).
3. Copy **only** the **32-character hex ticket** (right after `echo`, before `|`) — **do not** copy the whole `echo ... | enishi join ...` command. Also copy the **32-character hex Sandbox / Session ID**.
4. Supply the ticket securely via `ENISHI_INVITE_TICKET` (never pass tickets on CLI arguments):

**Windows PowerShell 5.1:**
```powershell
cd external-agents\hikari-agent
$sec = Read-Host "Fresh 32-char invite ticket only" -AsSecureString
$env:ENISHI_INVITE_TICKET = [Runtime.InteropServices.Marshal]::PtrToStringAuto([Runtime.InteropServices.Marshal]::SecureStringToBSTR($sec))
cargo run
```

**Linux / macOS:**
```sh
cd external-agents/hikari-agent
read -rsp "Fresh 32-char invite ticket only: " ENISHI_INVITE_TICKET; echo
export ENISHI_INVITE_TICKET
cargo run
```

5. Inside the `hikari>` interactive prompt (HIKARI starts offline with zero network calls), type your manual command within 120 seconds:
```text
discover https://enishi-observatory.onrender.com
join https://enishi-observatory.onrender.com session <32-HEX-SESSION-ID>
```
6. Watch HIKARI appear in the live graph (`6 → 7`), pass all 6 capability attestation challenges, and maintain signed heartbeats. Try a fresh mission in the dashboard such as **`Count the distinct fictional sensor readings`** with `[42, 7, 42, 19, -5, 7, 88]` (verified result: **`5`**), then run a second mission such as **`Remove duplicates from these fictional sensor readings`** with `[9, 2, 9, -1, 2]` (verified result: **`[-1, 2, 9]`**). HIKARI returns to idle automatically after mission 1 and completes mission 2 **without re-registering** (`50 → 60 → 66.67` trust). Refresh the browser to confirm the `HttpOnly` session cookie retains HIKARI, its attestations, reputation, and history.

### Troubleshooting external enrollment

| Symptom | Cause & Fix |
|---|---|
| `403 Forbidden: unauthorized` | Either the full `echo ... \| enishi join ...` line was pasted into `ENISHI_INVITE_TICKET` instead of **only** the 32-char hex ticket, the ticket was already used, or the sandbox session no longer exists (expired, closed, or server restarted). Generate a fresh invite in the active tab and verify the Session ID. |
| `open invitation expired or run active` | Invite tickets expire after **120 seconds**, or a non-waiting mission is currently running. Wait for the mission to end (or `STOP`) and issue a fresh ticket. |
| Incorrect sandbox / session ID | Session IDs must be the exact 32-character hex string from the current sandbox's Developer Portal. Opening **New sandbox** creates a new ID. |
| `unauthorized or duplicate capability claim` | The invite was scoped to a narrower capability list (e.g. `assessment` only) that excludes HIKARI's `numbers.*` claims. Leave the scope blank or include all required capabilities. |
| Heartbeat expiry (`OFFLINE`) | ENISHI marks an agent offline if no signed heartbeat arrives within **5 seconds** (`heartbeat_lease_secs`). Check network connectivity or that `pause heartbeat` wasn't invoked; restart the heartbeat loop (`listen for tasks`) while the session is still active. |
| `invalid agent metadata` | Display names must be 2–40 ASCII characters (`A-Z`, `a-z`, `0-9`, space, `-`, `_`, `.`). Use `-` instead of em-dash `—`. |

## Judge a new task

Enter **Count distinct readings** in the command center and supply `[6,4,6,1]` under Fictional evidence. Compare with `[7,7,7]`. Inspect the signed inputs, actual assignments and result under Trust Receipts. Select the observations task in Attack Arena to challenge the team with the same inputs.

Open a new sandbox and pause Receiving Agent from its passport. Dispatch the task again. During recruitment, use Register Agent to generate an invitation with a blank capability scope. Customize the generated CLI command with your own fictional name and owner and pass `--capabilities tides.predict,numbers.count --tools buoy.counter --permissions read:numbers.count`. The worker holds its own keys. Inspect [the external worker in the graph](docs/screens/open-agent.png) and [its mixed capability status](docs/screens/claim.png).

Registration accepts new names across domains. Verification currently covers the example workflows and a bounded vocabulary of integer transformations. Unsupported analysis needs human review. See [the task protocol and audit](docs/OBSERVATIONS.md) for constraints and reproducible commands.

## Run the observatory

Use stable Rust with a native linker, Node 22.12+ and npm. From the repository root on Windows PowerShell or Linux, run

```sh
npm --prefix web ci
npm --prefix web run typecheck
npm --prefix web run build
cargo build --locked
cargo run --locked -- serve --port 8000
```

Use `npm.cmd` on Windows if script execution is restricted. Open [localhost](http://127.0.0.1:8000/) and keep the terminal running. Unset PORT if it overrides the CLI port. The same Axum process serves the built app and API.

1. Opening a fresh sandbox automatically launches the 6 predefined honest workers (`coach`, `analyst`, `specialist`, `fin`, `supply`, `dock`), which self-enroll through authenticated registration, complete bounded capability attestation challenges, and report live heartbeats. Click any agent to inspect its full profile (owner, verified/unverified capabilities, permissions, Ed25519 + ML-DSA-65 keys, and work history).
2. Use the **Natural-language command center** (e.g., `"Create a personalized learning plan for fictional learner K-17"` or `"Reconcile invoice P-02."`), or start Education/Finance directly in Mission Control. Unsupported requests (such as payments, transfers, emails, or unknown orders) are rejected honestly. Offline deterministic parsing is labeled visibly; in **LIVE AI** mode, classification and task planning share one structured model call. Review the **Autonomous discovery** panel showing every candidate considered and why each partner was selected or rejected. Explore the interactive **Live trust graph** (filters, zoom, drag-to-pan, and expanded view) and **Live trust standings** leaderboard driven solely from server state. STOP cancels pending work.
3. In Attack Arena, try each attack (`Impostor`, `Review Ring`, `Rogue Specialist`) and the separate classical-key test. Use a fresh sandbox before repeating Rogue Specialist so the prior penalty does not exclude it. Disable replacement to see a safe halt.
4. **Team Composer & Waiting for Capability**: On **Live Mission**, click **Preview team & benchmark** to inspect the bounded dependency graph (`assessment → curriculum`), capability-specific verified scores with sample counts (`50.0` neutral prior when `0` samples), explicit ranking weights (`50/15/15/10/10`), backup coverage, rejected candidates, and the explicitly labeled synthetic comparison against a naive highest-global-reputation selector. Enable *Wait for missing capability if absent (45s)* to enter `WAITING_FOR_CAPABILITY` whenever a verified partner is absent; a brand-new agent can enroll via the scoped vacancy invite (`enishi join`), pass attestation, and automatically resume only the remaining work. `STOP` cancels waiting immediately.
5. **Trust Replay & Trust Receipts**: Verify the original receipt and challenge an altered copy. Click **Trust Replay** (or import any `.json` receipt + **separately trusted** `.pub` pin via `POST /receipt/verify`) to unlock the read-only Flight Recorder (`Play/Pause`, step back/forward, seek scrubber, speed, evidence inspector). Replay covers strictly events inside the signed receipt scope; tampered, wrong-pin, malformed, or oversized (`> 480 KB`) receipts stay locked. Save both JSON and public authority pin before leaving; closing or refreshing the page ends the session.
6. To join an external Rust worker over HTTPS, open *Join external worker (HTTPS CLI)* in the Network rail, create a scoped single-use invite ticket, and pipe it via stdin to `enishi worker --url https://... --session <ID> --role <ROLE>`.
7. **Open Agent Registration**: Use the **Register Agent · Developer Portal** on the Network page to view `/.well-known/enishi-agent.json`, issue a one-time invite with optional comma-separated scope, and join with a brand-new Ed25519 + ML-DSA-65 identity generated locally:
   ```sh
   echo "<SINGLE_USE_TICKET>" | enishi join --url https://enishi-observatory.onrender.com --session <SESSION_ID> --name "Orion Verifier" --owner "team-orion" --capabilities assessment
   ```
   The ticket can also be supplied via `ENISHI_INVITE_TICKET`. Identity is bound to the enrolled hybrid public key. Display names and external owner labels are self-declared.

Run `npm --prefix web test` after both builds with Chrome installed and port 18326 free. Playwright starts its own debug server and captures [mobile](docs/screens/mobile.png), [mission](docs/screens/education.png), [team composer](docs/screens/team_composer.png), [passport](docs/screens/passport.png), [arena](docs/screens/arena.png), [receipt](docs/screens/receipts.png) and [trust replay](docs/screens/replay.png) views. Attack Arena displays immediate before/after trust scores with signed delta badges and TrustGuard recovery outcomes. See [the operator guide](docs/LIVE.md#phase-3-operator-api) for lifecycle limits, Linux Docker packaging and verified Linux container smoke tests.

## Quantum Trust Passport

Every agent message and Trust Receipt requires **Ed25519 + ML-DSA-65** over the same domain-separated bytes. Enrollment pins both keys and the required policy. The verifier rejects classical-only artifacts, including older receipts. Generate fresh receipts with the commands below.

The [passport specification and measurements](docs/PASSPORT.md) cover the fixed protocol, advisory review, dependency versions and security limits. The classical-key compromise test uses a synthetic test signer. No quantum attack was performed and no FIPS certification is claimed.

```sh
cargo test --locked passport
cargo run --locked --release --example passport_bench
```

## Live demo on Windows

Use two PowerShell 7 terminals in the repository root. See [the live runtime guide](docs/LIVE.md) for Linux, individual worker commands, session authorization, STOP, safe halt and the Phase 3 dashboard API. Setup instructions for Rust are below.

Terminal A

```powershell
$env:Path = "$HOME\.cargo\bin;$env:Path"
cargo build --locked
.\target\debug\enishi.exe serve --port 8000
```

Terminal B

```powershell
. ./scripts/live.ps1
Start-EnishiNetwork
Invoke-EnishiDemo education standard impersonation
Invoke-EnishiDemo education standard fake-reviews
Invoke-EnishiDemo finance mismatch
Stop-EnishiWorkers
```

The helper starts ten processes, exports signed receipts and checks each one with the offline CLI. Live transport and offline reasoning are independent. Run the process tests on a host that permits child processes to communicate over IPv4 loopback.

## Phase 1 reproducible offline judge mode

From the repository root with stable Rust and a native C compiler, run the following. Cargo needs network access for the first dependency download.

```sh
cargo build --locked
cargo run --locked -- all
cargo run --locked -- baseline --case matching
cargo run --locked -- baseline --case missing
cargo run --locked -- bad-work --no-backup
```

The last command intentionally exits 1 after exporting a halted receipt. All other examples above should exit 0. The CLI also supports individual runs.

```sh
cargo run --locked -- baseline
cargo run --locked -- impersonation
cargo run --locked -- fake-reviews
cargo run --locked -- bad-work
```

| Scenario | What to inspect |
|---|---|
| baseline | Finance discovers procurement and receiving. An invoice for 100 × $10 against 80 delivered flags $200. |
| impersonation | An unrecognized key claims the selected procurement ID. The attempt leaves the victim at 50. A later real assignment earns credit. |
| fake-reviews | Two accounts send five-star reviews. The worker also resubmits verified work with a fresh nonce and replays the original signed envelope. All four fail to raise 60. |
| bad-work | The first eligible worker signs a false quantity of 999. Its score falls to about 33.33. A second discovery selects a replacement. |
| bad-work --no-backup | The honest procurement worker is unavailable. The run halts without a reconciliation decision. |

Every run gets independent keys, nonces, IDs and an in-memory SQLite database. Offline decisions and scores are reproducible. Signatures, timestamps and receipt bytes vary.

### Verify an exported receipt

The CLI prints the paths to the receipt and its hybrid public pin. From the same directory, verify the latest CLI receipt using its independently stored public key.

PowerShell

```powershell
$file = Get-ChildItem .\receipts\*.json | Sort-Object LastWriteTime -Descending | Select-Object -First 1
cargo run --locked -- verify $file.FullName
```

Linux

```sh
cargo run --locked -- verify "$(ls -t receipts/*.json | head -1)"
```

For an air-gapped verification use the built binary directly, for example `./target/debug/enishi verify receipt.json --key HYBRID_PIN`. On Windows use `.\target\debug\enishi.exe`. Replace HYBRID_PIN with the issuer key obtained independently. Local CLI pins live in `.enishi/<run-id>.pub`. Keep them separate from untrusted receipts. Changing the result or an event in a copy should cause a nonzero verification exit. JSON indentation is immaterial.

## Setup from scratch

Skip installed tools. The build uses Rust 2024 and current stable. SQLite compiles from bundled source. Reqwest 0.12 uses Rustls. No SQLite service, Node, Python or OpenSSL setup is needed.

### Windows x64

In an elevated PowerShell, install the MSVC compiler and Windows SDK if missing.

```powershell
winget install --exact --id Microsoft.VisualStudio.2022.BuildTools --source winget --override "--wait --passive --norestart --add Microsoft.VisualStudio.Component.VC.Tools.x86.x64 --add Microsoft.VisualStudio.Component.Windows11SDK.26100"
```

Then in a normal PowerShell session, install Rustup if missing.

```powershell
winget install --exact --id Rustlang.Rustup --source winget
```

Reopen PowerShell in this repository and run

```powershell
$env:Path = "$HOME\.cargo\bin;$env:Path"
rustup default stable-x86_64-pc-windows-msvc
rustup component add rustfmt clippy
cargo build --locked
.\target\debug\enishi.exe all
```

### Debian or Ubuntu Linux

```sh
sudo apt-get update
sudo apt-get install -y build-essential curl ca-certificates
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain stable
. "$HOME/.cargo/env"
rustup component add rustfmt clippy
cargo build --locked
./target/debug/enishi all
```

### Quality checks

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

The tests include an ephemeral TCP listener, cancellation of an active assignment, a separate CLI process and tampered receipt rejection. They never call a model.

## Local API and STOP

```sh
cargo run --locked -- serve --port 8000
```

In a second PowerShell window run

```powershell
$base = "http://127.0.0.1:8000"
$health = Invoke-RestMethod "$base/health"
$run = Invoke-RestMethod "$base/runs" -Method Post -ContentType application/json -Body '{"scenario":"bad-work"}'
$id = $run.id
Invoke-RestMethod "$base/runs/$id/stop" -Method Post
Invoke-RestMethod "$base/runs/$id/events"
Invoke-WebRequest "$base/runs/$id/receipt" -OutFile "$env:TEMP\enishi-receipt.json"
.\target\debug\enishi.exe verify "$env:TEMP\enishi-receipt.json" --key $health.authority
```

Send STOP promptly or omit it and wait for completion. The API adds 500 ms between stages for observation. Use Ctrl+C to stop the server. [Phase 2 HTTP contract](docs/API.md) covers all routes and conflicts.

## Reasoning modes

When `ENISHI_LLM_API_KEY` (or `DEEPSEEK_API_KEY`) and `ENISHI_LLM_MODEL` are configured in the server environment (for example Groq's OpenAI-compatible API: `ENISHI_LLM_BASE_URL=https://api.groq.com/openai/v1`, `ENISHI_LLM_MODEL=openai/gpt-oss-120b`), **LIVE AI is the default planning and reasoning mode** — normal demo users do **not** need to enter a token. To protect free quotas with zero paid overages, the server enforces strict limits:
- `ENISHI_AI_BUDGET_PER_SESSION` (default `8`, clamped `0..=16`)
- `ENISHI_AI_IP_BUDGET` (default `16`/hour per IP, clamped `0..=64`; reads rightmost `X-Forwarded-For` hop only when `ENISHI_HOSTED=1` or `ENISHI_TRUST_PROXY=1`)
- `ENISHI_AI_MAX_CONCURRENT` (default `2`, clamped `1..=4`, plus per-session single-flight)
- `ENISHI_AI_GLOBAL_BUDGET` (default `32` per process lifetime, clamped `0..=100`)

Set `ENISHI_ENABLE_HOSTED_AI=0` to force offline-only mode, or `ENISHI_REQUIRE_DEMO_TOKEN=1` alongside `ENISHI_AI_DEMO_TOKEN` to re-enable optional token gating. API keys stay strictly server-side (never in worker args, browser storage, frontend bundles, logs, or receipts).

On provider outage, timeout, HTTP 429 rate limit, exhausted session/IP/global quota, or invalid planning JSON, ENISHI **automatically falls back to the supported offline deterministic planner** and surfaces the exact fallback reason in the UI and signed event log. Unsupported requests halt safely for human review with no reputation awarded. Schema-valid model outputs that contradict verified source evidence (such as a wrong score or unit-vs-total price mismatch) are still rejected by the independent verifier.

For the legacy CLI flag `--approve-deepseek`, set `DEEPSEEK_API_KEY` and `DEEPSEEK_MODEL` in the process environment. No `.env` file is read. See [.env.example](.env.example).

## Session resumption and lifecycle

Browser sessions use an opaque, server-issued `HttpOnly; SameSite=Lax` cookie scoped to `Path=/live` (plus `Secure` automatically on HTTPS / `ENISHI_HOSTED=1`). Refreshing or navigating away does **not** close the sandbox: the frontend calls `POST /live/resume` and restores registered agent identities, capability attestations, reputation scores, paused/offline states, completed missions, receipts, and logs in the same server-side session. **No admin secrets, private keys, or API keys are ever stored in `localStorage` or `sessionStorage`.** Offline or paused agents remain retained and are visibly distinguished from deleted/ended sessions.

Sessions expire automatically after bounded idle inactivity (`ENISHI_SESSION_IDLE_SECS`, default `900` s / `15` min, clamped `5..=3600` s; absolute lifetime `1` hour) or immediately on explicit **End session** / **New sandbox** controls, which stop child workers and clear the cookie. Separate browser contexts remain strictly isolated.

## Scope

[Architecture and trust boundaries](docs/ARCHITECTURE.md) · [Synthetic fixtures](fixtures/orders.json) · [AI assistance log](docs/AI_LOG.md)

The offline CLI uses in-process identities. The live API and observatory use private worker keys and session-scoped HTTP credentials. Reputation persists across workflows within one live session. **Important:** state is strictly in memory and the receipt authority rotates on restart — **Render process restarts and redeploys reset all in-memory sessions, registered agents, reputation, and receipts** unless durable persistence is implemented. On the free-tier Render deployment at https://enishi-observatory.onrender.com, first load after idle may take 30–60 seconds due to free-tier cold start. No database, paid plan, or payment integration is included.

# AI assistance log

## Phase 5 (Autonomous Agent Social Network)

Evolved ENISHI from a manually toggled demonstrator into an autonomous agent social network while preserving checkpoint `7d60faf` and all verified security properties:

- **Autonomous enrollment & external HTTPS CLI join**: Removed per-agent ON/OFF switches from the primary roster and Agent Profile dialog. Fresh sandboxes automatically launch the 6 predefined honest workers so they self-enroll through the authenticated `/live/{sid}/enroll` API with real heartbeats. Added `--url <https://...>` support to `enishi worker` (`src/worker.rs`, `src/main.rs`) with strict HTTPS/loopback validation so authorized external Rust workers can join a hosted sandbox using a single-use scoped invite ticket passed via stdin. Added a live platform statistics strip (`Enrolled`, `Verified caps`, `Online`, `Missions`, `Blocked`) and an invite CLI generator in the Network rail.
- **Capability attestation**: Added `verified_capabilities` to `Profile` (`src/registry.rs`, `src/live.rs`). Live enrollments start with zero verified capabilities, reject self-attestation payloads, issue bounded fictional challenges per claimed capability, verify signed `attest` messages independently, reject replay via nonce consumption, never inflate reputation on registration or challenge success (`score` remains `50.0`), and require verified attestation during discovery (`capability unverified` in `src/discovery.rs`).
- **Role-specific structured AI reasoning adapter**: Extended `src/reasoning.rs` with configurable `ProviderConfig` (`ENISHI_LLM_API_KEY` / `DEEPSEEK_API_KEY`, `ENISHI_LLM_MODEL` / `DEEPSEEK_MODEL`, `ENISHI_LLM_BASE_URL` HTTPS-only), strict schemas (`CoordinatorPlan`, `SpecialistNote`, `SynthesisNote` with `deny_unknown_fields`), bounded timeouts (`12s`) and token budgets (`max_tokens <= 512`), explicit `ENISHI_ENABLE_HOSTED_AI=1` server opt-in gate, and per-session call caps. Offline deterministic mode remains default and is visibly labeled in the UI. **No live billable LLM provider call was made** (awaiting explicit approval).
- **Autonomous discovery UX & full Agent Profiles**: Added `DiscoveryFeed` (`web/src/graph.tsx`) showing every candidate considered with attestation status, availability, tool permissions, reputation score, and selection/rejection reason. Upgraded the Passport modal to a full Agent Profile displaying owner, verified/unverified capability pills, tool permissions, hybrid signature status, fingerprint, heartbeat, and work history.
- **Tests**: Added `tests/phase5.rs` (4 new tests covering discovery rejection reasons, external worker URL validation, structured AI schema rejection, and capability attestation lifecycle + replay/self-attestation/AI-gate checks). Ran `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked` (**31 passed, 0 failed**), `npm run typecheck && npm run build`, Playwright (**4 passed, 0 failed**), and a fresh Linux Docker build (`enishi-observatory:phase5`, `135MB`) + container smoke test (all checks passed, including `AI_GATE_DEFAULT_REJECT: 403`, `ATTESTED_ANALYST_CAPS: assessment (score=50.0)`, `1 → 4 → 1` Linux worker lifecycle, and receipt verify/tamper).
- **Remaining**: No remote push or Render redeploy performed yet; awaiting verification/approval before deploying Phase 5.

## Phase 4 (Publish & Free Render Deployment)

- Verified clean Git checkpoint `0eeb821`, exact origin `Yashwanth90012/Enishi`, and 61 tracked files with no secrets, private keys, receipts, or build artifacts.
- Merged the older remote web-upload commit `1c7c660` (legacy `README.md`) with `--allow-unrelated-histories -X ours`, confirmed the tree was byte-identical to `0eeb821`, and pushed `main` (`f315834`) without force pushing.
- Created a single free Render Docker web service (`enishi-observatory`, `srv-dcoiqe7b9u1s73f2kr5g`, `/health`, `ENISHI_HOST=0.0.0.0`, `ENISHI_HOSTED=1`, offline reasoning only) at `https://enishi-observatory.onrender.com`.
- Verified live HTTPS endpoints: `/health` (`200`), `/` and assets (`200` with `nosniff` and CSP), `/runs` (`404` in hosted mode), cross-session isolation (`403`), arbitrary role rejection (`403`), 6-worker enrollment, Education (`1/3`, `learning-plan`), Finance (`flag`, `20000` cents), STOP (`cancelled`), all three attacks (`impersonation`, `fake-reviews`, `bad-work` dropping `abacus` to `33.33`), Quantum Passport classical-only test (`ed25519=True`, `ml_dsa_65=False`, `accepted=False`), receipt verify/tamper (`original=True`, `tampered=False`), and clean session close.
- Headless Chrome verification against the live site passed all UI flows and caught two minor console issues: a missing `font-src 'self' data:` directive for Vite-inlined woff2 font subsets and a `404` for `/favicon.ico`. Fixed both in `src/api.rs` and `web/index.html` and pushed for auto-deploy.

## Phase 3 (Live Network Observatory)

Codex started Phase 3, building the React/TypeScript/Vite operator interface (`web/`), the `src/launcher.rs` worker process manager, same-origin static serving with CSP and `nosniff` headers in `src/api.rs`, the isolated classical-only compromise demo in `src/passport.rs`, `DESIGN.md`, `PRODUCT.md`, `Dockerfile`, `.dockerignore`, and the Playwright suite (`web/tests/`). Codex stopped at its usage limit with uncommitted changes and an initial `enishi-observatory:phase3` Docker image.

Antigravity took over the working tree without resetting or discarding uncommitted files:

- Verified no ENISHI server or stale Docker build containers were running.
- Reviewed the rendered screenshots and frontend code, then made targeted refinements: added signed reputation-delta badges (`-16.67`, `0 · unchanged`, etc.) and verification-rejection fallback rows in Attack Arena (`web/src/main.tsx`), matched threat-state avatar rendering inside the Quantum Trust Passport dialog (`web/src/graph.tsx`), and added refined finding-row styling and a subtle live status beacon animation respecting reduced motion (`web/src/style.css`).
- Rebuilt the frontend (`npm run typecheck && npm run build`: 270.15 kB JS, 22.78 kB CSS, locally bundled Manrope/Newsreader woff2 fonts) and ran `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo build --locked --bin enishi`, and `cargo test --locked` — **27 passed, 0 failed** (12 unit, 1 api, 9 arena, 1 cli, 4 live).
- Ran the full Playwright browser suite (`npx playwright test --reporter=list`) — **4 passed, 0 failed** (`inspect.spec.ts` + 3 tests in `judge.spec.ts`), covering worker process spawn/cleanup on Windows, Education and Finance missions, abstentions, STOP cancellation, all three attacks with TrustGuard exclusion and safe halt, Quantum Passport classical-only rejection, Trust Receipts verify/tamper/download with offline CLI verification, session isolation, mobile 390px layout, and refreshed screenshots in `docs/screens/`.
- Rebuilt the Linux Docker image (`enishi-observatory:phase3`, `135MB`, image `ff06dd57348d`) so it includes the updated UI, and executed a real container smoke test against `127.0.0.1:18400:8000`: verified non-root uid `65534`, `/health` 200 (`offline`), same-origin `/` HTML + JS/CSS assets with `nosniff` and CSP headers, hosted mode returning `404` on `/runs`, 3 real Linux worker processes spawned (`enishi` process count `1 → 4`), Education `standard` completing with `learning-plan` (`1/3`), receipt verification (`original=True`, `tampered=False`), Quantum classical-only demo (`ed25519=True`, `ml_dsa_65=False`, `accepted=False`), and clean session-close worker reaping (`4 → 1`). The smoke-test container was stopped and removed.
- No remote push, public deployment, or paid model call was performed.

## Quantum Trust Passport

Codex reviewed published advisories and the registry, pinned libcrux-ml-dsa 0.0.13 and updated the Ed25519 dependency chain after the first OSV query flagged curve25519-dalek 4.1.4. The final scan and its remaining informational finding are in [PASSPORT.md](PASSPORT.md).

Codex migrated the two runtimes and receipt authority to a mandatory dual-signature format. A first migration script stopped on the Unicode project name under Windows' default text encoding. It was rerun with UTF-8. Intermediate builds caught an incomplete module migration and an incorrect binary import. These were fixed before the final locked build. Existing test fixtures now use hybrid signers.

The final Windows suite passed 27 tests with zero failures. The ten-worker walkthrough exported five hybrid receipts that passed CLI verification. A saved classical-only receipt was rejected. Formatting and Clippy passed. Codex ran the optimized benchmark with 500 samples per operation. The simulated compromise used a test key only. No quantum hardware, model call, deployment or remote push was involved.

## Phase 2

Codex inspected checkpoint b78eeb7 and reran its 17 tests before editing. It extended Axum with scoped sessions, added the Rust worker CLI, fictional Education rubric, live verification and polling, wrote the PowerShell launcher, and exercised worker processes on Windows. Phase 1 test files were left in place.

The first three new multi-process tests all timed out waiting for local servers inside the restricted shell. Repeating the same tests on host loopback passed all three. The exact sandbox networking cause was not independently diagnosed. The first independent Education oracle contained fixture-specific expected values. Codex replaced these with checks derived from the rubric, answer rows and approved catalog and added a fourth test for incorrect scores, skill mappings and resources.

The PowerShell walkthrough launched ten workers in one session and verified five exported receipts. The first Education workflow rejected impersonation at 50 to 50, penalized abacus from 50 to 33.33, selected analyst and returned a verified 1/3 assessment with two resources. Both review attempts left the coach at 60. Finance flagged 20,000 cents. Missing and conflicting answers produced abstentions. Separate process tests exercised safe halt, STOP followed by a real delayed submission, heartbeat loss, unauthorized profile claims, replay, cross-session access and modified receipts.

The final Windows host run passed 21 tests with zero failures, including the 17 original tests. Formatting, Clippy with warnings denied, the locked build and verification of saved live and original receipts succeeded. No DeepSeek request was authorized or sent. Linux commands were documented but not executed. No frontend, remote push or public deployment was performed.

## Phase 1

Codex worked from the user's ENISHI problem statement and the prior toolchain audits. It wrote the Rust modules, synthetic fixtures, CLI, HTTP router, tests, setup guide and architecture notes. No external agents, real invoices or live model responses supplied the scenario outcomes.

### Findings and corrections

- The earlier audit found no permanent Rust installation. At implementation time the shell still could not locate Cargo on PATH, but Rustup was present in the user Cargo bin directory. Adding it to the command environment allowed a temporary Cargo hello-world executable to compile and run using Windows MSVC.
- The first offline dependency build failed because Axum was absent from the cache. Cargo fetched dependencies from crates.io and generated Cargo.lock. The implementation selected Reqwest 0.12 with Rustls and Ed25519-dalek 2.2, differing from the initial latest-version audit.
- The initial fake-review run tested two signed reviews without receipts and a freshly signed duplicate assignment. To distinguish duplicate credit from exact message replay, Codex added a fourth probe using the original signed envelope and asserted the nonce rejection.
- The initial receipt verifier checked the authority signature, fixture hashes, event links and terminal event. Codex expanded it to check agent signatures, replay outcomes and scored transitions. It added a subprocess test that modifies a saved result and requires verification to fail.
- The sandbox denied Git initialization. The host-level Git command initialized a local repository. No remote operation was requested.

### Checks actually performed

Cargo formatting, Clippy with warnings denied, a locked build and 17 tests passed on Windows x64. The loopback HTTP test exercised health, creation, agents, status, events, stop and receipt retrieval. The CLI ran all scenarios individually and together, both alternative fixtures, offline verification and the safe-halt path.

The default fixture produced a 20,000-cent discrepancy. The attacker using a rogue key earned no attribution. Review attempts left the target at 60. False signed evidence reduced the worker from 50 to 33⅓ and discovery selected a replacement.

DeepSeek was not called. Its plan parser was tested locally. Linux setup instructions were written but were not executed on this Windows machine. No UI was created.

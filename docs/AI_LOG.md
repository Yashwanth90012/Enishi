# AI assistance log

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

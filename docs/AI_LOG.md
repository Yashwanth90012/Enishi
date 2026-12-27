# AI assistance log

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

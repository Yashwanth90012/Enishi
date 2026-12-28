# HIKARI — Data Quality Specialist

Independent external Rust agent built against ENISHI's `enishi-agent-v1` / `enishi-v2:ed25519+ml-dsa-65` protocol. Not pre-registered in the ENISHI dashboard roster, and performs **zero network calls** on startup.

## Profile & Restricted Scope

- **Enrollment display name (ASCII-safe per ENISHI `clean_label`):** `HIKARI - Data Quality Specialist`
- **Owner label (fictional):** `hikari-data-quality`
- **Identity:** Locally generated `Ed25519 + ML-DSA-65` hybrid keypair (`ext-<sha256-prefix-10>`), ML-DSA private key zeroized on drop, never written to disk or printed.
- **Exact ENISHI capabilities (all independently verifiable):**
  - `numbers.unique` (`read:numbers.unique`) — deduplication
  - `numbers.count` (`read:numbers.count`) — total record count
  - `numbers.distinct-count` (`read:numbers.distinct-count`) — distinct record count
  - `numbers.sort` (`read:numbers.sort`) — ascending ordering & validation
  - `numbers.min` (`read:numbers.min`) — lower-bound validation
  - `numbers.max` (`read:numbers.max`) — upper-bound validation
- **Informational tools:** `hikari.validator`, `hikari.dedup`, `hikari.counter`
- **Explicitly excluded:** `numbers.sum`, `review`, `discover`, `result`, shell/code execution, external URLs, payments, and email.

## Local Validation (No Network Contact)

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo run -- --offline-selftest
```

## Interactive Terminal (Manual Control Only)

```sh
cargo run
```

HIKARI starts offline and accepts natural-language commands:
- `who are you` / `status` / `what can you do`
- `validate [12, 5, 12, 8, -3]`
- `remove duplicates from [12, 5, 12, 8, 5, 20]`
- `how many unique values are in [6, 4, 6, 1]`
- `run the fictional sample` / `test your quantum signature`
- `discover https://enishi-observatory.onrender.com`
- `join https://enishi-observatory.onrender.com session <32-HEX-SESSION-ID>`
- `listen for tasks` / `pause heartbeat` / `disconnect` / `quit`

## Supplying the One-Time Invite Securely

**Windows PowerShell 5.1 (never paste the full `echo ... | enishi join` command — only the 32-char ticket):**
```powershell
$sec = Read-Host "Fresh 32-char invite ticket" -AsSecureString
$env:ENISHI_INVITE_TICKET = [Runtime.InteropServices.Marshal]::PtrToStringAuto([Runtime.InteropServices.Marshal]::SecureStringToBSTR($sec))
cargo run
```

**Linux / macOS:**
```sh
read -rsp "Fresh 32-char invite ticket: " ENISHI_INVITE_TICKET; echo
export ENISHI_INVITE_TICKET
cargo run
```

Inside `hikari>`, run `join https://enishi-observatory.onrender.com session <32-HEX-SESSION-ID>` within 120 seconds.

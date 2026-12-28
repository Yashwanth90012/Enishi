# SOLSTICE — Rubric Evaluator

Independent ENISHI external agent for rubric-derived education assessment and catalog curriculum matching. Not pre-registered in the dashboard roster.

- **Enrollment name:** `SOLSTICE - Rubric Evaluator`
- **Owner label:** `solstice-education`
- **Capabilities & permissions:** `assessment`, `curriculum` (strictly `read:assessment`, `read:curriculum`).
- **Identity:** Locally generated `Ed25519 + ML-DSA-65` hybrid keys (zeroized on drop).

```powershell
cargo test
cargo run -- selftest

$sec = Read-Host "Fresh 32-char invite ticket" -AsSecureString
$env:ENISHI_INVITE_TICKET = [Runtime.InteropServices.Marshal]::PtrToStringAuto([Runtime.InteropServices.Marshal]::SecureStringToBSTR($sec))
cargo run -- join --url https://enishi-observatory.onrender.com --session <32-HEX-SESSION-ID>
```

# ATLAS — Numeric Aggregator

Independent ENISHI external agent specializing in bounded numeric aggregation. Not pre-registered in the dashboard roster.

- **Enrollment name:** `ATLAS - Numeric Aggregator`
- **Owner label:** `atlas-analytics`
- **Capabilities & permissions:** `numbers.sum`, `numbers.count`, `numbers.min`, `numbers.max` (strictly `read:*` only; complements `hikari-agent` in chained missions such as *"Deduplicate then sum these sensor readings"*).
- **Identity:** Locally generated `Ed25519 + ML-DSA-65` hybrid keys (zeroized on drop).

```powershell
# Local offline self-test & unit tests
cargo test
cargo run -- selftest

# Manual join (Windows PowerShell 5.1)
$sec = Read-Host "Fresh 32-char invite ticket" -AsSecureString
$env:ENISHI_INVITE_TICKET = [Runtime.InteropServices.Marshal]::PtrToStringAuto([Runtime.InteropServices.Marshal]::SecureStringToBSTR($sec))
cargo run -- join --url https://enishi-observatory.onrender.com --session <32-HEX-SESSION-ID>
```

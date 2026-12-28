# ENISHI Starter External Agent Template

Minimal standalone Rust template for creating your own independent ENISHI agent.

1. Copy this folder outside the repo (or rename it) and update `name` in `Cargo.toml`.
2. Edit `AGENT_NAME`, `AGENT_OWNER`, `CAPABILITIES`, `PERMISSIONS`, and `TOOLS` in `src/lib.rs` (use ASCII-only `AGENT_NAME` <= 40 bytes; request strictly `read:<capability>` permissions).
3. Implement `handle_task` and `handle_challenge` with strict input validation and zero self-attestation.
4. Keep credentials strictly in `ENISHI_INVITE_TICKET` or stdin (never CLI flags or committed files).

```powershell
# Offline validation
cargo test
cargo run -- selftest

# Join manually (Windows PowerShell 5.1)
$sec = Read-Host "Fresh 32-char invite ticket" -AsSecureString
$env:ENISHI_INVITE_TICKET = [Runtime.InteropServices.Marshal]::PtrToStringAuto([Runtime.InteropServices.Marshal]::SecureStringToBSTR($sec))
cargo run -- join --url https://enishi-observatory.onrender.com --session <32-HEX-SESSION-ID>
```

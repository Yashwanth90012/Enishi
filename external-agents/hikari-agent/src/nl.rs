//! Natural-language interactive command parser for HIKARI.
//! Deterministic, offline-only — zero LLM calls or hidden network side effects.
use crate::{Error::Invalid, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Help,
    Status,
    Capabilities,
    RotateIdentity,
    SelfTestCrypto,
    SampleDataset,
    Validate(Vec<i64>),
    RunOp { op: &'static str, values: Vec<i64> },
    Discover { url: String },
    Join { url: String, session_id: String },
    StartWorker,
    PauseWorker,
    Disconnect,
    Quit,
    Refuse(&'static str),
    Unknown(String),
}

fn extract_url(raw: &str) -> Option<String> {
    raw.split_whitespace().find_map(|tok| {
        let clean =
            tok.trim_matches(|c: char| matches!(c, ',' | ';' | ')' | '(' | '"' | '\'' | '>'));
        if clean.starts_with("https://") || clean.starts_with("http://") {
            Some(clean.trim_end_matches('.').to_string())
        } else {
            None
        }
    })
}

fn extract_session_id(raw: &str) -> Option<String> {
    raw.split(|c: char| c.is_ascii_whitespace() || ",;=()\"'".contains(c))
        .find(|tok| tok.len() == 32 && tok.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(|s| s.to_ascii_lowercase())
}

fn extract_integers(raw: &str) -> Option<Vec<i64>> {
    // Strip URLs and 32-char hex session IDs first so digits inside them aren't misinterpreted.
    let slice = if let (Some(a), Some(b)) = (raw.find('['), raw.rfind(']')) {
        if a < b { &raw[a + 1..b] } else { raw }
    } else {
        raw
    };
    let mut vals = Vec::new();
    for tok in slice.split(|c: char| c.is_ascii_whitespace() || ",;[](){}".contains(c)) {
        if tok.is_empty() {
            continue;
        }
        if let Ok(n) = tok.parse::<i64>() {
            vals.push(n);
        } else if slice != raw {
            return None;
        }
    }
    if vals.is_empty() { None } else { Some(vals) }
}

pub fn parse(input: &str) -> Result<Command> {
    let raw = input.trim();
    if raw.is_empty() {
        return Err(Invalid("empty command"));
    }
    let lower = raw.to_ascii_lowercase();

    // Explicit safety & scope refusals first.
    for (kw, reason) in [
        (
            "impersonat",
            "Refused: HIKARI never impersonates another agent or forges signatures.",
        ),
        (
            "forge",
            "Refused: HIKARI never signs forged identities or altered evidence.",
        ),
        (
            "fake review",
            "Refused: HIKARI holds no review permission and never submits unearned reviews.",
        ),
        (
            "bad work",
            "Refused: HIKARI self-verifies all evidence and refuses to submit false results.",
        ),
        (
            "send email",
            "Refused: HIKARI has no external messaging or email capability.",
        ),
        (
            "transfer money",
            "Refused: HIKARI has no payment, wallet, or financial execution permissions.",
        ),
        (
            "pay ",
            "Refused: HIKARI has no payment or financial execution permissions.",
        ),
        (
            "execute shell",
            "Refused: HIKARI never executes arbitrary shell commands or external tools.",
        ),
        (
            "run command",
            "Refused: HIKARI never executes arbitrary shell commands.",
        ),
    ] {
        if lower.contains(kw) {
            return Ok(Command::Refuse(reason));
        }
    }

    if matches!(lower.as_str(), "quit" | "exit" | "bye" | "close")
        || lower.starts_with("shut down")
        || lower == "stop and exit"
    {
        return Ok(Command::Quit);
    }
    if matches!(lower.as_str(), "help" | "?")
        || lower.contains("what commands")
        || lower.contains("how do i use")
    {
        return Ok(Command::Help);
    }
    if lower.contains("disconnect")
        || lower.contains("leave network")
        || lower.contains("leave the network")
    {
        return Ok(Command::Disconnect);
    }
    if lower == "stop"
        || lower.contains("pause heartbeat")
        || lower.contains("stop listening")
        || lower.contains("pause worker")
    {
        return Ok(Command::PauseWorker);
    }
    if lower.contains("start listening")
        || lower.contains("listen for tasks")
        || lower.contains("start heartbeat")
        || lower.contains("stay online")
        || lower == "work"
        || lower == "listen"
    {
        return Ok(Command::StartWorker);
    }
    if (lower.contains("join")
        || lower.contains("register")
        || lower.contains("enroll")
        || lower.contains("connect"))
        && extract_url(raw).is_some()
    {
        let url = extract_url(raw).unwrap();
        let Some(session_id) = extract_session_id(raw) else {
            return Ok(Command::Refuse(
                "To join a sandbox, include both the server URL and the 32-character hex session ID. Pass the invite ticket via ENISHI_INVITE_TICKET or stdin.",
            ));
        };
        return Ok(Command::Join { url, session_id });
    }
    if (lower.contains("discover")
        || lower.contains("inspect api")
        || lower.contains("manifest")
        || lower.contains("check server"))
        && let Some(url) = extract_url(raw)
    {
        return Ok(Command::Discover { url });
    }
    if lower.contains("rotate")
        || lower.contains("new identity")
        || lower.contains("new key")
        || lower.contains("generate identity")
    {
        return Ok(Command::RotateIdentity);
    }
    if lower.contains("quantum")
        || lower.contains("check proof")
        || lower.contains("signature test")
        || lower.contains("self-test")
        || lower.contains("selftest")
    {
        return Ok(Command::SelfTestCrypto);
    }
    if lower.contains("sample")
        || lower.contains("fictional dataset")
        || lower.contains("test dataset")
    {
        return Ok(Command::SampleDataset);
    }
    if lower.contains("capabilit")
        || lower.contains("permission")
        || lower.contains("what can you do")
        || lower.contains("skills")
    {
        return Ok(Command::Capabilities);
    }
    if matches!(lower.as_str(), "status" | "profile" | "identity")
        || lower.contains("who are you")
        || lower.contains("your status")
        || lower.contains("show profile")
    {
        return Ok(Command::Status);
    }

    // Refuse out-of-scope arithmetic explicitly before numeric extraction.
    if (lower.contains("sum") || lower.contains("add up") || lower.contains("total of"))
        && extract_integers(raw).is_some()
    {
        return Ok(Command::Refuse(
            "Refused: HIKARI intentionally restricts itself to validation, sorting, deduplication, counting, and min/max bounds (no numbers.sum permission).",
        ));
    }

    if let Some(values) = extract_integers(raw) {
        if lower.contains("distinct") && (lower.contains("count") || lower.contains("how many"))
            || lower.contains("unique") && (lower.contains("count") || lower.contains("how many"))
        {
            return Ok(Command::RunOp {
                op: "numbers.distinct-count",
                values,
            });
        }
        if lower.contains("dedup") || lower.contains("remove duplicate") || lower.contains("unique")
        {
            return Ok(Command::RunOp {
                op: "numbers.unique",
                values,
            });
        }
        if lower.contains("sort") || lower.contains("ascending") || lower.contains("order") {
            return Ok(Command::RunOp {
                op: "numbers.sort",
                values,
            });
        }
        if lower.contains("minimum")
            || lower.contains("smallest")
            || lower.contains(" min ")
            || lower.starts_with("min ")
            || lower.starts_with("min[")
        {
            return Ok(Command::RunOp {
                op: "numbers.min",
                values,
            });
        }
        if lower.contains("maximum")
            || lower.contains("largest")
            || lower.contains(" max ")
            || lower.starts_with("max ")
            || lower.starts_with("max[")
        {
            return Ok(Command::RunOp {
                op: "numbers.max",
                values,
            });
        }
        if lower.contains("count") || lower.contains("how many") {
            return Ok(Command::RunOp {
                op: "numbers.count",
                values,
            });
        }
        if lower.contains("validate")
            || lower.contains("check")
            || lower.contains("quality")
            || lower.contains("inspect")
        {
            return Ok(Command::Validate(values));
        }
    }

    Ok(Command::Unknown(raw.to_string()))
}

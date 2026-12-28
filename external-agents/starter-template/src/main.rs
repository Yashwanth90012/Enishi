use clap::{Parser, Subcommand};
use serde_json::json;
use starter_external_agent::{
    AGENT_NAME, AGENT_OWNER, AgentClient, CAPABILITIES, PERMISSIONS, Result, build_enrollment,
    handle_task,
    protocol::{MAX_BODY_BYTES, Message, POLICY, Passport},
};
use std::io::{self, BufRead};
use zeroize::Zeroizing;

#[derive(Parser)]
#[command(about = "Starter template for building independent ENISHI agents")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    Selftest,
    Join {
        #[arg(long)]
        url: String,
        #[arg(long)]
        session: String,
        #[arg(long, default_value_t = 0)]
        duration_secs: u64,
    },
}

fn read_ticket() -> Result<Zeroizing<String>> {
    if let Ok(v) = std::env::var("ENISHI_INVITE_TICKET")
        && !v.trim().is_empty()
    {
        return Ok(Zeroizing::new(v.trim().to_string()));
    }
    let mut line = String::new();
    io::stdin().lock().read_line(&mut line)?;
    Ok(Zeroizing::new(line.trim().to_string()))
}

#[tokio::main(worker_threads = 2)]
async fn main() -> Result<()> {
    match Cli::parse().cmd {
        Cmd::Selftest => {
            let key = Passport::generate();
            let e = build_enrollment(key.public_key().to_owned());
            e.validate()?;
            let msg = Message::new(
                &key,
                key.agent_id(),
                "network",
                &"0".repeat(32),
                "enroll",
                json!(e),
            );
            let bytes = serde_json::to_vec(&msg)?.len();
            assert!(bytes <= MAX_BODY_BYTES);
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "name": AGENT_NAME, "owner": AGENT_OWNER, "agent_id": key.agent_id(),
                    "policy": POLICY, "enrollment_bytes": bytes,
                    "capabilities": CAPABILITIES, "permissions": PERMISSIONS,
                    "sample_count": handle_task("numbers.count", &json!([10, 20, 30]))?,
                    "network_calls_made": 0
                }))?
            );
            Ok(())
        }
        Cmd::Join {
            url,
            session,
            duration_secs,
        } => {
            let ticket = read_ticket()?;
            AgentClient::new()?
                .run_session(&url, &session, ticket, duration_secs)
                .await
        }
    }
}

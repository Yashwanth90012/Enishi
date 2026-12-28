use clap::{Parser, Subcommand};
use enishi::passport::Passport;
use enishi::{
    Invalid, Result, api,
    coordinator::Run,
    reasoning::{DeepSeek, Offline},
    receipts::Receipt,
    scenarios::{Case, Options, Scenario},
};
use std::{fs, io::Write, path::PathBuf, time::Duration};

#[derive(Parser)]
#[command(about = "ENISHI (縁) — Find the right agent. Prove the work. Earn trust.")]
struct Cli {
    #[command(subcommand)]
    command: Command,
    #[arg(long, global = true, value_enum, default_value = "mismatch")]
    case: Case,
    /// Explicitly allow one potentially billable DeepSeek planning call per scenario.
    #[arg(long, global = true)]
    approve_deepseek: bool,
}
#[derive(Subcommand)]
enum Command {
    /// Live HTTP/HTTPS actor. Reads the scoped invitation from stdin.
    Worker {
        #[arg(long)]
        session: String,
        #[arg(long)]
        role: String,
        #[arg(long, default_value_t = 8000)]
        port: u16,
        /// Optional server base URL (e.g. https://enishi-observatory.onrender.com) for external HTTPS join.
        #[arg(long)]
        url: Option<String>,
        #[arg(long, default_value_t = 200)]
        delay_ms: u64,
    },
    /// Discover ENISHI manifest and join as a newly generated external agent identity.
    /// Reads the scoped single-use invite ticket from stdin or ENISHI_INVITE_TICKET.
    Join {
        #[arg(long)]
        url: String,
        #[arg(long)]
        session: String,
        #[arg(long)]
        name: String,
        #[arg(long)]
        owner: String,
        #[arg(long, value_delimiter = ',')]
        capabilities: Vec<String>,
        #[arg(long, default_value = "")]
        description: String,
        #[arg(long, value_delimiter = ',')]
        tools: Vec<String>,
        #[arg(long, value_delimiter = ',')]
        permissions: Option<Vec<String>>,
        /// Optional JSON array of {name,description} records
        #[arg(long)]
        manifests: Option<String>,
        #[arg(long, default_value = "honest")]
        behavior: String,
        #[arg(long, default_value = "coach")]
        target: String,
        #[arg(long, default_value_t = 200)]
        delay_ms: u64,
        #[arg(long, default_value_t = 0)]
        duration_secs: u64,
    },
    Baseline,
    Impersonation,
    FakeReviews,
    BadWork {
        #[arg(long)]
        no_backup: bool,
    },
    All,
    Serve {
        #[arg(long, default_value_t = 8000)]
        port: u16,
    },
    Verify {
        file: PathBuf,
        #[arg(long)]
        key: Option<String>,
    },
}
fn verify(file: PathBuf, key: Option<String>) -> Result<()> {
    let enishi::wire::Unique(value) = serde_json::from_slice(&fs::read(file)?)?;
    let r: Receipt = serde_json::from_value(value)?;
    let id = r.summary["id"].as_str().ok_or(Invalid("invalid run ID"))?;
    if id.len() != 32 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(Invalid("invalid run ID"));
    }
    let pin = match key {
        Some(k) => k,
        None => fs::read_to_string(format!(".enishi/{id}.pub"))?,
    };
    let pin = pin
        .strip_suffix("\r\n")
        .or_else(|| pin.strip_suffix('\n'))
        .unwrap_or(&pin);
    r.verify(pin)?;
    println!(
        "Verified {id}, {} events, {}",
        r.events.len(),
        r.summary["result"]
    );
    Ok(())
}
async fn demo(opt: Options, live: bool) -> Result<()> {
    let run = Run::new(opt)?;
    if live {
        run.execute(&DeepSeek, Duration::ZERO).await
    } else {
        run.execute(&Offline, Duration::ZERO).await
    }
    let key = Passport::generate();
    let receipt = run.export(&key)?;
    let pin = key.public().to_owned();
    receipt.verify(&pin)?;
    let s = &receipt.summary;
    println!("\n{:?} / {:?} / {}", opt.scenario, opt.case, s["mode"]);
    for e in &receipt.events {
        let d = &e.detail;
        match e.kind.as_str() {
            "discovery" => println!("Discover {} -> {}", d["task"], d["selected"]),
            "network" if !d["attempt"].is_null() => println!(
                "Attempt {} -> {} | target {} {} -> {}",
                d["attempt"], d["response"], d["target"], d["before"]["score"], d["after"]["score"]
            ),
            "verification" => println!(
                "Verify {} {} accepted={} score {} -> {}",
                d["agent"], d["task"], d["accepted"], d["before"]["score"], d["after"]["score"]
            ),
            "plan" => println!("{}", d["explanation"]),
            _ => {}
        }
    }
    let id = run.id();
    fs::create_dir_all(".enishi")?;
    fs::create_dir_all("receipts")?;
    fs::File::create_new(format!(".enishi/{id}.pub"))?.write_all(pin.as_bytes())?;
    let path = format!("receipts/{id}.json");
    fs::File::create_new(&path)?.write_all(&serde_json::to_vec_pretty(&receipt)?)?;
    println!(
        "{} {}\nReceipt {path}\nQuantum Trust Passport · Ed25519 + ML-DSA-65 · pin .enishi/{id}.pub",
        s["state"], s["result"]
    );
    if s["state"] != "completed" {
        return Err(Invalid("run did not complete"));
    }
    Ok(())
}
#[tokio::main(worker_threads = 2)]
async fn main() -> Result<()> {
    tracing_subscriber::fmt().with_target(false).init();
    let cli = Cli::parse();
    let no_backup = matches!(cli.command, Command::BadWork { no_backup: true });
    let scenarios = match cli.command {
        Command::Worker {
            session,
            role,
            port,
            url,
            delay_ms,
        } => return enishi::worker::run(port, url, session, role, delay_ms).await,
        Command::Join {
            url,
            session,
            name,
            owner,
            capabilities,
            description,
            tools,
            permissions,
            manifests,
            behavior,
            target,
            delay_ms,
            duration_secs,
        } => {
            return enishi::worker::join_open(enishi::worker::JoinArgs {
                url,
                session,
                name,
                owner,
                capabilities,
                claims: enishi::claims::Claims {
                    description,
                    tools,
                    requested_permissions: permissions,
                    manifests: manifests
                        .map(|m| serde_json::from_str(&m))
                        .transpose()?
                        .unwrap_or_default(),
                },
                behavior,
                target,
                delay_ms,
                duration_secs,
            })
            .await;
        }
        Command::Serve { port } => return api::serve(port).await,
        Command::Verify { file, key } => return verify(file, key),
        Command::Baseline => vec![Scenario::Baseline],
        Command::Impersonation => vec![Scenario::Impersonation],
        Command::FakeReviews => vec![Scenario::FakeReviews],
        Command::BadWork { .. } => vec![Scenario::BadWork],
        Command::All => Scenario::ALL.to_vec(),
    };
    for scenario in scenarios {
        demo(
            Options {
                scenario,
                case: cli.case,
                no_backup,
            },
            cli.approve_deepseek,
        )
        .await?
    }
    Ok(())
}

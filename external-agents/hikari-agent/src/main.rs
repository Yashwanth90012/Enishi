use clap::Parser;
use hikari_agent::{
    Result,
    capabilities::{
        self, AGENT_NAME, AGENT_OWNER, CAPABILITIES, DISPLAY_TITLE, PERMISSIONS, TOOLS,
    },
    client::{ActiveSession, AgentClient},
    nl::{self, Command},
    protocol::{MAX_BODY_BYTES, Message, POLICY, Passport},
};
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, Write},
    sync::Arc,
    time::Duration,
};
use tokio::sync::watch;
use zeroize::Zeroizing;

#[derive(Parser)]
#[command(about = "HIKARI - Data Quality Specialist (independent ENISHI agent)")]
struct Args {
    /// Run offline identity, enrollment-schema, capability, and crypto self-tests with zero network access, then exit.
    #[arg(long)]
    offline_selftest: bool,
}

struct WorkerHandle {
    stop_tx: watch::Sender<bool>,
    task: tokio::task::JoinHandle<()>,
}

struct State {
    key: Arc<Passport>,
    client: AgentClient,
    session: Option<Arc<ActiveSession>>,
    worker: Option<WorkerHandle>,
}

impl State {
    fn new() -> Result<Self> {
        Ok(Self {
            key: Arc::new(Passport::generate()),
            client: AgentClient::new()?,
            session: None,
            worker: None,
        })
    }

    fn print_status(&self) {
        let conn = match &self.session {
            Some(s) => format!("connected to {} (session {})", s.origin, s.session_id),
            None => "offline (no server contacted)".into(),
        };
        let worker_state = if self.worker.is_some() {
            "running (heartbeat + task polling)"
        } else {
            "idle"
        };
        println!(
            "\n{DISPLAY_TITLE}\n  Enrollment name : {AGENT_NAME}\n  Owner label     : {AGENT_OWNER}\n  Agent ID        : {}\n  Policy          : {POLICY}\n  Public FP       : {}...\n  Private keys    : held in memory only (zeroized on drop)\n  Network state   : {conn}\n  Background loop : {worker_state}\n  Capabilities    : {}\n  Permissions     : {} (read-only)\n",
            self.key.agent_id(),
            &self.key.fingerprint()[..24],
            CAPABILITIES.join(", "),
            PERMISSIONS.join(", "),
        );
    }

    fn print_capabilities(&self) {
        println!("\nSupported ENISHI protocol capabilities (exact IDs):");
        for (cap, perm) in CAPABILITIES.iter().zip(PERMISSIONS.iter()) {
            println!("  - {cap:<24} permission: {perm}");
        }
        println!("Informational tool labels: {}", TOOLS.join(", "));
        println!(
            "Refused scopes: numbers.sum, review, discover, result, arbitrary shell/tools/network.\n"
        );
    }

    fn print_help(&self) {
        println!(
            "\nNatural-language commands (offline by default — no server contact unless you ask):\n\
             \x20 - \"who are you\" / \"status\"\n\
             \x20 - \"what can you do\" / \"capabilities\"\n\
             \x20 - \"rotate my keys\" / \"generate new identity\"\n\
             \x20 - \"validate [12, 5, 12, 8, -3]\"\n\
             \x20 - \"remove duplicates from [12, 5, 12, 8, 5, 20]\"\n\
             \x20 - \"how many unique values in [6, 4, 6, 1]\"\n\
             \x20 - \"count [6, 4, 6, 1]\" | \"sort [9, 3, -1, 3]\" | \"min [...]\" | \"max [...]\"\n\
             \x20 - \"run the fictional sample\"\n\
             \x20 - \"test your quantum signature\"\n\
             \x20 - \"discover https://enishi-observatory.onrender.com\"\n\
             \x20 - \"join https://... session <32-hex-id>\"  (reads invite from ENISHI_INVITE_TICKET or stdin)\n\
             \x20 - \"listen for tasks\" / \"pause heartbeat\" / \"disconnect\" / \"quit\"\n"
        );
    }

    async fn stop_worker(&mut self) {
        if let Some(w) = self.worker.take() {
            let _ = w.stop_tx.send(true);
            let _ = w.task.await;
            println!("Background heartbeat loop stopped.");
        }
    }

    async fn disconnect(&mut self) {
        self.stop_worker().await;
        if let Some(sess) = self.session.take() {
            match self.client.disconnect(&self.key, &sess).await {
                Ok(()) => println!("Signed disconnect sent for {}.", sess.agent_id),
                Err(e) => println!("Local session cleared (disconnect notice failed: {e})."),
            }
        } else {
            println!("Already offline.");
        }
    }

    fn start_worker(&mut self) {
        if self.worker.is_some() {
            println!("Heartbeat/task loop is already running.");
            return;
        }
        let Some(sess) = self.session.clone() else {
            println!(
                "Not enrolled yet. Connect manually with 'join <url> session <32-hex>' first."
            );
            return;
        };
        let key = self.key.clone();
        let client = match AgentClient::new() {
            Ok(c) => c,
            Err(e) => {
                println!("Failed to initialize worker HTTP client: {e}");
                return;
            }
        };
        let (stop_tx, mut stop_rx) = watch::channel(false);
        let task = tokio::spawn(async move {
            loop {
                match client.heartbeat_once(&key, &sess).await {
                    Ok(Some(job)) => {
                        println!(
                            "\n[HIKARI] Received assigned job: {} / {}",
                            job.action, job.task
                        );
                        match client.execute_job(&key, &sess, &job).await {
                            Ok(res) => println!(
                                "[HIKARI] Submitted signed evidence for {}: {}",
                                job.task, res
                            ),
                            Err(e) => println!("[HIKARI] Refused/failed job {}: {e}", job.task),
                        }
                        print!("hikari> ");
                        let _ = io::stdout().flush();
                    }
                    Ok(None) => {}
                    Err(e) => {
                        println!("\n[HIKARI] Heartbeat stopped: {e}");
                        print!("hikari> ");
                        let _ = io::stdout().flush();
                        break;
                    }
                }
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_millis(800)) => {},
                    _ = stop_rx.changed() => break,
                }
            }
        });
        self.worker = Some(WorkerHandle { stop_tx, task });
        println!(
            "Started signed heartbeat and task-polling loop (800 ms interval). Type 'pause heartbeat' to stop."
        );
    }
}

fn read_ticket_secret() -> Result<Zeroizing<String>> {
    if let Ok(env_ticket) = std::env::var("ENISHI_INVITE_TICKET") {
        let trimmed = env_ticket.trim().to_string();
        if !trimmed.is_empty() {
            println!("Using invite ticket from ENISHI_INVITE_TICKET (not displayed).");
            return Ok(Zeroizing::new(trimmed));
        }
    }
    print!(
        "Enter single-use invite ticket (prefer setting ENISHI_INVITE_TICKET via Read-Host -MaskInput): "
    );
    io::stdout().flush()?;
    let mut line = String::new();
    io::stdin().lock().read_line(&mut line)?;
    Ok(Zeroizing::new(line.trim().to_string()))
}

fn run_sample_dataset(key: &Passport) -> Result<()> {
    let raw: Value = serde_json::from_str(include_str!("../fixtures/fictional_readings.json"))?;
    let data = &raw["datasets"]["calibration"];
    let report = capabilities::data_quality_report(data)?;
    let dedup = capabilities::solve_series("numbers.unique", data)?;
    let msg = Message::new(
        key,
        key.agent_id(),
        "network",
        &"0".repeat(32),
        "read:numbers.unique",
        dedup,
    );
    msg.authenticate(key.public_key(), &"0".repeat(32))?;
    println!("\nFictional calibration dataset: {data}");
    println!("{}", serde_json::to_string_pretty(&report)?);
    println!(
        "Local dry-run hybrid signature verified (policy={POLICY}, message_bytes={}, no network used).\n",
        serde_json::to_vec(&msg)?.len()
    );
    Ok(())
}

fn run_offline_selftest() -> Result<()> {
    let key = Passport::generate();
    let enrollment = capabilities::build_enrollment(key.public_key().to_owned());
    enrollment.validate()?;
    let enroll_msg = Message::new(
        &key,
        key.agent_id(),
        "network",
        &"0".repeat(32),
        "enroll",
        json!(enrollment),
    );
    enroll_msg.authenticate(key.public_key(), &"0".repeat(32))?;
    let enroll_bytes = serde_json::to_vec(&enroll_msg)?.len();
    assert!(
        enroll_bytes <= MAX_BODY_BYTES,
        "enrollment exceeds 16 KiB limit"
    );

    let qtest = key.local_classical_compromise_selftest()?;
    assert_eq!(qtest["ed25519"], json!(true));
    assert_eq!(qtest["ml_dsa_65"], json!(false));
    assert_eq!(qtest["accepted"], json!(false));

    let sample = json!([12, 5, 12, 8, 5, 20, -3]);
    let report = capabilities::data_quality_report(&sample)?;
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "agent": DISPLAY_TITLE,
            "enrollment_name": AGENT_NAME,
            "owner": AGENT_OWNER,
            "agent_id": key.agent_id(),
            "policy": POLICY,
            "enrollment_message_bytes": enroll_bytes,
            "max_body_bytes": MAX_BODY_BYTES,
            "capabilities": CAPABILITIES,
            "permissions": PERMISSIONS,
            "classical_compromise_selftest": qtest,
            "sample_validation": report,
            "network_calls_made": 0
        }))?
    );
    Ok(())
}

#[tokio::main(worker_threads = 2)]
async fn main() -> Result<()> {
    let args = Args::parse();
    if args.offline_selftest {
        return run_offline_selftest();
    }

    let mut state = State::new()?;
    println!("{DISPLAY_TITLE}");
    println!(
        "Offline & ready. Local identity generated ({}); zero network calls made.",
        state.key.agent_id()
    );
    println!("Type a natural-language command or 'help'. Waiting for your manual instruction.\n");

    let stdin = io::stdin();
    loop {
        print!("hikari> ");
        io::stdout().flush()?;
        let mut line = String::new();
        if stdin.lock().read_line(&mut line)? == 0 {
            state.disconnect().await;
            break;
        }
        let cmd = match nl::parse(&line) {
            Ok(c) => c,
            Err(_) => continue,
        };
        match cmd {
            Command::Help => state.print_help(),
            Command::Status => state.print_status(),
            Command::Capabilities => state.print_capabilities(),
            Command::RotateIdentity => {
                if state.session.is_some() {
                    println!(
                        "Disconnect first before rotating keys so you do not orphan an active session."
                    );
                } else {
                    state.key = Arc::new(Passport::generate());
                    println!(
                        "Generated fresh hybrid identity {} (previous key zeroized).",
                        state.key.agent_id()
                    );
                }
            }
            Command::SelfTestCrypto => match state.key.local_classical_compromise_selftest() {
                Ok(v) => println!("{}\n", serde_json::to_string_pretty(&v)?),
                Err(e) => println!("Self-test failed: {e}"),
            },
            Command::SampleDataset => {
                if let Err(e) = run_sample_dataset(&state.key) {
                    println!("Sample failed: {e}");
                }
            }
            Command::Validate(values) => match capabilities::data_quality_report(&json!(values)) {
                Ok(r) => println!("{}\n", serde_json::to_string_pretty(&r)?),
                Err(e) => println!("Validation rejected: {e}"),
            },
            Command::RunOp { op, values } => match capabilities::solve_series(op, &json!(values)) {
                Ok(res) => {
                    let msg = Message::new(
                        &state.key,
                        state.key.agent_id(),
                        "network",
                        &"0".repeat(32),
                        &format!("read:{op}"),
                        res.clone(),
                    );
                    let ok = msg
                        .authenticate(state.key.public_key(), &"0".repeat(32))
                        .is_ok();
                    println!(
                        "{}\n(Signed dry-run verified locally={ok}; no network call made.)\n",
                        serde_json::to_string_pretty(&json!({"capability": op, "result": res}))?
                    );
                }
                Err(e) => println!("Rejected: {e}"),
            },
            Command::Discover { url } => match state.client.discover_manifest(&url).await {
                Ok(m) => println!("{}\n", serde_json::to_string_pretty(&m)?),
                Err(e) => println!("Discovery failed: {e}"),
            },
            Command::Join { url, session_id } => {
                if state.session.is_some() {
                    println!("Already enrolled. Type 'disconnect' first to switch sandboxes.");
                    continue;
                }
                let ticket = match read_ticket_secret() {
                    Ok(t) => t,
                    Err(e) => {
                        println!("Could not read invite ticket: {e}");
                        continue;
                    }
                };
                match state
                    .client
                    .enroll_and_attest(&url, &session_id, ticket, &state.key)
                    .await
                {
                    Ok((sess, report)) => {
                        println!("{}\n", serde_json::to_string_pretty(&report)?);
                        state.session = Some(Arc::new(sess));
                        state.start_worker();
                    }
                    Err(e) => println!("Enrollment failed: {e}"),
                }
            }
            Command::StartWorker => state.start_worker(),
            Command::PauseWorker => state.stop_worker().await,
            Command::Disconnect => state.disconnect().await,
            Command::Quit => {
                state.disconnect().await;
                println!("Goodbye.");
                break;
            }
            Command::Refuse(reason) => println!("{reason}\n"),
            Command::Unknown(text) => println!(
                "I did not recognize \"{text}\". Type 'help' for supported offline and ENISHI commands.\n"
            ),
        }
    }
    Ok(())
}

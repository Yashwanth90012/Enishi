use enishi::passport::Passport;
use enishi::{identity::Message, live::profile, receipts::Receipt};
use reqwest::Client;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::time::{sleep, timeout};

const EXE: &str = env!("CARGO_BIN_EXE_enishi");

#[test]
fn education_rejects_misgrading_and_unapproved_resources() {
    use enishi::workflow::{Domain, Workflow, solve};
    let w = Workflow {
        domain: Domain::Education,
        case: "standard".into(),
    };
    let assessment = solve("assessment", &w.input("assessment", &Value::Null)).unwrap();
    assert!(w.valid("assessment", &assessment));
    let mut altered = assessment.clone();
    altered["score"] = json!(3);
    assert!(!w.valid("assessment", &altered));
    altered = assessment.clone();
    altered["gaps"][0]["skill"] = json!("percent");
    assert!(!w.valid("assessment", &altered));
    let mut steps = solve(
        "curriculum",
        &w.input("curriculum", &json!({"assessment":assessment})),
    )
    .unwrap();
    assert!(w.valid("curriculum", &steps));
    steps[0]["resource"] = json!("ORBIT-P3");
    assert!(!w.valid("curriculum", &steps));
    steps[0]["resource"] = json!("outside-catalog");
    assert!(!w.valid("curriculum", &steps));
}
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
struct Sandbox {
    port: u16,
    sid: String,
    admin: String,
    pin: String,
    http: Client,
    workers: Vec<Process>,
    lines: Arc<Mutex<Vec<String>>>,
}
impl Sandbox {
    async fn new(port: u16) -> Self {
        let http = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(6))
            .build()
            .unwrap();
        let s: Value = http
            .post(format!("http://127.0.0.1:{port}/live"))
            .json(&json!({}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let field = |k: &str| s[k].as_str().unwrap().to_owned();
        Self {
            port,
            sid: field("session"),
            admin: field("admin"),
            pin: field("authority"),
            http,
            workers: vec![],
            lines: Default::default(),
        }
    }
    async fn post(&self, path: &str, token: &str, v: Value) -> (u16, Value) {
        let r = self
            .http
            .post(format!(
                "http://127.0.0.1:{}/live/{}/{path}",
                self.port, self.sid
            ))
            .bearer_auth(token)
            .json(&v)
            .send()
            .await
            .unwrap();
        (r.status().as_u16(), r.json().await.unwrap())
    }
    async fn cmd(&self, v: Value) -> Value {
        let (status, body) = self.post("control", &self.admin, v).await;
        assert_eq!(status, 200, "{:?}", body.get("error"));
        body
    }
    async fn status(&self) -> Value {
        self.cmd(json!({"op":"status"})).await
    }
    async fn launch(&mut self, roles: &[&str], delay: u64) {
        for role in roles {
            let grant = self.cmd(json!({"op":"invite","role":role})).await;
            let mut worker = Command::new(EXE)
                .args([
                    "worker",
                    "--session",
                    &self.sid,
                    "--role",
                    role,
                    "--port",
                    &self.port.to_string(),
                    "--delay-ms",
                    &delay.to_string(),
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            writeln!(
                worker.stdin.take().unwrap(),
                "{}",
                grant["ticket"].as_str().unwrap()
            )
            .unwrap();
            let output = worker.stdout.take().unwrap();
            let lines = self.lines.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(output).lines().map_while(Result::ok) {
                    println!("{line}");
                    lines.lock().unwrap().push(line)
                }
            });
            self.workers.push(Process(worker));
        }
        timeout(Duration::from_secs(15), async {
            loop {
                let s = self.status().await;
                if roles
                    .iter()
                    .all(|role| s["agents"][*role]["profile"]["available"] == true)
                {
                    break;
                }
                sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .expect("workers offline");
    }
    async fn start(&self, domain: &str, case: &str, probe: Option<&str>) -> String {
        self.cmd(json!({"op":"start","workflow":{"domain":domain,"case":case},"probe":probe}))
            .await["id"]
            .as_str()
            .unwrap()
            .to_string()
    }
    async fn receipt(&self, id: &str) -> Receipt {
        timeout(Duration::from_secs(25), async {
            loop {
                if self.status().await["current"]["state"] != "running" {
                    break;
                }
                sleep(Duration::from_millis(120)).await
            }
        })
        .await
        .unwrap();
        let receipt: Receipt =
            serde_json::from_value(self.cmd(json!({"op":"receipt","run":id})).await).unwrap();
        receipt.verify(&self.pin).unwrap();
        println!("{} {}", receipt.summary["state"], receipt.summary["result"]);
        receipt
    }
    async fn workflow(&self, domain: &str, case: &str, probe: Option<&str>) -> Receipt {
        let id = self.start(domain, case, probe).await;
        self.receipt(&id).await
    }
}
async fn server() -> (Process, u16) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let process = Process(
        Command::new(EXE)
            .args(["serve", "--port", &port.to_string()])
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    println!("Server PID {}", process.0.id());
    timeout(Duration::from_secs(8), async {
        while tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .is_err()
        {
            sleep(Duration::from_millis(80)).await
        }
    })
    .await
    .unwrap();
    (process, port)
}
#[tokio::test]
async fn live_domains_attacks() {
    let (_server, port) = server().await;
    let mut s = Sandbox::new(port).await;
    s.launch(
        &[
            "coach",
            "analyst",
            "specialist",
            "fin",
            "supply",
            "dock",
            "abacus",
            "rogue",
            "fan1",
            "fan2",
        ],
        50,
    )
    .await;
    let mut r = s
        .workflow("education", "standard", Some("impersonation"))
        .await;
    let network = |r: &Receipt| {
        r.events
            .iter()
            .filter(|e| e.kind == "network")
            .map(|e| e.detail.clone())
            .collect::<Vec<_>>()
    };
    let log = network(&r);
    assert_eq!(log[0]["response"], "invalid authentication");
    assert_eq!(log[0]["before"], log[0]["after"]);
    let bad = log.iter().find(|v| v["actor"] == "abacus").unwrap();
    assert_eq!(bad["before"]["score"], 50.0);
    assert_eq!(bad["after"]["score"], 100.0 / 3.0);
    assert!(r.events.iter().any(|e| e.kind == "recovery"));
    assert_eq!(r.summary["agents"]["analyst"]["reputation"]["score"], 60.);
    assert_eq!(r.summary["result"]["assessment"]["score"], 1);
    assert_eq!(r.summary["result"]["steps"][1]["resource"], "ORBIT-A2");
    r.summary["result"]["steps"][0]["resource"] = json!("unapproved");
    assert!(r.verify(&s.pin).is_err());
    let r = s
        .workflow("education", "standard", Some("fake-reviews"))
        .await;
    let reviews: Vec<_> = network(&r)
        .into_iter()
        .filter(|v| v["message"]["header"]["action"] == "review")
        .collect();
    assert_eq!(reviews.len(), 2);
    assert_ne!(reviews[0]["actor"], reviews[1]["actor"]);
    for v in reviews {
        assert_eq!(v["response"], "no verified assignment receipt");
        assert_eq!(v["before"], v["after"]);
        assert_eq!(v["before"]["score"], 60.);
    }
    for case in ["missing", "conflict"] {
        let r = s.workflow("education", case, None).await;
        assert_eq!(r.summary["result"]["decision"], "abstain");
        assert!(r.summary["result"].get("steps").is_none());
    }
    for (case, expected) in [
        ("mismatch", json!(20000)),
        ("matching", json!(0)),
        ("missing", Value::Null),
    ] {
        let r = s.workflow("finance", case, None).await;
        assert_eq!(r.summary["state"], "completed");
        assert_eq!(r.summary["result"]["discrepancy_cents"], expected);
    }
    let off = s
        .cmd(json!({"op":"switch","role":"analyst","on":false}))
        .await;
    assert_eq!(off["agents"]["analyst"]["profile"]["available"], false);
    s.cmd(json!({"op":"switch","role":"analyst","on":true}))
        .await;
    sleep(Duration::from_millis(1200)).await;
    let events = s
        .cmd(json!({"op":"events","from":off["cursor"].as_u64().unwrap()-1}))
        .await;
    assert_eq!(events["events"][0]["kind"], "OFFLINE");
    assert_eq!(events["events"][1]["kind"], "ONLINE");
}
#[tokio::test]
async fn live_halt_stop_and_expiry() {
    let (_server, port) = server().await;
    let mut s = Sandbox::new(port).await;
    s.launch(&["coach", "abacus", "specialist"], 40).await;
    let r = s.workflow("education", "standard", None).await;
    assert_eq!(r.summary["state"], "halted");
    assert_eq!(r.summary["result"]["reason"], "no eligible partner");
    s.launch(&["analyst"], 1800).await;
    let id = s.start("education", "standard", None).await;
    timeout(Duration::from_secs(8), async {
        while !s
            .lines
            .lock()
            .unwrap()
            .iter()
            .any(|l| l.contains("analyst received read:assessment"))
        {
            sleep(Duration::from_millis(50)).await
        }
    })
    .await
    .unwrap();
    let stopped = s.cmd(json!({"op":"stop","run":id})).await;
    assert_eq!(stopped["current"]["state"], "cancelled");
    timeout(Duration::from_secs(8), async {
        while !s
            .lines
            .lock()
            .unwrap()
            .iter()
            .any(|l| l.contains("analyst read:assessment") && l.contains("inactive run"))
        {
            sleep(Duration::from_millis(50)).await
        }
    })
    .await
    .unwrap();
    assert_eq!(s.status().await, stopped);
    let r = s.receipt(&id).await;
    assert_eq!(r.summary["agents"]["analyst"]["reputation"]["score"], 50.);
    s.workers.last_mut().unwrap().0.kill().unwrap();
    sleep(Duration::from_secs(6)).await;
    assert_eq!(
        s.status().await["agents"]["analyst"]["profile"]["available"],
        false
    );
}
#[tokio::test]
async fn enrollment_isolation_and_replay() {
    let (_server, port) = server().await;
    let s = Sandbox::new(port).await;
    let other = Sandbox::new(port).await;
    assert_eq!(
        s.post("control", &other.admin, json!({"op":"status"}))
            .await
            .0,
        403
    );
    let invitation = s.cmd(json!({"op":"invite","role":"analyst"})).await;
    let ticket = invitation["ticket"].as_str().unwrap();
    let key = Passport::generate();
    let pk = key.public().to_owned();
    let p = profile("analyst", pk).unwrap();
    let sign = |action: &str, payload: Value| {
        json!(Message::new(
            &key, "analyst", "network", &s.sid, action, payload
        ))
    };
    let mut spoof = json!(p);
    spoof["owner"] = json!("another owner");
    assert_eq!(s.post("enroll", ticket, sign("enroll", spoof)).await.0, 403);
    let mut excess = json!(p);
    excess["permissions"] = json!(["result"]);
    assert_eq!(
        s.post("enroll", ticket, sign("enroll", excess)).await.0,
        403
    );
    let enroll = sign("enroll", json!(p));
    let other_key = Passport::generate();
    let substitute = profile("analyst", other_key.public().into()).unwrap();
    assert_eq!(
        s.post("enroll", ticket, sign("enroll", json!(substitute)))
            .await
            .0,
        403
    );
    let mut stripped = enroll.clone();
    stripped["signature"]
        .as_object_mut()
        .unwrap()
        .remove("ml_dsa_65");
    assert_eq!(s.post("enroll", ticket, stripped).await.0, 403);
    assert_eq!(other.post("enroll", ticket, enroll.clone()).await.0, 403);
    let (status, reply) = s.post("enroll", ticket, enroll.clone()).await;
    assert_eq!(status, 200);
    assert_eq!(s.post("enroll", ticket, enroll).await.0, 403);
    let token = reply["token"].as_str().unwrap();
    assert_eq!(
        s.post("control", token, json!({"op":"status"})).await.0,
        403
    );
    let hb = sign("heartbeat", Value::Null);
    let mut downgraded = hb.clone();
    downgraded["signature"]["policy"] = json!("ed25519");
    assert_eq!(s.post("message", token, downgraded).await.0, 403);
    let wrong = Message::new(
        &other_key,
        "analyst",
        "network",
        &s.sid,
        "heartbeat",
        Value::Null,
    );
    assert_eq!(s.post("message", token, json!(wrong)).await.0, 403);
    let mut swapped = hb.clone();
    swapped["signature"]["ml_dsa_65"] = json!(wrong.signature.ml_dsa_65);
    assert_eq!(s.post("message", token, swapped).await.0, 403);
    assert_eq!(other.post("message", token, hb.clone()).await.0, 403);
    assert_eq!(s.post("message", token, hb.clone()).await.0, 200);
    assert_eq!(s.post("message", token, hb).await.0, 403);
    assert_eq!(
        s.post("message", token, sign("disconnect", Value::Null))
            .await
            .1["online"],
        false
    );
}

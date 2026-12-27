use enishi::identity::id;
use serde_json::{Value, json};
use std::{fs, process::Command};

#[test]
fn cli_roundtrip_then_tamper() {
    let dir = std::env::temp_dir().join(format!("enishi-test-{}", id()));
    fs::create_dir(&dir).unwrap();
    let exec = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_enishi"))
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap()
    };
    let run = exec(&["bad-work"]);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let path = fs::read_dir(dir.join("receipts"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let args = ["verify", path.to_str().unwrap()];
    assert!(exec(&args).status.success());
    let mut v: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    v["summary"]["result"]["discrepancy_cents"] = json!(0);
    fs::write(&path, serde_json::to_vec(&v).unwrap()).unwrap();
    assert!(!exec(&args).status.success());
    fs::remove_file(&path).unwrap();
    fs::remove_file(
        dir.join(".enishi")
            .join(format!("{}.pub", v["summary"]["id"].as_str().unwrap())),
    )
    .unwrap();
    fs::remove_dir(dir.join(".enishi")).unwrap();
    fs::remove_dir(dir.join("receipts")).unwrap();
    fs::remove_dir(dir).unwrap();
}

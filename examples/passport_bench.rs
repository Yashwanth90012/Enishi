//! End-to-end signing and online authentication, without database or transport.
use enishi::{
    identity::{Message, id},
    passport::Passport,
};
use serde_json::json;
use std::{hint::black_box, time::Instant};

fn measure<T>(name: &str, mut f: impl FnMut() -> T) {
    const N: usize = 500;
    for _ in 0..30 {
        black_box(f());
    }
    let mut ns = [0u128; N];
    for item in &mut ns {
        let start = Instant::now();
        let value = black_box(f());
        *item = start.elapsed().as_nanos();
        drop(value);
    }
    ns.sort_unstable();
    println!(
        "{name} n={N} median_us={:.2} p95_us={:.2}",
        (ns[249] + ns[250]) as f64 / 2000.,
        ns[474] as f64 / 1000.
    );
}
fn main() {
    let key = Passport::generate();
    let run = id();
    let make = || {
        Message::new(
            &key,
            "analyst",
            "coach",
            &run,
            "read:assessment",
            json!({"score":1,"total":3}),
        )
    };
    let m = make();
    println!(
        "pin_bytes={} signature_json_bytes={} message_json_bytes={}",
        key.public().len(),
        serde_json::to_vec(&m.signature).unwrap().len(),
        serde_json::to_vec(&m).unwrap().len()
    );
    measure("generate", Passport::generate);
    measure("sign_envelope", make);
    measure("authenticate", || {
        black_box(&m).authenticate(key.public(), &run).unwrap()
    });
}

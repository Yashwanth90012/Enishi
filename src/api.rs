use crate::passport::Passport;
use crate::{Result, coordinator::Run, reasoning::Offline, scenarios::Options};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::StatusCode,
    routing::{get, post},
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};
#[derive(Clone)]
struct App {
    runs: Arc<Mutex<HashMap<String, Run>>>,
    key: Arc<Passport>,
}
type Response = std::result::Result<Json<Value>, (StatusCode, Json<Value>)>;
fn error(status: StatusCode, msg: &str) -> (StatusCode, Json<Value>) {
    (status, Json(json!({"error":msg})))
}
fn internal(_: crate::Error) -> (StatusCode, Json<Value>) {
    error(StatusCode::INTERNAL_SERVER_ERROR, "storage failure")
}
impl App {
    fn find(&self, id: &str) -> std::result::Result<Run, (StatusCode, Json<Value>)> {
        self.runs
            .lock()
            .unwrap()
            .get(id)
            .cloned()
            .ok_or_else(|| error(StatusCode::NOT_FOUND, "unknown run"))
    }
}
async fn health(State(app): State<App>) -> Json<Value> {
    Json(json!({"status":"ok","mode":"offline","authority":app.key.public().to_owned()}))
}
async fn start(
    State(app): State<App>,
    Json(opt): Json<Options>,
) -> std::result::Result<(StatusCode, Json<Value>), (StatusCode, Json<Value>)> {
    let r = Run::new(opt).map_err(internal)?;
    let id = r.id();
    {
        let mut runs = app.runs.lock().unwrap();
        if runs.len() >= 128 {
            return Err(error(
                StatusCode::SERVICE_UNAVAILABLE,
                "demo capacity reached; restart server",
            ));
        }
        runs.insert(id.clone(), r.clone());
    }
    tracing::info!(%id,"started offline run");
    tokio::spawn(async move { r.execute(&Offline, Duration::from_millis(500)).await });
    Ok((StatusCode::ACCEPTED, Json(json!({"id":id}))))
}
async fn status(State(app): State<App>, Path(id): Path<String>) -> Response {
    Ok(Json(app.find(&id)?.status().map_err(internal)?))
}
async fn events(State(app): State<App>, Path(id): Path<String>) -> Response {
    Ok(Json(json!(app.find(&id)?.events())))
}
async fn stop(State(app): State<App>, Path(id): Path<String>) -> Response {
    let r = app.find(&id)?;
    if !r.stop() {
        return Err(error(StatusCode::CONFLICT, "already terminal"));
    }
    Ok(Json(r.status().map_err(internal)?))
}
async fn receipt(State(app): State<App>, Path(id): Path<String>) -> Response {
    let r = app.find(&id)?;
    let receipt = r
        .export(&app.key)
        .map_err(|_| error(StatusCode::CONFLICT, "receipt unavailable"))?;
    Ok(Json(json!(receipt)))
}
#[derive(serde::Deserialize)]
struct Filter {
    run: Option<String>,
}
async fn agents(State(app): State<App>, Query(f): Query<Filter>) -> Response {
    let id = f
        .run
        .ok_or_else(|| error(StatusCode::BAD_REQUEST, "provide ?run=<id>"))?;
    Ok(Json(json!(app.find(&id)?.agents().map_err(internal)?)))
}
pub fn router() -> Router {
    build(0)
}
fn build(port: u16) -> Router {
    let key = Arc::new(Passport::generate());
    let live = crate::live::router(key.clone(), port)
        .route("/.well-known/enishi-agent.json", get(agent_manifest))
        .route(
            "/receipt/verify",
            post(verify_receipt).layer(DefaultBodyLimit::max(512 * 1024)),
        );
    if std::env::var("ENISHI_HOSTED").as_deref() == Ok("1") {
        let mode = if crate::reasoning::ProviderConfig::from_env().is_some_and(|c| c.ai_active()) {
            "live-ai"
        } else {
            "offline"
        };
        return live.route(
            "/health",
            get(move || async move { Json(json!({"status":"ok","reasoning":mode})) }),
        );
    }
    Router::new()
        .route("/health", get(health))
        .route("/agents", get(agents))
        .route("/runs", post(start))
        .route("/runs/{id}", get(status))
        .route("/runs/{id}/events", get(events))
        .route("/runs/{id}/stop", post(stop))
        .route("/runs/{id}/receipt", get(receipt))
        .with_state(App {
            runs: Default::default(),
            key,
        })
        .merge(live)
}
pub async fn serve(port: u16) -> Result<()> {
    let port = std::env::var("PORT")
        .ok()
        .map(|p| p.parse::<u16>().map_err(|_| crate::Invalid("invalid PORT")))
        .transpose()?
        .unwrap_or(port);
    let host = std::env::var("ENISHI_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    if !matches!(host.as_str(), "127.0.0.1" | "0.0.0.0") {
        return Err(crate::Invalid("invalid bind host"));
    }
    let listener = tokio::net::TcpListener::bind((host.as_str(), port)).await?;
    tracing::info!(address=%listener.local_addr()?,"ENISHI live and offline API");
    let app = build(listener.local_addr()?.port())
        .route("/", get(|| asset("index.html".into())))
        .route(
            "/assets/{name}",
            get(|Path(name): Path<String>| asset(name)),
        );
    axum::serve(listener, app).await?;
    Ok(())
}

async fn agent_manifest() -> impl axum::response::IntoResponse {
    let body = json!({
        "protocol": "enishi-agent-v1",
        "name": "ENISHI Agent Trust Network",
        "policy": crate::passport::POLICY,
        "endpoints": {
            "manifest": "/.well-known/enishi-agent.json",
            "health": "/health",
            "create_session": "/live",
            "resume_session": "/live/resume",
            "enroll": "/live/{session}/enroll",
            "message": "/live/{session}/message",
            "control": "/live/{session}/control",
            "verify_receipt": "/receipt/verify"
        },
        "capability_names":"1-8 scoped identifiers matching [a-z][a-z0-9._-]{1,47}; unknown claims are unverified",
        "trusted_verifiers":crate::claims::VERIFIABLE,
        "claims":{"description":"280 bytes","manifests":[{"name":"identifier","description":"160 bytes"}],"tools":"up to eight identifiers, informational only","requested_permissions":"read:<capability> or review, subject to server grants"},
        "waiting_for_capability": true,
        "identity_binding": "key-derived (ext-<sha256-prefix-10>); display name is non-authoritative",
        "attestation_required": true,
        "reputation_floor": 40.0,
        "discovery_rule": "highest score >= 40, then ascending enrollment ID",
        "ticket_ttl_secs": 120,
        "heartbeat_lease_secs": 5,
        "cli_example": "echo <INVITE_TICKET> | enishi join --url <ORIGIN> --session <SESSION_ID> --name \"External Agent\" --owner \"team-id\" --capabilities assessment",
        "security_boundaries": [
            "Mandatory Ed25519 + ML-DSA-65 hybrid signatures on enrollment, attestation, heartbeats and work.",
            "No self-attestation: capabilities enter discovery only after passing server-checked challenges.",
            "Single-use scoped invite ticket passed via stdin or ENISHI_INVITE_TICKET env var only.",
            "No external posting or human contact; isolated in-memory sandbox sessions only.",
            "Groq LIVE AI is default when configured server-side under strict session/IP/concurrency/global limits; provider errors automatically fall back to deterministic offline planning."
        ]
    });
    (
        [
            ("content-type", "application/json; charset=utf-8"),
            ("x-content-type-options", "nosniff"),
            ("cache-control", "public, max-age=300"),
        ],
        serde_json::to_string_pretty(&body).unwrap_or_default(),
    )
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct VerifyReceiptReq {
    receipt_json: String,
    trusted_pin: String,
}

async fn verify_receipt(Json(req): Json<VerifyReceiptReq>) -> impl axum::response::IntoResponse {
    let fail = |status: StatusCode, msg: &str| {
        (
            status,
            [
                ("content-type", "application/json; charset=utf-8"),
                ("x-content-type-options", "nosniff"),
                ("cache-control", "no-store"),
            ],
            serde_json::to_string(&json!({"verified": false, "error": msg})).unwrap_or_default(),
        )
    };
    let pin = req.trusted_pin.trim();
    if pin.is_empty() {
        return fail(
            StatusCode::BAD_REQUEST,
            "Provide a separately trusted issuer public pin (never extracted from the receipt).",
        );
    }
    if req.receipt_json.len() > 480 * 1024 {
        return fail(
            StatusCode::PAYLOAD_TOO_LARGE,
            "Receipt exceeds the 480 KB verification limit.",
        );
    }
    let receipt: crate::receipts::Receipt = match serde_json::from_str(&req.receipt_json) {
        Ok(r) => r,
        Err(_) => {
            return fail(
                StatusCode::BAD_REQUEST,
                "Malformed receipt JSON or unexpected fields.",
            );
        }
    };
    if let Err(err) = receipt.verify(pin) {
        return fail(
            StatusCode::BAD_REQUEST,
            &format!("Verification rejected: {err}"),
        );
    }
    let first_kind = receipt
        .events
        .first()
        .map(|e| e.kind.as_str())
        .unwrap_or("");
    let last_kind = receipt.events.last().map(|e| e.kind.as_str()).unwrap_or("");
    let body = json!({
        "verified": true,
        "policy": receipt.signature.policy,
        "run_id": receipt.summary["id"],
        "runtime": receipt.summary["runtime"],
        "state": receipt.summary["state"],
        "event_count": receipt.events.len(),
        "signed_scope": {
            "first_kind": first_kind,
            "last_kind": last_kind,
            "note": "Replay includes only events cryptographically covered by this signed Trust Receipt. Earlier session enrollments are outside its scope unless they occurred during WAITING_FOR_CAPABILITY."
        },
        "receipt": receipt,
    });
    (
        StatusCode::OK,
        [
            ("content-type", "application/json; charset=utf-8"),
            ("x-content-type-options", "nosniff"),
            ("cache-control", "no-store"),
        ],
        serde_json::to_string(&body).unwrap_or_default(),
    )
}

async fn asset(name: String) -> std::result::Result<impl axum::response::IntoResponse, StatusCode> {
    if !name
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    {
        return Err(StatusCode::NOT_FOUND);
    }
    let (file, mime) = if name == "index.html" {
        ("web/dist/index.html".into(), "text/html; charset=utf-8")
    } else {
        let mime = match name.rsplit('.').next() {
            Some("js") => "text/javascript",
            Some("css") => "text/css",
            Some("woff2") => "font/woff2",
            _ => return Err(StatusCode::NOT_FOUND),
        };
        (format!("web/dist/assets/{name}"), mime)
    };
    let bytes = tokio::fs::read(file)
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;
    Ok((
        [
            ("content-type", mime),
            ("x-content-type-options", "nosniff"),
            (
                "content-security-policy",
                "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self' data:; frame-ancestors 'none'; base-uri 'none'",
            ),
        ],
        bytes,
    ))
}

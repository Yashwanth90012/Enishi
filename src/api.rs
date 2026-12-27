use crate::passport::Passport;
use crate::{Result, coordinator::Run, reasoning::Offline, scenarios::Options};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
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
    let live = crate::live::router(key.clone(), port);
    if std::env::var("ENISHI_HOSTED").as_deref() == Ok("1") {
        return live.route(
            "/health",
            get(|| async { Json(json!({"status":"ok","reasoning":"offline"})) }),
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

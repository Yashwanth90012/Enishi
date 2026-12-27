use crate::{Result, coordinator::Run, identity::random, reasoning::Offline, scenarios::Options};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, post},
};
use ed25519_dalek::SigningKey;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};
#[derive(Clone)]
struct App {
    runs: Arc<Mutex<HashMap<String, Run>>>,
    key: Arc<SigningKey>,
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
    Json(
        json!({"status":"ok","mode":"offline","authority":hex::encode(app.key.verifying_key().as_bytes())}),
    )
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
    let key = Arc::new(SigningKey::from_bytes(&random()));
    let live = crate::live::router(key.clone());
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
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    tracing::info!(address=%listener.local_addr()?,"ENISHI live and offline API");
    axum::serve(listener, router()).await?;
    Ok(())
}

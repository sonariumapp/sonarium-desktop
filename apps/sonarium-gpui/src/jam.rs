
use std::collections::HashSet;
use std::future::Future;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::broadcast;

pub const JAM_PORT: u16 = 17492;

#[derive(Clone, Debug)]
pub enum JamCommand {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Volume(f32),
    SeekMs(u64),
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct JamStateSnapshot {
    pub playing: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub volume: f32,
    pub shuffle: bool,
    pub loop_mode: String,
    pub queue_len: usize,
}

impl JamStateSnapshot {
    pub fn apply_privacy_shield(&mut self) {
        self.title = "Sonarium".to_string();
        self.artist.clear();
        self.album.clear();
        self.duration_ms = 0;
    }
}

struct SharedJam {
    pairing_code: String,
    token_hashes: Mutex<HashSet<String>>,
    snapshot: Mutex<JamStateSnapshot>,
    cmd_tx: Sender<JamCommand>,
    events_tx: broadcast::Sender<String>,
}

fn sha256_hex(input: &str) -> String {
    let mut h = Sha256::new();
    h.update(input.as_bytes());
    format!("{:x}", h.finalize())
}

fn generate_pairing_code() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(123456);
    let code = (nanos % 900_000) + 100_000;
    format!("{code:06}")
}

fn generate_token(code: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    sha256_hex(&format!("sonarium-jam-{code}-{nanos}"))
}

fn extract_bearer(headers: &HeaderMap) -> Option<String> {
    let auth = headers.get("authorization")?.to_str().ok()?;
    auth.strip_prefix("Bearer ").map(str::to_string)
}

fn is_authorized(shared: &SharedJam, token: Option<&str>) -> bool {
    let Some(t) = token else {
        return false;
    };
    let hash = sha256_hex(t);
    shared
        .token_hashes
        .lock()
        .map(|set| set.contains(&hash))
        .unwrap_or(false)
}

#[derive(Deserialize)]
struct PairRequest {
    code: String,
}

#[derive(Serialize)]
struct PairResponse {
    token: String,
}

async fn handle_pair(
    State(shared): State<Arc<SharedJam>>,
    Json(req): Json<PairRequest>,
) -> Result<Json<PairResponse>, StatusCode> {
    if req.code.trim() != shared.pairing_code {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let token = generate_token(&shared.pairing_code);
    let hash = sha256_hex(&token);
    if let Ok(mut set) = shared.token_hashes.lock() {
        set.insert(hash);
    }
    Ok(Json(PairResponse { token }))
}

async fn handle_state(
    State(shared): State<Arc<SharedJam>>,
    headers: HeaderMap,
) -> Result<Json<JamStateSnapshot>, StatusCode> {
    let token = extract_bearer(&headers);
    if !is_authorized(&shared, token.as_deref()) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let snap = shared.snapshot.lock().unwrap().clone();
    Ok(Json(snap))
}

#[derive(Deserialize)]
struct ControlRequest {
    action: String,
    #[serde(default)]
    value: Option<f64>,
}

async fn handle_control(
    State(shared): State<Arc<SharedJam>>,
    headers: HeaderMap,
    Json(req): Json<ControlRequest>,
) -> StatusCode {
    let token = extract_bearer(&headers);
    if !is_authorized(&shared, token.as_deref()) {
        return StatusCode::UNAUTHORIZED;
    }
    let cmd = match req.action.as_str() {
        "play" => JamCommand::Play,
        "pause" => JamCommand::Pause,
        "toggle" => JamCommand::Toggle,
        "next" => JamCommand::Next,
        "previous" => JamCommand::Previous,
        "volume" => JamCommand::Volume(req.value.unwrap_or(0.5).clamp(0.0, 1.0) as f32),
        "seek" => JamCommand::SeekMs(req.value.unwrap_or(0.0).max(0.0) as u64),
        _ => return StatusCode::BAD_REQUEST,
    };
    let _ = shared.cmd_tx.send(cmd);
    StatusCode::NO_CONTENT
}

#[derive(Deserialize)]
struct SseQuery {
    token: Option<String>,
}

async fn handle_events(
    State(shared): State<Arc<SharedJam>>,
    headers: HeaderMap,
    Query(query): Query<SseQuery>,
) -> Result<Sse<impl futures_core::Stream<Item = Result<Event, std::convert::Infallible>>>, StatusCode> {
    let token = extract_bearer(&headers).or(query.token);
    if !is_authorized(&shared, token.as_deref()) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let mut rx = shared.events_tx.subscribe();
    let initial = serde_json::to_string(&*shared.snapshot.lock().unwrap()).unwrap_or_default();
    let stream = async_stream_sse(initial, move || rx.try_recv().ok());
    Ok(Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(15))))
}

// hacky sse stream, works tho
fn async_stream_sse(
    initial: String,
    poll_next: impl FnMut() -> Option<String> + Send + Unpin + 'static,
) -> impl futures_core::Stream<Item = Result<Event, std::convert::Infallible>> {
    struct JamStream<F> {
        initial: Option<String>,
        poll_next: F,
        sleep: std::pin::Pin<Box<tokio::time::Sleep>>,
    }
    impl<F: FnMut() -> Option<String> + Unpin> futures_core::Stream for JamStream<F> {
        type Item = Result<Event, std::convert::Infallible>;
        fn poll_next(
            mut self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<Option<Self::Item>> {
            if let Some(init) = self.initial.take() {
                return std::task::Poll::Ready(Some(Ok(Event::default().data(init))));
            }
            if let Some(msg) = (self.poll_next)() {
                return std::task::Poll::Ready(Some(Ok(Event::default().data(msg))));
            }
            if self.sleep.as_mut().poll(cx).is_ready() {
                self.sleep
                    .as_mut()
                    .reset(tokio::time::Instant::now() + Duration::from_millis(400));
                let _ = self.sleep.as_mut().poll(cx);
            }
            std::task::Poll::Pending
        }
    }
    JamStream {
        initial: Some(initial),
        poll_next,
        sleep: Box::pin(tokio::time::sleep(Duration::from_millis(400))),
    }
}

pub struct JamServer {
    enabled: Arc<AtomicBool>,
    shared: Arc<SharedJam>,
    cmd_rx: Receiver<JamCommand>,
    shutdown_tx: Option<tokio::sync::oneshot::Sender<()>>,
    pub pairing_code: String,
    pub bind_addr: String,
}

impl JamServer {
    pub fn new() -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (events_tx, _) = broadcast::channel(16);
        let pairing_code = generate_pairing_code();
        let shared = Arc::new(SharedJam {
            pairing_code: pairing_code.clone(),
            token_hashes: Mutex::new(HashSet::new()),
            snapshot: Mutex::new(JamStateSnapshot::default()),
            cmd_tx,
            events_tx,
        });
        Self {
            enabled: Arc::new(AtomicBool::new(false)),
            shared,
            cmd_rx,
            shutdown_tx: None,
            pairing_code,
            bind_addr: format!("0.0.0.0:{JAM_PORT}"),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn start(&mut self) {
        if self.is_enabled() {
            return;
        }
        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        self.shutdown_tx = Some(shutdown_tx);
        self.enabled.store(true, Ordering::Relaxed);
        let shared = self.shared.clone();
        let enabled_flag = self.enabled.clone();
        let _ = thread::Builder::new()
            .name("sonarium-jam".to_string())
            .spawn(move || {
                let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                else {
                    enabled_flag.store(false, Ordering::Relaxed);
                    return;
                };
                rt.block_on(async move {
                    let app = Router::new()
                        .route("/api/jam/pair", post(handle_pair))
                        .route("/api/jam/state", get(handle_state))
                        .route("/api/jam/control", post(handle_control))
                        .route("/api/jam/events", get(handle_events))
                        .with_state(shared);
                    let addr = SocketAddr::from(([0, 0, 0, 0], JAM_PORT));
                    let Ok(listener) = tokio::net::TcpListener::bind(addr).await else {
                        enabled_flag.store(false, Ordering::Relaxed);
                        return;
                    };
                    let _ = axum::serve(listener, app)
                        .with_graceful_shutdown(async {
                            let _ = shutdown_rx.await;
                        })
                        .await;
                    enabled_flag.store(false, Ordering::Relaxed);
                });
            });
    }

    pub fn stop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        self.enabled.store(false, Ordering::Relaxed);
    }

    pub fn update(&self, snap: JamStateSnapshot) {
        if let Ok(mut guard) = self.shared.snapshot.lock() {
            *guard = snap.clone();
        }
        if self.is_enabled() {
            if let Ok(json) = serde_json::to_string(&snap) {
                let _ = self.shared.events_tx.send(json);
            }
        }
    }

    pub fn poll_commands(&self) -> Vec<JamCommand> {
        let mut out = Vec::new();
        while let Ok(cmd) = self.cmd_rx.try_recv() {
            out.push(cmd);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_shield_redacts_jam_remote_state() {
        let mut snap = JamStateSnapshot {
            playing: true,
            title: "Secret Song".into(),
            artist: "Secret Artist".into(),
            album: "Secret Album".into(),
            position_ms: 12_000,
            duration_ms: 200_000,
            volume: 0.5,
            shuffle: true,
            loop_mode: "All".into(),
            queue_len: 3,
        };
        snap.apply_privacy_shield();
        assert_eq!(snap.title, "Sonarium");
        assert!(snap.artist.is_empty());
        assert!(snap.album.is_empty());
        assert_eq!(snap.duration_ms, 0);
        assert!(snap.playing);
        assert_eq!(snap.position_ms, 12_000);
        assert_eq!(snap.queue_len, 3);
    }
}

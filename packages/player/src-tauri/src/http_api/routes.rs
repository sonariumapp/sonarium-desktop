use std::{convert::Infallible, net::SocketAddr, sync::Arc};

use axum::{
    extract::{ConnectInfo, Path, State},
    http::StatusCode,
    middleware::from_fn_with_state,
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Response,
    },
    routing::{delete, get, post},
    Json, Router,
};
use futures::Stream;
use serde_json::{json, Value};
use tokio::sync::broadcast;

use super::access::{restrict_to, Audience};
use super::auth::{self, AuthState, PairRequest};
use super::{actions, lyrics, navigation, search, views, RemoteEvent};
use crate::bridge::{bridge::Bridge, types::BridgeError};

#[derive(Clone)]
pub struct AppState {
    pub(super) bridge: Bridge,
    events_tx: broadcast::Sender<RemoteEvent>,
    auth: Arc<AuthState>,
}

pub(super) struct ApiError {
    status: StatusCode,
    code: &'static str,
    message: String,
}

impl ApiError {
    pub(super) fn bridge(error: BridgeError) -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            code: "bridge_error",
            message: error.to_string(),
        }
    }

    fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(json!({
                "error": {
                    "code": self.code,
                    "message": self.message,
                }
            })),
        )
            .into_response()
    }
}

async fn health() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}

async fn get_queue(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    state
        .bridge
        .call("Queue.getQueue", json!({}))
        .await
        .map(Json)
        .map_err(ApiError::bridge)
}

async fn get_downloads(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    state
        .bridge
        .call("Downloads.snapshot", json!({}))
        .await
        .map(Json)
        .map_err(ApiError::bridge)
}

async fn download_queue(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    state
        .bridge
        .call("Downloads.downloadQueue", json!({}))
        .await
        .map(Json)
        .map_err(ApiError::bridge)
}

async fn cancel_downloads(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    state
        .bridge
        .call("Downloads.cancel", json!({}))
        .await
        .map(Json)
        .map_err(ApiError::bridge)
}

async fn clear_downloads(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    state
        .bridge
        .call("Downloads.clear", json!({}))
        .await
        .map(Json)
        .map_err(ApiError::bridge)
}

async fn remove_download(
    State(state): State<AppState>,
    Path(key): Path<String>,
) -> Result<Json<Value>, ApiError> {
    state
        .bridge
        .call("Downloads.remove", json!({ "key": key }))
        .await
        .map(Json)
        .map_err(ApiError::bridge)
}

async fn retry_download(
    State(state): State<AppState>,
    Path(key): Path<String>,
) -> Result<Json<Value>, ApiError> {
    state
        .bridge
        .call("Downloads.retry", json!({ "key": key }))
        .await
        .map(Json)
        .map_err(ApiError::bridge)
}

async fn get_playlists(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    state
        .bridge
        .call("Playlists.getIndexTree", json!({}))
        .await
        .map(Json)
        .map_err(ApiError::bridge)
}

async fn get_playback(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    state
        .bridge
        .call("Playback.getState", json!({}))
        .await
        .map(Json)
        .map_err(ApiError::bridge)
}

async fn get_volume(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    state
        .bridge
        .call("Playback.getVolume", json!({}))
        .await
        .map(|volume| Json(json!({ "volume": volume })))
        .map_err(ApiError::bridge)
}

async fn get_settings(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let bridge = &state.bridge;
    let (shuffle, repeat, discovery, language, dark, theme_id, lyrics_text_size) =
        tokio::try_join!(
            bridge.call("Settings.getGlobal", json!({"id": "core.playback.shuffle"})),
            bridge.call("Settings.getGlobal", json!({"id": "core.playback.repeat"})),
            bridge.call(
                "Settings.getGlobal",
                json!({"id": "core.playback.discovery"})
            ),
            bridge.call("Settings.getGlobal", json!({"id": "core.general.language"})),
            bridge.call("Settings.getGlobal", json!({"id": "core.theme.dark"})),
            bridge.call("Settings.getGlobal", json!({"id": "core.theme.active.id"})),
            bridge.call("Settings.getGlobal", json!({"id": "core.lyrics.textSize"})),
        )
        .map_err(ApiError::bridge)?;

    Ok(Json(json!({
        "shuffle": shuffle,
        "repeat": repeat,
        "discovery": discovery,
        "language": language,
        "dark": dark,
        "themeId": theme_id,
        "lyricsTextSize": lyrics_text_size,
    })))
}

fn is_protected_setting(id: &str) -> bool {
    id == "core.remote.tokens"
        || id == crate::offline::STRICT_OFFLINE_SETTING_KEY
        || id.starts_with("core.integrations.jam.")
}

fn reject_protected_setting(id: &str) -> Result<(), ApiError> {
    if is_protected_setting(id) {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "protected_setting",
            "This setting cannot be accessed from Sonarium Jam.",
        ));
    }
    Ok(())
}

async fn get_setting(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    reject_protected_setting(&id)?;
    state
        .bridge
        .call("Settings.getGlobal", json!({"id": id}))
        .await
        .map(Json)
        .map_err(ApiError::bridge)
}

async fn set_setting(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Result<StatusCode, ApiError> {
    reject_protected_setting(&id)?;
    state
        .bridge
        .call("Settings.setGlobal", json!({"id": id, "value": body}))
        .await
        .map(|_| StatusCode::OK)
        .map_err(ApiError::bridge)
}

async fn pair(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(request): Json<PairRequest>,
) -> Result<Json<Value>, auth::PairError> {
    state
        .auth
        .pair(&state.bridge, peer.ip(), request)
        .await
        .map(Json)
}

async fn devices(State(state): State<AppState>) -> Json<Value> {
    Json(json!({ "devices": state.auth.devices().await }))
}

async fn revoke_all(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    state
        .auth
        .revoke_all(&state.bridge)
        .await
        .map_err(|message| {
            ApiError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "bridge_error",
                message,
            )
        })?;
    Ok(Json(json!({ "revoked": true })))
}

fn events_stream(
    mut receiver: broadcast::Receiver<RemoteEvent>,
) -> impl Stream<Item = Result<Event, Infallible>> {
    async_stream::stream! {
        yield Ok(Event::default().comment("connected"));

        loop {
            match receiver.recv().await {
                Ok(remote_event) => {
                    let event = Event::default()
                        .event(remote_event.kind.as_str())
                        .data(remote_event.data);
                    yield Ok(event);
                }
                Err(broadcast::error::RecvError::Lagged(count)) => {
                    log::warn!("SSE client lagged, skipped {count} events");
                    continue;
                }
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    }
}

async fn get_events(
    State(state): State<AppState>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let receiver = state.events_tx.subscribe();
    Sse::new(events_stream(receiver)).keep_alive(KeepAlive::default())
}

pub fn router(
    bridge: Bridge,
    events_tx: broadcast::Sender<RemoteEvent>,
    auth: Arc<AuthState>,
) -> Router {
    let state = AppState {
        bridge,
        events_tx,
        auth: auth.clone(),
    };

    let api = Router::new()
        .route("/health", get(health))
        .route("/pair", post(pair))
        .route("/auth/devices", get(devices))
        .route("/auth/revoke-all", delete(revoke_all))
        .route("/queue", get(get_queue))
        .route("/playback", get(get_playback))
        .route("/settings", get(get_settings))
        .route("/settings/{id}", get(get_setting).post(set_setting))
        .route("/events", get(get_events))
        .route("/playback/play", post(actions::play))
        .route("/playback/pause", post(actions::pause))
        .route("/playback/toggle", post(actions::toggle_playback))
        .route("/playback/next", post(actions::next_track))
        .route("/playback/previous", post(actions::previous_track))
        .route("/playback/seek", post(actions::seek))
        .route("/playback/shuffle", post(actions::set_shuffle))
        .route("/playback/repeat", post(actions::set_repeat))
        .route(
            "/playback/volume",
            get(get_volume).post(actions::set_volume),
        )
        .route("/queue/add", post(actions::add_to_queue))
        .route("/queue/remove", post(actions::remove_from_queue))
        .route("/queue/go-to", post(actions::go_to_index))
        .route("/queue/clear", post(actions::clear_queue))
        .route(
            "/favorites/tracks/add",
            post(actions::add_favorite_track),
        )
        .route(
            "/favorites/tracks/remove",
            post(actions::remove_favorite_track),
        )
        .route("/playlists", get(get_playlists))
        .route(
            "/playlists/from-queue",
            post(actions::save_queue_as_playlist),
        )
        .route("/downloads", get(get_downloads).delete(clear_downloads))
        .route("/downloads/queue", post(download_queue))
        .route("/downloads/cancel", post(cancel_downloads))
        .route("/downloads/{key}", delete(remove_download))
        .route("/downloads/{key}/retry", post(retry_download))
        .route("/search", post(search::search))
        .route("/lyrics/current", get(lyrics::get_current_lyrics))
        .route("/navigation/navigate", post(navigation::navigate))
        .route("/navigation/back", post(navigation::back))
        .route("/navigation/forward", post(navigation::forward))
        .route("/navigation/current", get(navigation::current))
        .layer(from_fn_with_state(auth, auth::require_token));

    Router::new()
        .nest("/api", api.clone())
        .nest("/api/v1", api)
        .merge(views_router())
        .fallback(super::frontend::serve_frontend)
        .layer(from_fn_with_state(Audience::LocalNetwork, restrict_to))
        .with_state(state)
}

fn views_router() -> Router<AppState> {
    Router::new()
        .route("/api/views/register", post(views::register))
        .route("/api/views/unregister", post(views::unregister))
        .route_layer(from_fn_with_state(Audience::ThisComputer, restrict_to))
}

use std::{
    collections::HashMap,
    net::IpAddr,
    sync::Arc,
    time::{Duration, Instant},
};

use axum::{
    extract::{Query, Request, State},
    http::{header::AUTHORIZATION, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;

use crate::bridge::bridge::Bridge;

const TOKENS_SETTING: &str = "core.remote.tokens";
const PAIR_ATTEMPTS: usize = 5;
const PAIR_WINDOW: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenRecord {
    pub id: String,
    pub name: String,
    /// Hex SHA-256 of the bearer token. The token itself is never persisted.
    pub hash: String,
    pub created_at: String,
}

pub struct AuthState {
    pub pairing_code: String,
    tokens: Mutex<Vec<TokenRecord>>,
    attempts: Mutex<HashMap<IpAddr, Vec<Instant>>>,
}

#[derive(Debug, Deserialize)]
pub struct PairRequest {
    pub code: String,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct TokenQuery {
    pub token: Option<String>,
}

fn hash_token(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn constant_time_eq(left: &str, right: &str) -> bool {
    let left = left.as_bytes();
    let right = right.as_bytes();
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in left.iter().zip(right) {
        diff |= a ^ b;
    }
    diff == 0
}

fn generate_pairing_code() -> String {
    let mut rng = rand::thread_rng();
    format!("{:06}", rng.next_u32() % 1_000_000)
}

fn generate_token() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

impl AuthState {
    pub async fn load(bridge: &Bridge) -> Arc<Self> {
        let tokens = match bridge
            .call(
                "Settings.getGlobal",
                json!({ "id": TOKENS_SETTING }),
            )
            .await
        {
            Ok(Value::Array(items)) => items
                .into_iter()
                .filter_map(|item| serde_json::from_value::<TokenRecord>(item).ok())
                .collect(),
            _ => Vec::new(),
        };

        Arc::new(Self {
            pairing_code: generate_pairing_code(),
            tokens: Mutex::new(tokens),
            attempts: Mutex::new(HashMap::new()),
        })
    }

    async fn persist(&self, bridge: &Bridge) -> Result<(), String> {
        let tokens = self.tokens.lock().await.clone();
        bridge
            .call(
                "Settings.setGlobal",
                json!({ "id": TOKENS_SETTING, "value": tokens }),
            )
            .await
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    pub async fn is_valid(&self, token: &str) -> bool {
        if token.is_empty() {
            return false;
        }
        let hash = hash_token(token);
        self.tokens
            .lock()
            .await
            .iter()
            .any(|record| constant_time_eq(&record.hash, &hash))
    }

    async fn allow_pair_attempt(&self, ip: IpAddr) -> bool {
        let now = Instant::now();
        let mut attempts = self.attempts.lock().await;
        let entry = attempts.entry(ip).or_default();
        entry.retain(|time| now.duration_since(*time) < PAIR_WINDOW);
        if entry.len() >= PAIR_ATTEMPTS {
            return false;
        }
        entry.push(now);
        true
    }

    pub async fn pair(
        &self,
        bridge: &Bridge,
        ip: IpAddr,
        request: PairRequest,
    ) -> Result<Value, PairError> {
        if !self.allow_pair_attempt(ip).await {
            return Err(PairError::RateLimited);
        }
        if !constant_time_eq(&self.pairing_code, request.code.trim()) {
            return Err(PairError::InvalidCode);
        }

        let token = generate_token();
        let record = TokenRecord {
            id: uuid::Uuid::new_v4().to_string(),
            name: request
                .name
                .unwrap_or_else(|| "Jam browser".to_string())
                .chars()
                .take(64)
                .collect(),
            hash: hash_token(&token),
            created_at: chrono::Utc::now().to_rfc3339(),
        };
        self.tokens.lock().await.push(record.clone());
        if self.persist(bridge).await.is_err() {
            // The token still works for this session; persistence can retry on
            // the next pairing.
        }

        Ok(json!({
            "token": token,
            "device": {
                "id": record.id,
                "name": record.name,
                "createdAt": record.created_at,
            }
        }))
    }

    pub async fn devices(&self) -> Vec<Value> {
        self.tokens
            .lock()
            .await
            .iter()
            .map(|record| {
                json!({
                    "id": record.id,
                    "name": record.name,
                    "createdAt": record.created_at,
                })
            })
            .collect()
    }

    pub async fn revoke_all(&self, bridge: &Bridge) -> Result<(), String> {
        self.tokens.lock().await.clear();
        self.persist(bridge).await
    }
}

pub enum PairError {
    InvalidCode,
    RateLimited,
}

impl IntoResponse for PairError {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            Self::InvalidCode => (
                StatusCode::UNAUTHORIZED,
                "invalid_pairing_code",
                "The pairing code is missing or expired.",
            ),
            Self::RateLimited => (
                StatusCode::TOO_MANY_REQUESTS,
                "rate_limited",
                "Too many pairing attempts. Wait a minute and try again.",
            ),
        };
        (
            status,
            Json(json!({ "error": { "code": code, "message": message } })),
        )
            .into_response()
    }
}

/// EventSource cannot set an Authorization header, so the SSE endpoint alone
/// may take the token as a query parameter. Every other route requires the
/// bearer header, keeping tokens out of server logs, referrers and history.
fn query_token_allowed(path: &str) -> bool {
    path.ends_with("/events")
}

fn token_from_request(request: &Request, query: Option<&TokenQuery>) -> Option<String> {
    let path = request.uri().path();
    if let Some(token) = query.and_then(|query| query.token.clone()) {
        if !token.is_empty() && query_token_allowed(path) {
            return Some(token);
        }
    }
    request
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

pub async fn require_token(
    State(auth): State<Arc<AuthState>>,
    Query(query): Query<TokenQuery>,
    request: Request,
    next: Next,
) -> Response {
    let path = request.uri().path();
    if path.ends_with("/health") || path.ends_with("/pair") {
        return next.run(request).await;
    }

    let Some(token) = token_from_request(&request, Some(&query)) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({
                "error": {
                    "code": "unauthorized",
                    "message": "Pair this device from Sonarium to use Jam."
                }
            })),
        )
            .into_response();
    };

    if !auth.is_valid(&token).await {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({
                "error": {
                    "code": "unauthorized",
                    "message": "The Jam token is invalid or was revoked."
                }
            })),
        )
            .into_response();
    }

    next.run(request).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_tokens_are_limited_to_events() {
        assert!(query_token_allowed("/api/events"));
        assert!(query_token_allowed("/events"));
        assert!(!query_token_allowed("/api/playback/play"));
        assert!(!query_token_allowed("/api/auth/devices"));
        assert!(!query_token_allowed("/api/queue"));
    }

    #[test]
    fn token_hashes_are_stable_and_fixed_length() {
        let hash = hash_token("hello");
        assert_eq!(hash, hash_token("hello"));
        assert_eq!(hash.len(), 64);
        assert_ne!(hash, hash_token("world"));
    }

    #[test]
    fn constant_time_compare_matches() {
        assert!(constant_time_eq("abc", "abc"));
        assert!(!constant_time_eq("abc", "abd"));
        assert!(!constant_time_eq("abc", "abcd"));
    }
}

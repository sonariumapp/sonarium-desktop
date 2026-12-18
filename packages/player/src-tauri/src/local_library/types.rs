use serde::{Deserialize, Serialize};
use specta_typescript::Number;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, specta::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(rename_all = "lowercase")]
pub enum ImportJobStatus {
    Pending,
    Running,
    Completed,
    Cancelled,
    Interrupted,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Serialize, sqlx::FromRow, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ImportJob {
    pub id: String,
    #[specta(type = Number<i64>)]
    pub root_id: i64,
    pub root_path: String,
    pub status: ImportJobStatus,
    #[specta(type = Number<i64>)]
    pub created_at: i64,
    #[specta(type = Number<i64>)]
    pub updated_at: i64,
    #[specta(type = Number<i64>)]
    pub total: i64,
    #[specta(type = Number<i64>)]
    pub processed: i64,
    #[specta(type = Number<i64>)]
    pub imported: i64,
    #[specta(type = Number<i64>)]
    pub updated: i64,
    #[specta(type = Number<i64>)]
    pub unchanged: i64,
    #[specta(type = Number<i64>)]
    pub skipped: i64,
    #[specta(type = Number<i64>)]
    pub failed: i64,
    pub current_path: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, sqlx::FromRow, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LibraryRoot {
    #[specta(type = Number<i64>)]
    pub id: i64,
    pub path: String,
    #[specta(type = Number<i64>)]
    pub added_at: i64,
    #[specta(type = Option<Number<i64>>)]
    pub last_scan_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, sqlx::FromRow, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LibraryTrack {
    #[specta(type = Number<i64>)]
    pub id: i64,
    #[specta(type = Number<i64>)]
    pub root_id: i64,
    pub path: String,
    pub file_name: String,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    #[specta(type = Option<Number<i64>>)]
    pub duration_ms: Option<i64>,
    #[specta(type = Option<Number<i64>>)]
    pub track_no: Option<i64>,
    pub format: String,
    #[specta(type = Number<i64>)]
    pub file_size: i64,
    #[specta(type = Number<i64>)]
    pub modified_ms: i64,
    pub artwork_hash: Option<String>,
    pub available: bool,
    #[specta(type = Option<Number<i64>>)]
    pub unavailable_since: Option<i64>,
    #[specta(type = Number<i64>)]
    pub indexed_at: i64,
    #[specta(type = Number<i64>)]
    pub updated_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum LibrarySortColumn {
    Title,
    Artist,
    Album,
    Duration,
    Added,
    Track,
    FileName,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum LibrarySortDirection {
    Asc,
    Desc,
}

#[derive(Clone, Debug, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase", default)]
pub struct LibraryPageRequest {
    #[specta(type = Number<i64>)]
    pub limit: i64,
    #[specta(type = Number<i64>)]
    pub offset: i64,
    pub search: Option<String>,
    pub sort: Option<LibrarySortColumn>,
    pub direction: Option<LibrarySortDirection>,
    #[specta(type = Option<Number<i64>>)]
    pub root_id: Option<i64>,
    pub available: Option<bool>,
    pub artist: Option<String>,
    pub album: Option<String>,
}

impl Default for LibraryPageRequest {
    fn default() -> Self {
        Self {
            limit: 50,
            offset: 0,
            search: None,
            sort: None,
            direction: None,
            root_id: None,
            available: None,
            artist: None,
            album: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LibraryPage {
    pub items: Vec<LibraryTrack>,
    #[specta(type = Number<i64>)]
    pub total: i64,
    #[specta(type = Number<i64>)]
    pub version: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LibraryStats {
    #[specta(type = Number<i64>)]
    pub total_tracks: i64,
    #[specta(type = Number<i64>)]
    pub available_tracks: i64,
    #[specta(type = Number<i64>)]
    pub missing_tracks: i64,
    #[specta(type = Number<i64>)]
    pub roots: i64,
    #[specta(type = Number<i64>)]
    pub version: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ArtworkPayload {
    pub hash: String,
    pub mime_type: String,
    pub data: String,
}

//! Native core plugins.
//!
//! Monochrome, YouTube, archive.org, Sonarium sync (E2E) and public Spotify
//! sync are compiled into the app on both Android and gpui desktop. They share
//! the declarative UI schema: both shells render the same [`UiDocument`] and
//! dispatch [`UiActionEvent`]s back into these modules.

use std::collections::BTreeMap;

use serde_json::{json, Value};
use sonarium_plugin_ui::{
    ActionKind, InputKind, TextEmphasis, Tone, UiActionEvent, UiDocument, UiListItem, UiNode,
    UiOption, UiRowAction,
};

use crate::manifest::{NetworkScope, PermissionSet, PluginCategory};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativePluginInfo {
    pub id: &'static str,
    pub display_name: &'static str,
    pub description: &'static str,
    pub category: PluginCategory,
}

/// Side effects a native plugin asks its host to perform. The host owns all
/// I/O, credentials, database writes and playback.
#[derive(Debug, Clone, PartialEq)]
pub enum PluginEffect {
    /// Persist the plugin's current input values under its settings namespace.
    SaveSettings {
        plugin_id: String,
        values: BTreeMap<String, Value>,
    },
    /// Ask the host to call the plugin's native provider with parameters.
    Command {
        plugin_id: String,
        method: String,
        params: Value,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct PluginUpdate {
    pub document: UiDocument,
    pub effects: Vec<PluginEffect>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginError {
    InvalidAction(String),
    InvalidInput(String),
    Ui(String),
}

impl std::fmt::Display for PluginError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidAction(action) => write!(f, "unknown plugin action `{action}`"),
            Self::InvalidInput(message) => write!(f, "{message}"),
            Self::Ui(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for PluginError {}

pub trait NativePlugin {
    fn info(&self) -> NativePluginInfo;
    fn permissions(&self) -> PermissionSet;
    fn document(&self) -> &UiDocument;
    fn handle(&mut self, event: &UiActionEvent) -> Result<PluginUpdate, PluginError>;

    /// Convenience for hosts/renderers: merged action event from current values
    /// with optional overrides applied.
    fn apply_inputs(
        &mut self,
        values: &BTreeMap<String, Value>,
    ) -> Result<UiDocument, PluginError> {
        let mut document = self.document().clone();
        for (id, value) in values {
            document = document
                .with_input_value(id, value.clone())
                .ok_or_else(|| PluginError::InvalidInput(format!("unknown input `{id}`")))?;
        }
        document
            .validate()
            .map_err(|error| PluginError::Ui(error.to_string()))?;
        Ok(document)
    }
}

pub fn core_plugins() -> Vec<Box<dyn NativePlugin>> {
    vec![
        Box::new(MonochromePlugin::new()),
        Box::new(YouTubePlugin::new()),
        Box::new(ArchiveOrgPlugin::new()),
        Box::new(SyncPlugin::new()),
        Box::new(SpotifyPublicPlugin::new()),
    ]
}

fn permissions(network: NetworkScope) -> PermissionSet {
    PermissionSet {
        network,
        ..PermissionSet::default()
    }
}

fn host_permissions(hosts: &[&str]) -> PermissionSet {
    permissions(NetworkScope::Hosts(
        hosts.iter().map(|h| h.to_string()).collect(),
    ))
}

fn status(id: &str, text: &str, tone: Tone) -> UiNode {
    UiNode::Status {
        id: Some(id.to_string()),
        text: text.to_string(),
        tone,
    }
}

fn text_input(
    id: &str,
    label: &str,
    value: &str,
    placeholder: &str,
    description: Option<&str>,
) -> UiNode {
    UiNode::Input {
        id: id.to_string(),
        label: label.to_string(),
        description: description.map(str::to_string),
        input: InputKind::Text,
        value: Some(json!(value)),
        placeholder: Some(placeholder.to_string()),
        options: vec![],
        disabled: false,
        error: None,
    }
}

fn password_input(id: &str, label: &str, placeholder: &str, description: &str) -> UiNode {
    UiNode::Input {
        id: id.to_string(),
        label: label.to_string(),
        description: Some(description.to_string()),
        input: InputKind::Password,
        value: Some(json!("")),
        placeholder: Some(placeholder.to_string()),
        options: vec![],
        disabled: false,
        error: None,
    }
}

fn select_input(id: &str, label: &str, value: &str, options: &[(&str, &str)]) -> UiNode {
    UiNode::Input {
        id: id.to_string(),
        label: label.to_string(),
        description: None,
        input: InputKind::Select,
        value: Some(json!(value)),
        placeholder: None,
        options: options
            .iter()
            .map(|(label, value)| UiOption {
                label: label.to_string(),
                value: value.to_string(),
            })
            .collect(),
        disabled: false,
        error: None,
    }
}

fn toggle_input(id: &str, label: &str, value: bool, description: &str) -> UiNode {
    UiNode::Input {
        id: id.to_string(),
        label: label.to_string(),
        description: Some(description.to_string()),
        input: InputKind::Toggle,
        value: Some(json!(value)),
        placeholder: None,
        options: vec![],
        disabled: false,
        error: None,
    }
}

fn button(id: &str, label: &str, action: &str, kind: ActionKind) -> UiNode {
    UiNode::Button {
        id: Some(id.to_string()),
        label: label.to_string(),
        action: action.to_string(),
        kind,
        disabled: false,
        busy: false,
    }
}

fn section(title: &str, children: Vec<UiNode>) -> UiNode {
    UiNode::Section {
        id: None,
        title: Some(title.to_string()),
        description: None,
        children,
    }
}

fn new_document(title: &str, description: &str, body: Vec<UiNode>) -> UiDocument {
    let document = UiDocument {
        version: sonarium_plugin_ui::SCHEMA_VERSION,
        title: Some(title.to_string()),
        description: Some(description.to_string()),
        body,
    };
    document
        .validate()
        .expect("built-in plugin UI must validate");
    document
}

/// Walk every node and let `visit` replace text inputs/status values. Returns
/// true when the node was found.
fn update_node(
    nodes: &mut [UiNode],
    target_id: &str,
    update: &dyn Fn(&mut UiNode) -> bool,
) -> bool {
    for node in nodes {
        match node {
            UiNode::Section { children, .. } | UiNode::Row { children, .. } => {
                if update_node(children, target_id, update) {
                    return true;
                }
            }
            _ => {
                let node_id = match node {
                    UiNode::Status { id, .. } => id.as_deref(),
                    UiNode::Input { id, .. } => Some(id.as_str()),
                    UiNode::Button { id, .. } => id.as_deref(),
                    UiNode::List { id, .. } => id.as_deref(),
                    _ => None,
                };
                if node_id == Some(target_id) && update(node) {
                    return true;
                }
            }
        }
    }
    false
}

fn set_status(document: &mut UiDocument, id: &str, message: &str, tone: Tone) {
    update_node(&mut document.body, id, &|node| match node {
        UiNode::Status {
            text,
            tone: node_tone,
            ..
        } => {
            *text = message.to_string();
            *node_tone = tone;
            true
        }
        _ => false,
    });
}

fn set_input_error(document: &mut UiDocument, id: &str, message: Option<&str>) {
    update_node(&mut document.body, id, &|node| match node {
        UiNode::Input { error, .. } => {
            *error = message.map(str::to_string);
            true
        }
        _ => false,
    });
}

fn apply_values(document: &mut UiDocument, values: &BTreeMap<String, Value>) {
    // Apply via a clone so we can preserve document identity and validation.
    let mut next = document.clone();
    for (id, value) in values {
        if let Some(updated) = next.with_input_value(id, value.clone()) {
            next = updated;
        }
    }
    if next.validate().is_ok() {
        *document = next;
    }
}

fn validate_values(document: &UiDocument) -> Result<(), PluginError> {
    document
        .validate()
        .map_err(|error| PluginError::Ui(error.to_string()))
}

// ---------------------------------------------------------------------------
// Monochrome
// ---------------------------------------------------------------------------

pub struct MonochromePlugin {
    document: UiDocument,
}

impl MonochromePlugin {
    pub fn new() -> Self {
        let document = new_document(
            "Monochrome",
            "Lossless streaming up to 24-bit/96 kHz through Monochrome.",
            vec![
                status("monochrome.status", "Not connected", Tone::Neutral),
                section(
                    "Playback",
                    vec![
                        select_input(
                            "monochrome.quality",
                            "Preferred quality",
                            "lossless",
                            &[("Lossless (up to 24-bit/96 kHz)", "lossless"), ("High", "high"), ("Data saver", "saver")],
                        ),
                        toggle_input(
                            "monochrome.fallback",
                            "Fall back to other providers",
                            true,
                            "Try YouTube when Monochrome cannot resolve or play a track, including when no playback session is set.",
                        ),
                    ],
                ),
                section(
                    "Service",
                    vec![
                        password_input(
                            "monochrome.session",
                            "Playback session",
                            "Optional playback session token",
                            "Monochrome playback requires a session from monochrome.st. Leave empty to use provider fallback when enabled.",
                        ),
                        text_input(
                            "monochrome.endpoint",
                            "API URL",
                            crate::monochrome::API_ROOT,
                            crate::monochrome::API_ROOT,
                            Some("Only change this if you self-host a compatible Monochrome v2 gateway."),
                        ),
                        UiNode::Row {
                            id: None,
                            children: vec![
                                button("monochrome.save", "Save", "monochrome.save", ActionKind::Primary),
                                button("monochrome.test", "Test connection", "monochrome.test", ActionKind::Secondary),
                            ],
                        },
                    ],
                ),
            ],
        );
        Self { document }
    }
}

impl NativePlugin for MonochromePlugin {
    fn info(&self) -> NativePluginInfo {
        NativePluginInfo {
            id: "monochrome",
            display_name: "Monochrome",
            description: "Native lossless streaming provider",
            category: PluginCategory::Streaming,
        }
    }

    fn permissions(&self) -> PermissionSet {
        host_permissions(&[
            "api.jukebox.work",
            "*.jukebox.work",
            "monochrome.st",
            "*.monochrome.st",
        ])
    }

    fn document(&self) -> &UiDocument {
        &self.document
    }

    fn handle(&mut self, event: &UiActionEvent) -> Result<PluginUpdate, PluginError> {
        apply_values(&mut self.document, &event.values);
        validate_values(&self.document)?;
        let values = self.document.input_values();
        match event.action.as_str() {
            "monochrome.save" => {
                let endpoint = values["monochrome.endpoint"].as_str().unwrap_or("");
                if let Err(message) = validate_service_url(endpoint) {
                    set_input_error(&mut self.document, "monochrome.endpoint", Some(message));
                    set_status(
                        &mut self.document,
                        "monochrome.status",
                        message,
                        Tone::Error,
                    );
                    return Err(PluginError::InvalidInput(message.to_string()));
                }
                set_input_error(&mut self.document, "monochrome.endpoint", None);
                set_status(
                    &mut self.document,
                    "monochrome.status",
                    "Settings saved",
                    Tone::Success,
                );
                Ok(PluginUpdate {
                    document: self.document.clone(),
                    effects: vec![
                        PluginEffect::SaveSettings {
                            plugin_id: "monochrome".into(),
                            values: values.clone(),
                        },
                        PluginEffect::Command {
                            plugin_id: "monochrome".into(),
                            method: "monochrome.configure".into(),
                            params: json!({
                                "endpoint": endpoint,
                                "session": values["monochrome.session"],
                                "quality": values["monochrome.quality"],
                                "fallback": values["monochrome.fallback"],
                            }),
                        },
                    ],
                })
            }
            "monochrome.test" => {
                let endpoint = values["monochrome.endpoint"].as_str().unwrap_or("");
                if let Err(message) = validate_service_url(endpoint) {
                    set_status(
                        &mut self.document,
                        "monochrome.status",
                        message,
                        Tone::Error,
                    );
                    return Err(PluginError::InvalidInput(message.to_string()));
                }
                set_status(
                    &mut self.document,
                    "monochrome.status",
                    "Checking Monochrome…",
                    Tone::Info,
                );
                Ok(PluginUpdate {
                    document: self.document.clone(),
                    effects: vec![PluginEffect::Command {
                        plugin_id: "monochrome".into(),
                        method: "monochrome.test".into(),
                        params: json!({ "endpoint": endpoint }),
                    }],
                })
            }
            other => Err(PluginError::InvalidAction(other.to_string())),
        }
    }
}

impl Default for MonochromePlugin {
    fn default() -> Self {
        Self::new()
    }
}

fn validate_service_url(value: &str) -> Result<(), &'static str> {
    let parsed = reqwest_url(value.trim()).ok_or("Service URL is not a valid URL")?;
    if parsed.scheme() != "https"
        && !(parsed.scheme() == "http"
            && parsed
                .host_str()
                .is_some_and(|host| matches!(host, "localhost" | "127.0.0.1" | "::1")))
    {
        return Err("Service URL must use https (http is only allowed for localhost)");
    }
    if parsed.host_str().is_none() {
        return Err("Service URL is missing a host");
    }
    Ok(())
}

fn reqwest_url(value: &str) -> Option<url::Url> {
    url::Url::parse(value).ok()
}

// ---------------------------------------------------------------------------
// YouTube
// ---------------------------------------------------------------------------

pub struct YouTubePlugin {
    document: UiDocument,
}

impl YouTubePlugin {
    pub fn new() -> Self {
        let document = new_document(
            "YouTube",
            "Search and stream audio from YouTube using the native yt-dlp backend.",
            vec![
                status("youtube.status", "Ready", Tone::Neutral),
                section(
                    "Playback",
                    vec![
                        select_input(
                            "youtube.format",
                            "Audio format",
                            "best",
                            &[("Best available", "best"), ("M4A", "m4a"), ("Opus", "opus")],
                        ),
                        toggle_input(
                            "youtube.playlists",
                            "Resolve playlists",
                            true,
                            "Allow importing public YouTube playlists.",
                        ),
                    ],
                ),
                section(
                    "yt-dlp",
                    vec![
                        text_input(
                            "youtube.ytdlp",
                            "yt-dlp binary",
                            "yt-dlp",
                            "yt-dlp",
                            Some("Command name on PATH or an absolute path to the binary."),
                        ),
                        UiNode::Row {
                            id: None,
                            children: vec![
                                button("youtube.save", "Save", "youtube.save", ActionKind::Primary),
                                button(
                                    "youtube.test",
                                    "Check yt-dlp",
                                    "youtube.test",
                                    ActionKind::Secondary,
                                ),
                            ],
                        },
                    ],
                ),
            ],
        );
        Self { document }
    }
}

impl NativePlugin for YouTubePlugin {
    fn info(&self) -> NativePluginInfo {
        NativePluginInfo {
            id: "youtube",
            display_name: "YouTube",
            description: "Native YouTube streaming provider via yt-dlp",
            category: PluginCategory::Streaming,
        }
    }

    fn permissions(&self) -> PermissionSet {
        host_permissions(&[
            "youtube.com",
            "*.youtube.com",
            "googlevideo.com",
            "*.googlevideo.com",
            "ytimg.com",
            "*.ytimg.com",
        ])
    }

    fn document(&self) -> &UiDocument {
        &self.document
    }

    fn handle(&mut self, event: &UiActionEvent) -> Result<PluginUpdate, PluginError> {
        apply_values(&mut self.document, &event.values);
        validate_values(&self.document)?;
        let values = self.document.input_values();
        match event.action.as_str() {
            "youtube.save" => {
                let binary = values["youtube.ytdlp"].as_str().unwrap_or("").trim();
                if binary.is_empty() {
                    let message = "yt-dlp binary cannot be empty";
                    set_input_error(&mut self.document, "youtube.ytdlp", Some(message));
                    set_status(&mut self.document, "youtube.status", message, Tone::Error);
                    return Err(PluginError::InvalidInput(message.to_string()));
                }
                set_input_error(&mut self.document, "youtube.ytdlp", None);
                set_status(
                    &mut self.document,
                    "youtube.status",
                    "Settings saved",
                    Tone::Success,
                );
                Ok(PluginUpdate {
                    document: self.document.clone(),
                    effects: vec![
                        PluginEffect::SaveSettings {
                            plugin_id: "youtube".into(),
                            values: values.clone(),
                        },
                        PluginEffect::Command {
                            plugin_id: "youtube".into(),
                            method: "youtube.configure".into(),
                            params: json!({
                                "format": values["youtube.format"],
                                "playlists": values["youtube.playlists"],
                                "binary": binary,
                            }),
                        },
                    ],
                })
            }
            "youtube.test" => {
                let binary = values["youtube.ytdlp"].as_str().unwrap_or("").trim();
                if binary.is_empty() {
                    let message = "yt-dlp binary cannot be empty";
                    set_status(&mut self.document, "youtube.status", message, Tone::Error);
                    return Err(PluginError::InvalidInput(message.to_string()));
                }
                set_status(
                    &mut self.document,
                    "youtube.status",
                    "Checking yt-dlp…",
                    Tone::Info,
                );
                Ok(PluginUpdate {
                    document: self.document.clone(),
                    effects: vec![PluginEffect::Command {
                        plugin_id: "youtube".into(),
                        method: "youtube.test".into(),
                        params: json!({ "binary": binary }),
                    }],
                })
            }
            other => Err(PluginError::InvalidAction(other.to_string())),
        }
    }
}

impl Default for YouTubePlugin {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// archive.org
// ---------------------------------------------------------------------------

pub struct ArchiveOrgPlugin {
    document: UiDocument,
}

impl ArchiveOrgPlugin {
    pub fn new() -> Self {
        let document = new_document(
            "archive.org",
            "Search the Internet Archive's live music and audio collections.",
            vec![
                status("archive.status", "Ready", Tone::Neutral),
                section(
                    "Search",
                    vec![
                        text_input(
                            "archive.query",
                            "Artist or album",
                            "",
                            "Grateful Dead",
                            None,
                        ),
                        select_input(
                            "archive.collection",
                            "Collection",
                            "live",
                            &[("Live Music Archive", "live"), ("All audio", "audio")],
                        ),
                        toggle_input(
                            "archive.lossless",
                            "Lossless only",
                            true,
                            "Hide MP3-only recordings.",
                        ),
                        UiNode::Row {
                            id: None,
                            children: vec![
                                button(
                                    "archive.search",
                                    "Search",
                                    "archive.search",
                                    ActionKind::Primary,
                                ),
                                button(
                                    "archive.clear",
                                    "Clear",
                                    "archive.clear",
                                    ActionKind::Quiet,
                                ),
                            ],
                        },
                    ],
                ),
                UiNode::List {
                    id: Some("archive.results".into()),
                    empty_text: Some("No results yet".into()),
                    items: vec![],
                    selected: None,
                },
            ],
        );
        Self { document }
    }
}

impl NativePlugin for ArchiveOrgPlugin {
    fn info(&self) -> NativePluginInfo {
        NativePluginInfo {
            id: "archive.org",
            display_name: "archive.org",
            description: "Native Internet Archive audio search and streaming",
            category: PluginCategory::Streaming,
        }
    }

    fn permissions(&self) -> PermissionSet {
        host_permissions(&["archive.org", "*.archive.org"])
    }

    fn document(&self) -> &UiDocument {
        &self.document
    }

    fn handle(&mut self, event: &UiActionEvent) -> Result<PluginUpdate, PluginError> {
        apply_values(&mut self.document, &event.values);
        validate_values(&self.document)?;
        let values = self.document.input_values();
        match event.action.as_str() {
            "archive.search" => {
                let query = values["archive.query"]
                    .as_str()
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if query.is_empty() {
                    let message = "Enter an artist or album to search";
                    set_input_error(&mut self.document, "archive.query", Some(message));
                    set_status(&mut self.document, "archive.status", message, Tone::Error);
                    return Err(PluginError::InvalidInput(message.to_string()));
                }
                set_input_error(&mut self.document, "archive.query", None);
                set_status(
                    &mut self.document,
                    "archive.status",
                    &format!("Searching archive.org for “{query}”…"),
                    Tone::Info,
                );
                Ok(PluginUpdate {
                    document: self.document.clone(),
                    effects: vec![PluginEffect::Command {
                        plugin_id: "archive.org".into(),
                        method: "archive.search".into(),
                        params: json!({
                            "query": query,
                            "collection": values["archive.collection"],
                            "lossless": values["archive.lossless"],
                        }),
                    }],
                })
            }
            "archive.clear" => {
                let document = self.document.clone();
                let updated = document.with_input_value("archive.query", json!(""));
                if let Some(updated) = updated {
                    self.document = updated;
                }
                clear_list(&mut self.document, "archive.results");
                set_input_error(&mut self.document, "archive.query", None);
                set_status(&mut self.document, "archive.status", "Ready", Tone::Neutral);
                Ok(PluginUpdate {
                    document: self.document.clone(),
                    effects: vec![],
                })
            }
            "archive.play" => {
                let item_id = event.item_id.clone().unwrap_or_default();
                if item_id.trim().is_empty() {
                    return Err(PluginError::InvalidInput(
                        "missing archive.org item id".into(),
                    ));
                }
                set_status(
                    &mut self.document,
                    "archive.status",
                    &format!("Loading {item_id}…"),
                    Tone::Info,
                );
                Ok(PluginUpdate {
                    document: self.document.clone(),
                    effects: vec![PluginEffect::Command {
                        plugin_id: "archive.org".into(),
                        method: "archive.resolve".into(),
                        params: json!({ "item_id": item_id }),
                    }],
                })
            }
            other => Err(PluginError::InvalidAction(other.to_string())),
        }
    }
}

impl Default for ArchiveOrgPlugin {
    fn default() -> Self {
        Self::new()
    }
}

fn clear_list(document: &mut UiDocument, id: &str) {
    update_node(&mut document.body, id, &|node| match node {
        UiNode::List {
            items, selected, ..
        } => {
            items.clear();
            *selected = None;
            true
        }
        _ => false,
    });
}

/// Populate an archive.org search result list. Hosts call this after the
/// `archive.search` command resolves.
pub fn set_archive_results(
    document: &mut UiDocument,
    items: Vec<UiListItem>,
) -> Result<(), PluginError> {
    let mut list = items;
    for item in &mut list {
        if !item
            .actions
            .iter()
            .any(|action| action.action == "archive.play")
        {
            item.actions.push(UiRowAction {
                id: Some("play".into()),
                label: "Play".into(),
                action: "archive.play".into(),
                kind: ActionKind::Primary,
                disabled: false,
                busy: false,
            });
        }
    }
    update_node(&mut document.body, "archive.results", &|node| match node {
        UiNode::List {
            items: node_items, ..
        } => {
            *node_items = list.clone();
            true
        }
        _ => false,
    });
    document
        .validate()
        .map_err(|error| PluginError::Ui(error.to_string()))
}

// ---------------------------------------------------------------------------
// Sonarium sync (E2E)
// ---------------------------------------------------------------------------

pub struct SyncPlugin {
    document: UiDocument,
}

impl SyncPlugin {
    pub fn new() -> Self {
        let document = new_document(
            "Sonarium Sync",
            "End-to-end encrypted sync of playlists, favorites, history and settings across your devices. Audio never leaves the device.",
            vec![
                status("sync.status", "Not connected", Tone::Neutral),
                section(
                    "Account",
                    vec![
                        text_input(
                            "sync.server",
                            "Server",
                            "https://api.sonarium.app",
                            "https://api.sonarium.app",
                            Some("Use your own self-hosted Sonarium API if you prefer."),
                        ),
                        password_input(
                            "sync.pairing_code",
                            "Pairing code",
                            "123456",
                            "Six-digit code from a device that is already signed in.",
                        ),
                        UiNode::Row {
                            id: None,
                            children: vec![
                                button("sync.connect", "Connect", "sync.connect", ActionKind::Primary),
                                button("sync.disconnect", "Disconnect", "sync.disconnect", ActionKind::Destructive),
                            ],
                        },
                    ],
                ),
                section(
                    "Sync",
                    vec![
                        toggle_input("sync.auto", "Sync automatically", true, "Push local changes when online."),
                        UiNode::Row {
                            id: None,
                            children: vec![button("sync.now", "Sync now", "sync.now", ActionKind::Secondary)],
                        },
                    ],
                ),
            ],
        );
        Self { document }
    }
}

impl NativePlugin for SyncPlugin {
    fn info(&self) -> NativePluginInfo {
        NativePluginInfo {
            id: "sonarium-sync",
            display_name: "Sonarium Sync",
            description: "End-to-end encrypted account and device sync",
            category: PluginCategory::Other,
        }
    }

    fn permissions(&self) -> PermissionSet {
        PermissionSet {
            network: NetworkScope::Unrestricted,
            library: true,
            history: true,
            favorites: true,
            playlists: true,
            downloads: true,
            storage: true,
            credentials: true,
            ..PermissionSet::default()
        }
    }

    fn document(&self) -> &UiDocument {
        &self.document
    }

    fn handle(&mut self, event: &UiActionEvent) -> Result<PluginUpdate, PluginError> {
        apply_values(&mut self.document, &event.values);
        validate_values(&self.document)?;
        let values = self.document.input_values();
        match event.action.as_str() {
            "sync.connect" => {
                let server = values["sync.server"]
                    .as_str()
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let pairing_code = values["sync.pairing_code"]
                    .as_str()
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if let Err(message) = validate_sync_server(&server) {
                    set_input_error(&mut self.document, "sync.server", Some(message));
                    set_status(&mut self.document, "sync.status", message, Tone::Error);
                    return Err(PluginError::InvalidInput(message.to_string()));
                }
                if !pairing_code.is_empty()
                    && (pairing_code.len() != 6
                        || !pairing_code.chars().all(|c| c.is_ascii_digit()))
                {
                    let message = "Pairing code must be six digits";
                    set_input_error(&mut self.document, "sync.pairing_code", Some(message));
                    set_status(&mut self.document, "sync.status", message, Tone::Error);
                    return Err(PluginError::InvalidInput(message.to_string()));
                }
                set_input_error(&mut self.document, "sync.server", None);
                set_input_error(&mut self.document, "sync.pairing_code", None);
                set_status(&mut self.document, "sync.status", "Connecting…", Tone::Info);
                Ok(PluginUpdate {
                    document: self.document.clone(),
                    effects: vec![
                        PluginEffect::SaveSettings {
                            plugin_id: "sonarium-sync".into(),
                            values: json!({ "server": server, "auto": values["sync.auto"] })
                                .as_object()
                                .cloned()
                                .unwrap_or_default()
                                .into_iter()
                                .collect(),
                        },
                        PluginEffect::Command {
                            plugin_id: "sonarium-sync".into(),
                            method: "sync.connect".into(),
                            params: json!({
                                "server": server,
                                "pairing_code": if pairing_code.is_empty() { Value::Null } else { json!(pairing_code) },
                            }),
                        },
                    ],
                })
            }
            "sync.disconnect" => {
                set_status(
                    &mut self.document,
                    "sync.status",
                    "Disconnected",
                    Tone::Neutral,
                );
                Ok(PluginUpdate {
                    document: self.document.clone(),
                    effects: vec![PluginEffect::Command {
                        plugin_id: "sonarium-sync".into(),
                        method: "sync.disconnect".into(),
                        params: json!({}),
                    }],
                })
            }
            "sync.now" => {
                set_status(&mut self.document, "sync.status", "Syncing…", Tone::Info);
                Ok(PluginUpdate {
                    document: self.document.clone(),
                    effects: vec![PluginEffect::Command {
                        plugin_id: "sonarium-sync".into(),
                        method: "sync.run".into(),
                        params: json!({ "auto": values["sync.auto"] }),
                    }],
                })
            }
            other => Err(PluginError::InvalidAction(other.to_string())),
        }
    }
}

impl Default for SyncPlugin {
    fn default() -> Self {
        Self::new()
    }
}

fn validate_sync_server(value: &str) -> Result<(), &'static str> {
    let parsed = reqwest_url(value).ok_or("Server URL is not a valid URL")?;
    sonarium_core::net::validate_http_url(&parsed, true)
        .map_err(|_| "Server URL must be https, or http on localhost only")
}

// ---------------------------------------------------------------------------
// Spotify public playlist sync
// ---------------------------------------------------------------------------

pub struct SpotifyPublicPlugin {
    document: UiDocument,
}

impl SpotifyPublicPlugin {
    pub fn new() -> Self {
        let document = new_document(
            "Spotify Public Sync",
            "Import metadata from public Spotify playlists and albums. No Spotify account or login is required.",
            vec![
                status("spotify.status", "Paste a public Spotify link to begin", Tone::Neutral),
                section(
                    "Import",
                    vec![
                        text_input(
                            "spotify.url",
                            "Playlist or album URL",
                            "",
                            "https://open.spotify.com/playlist/…",
                            Some("Public links only; private library data is never requested."),
                        ),
                        toggle_input(
                            "spotify.match",
                            "Match tracks to streaming providers",
                            true,
                            "Look up playable matches after importing the track list.",
                        ),
                        UiNode::Row {
                            id: None,
                            children: vec![button("spotify.import", "Import", "spotify.import", ActionKind::Primary)],
                        },
                    ],
                ),
                UiNode::Text {
                    text: "Imported playlists are saved locally in Sonarium.".into(),
                    emphasis: TextEmphasis::Caption,
                },
            ],
        );
        Self { document }
    }
}

fn parse_spotify_public_url(value: &str) -> Result<String, &'static str> {
    let parsed = reqwest_url(value.trim()).ok_or("Enter a valid Spotify URL")?;
    if parsed.scheme() != "https" {
        return Err("Spotify links must use https");
    }
    if parsed.host_str() != Some("open.spotify.com") {
        return Err("Only open.spotify.com links are supported");
    }
    let segments: Vec<&str> = parsed
        .path_segments()
        .map(|segments| segments.filter(|part| !part.is_empty()).collect())
        .unwrap_or_default();
    // Accept /playlist/{id}, /album/{id} and locale-prefixed /intl-xx/... links.
    let segments = if segments
        .first()
        .is_some_and(|part| part.starts_with("intl-"))
    {
        &segments[1..]
    } else {
        &segments[..]
    };
    match segments {
        [kind, id] if matches!(*kind, "playlist" | "album") && !id.is_empty() => {
            if !id.chars().all(|c| c.is_ascii_alphanumeric()) {
                return Err("Spotify link has an invalid id");
            }
            Ok(format!("{kind}/{id}"))
        }
        _ => Err("Expected a public playlist or album link"),
    }
}

impl NativePlugin for SpotifyPublicPlugin {
    fn info(&self) -> NativePluginInfo {
        NativePluginInfo {
            id: "spotify-public",
            display_name: "Spotify Public Sync",
            description: "Import public Spotify playlists and albums without an account",
            category: PluginCategory::Metadata,
        }
    }

    fn permissions(&self) -> PermissionSet {
        let mut permissions = host_permissions(&["open.spotify.com"]);
        permissions.playlists = true;
        permissions
    }

    fn document(&self) -> &UiDocument {
        &self.document
    }

    fn handle(&mut self, event: &UiActionEvent) -> Result<PluginUpdate, PluginError> {
        apply_values(&mut self.document, &event.values);
        validate_values(&self.document)?;
        let values = self.document.input_values();
        match event.action.as_str() {
            "spotify.import" => {
                let url = values["spotify.url"].as_str().unwrap_or("");
                let reference = match parse_spotify_public_url(url) {
                    Ok(reference) => reference,
                    Err(message) => {
                        set_input_error(&mut self.document, "spotify.url", Some(message));
                        set_status(&mut self.document, "spotify.status", message, Tone::Error);
                        return Err(PluginError::InvalidInput(message.to_string()));
                    }
                };
                set_input_error(&mut self.document, "spotify.url", None);
                set_status(
                    &mut self.document,
                    "spotify.status",
                    &format!("Importing {reference}…"),
                    Tone::Info,
                );
                Ok(PluginUpdate {
                    document: self.document.clone(),
                    effects: vec![PluginEffect::Command {
                        plugin_id: "spotify-public".into(),
                        method: "spotify.import".into(),
                        params: json!({
                            "reference": reference,
                            "match": values["spotify.match"],
                        }),
                    }],
                })
            }
            other => Err(PluginError::InvalidAction(other.to_string())),
        }
    }
}

impl Default for SpotifyPublicPlugin {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action(action: &str, values: Value) -> UiActionEvent {
        UiActionEvent {
            view_id: "settings".into(),
            node_id: None,
            item_id: None,
            action: action.into(),
            values: values.as_object().unwrap().clone().into_iter().collect(),
        }
    }

    #[test]
    fn every_core_plugin_exposes_a_valid_declarative_document() {
        let plugins = core_plugins();
        assert_eq!(plugins.len(), 5);
        let ids: Vec<String> = plugins
            .iter()
            .map(|plugin| plugin.info().id.to_string())
            .collect();
        assert_eq!(
            ids,
            [
                "monochrome",
                "youtube",
                "archive.org",
                "sonarium-sync",
                "spotify-public"
            ]
        );
        for plugin in &plugins {
            let document = plugin.document();
            document.validate().unwrap();
            assert!(document.title.is_some());
            assert!(!document.body.is_empty());
            let permissions = plugin.permissions();
            assert!(!permissions.legacy_full_access);
            assert!(!permissions
                .warnings
                .iter()
                .any(|warning| warning.contains("unknown")));
        }
    }

    #[test]
    fn monochrome_saves_settings_and_rejects_non_https_endpoint() {
        let mut plugin = MonochromePlugin::new();
        let update = plugin
            .handle(&action(
                "monochrome.save",
                json!({
                    "monochrome.quality": "high",
                    "monochrome.fallback": false,
                    "monochrome.session": "playback-session-token",
                    "monochrome.endpoint": "https://mono.example"
                }),
            ))
            .unwrap();
        assert_eq!(update.effects.len(), 2);
        assert!(
            matches!(&update.effects[0], PluginEffect::SaveSettings { values, .. } if values["monochrome.quality"] == json!("high") && values["monochrome.session"] == json!("playback-session-token"))
        );
        assert!(
            matches!(&update.effects[1], PluginEffect::Command { method, .. } if method == "monochrome.configure")
        );

        let error = plugin
            .handle(&action(
                "monochrome.save",
                json!({
                    "monochrome.quality": "high",
                    "monochrome.fallback": false,
                    "monochrome.endpoint": "http://evil.example"
                }),
            ))
            .unwrap_err();
        assert!(matches!(error, PluginError::InvalidInput(_)));
    }

    #[test]
    fn youtube_persists_binary_and_format() {
        let mut plugin = YouTubePlugin::new();
        let update = plugin
            .handle(&action(
                "youtube.save",
                json!({ "youtube.format": "opus", "youtube.playlists": false, "youtube.ytdlp": "yt-dlp" }),
            ))
            .unwrap();
        assert!(
            matches!(&update.effects[0], PluginEffect::SaveSettings { values, .. } if values["youtube.format"] == json!("opus"))
        );
        assert!(plugin
            .handle(&action("youtube.save", json!({ "youtube.format": "opus", "youtube.playlists": false, "youtube.ytdlp": "  " })))
            .is_err());
    }

    #[test]
    fn archive_search_requires_a_query_and_refreshes_results() {
        let mut plugin = ArchiveOrgPlugin::new();
        assert!(plugin
            .handle(&action("archive.search", json!({ "archive.query": " ", "archive.collection": "live", "archive.lossless": true })))
            .is_err());
        let update = plugin
            .handle(&action("archive.search", json!({ "archive.query": "Grateful Dead", "archive.collection": "live", "archive.lossless": true })))
            .unwrap();
        assert!(
            matches!(&update.effects[0], PluginEffect::Command { method, params, .. } if method == "archive.search" && params["query"] == "Grateful Dead")
        );

        let mut document = update.document.clone();
        set_archive_results(
            &mut document,
            vec![UiListItem {
                id: "gd1977-05-08".into(),
                title: "Cornell 5/8/77".into(),
                subtitle: Some("Grateful Dead".into()),
                meta: None,
                badge: Some("FLAC".into()),
                tone: Tone::Success,
                selected: false,
                actions: vec![],
            }],
        )
        .unwrap();
        let list = &document.body[2];
        match list {
            UiNode::List { items, .. } => {
                assert_eq!(items.len(), 1);
                assert_eq!(items[0].actions[0].action, "archive.play");
            }
            _ => panic!("expected list"),
        }
    }

    #[test]
    fn sync_validates_server_and_pairing_code() {
        let mut plugin = SyncPlugin::new();
        assert!(plugin
            .handle(&action("sync.connect", json!({ "sync.server": "http://evil.example", "sync.pairing_code": "", "sync.auto": true })))
            .is_err());
        assert!(plugin
            .handle(&action("sync.connect", json!({ "sync.server": "https://api.sonarium.app", "sync.pairing_code": "12345", "sync.auto": true })))
            .is_err());
        let update = plugin
            .handle(&action("sync.connect", json!({ "sync.server": "https://api.sonarium.app", "sync.pairing_code": "123456", "sync.auto": true })))
            .unwrap();
        assert!(update.effects.iter().any(|effect| matches!(effect, PluginEffect::Command { method, params, .. } if method == "sync.connect" && params["pairing_code"] == "123456")));
    }

    #[test]
    fn spotify_accepts_only_public_https_links() {
        let mut plugin = SpotifyPublicPlugin::new();
        for invalid in [
            "http://open.spotify.com/playlist/abc",
            "https://open.spotify.com/track/abc",
            "https://open.spotify.com/playlist/",
            "https://evil.example/playlist/abc",
            "https://open.spotify.com/playlist/a/b",
        ] {
            assert!(
                plugin
                    .handle(&action(
                        "spotify.import",
                        json!({ "spotify.url": invalid, "spotify.match": true })
                    ))
                    .is_err(),
                "{invalid} must be rejected"
            );
        }
        let update = plugin
            .handle(&action("spotify.import", json!({ "spotify.url": "https://open.spotify.com/intl-de/playlist/37i9dQZF1DXcBWIGoYBM5M", "spotify.match": true })))
            .unwrap();
        assert!(
            matches!(&update.effects[0], PluginEffect::Command { method, params, .. } if method == "spotify.import" && params["reference"] == "playlist/37i9dQZF1DXcBWIGoYBM5M")
        );
    }
}

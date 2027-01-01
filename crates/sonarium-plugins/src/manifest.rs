//! Plugin manifest and capability model shared by Android and gpui desktop.
//!
//! The wire shape matches the existing Sonarium `package.json` manifests so the
//! registry keeps working, but permissions are parsed into a typed, enforceable
//! capability set instead of free-form strings.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

const MAX_PERMISSION_ENTRIES: usize = 64;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginManifest {
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: String,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(rename = "main", default = "default_main")]
    pub entry: String,
    pub sonarium: SonariumManifest,
}

fn default_main() -> String {
    "dist/index.js".to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SonariumManifest {
    #[serde(default)]
    pub display_name: Option<String>,
    pub category: PluginCategory,
    #[serde(default)]
    pub icon: Option<PluginIcon>,
    /// Raw permission strings. Kept raw so hosts can show/report warnings.
    #[serde(default)]
    pub permissions: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PluginCategory {
    Streaming,
    Metadata,
    Lyrics,
    Scrobbling,
    Ui,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum PluginIcon {
    Link { link: String },
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ManifestError {
    #[error("plugin manifest JSON is invalid: {0}")]
    Json(String),
    #[error("plugin name `{0}` is invalid; use lowercase letters, digits or hyphens")]
    InvalidName(String),
    #[error("plugin version `{0}` is not a semver version (expected major.minor.patch)")]
    InvalidVersion(String),
    #[error("plugin entry `{0}` must be a safe relative path ending in .js")]
    InvalidEntry(String),
    #[error("plugin icon link `{0}` must be an https URL")]
    InvalidIcon(String),
    #[error("plugin manifest declares too many permission entries ({0})")]
    TooManyPermissions(usize),
}

impl PluginManifest {
    pub fn parse(json: &str) -> Result<Self, ManifestError> {
        let manifest: Self =
            serde_json::from_str(json).map_err(|error| ManifestError::Json(error.to_string()))?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn validate(&self) -> Result<(), ManifestError> {
        let valid_name = !self.name.is_empty()
            && self.name.len() <= 64
            && self
                .name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            && self
                .name
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
        if !valid_name {
            return Err(ManifestError::InvalidName(self.name.clone()));
        }
        if !is_semver(&self.version) {
            return Err(ManifestError::InvalidVersion(self.version.clone()));
        }
        validate_entry(&self.entry)?;
        if let Some(PluginIcon::Link { link }) = &self.sonarium.icon {
            let parsed =
                reqwest_url(link).ok_or_else(|| ManifestError::InvalidIcon(link.clone()))?;
            if parsed.scheme() != "https" || parsed.host_str().is_none() {
                return Err(ManifestError::InvalidIcon(link.clone()));
            }
        }
        if self.sonarium.permissions.len() > MAX_PERMISSION_ENTRIES {
            return Err(ManifestError::TooManyPermissions(
                self.sonarium.permissions.len(),
            ));
        }
        Ok(())
    }

    pub fn display_name(&self) -> &str {
        self.sonarium.display_name.as_deref().unwrap_or(&self.name)
    }

    pub fn permissions(&self) -> PermissionSet {
        PermissionSet::parse(&self.sonarium.permissions)
    }
}

fn reqwest_url(value: &str) -> Option<url::Url> {
    url::Url::parse(value).ok()
}

fn is_semver(version: &str) -> bool {
    let core = version.split(['-', '+']).next().unwrap_or("");
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|part| {
            !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()) && part.len() <= 6
        })
}

fn validate_entry(entry: &str) -> Result<(), ManifestError> {
    let invalid = entry.is_empty()
        || entry.starts_with('/')
        || entry.contains('\\')
        || entry.contains('\0')
        || entry
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
        || !entry.ends_with(".js");
    if invalid {
        return Err(ManifestError::InvalidEntry(entry.to_string()));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetworkScope {
    /// Only the implicit loopback exception applies.
    None,
    /// `network` / `network:*`: any public host.
    Unrestricted,
    /// `network:api.example.com,*.cover.example`.
    Hosts(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PermissionSet {
    pub network: NetworkScope,
    pub library: bool,
    pub history: bool,
    pub favorites: bool,
    pub playlists: bool,
    pub downloads: bool,
    pub storage: bool,
    pub credentials: bool,
    pub shell: bool,
    /// Human-readable warnings for unknown or legacy entries.
    pub warnings: Vec<String>,
    /// True when the plugin omitted permissions entirely (legacy full access).
    pub legacy_full_access: bool,
}

impl Default for NetworkScope {
    fn default() -> Self {
        Self::None
    }
}

impl PermissionSet {
    /// Parse manifest permission strings. Missing or empty lists are treated as
    /// legacy full access (matching existing registry plugins) and reported as
    /// a warning. `none` opts into default-deny.
    pub fn parse(entries: &[String]) -> Self {
        let mut set = Self::default();
        if entries.is_empty() {
            set.legacy_full_access = true;
            set.network = NetworkScope::Unrestricted;
            set.library = true;
            set.history = true;
            set.favorites = true;
            set.playlists = true;
            set.downloads = true;
            set.storage = true;
            set.credentials = true;
            set.shell = true;
            set.warnings
                .push("plugin does not declare permissions; granting legacy full access".into());
            return set;
        }

        let mut hosts: Vec<String> = Vec::new();
        let mut has_unrestricted = false;
        let mut seen_none = false;
        for raw in entries {
            let entry = raw.trim();
            let lower = entry.to_ascii_lowercase();
            if lower == "none" {
                seen_none = true;
            } else if lower == "network" || lower == "network:*" {
                has_unrestricted = true;
            } else if let Some(scope) = lower.strip_prefix("network:") {
                for host in scope.split(',') {
                    let host = host.trim().trim_end_matches('.');
                    if host.is_empty() {
                        set.warnings
                            .push(format!("ignored empty network host in `{entry}`"));
                    } else if is_valid_host_pattern(host) {
                        if !hosts.iter().any(|existing| existing == host) {
                            hosts.push(host.to_string());
                        }
                    } else {
                        set.warnings
                            .push(format!("ignored invalid network host `{host}`"));
                    }
                }
            } else if matches!(
                lower.as_str(),
                "library"
                    | "history"
                    | "history:read"
                    | "favorites"
                    | "playlists"
                    | "downloads"
                    | "storage"
                    | "credentials"
                    | "shell"
            ) {
                match lower.as_str() {
                    "library" => set.library = true,
                    "history" | "history:read" => set.history = true,
                    "favorites" => set.favorites = true,
                    "playlists" => set.playlists = true,
                    "downloads" => set.downloads = true,
                    "storage" => set.storage = true,
                    "credentials" => set.credentials = true,
                    "shell" => set.shell = true,
                    _ => {}
                }
            } else {
                set.warnings
                    .push(format!("unknown permission `{entry}` ignored"));
            }
        }

        if has_unrestricted && !seen_none {
            set.network = NetworkScope::Unrestricted;
        } else if !has_unrestricted && !hosts.is_empty() && !seen_none {
            set.network = NetworkScope::Hosts(hosts);
        }
        set
    }

    /// Loopback is always reachable for the local stream server and MPD; every
    /// other host requires a matching network grant.
    pub fn allows_network_host(&self, host: &str) -> bool {
        let host = normalize_host(host);
        if host.is_empty() {
            return false;
        }
        if is_loopback_host(&host) {
            return true;
        }
        match &self.network {
            NetworkScope::None => false,
            NetworkScope::Unrestricted => true,
            NetworkScope::Hosts(patterns) => {
                patterns.iter().any(|pattern| host_matches(pattern, &host))
            }
        }
    }

    /// Check a bucket of already-resolved addresses for a permitted host, so
    /// IP literals and DNS rebinding cannot bypass the host allowlist.
    pub fn authorize_host(&self, host: &str, resolved: &[std::net::IpAddr]) -> Result<(), String> {
        if !self.allows_network_host(host) {
            return Err(format!("plugin is not allowed network access to `{host}`"));
        }
        if !is_loopback_host(&normalize_host(host)) {
            if resolved.is_empty() {
                return Err(format!("DNS lookup returned no addresses for `{host}`"));
            }
            if resolved.iter().any(|ip| is_private_ip(*ip)) {
                return Err(format!("blocked private network address for `{host}`"));
            }
        }
        Ok(())
    }

    /// Domain grants for host-api resources.
    pub fn allows_resource(&self, resource: PluginResource) -> bool {
        match resource {
            PluginResource::Library => self.library,
            PluginResource::History => self.history,
            PluginResource::Favorites => self.favorites,
            PluginResource::Playlists => self.playlists,
            PluginResource::Downloads => self.downloads,
            PluginResource::Storage => self.storage,
            PluginResource::Credentials => self.credentials,
            PluginResource::Shell => self.shell,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginResource {
    Library,
    History,
    Favorites,
    Playlists,
    Downloads,
    Storage,
    Credentials,
    Shell,
}

fn normalize_host(host: &str) -> String {
    host.trim()
        .trim_end_matches('.')
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_ascii_lowercase()
}

fn is_valid_host_pattern(host: &str) -> bool {
    if host == "*" {
        return true;
    }
    let bare = host.strip_prefix("*.").unwrap_or(host);
    !bare.is_empty()
        && !bare.contains('*')
        && !bare.contains('/')
        && !bare.contains(' ')
        && bare
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '_'))
}

fn host_matches(pattern: &str, host: &str) -> bool {
    if pattern == "*" {
        return true;
    }
    if let Some(suffix) = pattern.strip_prefix("*.") {
        host == suffix || host.ends_with(&format!(".{suffix}"))
    } else {
        host == pattern
    }
}

fn is_loopback_host(host: &str) -> bool {
    if host == "localhost" {
        return true;
    }
    host.parse::<std::net::IpAddr>()
        .is_ok_and(|ip| ip.is_loopback())
}

fn is_private_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(ip) => {
            ip.is_loopback()
                || ip.is_private()
                || ip.is_link_local()
                || ip.is_unspecified()
                || ip.is_multicast()
                || ip.is_broadcast()
                || ip.octets()[0] == 0
                || ip.octets()[0] >= 240
                || (ip.octets()[0] == 100 && (ip.octets()[1] & 0xc0) == 64)
        }
        std::net::IpAddr::V6(ip) => {
            ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_unique_local()
                || ip.is_unicast_link_local()
                || ip.is_multicast()
                || ip
                    .to_ipv4_mapped()
                    .is_some_and(|v4| is_private_ip(v4.into()))
        }
    }
}

/// Allowlist helper used when resolving hosts for plugin `api.Http.fetch`.
pub fn dedupe_hosts(hosts: impl IntoIterator<Item = String>) -> HashSet<String> {
    hosts
        .into_iter()
        .map(|host| normalize_host(&host))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(permissions: Vec<&str>) -> PluginManifest {
        PluginManifest {
            name: "discogs-metadata".into(),
            version: "1.2.3".into(),
            description: "Fetch album metadata".into(),
            author: "sonarium".into(),
            license: Some("MIT".into()),
            entry: "dist/index.js".into(),
            sonarium: SonariumManifest {
                display_name: Some("Discogs Metadata".into()),
                category: PluginCategory::Metadata,
                icon: Some(PluginIcon::Link {
                    link: "https://example.com/icon.png".into(),
                }),
                permissions: permissions.into_iter().map(String::from).collect(),
            },
        }
    }

    #[test]
    fn parses_the_existing_package_json_shape() {
        let json = r#"{
            "name": "discogs-metadata",
            "version": "1.0.0",
            "description": "Fetch album and artist metadata from Discogs",
            "author": "sonarium",
            "license": "MIT",
            "main": "dist/index.js",
            "sonarium": {
                "displayName": "Discogs Metadata",
                "category": "metadata",
                "icon": { "type": "link", "link": "https://example.com/icon.png" },
                "permissions": ["network:api.discogs.com,*.cover.example", "storage"]
            }
        }"#;
        let parsed = PluginManifest::parse(json).unwrap();
        assert_eq!(parsed.display_name(), "Discogs Metadata");
        assert_eq!(parsed.sonarium.category, PluginCategory::Metadata);
        let permissions = parsed.permissions();
        assert!(
            permissions.network
                == NetworkScope::Hosts(vec!["api.discogs.com".into(), "*.cover.example".into()])
        );
        assert!(permissions.storage);
        assert!(!permissions.history);
        assert!(permissions.warnings.is_empty());
    }

    #[test]
    fn validates_names_versions_entries_and_icons() {
        let mut bad = manifest(vec!["none"]);
        bad.name = "Bad Name".into();
        assert!(matches!(bad.validate(), Err(ManifestError::InvalidName(_))));

        let mut bad = manifest(vec!["none"]);
        bad.version = "1.0".into();
        assert!(matches!(
            bad.validate(),
            Err(ManifestError::InvalidVersion(_))
        ));

        let mut bad = manifest(vec!["none"]);
        bad.entry = "../escape.js".into();
        assert!(matches!(
            bad.validate(),
            Err(ManifestError::InvalidEntry(_))
        ));

        let mut bad = manifest(vec!["none"]);
        bad.sonarium.icon = Some(PluginIcon::Link {
            link: "http://example.com/icon.png".into(),
        });
        assert!(matches!(bad.validate(), Err(ManifestError::InvalidIcon(_))));
    }

    #[test]
    fn empty_permissions_are_legacy_full_access_with_a_warning() {
        let permissions = PermissionSet::parse(&[]);
        assert!(permissions.legacy_full_access);
        assert_eq!(permissions.network, NetworkScope::Unrestricted);
        assert!(permissions.allows_resource(PluginResource::Shell));
        assert_eq!(permissions.warnings.len(), 1);
    }

    #[test]
    fn none_denies_resources_and_remote_network_but_keeps_loopback() {
        let permissions = PermissionSet::parse(&["none".into()]);
        assert!(!permissions.legacy_full_access);
        assert!(!permissions.allows_resource(PluginResource::Library));
        assert!(!permissions.allows_network_host("example.com"));
        assert!(permissions.allows_network_host("127.0.0.1"));
        assert!(permissions.allows_network_host("localhost"));
        assert!(permissions.allows_network_host("::1"));
    }

    #[test]
    fn scoped_network_checks_hosts_wildcards_ports_and_loopback() {
        let permissions = PermissionSet::parse(&[
            "network:api.example.com, *.cover.example".into(),
            "history:read".into(),
        ]);
        assert!(permissions.allows_network_host("api.example.com"));
        assert!(permissions.allows_network_host("API.EXAMPLE.COM."));
        assert!(permissions.allows_network_host("img.cover.example"));
        assert!(permissions.allows_network_host("cover.example"));
        assert!(!permissions.allows_network_host("evilapi.example.com"));
        assert!(!permissions.allows_network_host("example.com"));
        assert!(permissions.allows_network_host("127.0.0.1"));
        assert!(permissions.history);
        assert!(!permissions.library);
    }

    #[test]
    fn unknown_permissions_produce_warnings_and_do_not_grant() {
        let permissions = PermissionSet::parse(&["telepathy".into(), "network:bad host".into()]);
        assert!(!permissions.allows_network_host("example.com"));
        assert!(permissions.warnings.iter().any(|w| w.contains("telepathy")));
        assert!(permissions.warnings.iter().any(|w| w.contains("bad host")));
        assert!(permissions.network == NetworkScope::None);
    }

    #[test]
    fn authorize_host_rejects_private_dns_answers_and_missing_answers() {
        let permissions = PermissionSet::parse(&["network:api.example.com".into()]);
        let public: Vec<std::net::IpAddr> = vec!["8.8.8.8".parse().unwrap()];
        assert!(permissions
            .authorize_host("api.example.com", &public)
            .is_ok());
        assert!(permissions
            .authorize_host("api.example.com", &["10.0.0.5".parse().unwrap()])
            .is_err());
        assert!(permissions.authorize_host("api.example.com", &[]).is_err());
        assert!(permissions
            .authorize_host("other.example", &public)
            .is_err());
    }
}

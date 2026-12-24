use std::sync::OnceLock;
use url::Url;

/// Generated network host rules from the lists AdNauseam enables by default
/// (EasyList and EasyPrivacy). Regenerate with
/// `node scripts/update-adblock.mjs`; the file is committed so release builds
/// stay offline. Only `||host^` rules are compiled, not path or cosmetic
/// rules.
const BLOCKED_HOSTS_TEXT: &str = include_str!("adblock_hosts.txt");

/// Explicit ad and tracker hosts kept even when the upstream lists do not
/// carry them as host rules.
const EXTRA_BLOCKED_HOSTS: &[&str] = &[
    // Explicit ad/tracker hosts the upstream lists do not carry as host rules.
    "adservice.google.com",
    "ads-twitter.com",
    "analytics.twitter.com",
    // AI feature widgets from Stevo's AI Blocklist (network rules only).
    "widget.kapa.ai",
    "widget.molin.ai",
];

/// Provider and media hosts that a broad privacy list can otherwise catch.
/// Allow wins over block, and matching includes subdomains. Keep this narrow:
/// it exists so playback, artwork and lyrics providers keep working.
const ALLOWED_HOSTS: &[&str] = &[
    // youtube / video CDNs
    "youtube.com",
    "googlevideo.com",
    "ytimg.com",
    "ggpht.com",
    "youtubei.googleapis.com",
    // soundcloud
    "soundcloud.com",
    "sndcdn.com",
    // spotify
    "spotify.com",
    "scdn.co",
    "spotifycdn.com",
    // deezer
    "deezer.com",
    "dzcdn.net",
    // bandcamp
    "bandcamp.com",
    "bcbits.com",
    "bandcampusercontent.com",
    // metadata and lyrics providers
    "discogs.com",
    "musicbrainz.org",
    "coverartarchive.org",
    "archive.org",
    "listenbrainz.org",
    "last.fm",
    "audioscrobbler.com",
    "lastfm.freetls.fastly.net",
    "khinsider.com",
    "lrclib.net",
    "kugou.com",
    "y.qq.com",
    "qqmusic.qq.com",
    // registries, plugins and the app itself
    "github.com",
    "raw.githubusercontent.com",
    "git.cafe",
    "sonarium.app",
    "sonariumapp.github.io",
    "nuclear.app",
    "nuclearplayer.org",
];

fn blocked_hosts() -> &'static [&'static str] {
    static HOSTS: OnceLock<Vec<&'static str>> = OnceLock::new();
    HOSTS.get_or_init(|| {
        let mut hosts: Vec<&'static str> = BLOCKED_HOSTS_TEXT
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .collect();
        hosts.sort_unstable();
        hosts
    })
}

fn matches_host(host: &str, domain: &str) -> bool {
    host == domain
        || host
            .strip_suffix(domain)
            .is_some_and(|prefix| prefix.ends_with('.'))
}

/// Returns true when `url` points at a known ad or tracker host.
///
/// Matching is done against the parsed host and its parent domains, so
/// `ads.doubleclick.net` is blocked while a lookalike such as
/// `evil-doubleclick.net` is not. Allowed provider hosts win over the list.
pub fn is_blocked_host(url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();

    if EXTRA_BLOCKED_HOSTS
        .iter()
        .any(|blocked| matches_host(&host, blocked))
    {
        return true;
    }

    if ALLOWED_HOSTS
        .iter()
        .any(|allowed| matches_host(&host, allowed))
    {
        return false;
    }

    let hosts = blocked_hosts();
    let mut candidate = host.as_str();
    loop {
        if hosts.binary_search(&candidate).is_ok() {
            return true;
        }
        match candidate.split_once('.') {
            Some((_, rest)) if !rest.is_empty() => candidate = rest,
            _ => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(input: &str) -> Url {
        Url::parse(input).unwrap()
    }

    #[test]
    fn has_a_sorted_non_empty_list() {
        let hosts = blocked_hosts();
        assert!(hosts.len() > 1000);
        assert!(hosts.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn blocks_listed_hosts() {
        assert!(is_blocked_host(&url("https://doubleclick.net/pixel")));
        assert!(is_blocked_host(&url("https://www.googlesyndication.com/x")));
        assert!(is_blocked_host(&url(
            "https://sb.scorecardresearch.com/beacon"
        )));
    }

    #[test]
    fn blocks_subdomains() {
        assert!(is_blocked_host(&url("https://ads.doubleclick.net/pixel")));
        assert!(is_blocked_host(&url(
            "https://pagead2.googlesyndication.com/x"
        )));
    }

    #[test]
    fn does_not_match_lookalike_suffixes() {
        assert!(!is_blocked_host(&url("https://evil-doubleclick.net/x")));
        assert!(!is_blocked_host(&url("https://notdoubleclick.net/x")));
        assert!(!is_blocked_host(&url(
            "https://doubleclick.net.evil.example/x"
        )));
    }

    #[test]
    fn allows_provider_and_media_hosts() {
        for host in [
            "https://soundcloud.com/track",
            "https://api-v2.soundcloud.com/track",
            "https://i1.sndcdn.com/artwork.jpg",
            "https://googlevideo.com/videoplayback",
            "https://i.ytimg.com/vi/x/hq.jpg",
            "https://api.deezer.com/track",
            "https://e-cdns-images.dzcdn.net/cover.jpg",
            "https://ws.audioscrobbler.com/2.0/",
            "https://coverartarchive.org/release/x",
            "https://raw.githubusercontent.com/NuclearPlayer/x/master/icon.png",
        ] {
            assert!(!is_blocked_host(&url(host)), "{host} should be allowed");
        }
    }

    #[test]
    fn allowed_subdomains_do_not_leak_ad_hosts() {
        // Allowing `google.com` would unblock adservice.google.com, so it is
        // deliberately not in the allowlist.
        assert!(is_blocked_host(&url("https://adservice.google.com/x")));
        assert!(is_blocked_host(&url(
            "https://pagead2.googlesyndication.com/x"
        )));
    }

    #[test]
    fn allows_unrelated_hosts() {
        assert!(!is_blocked_host(&url("https://example.com/audio.mp3")));
        assert!(!is_blocked_host(&url("https://www.google.com/search")));
    }

    #[test]
    fn is_case_insensitive_and_ignores_trailing_dot() {
        assert!(is_blocked_host(&url("https://ADS.DoubleClick.NET/x")));
        assert!(is_blocked_host(&url("https://doubleclick.net./x")));
    }
}

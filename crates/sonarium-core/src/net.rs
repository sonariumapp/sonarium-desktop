pub async fn bind_first_available_port(
    host: &str,
    port_start: u16,
    port_end: u16,
) -> Result<tokio::net::TcpListener, String> {
    let mut last_error = String::new();
    for port in port_start..=port_end {
        match tokio::net::TcpListener::bind(format!("{host}:{port}")).await {
            Ok(listener) => return Ok(listener),
            Err(err) => {
                log::debug!("Port {port} unavailable: {err}");
                last_error = format!("{err}");
            }
        }
    }
    Err(format!(
        "No available port in range {port_start}-{port_end}: {last_error}"
    ))
}

pub fn local_lan_ip() -> Option<std::net::IpAddr> {
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    // RFC 5737 TEST-NET-1: triggers a routing table lookup without contacting any real host so we can get the local IP
    socket.connect("192.0.2.1:80").ok()?;
    socket.local_addr().ok().map(|addr| addr.ip())
}

/// Cleartext HTTP is only allowed for the local stream proxy and loopback
/// development. Android's network-security-config covers the WebView/Java
/// stack, not raw reqwest sockets, so the Rust layer enforces it too.
pub fn is_allowed_cleartext_host(host: Option<&str>) -> bool {
    let Some(host) = host else {
        return false;
    };
    let host = host.trim().trim_end_matches('.');
    let bare = host
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .unwrap_or(host);
    bare.eq_ignore_ascii_case("localhost") || matches!(bare, "127.0.0.1" | "::1")
}

fn is_private_ipv4(ip: std::net::Ipv4Addr) -> bool {
    let octets = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_multicast()
        || ip.is_broadcast()
        // "This network" / reserved class E (0.0.0.0/8, 240.0.0.0/4).
        || octets[0] == 0
        || octets[0] >= 240
        // Documentation ranges (192.0.2.0/24, 198.51.100.0/24, 203.0.113.0/24).
        || (octets[0] == 192 && octets[1] == 0 && octets[2] == 2)
        || (octets[0] == 198 && octets[1] == 51 && octets[2] == 100)
        || (octets[0] == 203 && octets[1] == 0 && octets[2] == 113)
        // Carrier-grade NAT (100.64.0.0/10).
        || (octets[0] == 100 && (octets[1] & 0xc0) == 64)
        // Benchmarking (198.18.0.0/15).
        || (octets[0] == 198 && (octets[1] == 18 || octets[1] == 19))
        // IETF protocol assignments (192.0.0.0/24).
        || (octets[0] == 192 && octets[1] == 0 && octets[2] == 0)
}

fn embedded_ipv4(high: u16, low: u16) -> std::net::Ipv4Addr {
    std::net::Ipv4Addr::new((high >> 8) as u8, high as u8, (low >> 8) as u8, low as u8)
}

fn is_private_ipv6(ip: std::net::Ipv6Addr) -> bool {
    let segments = ip.segments();
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_unique_local()
        || ip.is_unicast_link_local()
        || ip.is_multicast()
        // Deprecated site-local fec0::/10.
        || (segments[0] & 0xffc0) == 0xfec0
        // IPv4-mapped ::ffff:0:0/96 and IPv4-compatible ::/96.
        || ip.to_ipv4_mapped().is_some_and(is_private_ipv4)
        || (segments[0..6] == [0, 0, 0, 0, 0, 0]
            && is_private_ipv4(embedded_ipv4(segments[6], segments[7])))
        // NAT64 well-known and local-use prefixes (64:ff9b::/96, 64:ff9b:1::/48).
        || ((segments[0] == 0x0064 && segments[1] == 0xff9b)
            && ((segments[2..6] == [0, 0, 0, 0]
                && is_private_ipv4(embedded_ipv4(segments[6], segments[7])))
                || (segments[2] == 1 && segments[3] == 0 && segments[4] == 0 && segments[5] == 0)))
        // 6to4 2002::/16 embeds the IPv4 destination in segments 1 and 2.
        || (segments[0] == 0x2002
            && is_private_ipv4(embedded_ipv4(segments[1], segments[2])))
        // Teredo 2001:0::/32 embeds server and obfuscated client IPv4 addresses.
        || (segments[0] == 0x2001
            && segments[1] == 0
            && (is_private_ipv4(embedded_ipv4(segments[2], segments[3]))
                || is_private_ipv4(embedded_ipv4(
                    !segments[6],
                    !segments[7],
                ))))
        // IPv6 documentation prefix 2001:db8::/32.
        || (segments[0] == 0x2001 && segments[1] == 0x0db8)
}

fn is_private_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(ip) => is_private_ipv4(ip),
        std::net::IpAddr::V6(ip) => is_private_ipv6(ip),
    }
}

pub fn is_private_target(host: &str) -> bool {
    let host = host.trim().trim_end_matches('.');
    let bare = host
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .unwrap_or(host);
    if bare.eq_ignore_ascii_case("localhost") {
        return true;
    }
    match bare.parse::<std::net::IpAddr>() {
        Ok(ip) => is_private_ip(ip),
        Err(_) => false,
    }
}

/// Validate an outbound URL before a native request is made. Loopback is
/// optionally allowed for the local stream proxy and MPD artwork; private LAN
/// ranges, link-local addresses, cleartext remote hosts and non-http schemes
/// are always rejected.
pub fn validate_http_url(url: &reqwest::Url, allow_loopback: bool) -> Result<(), String> {
    match url.scheme() {
        "http" | "https" => {}
        scheme => return Err(format!("Blocked URL scheme: {scheme}")),
    }
    let Some(host) = url.host_str() else {
        return Err("URL is missing a host".to_string());
    };
    if url.scheme() == "http" && !is_allowed_cleartext_host(Some(host)) {
        return Err(format!("Blocked cleartext HTTP outside loopback: {host}"));
    }
    if is_private_target(host) && !(allow_loopback && is_allowed_cleartext_host(Some(host))) {
        return Err("Blocked private network target".to_string());
    }
    Ok(())
}

fn filter_resolved_addresses(
    host: &str,
    addrs: Vec<std::net::SocketAddr>,
) -> Result<Vec<std::net::SocketAddr>, String> {
    if addrs.is_empty() {
        return Err("DNS lookup returned no addresses".to_string());
    }
    let is_localhost = host
        .trim()
        .trim_end_matches('.')
        .eq_ignore_ascii_case("localhost");
    if is_localhost {
        if addrs.iter().all(|addr| addr.ip().is_loopback()) {
            return Ok(addrs);
        }
        return Err("blocked DNS resolution to a non-loopback address".to_string());
    }
    // Reject a hostname if any answer is private, not just the first one:
    // a DNS-rebinding responder can mix a public and a private address.
    if addrs.iter().any(|addr| is_private_ip(addr.ip())) {
        return Err("blocked DNS resolution to a private network target".to_string());
    }
    Ok(addrs)
}

struct FilteredDnsResolver;

impl reqwest::dns::Resolve for FilteredDnsResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            let addrs: Vec<std::net::SocketAddr> = tokio::net::lookup_host((host.as_str(), 0))
                .await
                .map_err(|err| -> Box<dyn std::error::Error + Send + Sync> { Box::new(err) })?
                .collect();
            let filtered = filter_resolved_addresses(&host, addrs).map_err(
                |message| -> Box<dyn std::error::Error + Send + Sync> {
                    Box::new(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        message,
                    ))
                },
            )?;
            Ok(Box::new(filtered.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

fn validate_redirect_target(url: &reqwest::Url) -> Result<(), String> {
    match url.scheme() {
        "http" | "https" => {}
        scheme => return Err(format!("blocked redirect scheme: {scheme}")),
    }
    if url.host_str().is_some_and(is_private_target) {
        return Err("blocked redirect to private network target".to_string());
    }
    crate::offline::check_url(url)?;
    if url.scheme() == "http" && !is_allowed_cleartext_host(url.host_str()) {
        return Err("blocked cleartext redirect outside loopback".to_string());
    }
    if crate::adblock::is_blocked_host(url) {
        return Err("blocked redirect by built-in adblocker".to_string());
    }
    Ok(())
}

fn validate_redirect_chain(previous: &[reqwest::Url], target: &reqwest::Url) -> Result<(), String> {
    if previous.len() >= 10 {
        return Err("too many redirects".to_string());
    }
    validate_redirect_target(target)
}

pub fn http_client_builder() -> reqwest::ClientBuilder {
    // The rustls aws-lc-rs provider with prefer-post-quantum offers
    // X25519MLKEM768 first, then classic X25519/P-256/P-384. Android's
    // WebView negotiates the same hybrid group on current Chromium.
    static TLS_CONFIG: std::sync::OnceLock<rustls::ClientConfig> = std::sync::OnceLock::new();
    let tls = TLS_CONFIG
        .get_or_init(|| {
            let mut root_store = rustls::RootCertStore::empty();
            root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
            let mut cfg = rustls::ClientConfig::builder_with_provider(std::sync::Arc::new(
                rustls::crypto::aws_lc_rs::default_provider(),
            ))
            .with_safe_default_protocol_versions()
            .expect("valid TLS protocol versions")
            .with_root_certificates(root_store)
            .with_no_client_auth();
            cfg.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
            cfg
        })
        .clone();
    reqwest::Client::builder()
        .tls_backend_preconfigured(tls)
        .dns_resolver(FilteredDnsResolver)
        .redirect(reqwest::redirect::Policy::custom(
            |attempt| match validate_redirect_chain(attempt.previous(), attempt.url()) {
                Ok(()) => attempt.follow(),
                Err(message) => {
                    attempt.error(std::io::Error::new(std::io::ErrorKind::Other, message))
                }
            },
        ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{IpAddr, SocketAddr};

    fn addr(ip: &str, port: u16) -> SocketAddr {
        SocketAddr::new(ip.parse::<IpAddr>().unwrap(), port)
    }

    #[test]
    fn allows_cleartext_only_for_normalized_loopback_hosts() {
        assert!(is_allowed_cleartext_host(Some("127.0.0.1")));
        assert!(is_allowed_cleartext_host(Some("localhost")));
        assert!(is_allowed_cleartext_host(Some("LOCALHOST.")));
        assert!(is_allowed_cleartext_host(Some("::1")));
        assert!(is_allowed_cleartext_host(Some("[::1]")));
        assert!(!is_allowed_cleartext_host(Some("example.com")));
        assert!(!is_allowed_cleartext_host(Some("localhost.example")));
    }

    #[test]
    fn blocks_private_targets_including_ipv6_and_mapped_forms() {
        for host in [
            "localhost",
            "localhost.",
            "LOCALHOST",
            "127.0.0.1",
            "10.0.0.1",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.1.1",
            "100.64.0.1",
            "198.18.0.1",
            "0.0.0.0",
            "224.0.0.1",
            "255.255.255.255",
            "::1",
            "[::1]",
            "::",
            "fc00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
            "::ffff:192.168.1.1",
        ] {
            assert!(is_private_target(host), "{host} should be blocked");
        }
        assert!(!is_private_target("8.8.8.8"));
        assert!(!is_private_target("example.com"));

        // Tunnels and IPv6 forms that embed a private IPv4 destination.
        for host in [
            "0.1.2.3",
            "240.0.0.1",
            "::ffff:7f00:1",
            "::ffff:c0a8:0101",
            "::7f00:1",
            "64:ff9b::7f00:1",
            "64:ff9b:1::a00:1",
            "2002:7f00:1::",
            "2002:c0a8:0101::",
            "2001:0:4136:e378:8000:63bf:80ff:fffe",
            "fec0::1",
        ] {
            assert!(is_private_target(host), "{host} should be blocked");
        }
        assert!(!is_private_target("2606:4700:4700::1111"));
        assert!(!is_private_target("2002:0808:0808::"));
    }

    #[test]
    fn validates_outbound_http_urls() {
        let url = |value: &str| reqwest::Url::parse(value).unwrap();

        assert!(validate_http_url(&url("https://example.com/x"), true).is_ok());
        assert!(validate_http_url(&url("http://127.0.0.1:9100/local/a.mp3"), true).is_ok());
        assert!(validate_http_url(&url("http://localhost:6600/status"), true).is_ok());
        assert!(validate_http_url(&url("http://[::1]:9100/local/a.mp3"), true).is_ok());

        assert!(validate_http_url(&url("http://example.com/x"), true).is_err());
        assert!(validate_http_url(&url("https://192.168.1.1/x"), true).is_err());
        assert!(validate_http_url(&url("https://[::1]/x"), false).is_err());
        assert!(validate_http_url(&url("https://[::1]/x"), true).is_ok());
        assert!(validate_http_url(&url("https://[::1]/x"), false).is_err());
        assert!(validate_http_url(&url("http://localhost/x"), true).is_ok());
        assert!(validate_http_url(&url("http://localhost/x"), false).is_err());
        assert!(validate_http_url(&url("file:///etc/passwd"), true).is_err());
        assert!(validate_http_url(&url("ftp://example.com/x"), true).is_err());

        // Numeric IPv4 spellings canonicalize to 127.0.0.1. That is only ever
        // accepted when loopback is explicitly allowed; other local-looking
        // aliases (0.0.0.0, 127.10.x, mapped loopback) stay blocked.
        for target in [
            "https://2130706433/",
            "https://0x7f000001/",
            "https://0177.0.0.1/",
            "https://127.1/",
            "https://user@127.0.0.1/",
        ] {
            assert!(
                validate_http_url(&url(target), true).is_ok(),
                "{target} should canonicalize to allowed loopback"
            );
            assert!(
                validate_http_url(&url(target), false).is_err(),
                "{target} must be rejected without loopback"
            );
        }
        for target in [
            "https://0.0.0.0/",
            "https://127.10.0.2/",
            "https://[::ffff:127.0.0.1]/",
            "https://[::ffff:7f00:1]/",
        ] {
            assert!(
                validate_http_url(&url(target), true).is_err(),
                "{target} must not be accepted as loopback"
            );
        }
        for target in [
            "https://[::ffff:192.168.1.1]/",
            "https://[::ffff:c0a8:0101]/",
            "https://[64:ff9b::192.168.1.1]/",
            "https://[2002:7f00:1::]/",
            "https://[fec0::1]/",
            "http://192.168.1.1/",
            "http://10.0.0.1/",
        ] {
            assert!(
                validate_http_url(&url(target), true).is_err(),
                "{target} must be rejected"
            );
        }
        assert!(validate_http_url(&url("https://8.8.8.8/"), true).is_ok());
        assert!(validate_http_url(&url("https://[2606:4700:4700::1111]/"), true).is_ok());
    }

    #[test]
    fn filters_dns_answers_before_connecting() {
        let public_a = addr("8.8.8.8", 443);
        let public_aaaa = addr("2606:4700:4700::1111", 443);
        let loopback = addr("127.0.0.1", 443);
        let mapped = addr("::ffff:127.0.0.1", 443);
        let private = addr("10.0.0.5", 443);

        assert_eq!(
            filter_resolved_addresses("example.com", vec![public_a, public_aaaa]).unwrap(),
            vec![public_a, public_aaaa]
        );
        // DNS rebinding: one private answer is enough to reject the hostname.
        for answers in [
            vec![private],
            vec![public_a, private],
            vec![loopback],
            vec![mapped],
        ] {
            let error = filter_resolved_addresses("rebind.example", answers).unwrap_err();
            assert!(error.contains("private network"), "{error}");
        }
        assert!(filter_resolved_addresses("localhost", vec![loopback]).is_ok());
        let error = filter_resolved_addresses("localhost", vec![loopback, private]).unwrap_err();
        assert!(error.contains("non-loopback"), "{error}");
        let error = filter_resolved_addresses("example.com", vec![]).unwrap_err();
        assert!(error.contains("no addresses"), "{error}");
    }

    #[test]
    fn validates_redirect_targets() {
        let url = |value: &str| reqwest::Url::parse(value).unwrap();
        let _guard = crate::offline::OFFLINE_TEST_LOCK.lock().unwrap();
        crate::offline::set_strict_offline_enabled(false);
        crate::offline::set_online(true);

        assert!(validate_redirect_target(&url("https://example.com/next")).is_ok());
        assert!(validate_redirect_target(&url("https://8.8.8.8/next")).is_ok());
        for target in [
            "https://127.0.0.1/next",
            "https://192.168.1.1/next",
            "https://[::ffff:127.0.0.1]/next",
            "http://127.0.0.1/next",
            "http://192.168.1.1/next",
            "file:///etc/passwd",
            "ftp://example.com/file",
            "http://example.com/next",
            "https://adservice.google.com/next",
        ] {
            assert!(
                validate_redirect_target(&url(target)).is_err(),
                "redirect to {target} must be rejected"
            );
        }
    }

    async fn serve_redirect_to(location: &str) -> u16 {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let response = format!(
            "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        tokio::spawn(async move {
            if let Ok((mut socket, _)) = listener.accept().await {
                let mut buffer = [0u8; 2048];
                let _ = socket.read(&mut buffer).await;
                let _ = socket.write_all(response.as_bytes()).await;
            }
        });
        port
    }

    async fn redirect_result(location: &str) -> Result<reqwest::StatusCode, String> {
        let port = serve_redirect_to(location).await;
        let client = http_client_builder().build().unwrap();
        match client
            .get(format!("http://127.0.0.1:{port}/start"))
            .send()
            .await
        {
            Ok(response) => Ok(response.status()),
            Err(error) => {
                let mut messages = vec![error.to_string()];
                let mut source = std::error::Error::source(&error);
                while let Some(err) = source {
                    messages.push(err.to_string());
                    source = err.source();
                }
                Err(messages.join(": "))
            }
        }
    }

    #[tokio::test]
    async fn http_client_rejects_unsafe_redirects() {
        let _guard = crate::offline::OFFLINE_TEST_LOCK.lock().unwrap();
        crate::offline::set_strict_offline_enabled(false);
        crate::offline::set_online(true);

        for target in [
            "http://127.0.0.1/next",
            "https://192.168.1.1/next",
            "https://[::ffff:127.0.0.1]/next",
        ] {
            let error = redirect_result(target)
                .await
                .expect_err("private redirect must be rejected");
            assert!(
                error.contains("blocked redirect to private network target"),
                "{target}: {error}"
            );
        }

        // reqwest does not invoke the custom policy for non-HTTP schemes, but
        // it also must not follow the redirect: returning the 302 untouched or
        // an explicit scheme error are both safe.
        match redirect_result("file:///etc/passwd").await {
            Ok(status) => assert_eq!(status, reqwest::StatusCode::FOUND),
            Err(error) => assert!(error.contains("blocked redirect scheme"), "{error}"),
        }

        let error = redirect_result("http://example.com/next")
            .await
            .expect_err("cleartext redirect must be rejected");
        assert!(error.contains("blocked cleartext redirect"), "{error}");

        let error = redirect_result("https://adservice.google.com/next")
            .await
            .expect_err("adblock redirect must be rejected");
        assert!(error.contains("built-in adblocker"), "{error}");
    }

    #[test]
    fn caps_the_redirect_chain_length() {
        let url = |value: &str| reqwest::Url::parse(value).unwrap();
        let _guard = crate::offline::OFFLINE_TEST_LOCK.lock().unwrap();
        crate::offline::set_strict_offline_enabled(false);
        crate::offline::set_online(true);

        let public_target = url("https://example.com/next");
        let nine = vec![url("https://example.com/0"); 9];
        assert!(validate_redirect_chain(&nine, &public_target).is_ok());

        let ten = vec![url("https://example.com/0"); 10];
        let error = validate_redirect_chain(&ten, &public_target).unwrap_err();
        assert_eq!(error, "too many redirects");
    }
}

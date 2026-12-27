//! Shared origin constants and trust checks used when validating browser
//! requests and post-auth redirects.
//!
//! One allowlist lives here so the API's credentialed CORS policy, OAuth and
//! logout redirect targets, and `WebAuthn` origin checks cannot drift apart.

/// Production frontend origins.
pub const PRODUCTION_ORIGINS: &[&str] = &["https://cadiotheka.com", "https://www.cadiotheka.com"];

/// Staging frontend origin.
///
/// Preview deployments of `feat/staging-api` and later point at the staging API,
/// which must therefore accept credentialed requests, post-auth redirects, and
/// `WebAuthn` assertions from this origin.
pub const STAGING_ORIGIN: &str = "https://staging.cadiotheka.com";

/// Origins of the Xodium site that embeds the app.
pub const EMBED_ORIGINS: &[&str] = &["https://xodium.org", "https://www.xodium.org"];

/// Cloudflare Pages project hostname whose branch previews may call the API.
///
/// A preview is served from a subdomain such as
/// `https://dev.cadiotheka.pages.dev`, and the project root serves the Pages
/// default domain.
pub const PAGES_PREVIEW_HOST: &str = "cadiotheka.pages.dev";

/// Hosts allowed for non-HTTPS development origins, on any port.
///
/// Trunk serves the frontend on a configurable port, so the port cannot be part
/// of the allow list.
pub const ALLOWED_LOCALHOST_HOSTS: &[&str] = &["localhost", "127.0.0.1"];

/// Returns whether `origin` may read credentialed responses and receive
/// post-auth redirects.
///
/// `allow_local_dev` must only be set when the request itself arrived over plain
/// HTTP, so a local page cannot reach a production deployment.
#[must_use]
pub fn is_trusted_origin(origin: &str, allow_local_dev: bool) -> bool {
    PRODUCTION_ORIGINS.contains(&origin)
        || EMBED_ORIGINS.contains(&origin)
        || origin == STAGING_ORIGIN
        || is_pages_preview_origin(origin)
        || (allow_local_dev && is_local_dev_origin(origin))
}

/// Returns whether `origin` is a plain-HTTP local development origin.
///
/// Development serves the frontend on an arbitrary port, so any numeric port is
/// accepted. Localhost and private IPv4 hosts are covered so a phone or another
/// machine on the LAN can use the Trunk dev server; HTTPS origins are not
/// treated as development because the deployed API is HTTPS.
#[must_use]
pub fn is_local_dev_origin(origin: &str) -> bool {
    let Some(rest) = origin.strip_prefix("http://") else {
        return false;
    };
    let (host, port) = match rest.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (rest, None),
    };
    is_local_dev_host(host)
        && port
            .is_none_or(|port| !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Returns whether `host` is localhost or a private IPv4 address.
fn is_local_dev_host(host: &str) -> bool {
    ALLOWED_LOCALHOST_HOSTS.contains(&host) || is_private_ipv4(host)
}

/// Returns whether `host` is a private or loopback IPv4 address.
fn is_private_ipv4(host: &str) -> bool {
    host.parse::<std::net::Ipv4Addr>()
        .is_ok_and(|addr| addr.is_private() || addr.is_loopback())
}

/// Returns the relying-party host for a Pages preview origin.
///
/// Pages serves previews from subdomains such as `dev.cadiotheka.pages.dev`;
/// `cadiotheka.pages.dev` is the registrable domain a browser accepts as the
/// WebAuthn RP ID for those previews.
#[must_use]
pub fn pages_preview_host(origin: &str) -> Option<&'static str> {
    let host = origin.strip_prefix("https://")?;
    if !host
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.'))
    {
        return None;
    }
    let is_project_host = host == PAGES_PREVIEW_HOST;
    let is_preview = host
        .strip_suffix(PAGES_PREVIEW_HOST)
        .is_some_and(|prefix| prefix.len() > 1 && prefix.ends_with('.'));
    (is_project_host || is_preview).then_some(PAGES_PREVIEW_HOST)
}

/// Returns whether `origin` is the Pages project host or one of its preview
/// subdomains.
fn is_pages_preview_origin(origin: &str) -> bool {
    pages_preview_host(origin).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn production_and_embedding_origins_are_trusted() {
        for origin in [
            "https://cadiotheka.com",
            "https://www.cadiotheka.com",
            "https://xodium.org",
            "https://www.xodium.org",
        ] {
            assert!(is_trusted_origin(origin, false), "{origin}");
        }
    }

    #[test]
    fn staging_origin_is_trusted() {
        assert!(is_trusted_origin(STAGING_ORIGIN, false));
        assert!(!is_trusted_origin(
            "https://evil.staging.cadiotheka.com",
            false
        ));
    }

    #[test]
    fn pages_previews_are_trusted() {
        for origin in [
            "https://cadiotheka.pages.dev",
            "https://dev.cadiotheka.pages.dev",
            "https://a1b2c3.cadiotheka.pages.dev",
        ] {
            assert!(is_trusted_origin(origin, false), "{origin}");
            assert_eq!(pages_preview_host(origin), Some(PAGES_PREVIEW_HOST));
        }
    }

    #[test]
    fn pages_lookalikes_and_ports_are_rejected() {
        for origin in [
            "https://evilcadiotheka.pages.dev",
            "https://cadiotheka.pages.dev.evil.com",
            "https://.cadiotheka.pages.dev",
            "https://cadiotheka.pages.dev:8443",
            "http://cadiotheka.pages.dev",
        ] {
            assert!(!is_trusted_origin(origin, false), "{origin}");
        }
    }

    #[test]
    fn localhost_is_trusted_only_for_http_dev() {
        for origin in [
            "http://localhost",
            "http://localhost:8080",
            "http://127.0.0.1:5173",
            "http://192.168.1.10:8080",
            "http://10.0.0.5:3000",
            "http://172.16.0.1",
        ] {
            assert!(is_local_dev_origin(origin), "{origin}");
            assert!(is_trusted_origin(origin, true), "{origin}");
            assert!(!is_trusted_origin(origin, false), "{origin}");
        }
        for origin in [
            "https://localhost:8080",
            "http://localhost:abc",
            "http://localhost:8080/path",
            "http://localhost.evil.com",
            "http://[::1]:8080",
            "http://8.8.8.8",
            "http://172.32.0.1",
            "http://192.169.1.1",
        ] {
            assert!(!is_local_dev_origin(origin), "{origin}");
            assert!(!is_trusted_origin(origin, true), "{origin}");
        }
    }

    #[test]
    fn unknown_origins_and_malformed_values_are_rejected() {
        for origin in [
            "https://evil.example",
            "https://cadiotheka.com.evil.example",
            "https://cadiotheka.com:8443",
            "https://cadiotheka.com/path",
            "cadiotheka.com",
            "null",
            "*",
        ] {
            assert!(!is_trusted_origin(origin, false), "{origin}");
        }
    }
}

//! One restricted HTTP boundary. No redirects, ambient proxies, cookies or body logs.
use serde_json::Value;
use std::{sync::OnceLock, time::Duration};
use url::Url;

pub const PUBLIC: &str = "https://public.api.bsky.app";
pub const ISSUER: &str = "https://bsky.social";

/// Only fixed, local error text may reach logs or the display.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Error(pub &'static str);
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;
pub const INVALID: Error = Error("Bluesky sent an unexpected response.");
pub const SIGN_IN: Error = Error("Sign in to do that.");
pub const EXPIRED: Error = Error("Session expired. Sign in again.");
pub const NETWORK: Error = Error("Can’t reach Bluesky. Check your connection.");
pub const STORAGE: Error = Error("Couldn’t save to this device.");
pub const CONFLICT: Error = Error("This changed on another device. Refresh and try again.");

pub struct Request<'a> {
    pub url: &'a str,
    pub headers: Vec<(&'static str, String)>,
    pub payload: Option<(&'static str, &'a [u8])>,
    pub limit: usize,
}
impl<'a> Request<'a> {
    pub fn get(url: &'a str, limit: usize) -> Self {
        Self {
            url,
            headers: vec![],
            payload: None,
            limit,
        }
    }
    pub fn post(url: &'a str, mime: &'static str, bytes: &'a [u8]) -> Self {
        Self {
            url,
            headers: vec![],
            payload: Some((mime, bytes)),
            limit: 256 << 10,
        }
    }
    pub fn header(mut self, key: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((key, value.into()));
        self
    }
    pub fn method(&self) -> &'static str {
        if self.payload.is_some() {
            "POST"
        } else {
            "GET"
        }
    }
}
pub struct Reply {
    pub status: u16,
    pub nonce: Option<String>,
    pub body: Vec<u8>,
}
impl Reply {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
    pub fn fault(&self) -> String {
        serde_json::from_slice::<Value>(&self.body)
            .ok()
            .and_then(|v| v["error"].as_str().map(str::to_owned))
            .unwrap_or_default()
    }
    pub fn json(&self) -> Result<Value> {
        if !self.ok() {
            return Err(match (self.status, self.fault().as_str()) {
                (429, _) => Error("Rate limit reached. Try again shortly."),
                (_, "InvalidSwap") => CONFLICT,
                (_, "AccountTakedown" | "AccountDeactivated") => {
                    Error("This account isn’t available.")
                }
                (_, "AccountFactorTokenRequired") => crate::auth::FACTOR,
                (_, "InvalidToken" | "ExpiredToken" | "invalid_grant") => EXPIRED,
                (_, "AuthRequired") => SIGN_IN,
                (401, _) => Error("Bluesky couldn’t verify this sign-in."),
                (403, _) => Error("Bluesky didn’t allow this request."),
                (404, _) => Error("This item is no longer available."),
                (413, _) => Error("Choose a smaller photo."),
                (400, _) => Error("Bluesky couldn’t accept this. Check the details."),
                (500..=599, _) => Error("Bluesky is temporarily unavailable."),
                _ => INVALID,
            });
        }
        if self.body.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&self.body).map_err(|_| INVALID)
    }
}
pub trait Transport: Send + Sync {
    fn send(&self, r: Request<'_>) -> Result<Reply>;
    fn read(&self, url: &str) -> Result<Value> {
        self.send(Request::get(url, 256 << 10))?.json()
    }
}

pub fn form(fields: &[(&str, &str)]) -> String {
    url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(fields.iter().copied())
        .finish()
}

#[derive(Default, Clone, Copy)]
pub struct Https;
fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        // The SDK and the static musl application share ring's CPU support.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        ureq::Agent::config_builder()
            .user_agent(concat!(
                "VioletSky/",
                env!("CARGO_PKG_VERSION"),
                " (VioletOS)"
            ))
            .https_only(true)
            .http_status_as_error(false)
            .proxy(None)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .max_response_header_size(64 << 10)
            .max_idle_connections(5)
            .max_idle_connections_per_host(2)
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_global(Some(Duration::from_secs(25)))
            .timeout_per_read(Some(Duration::from_secs(12)))
            .build()
            .into()
    })
}
pub fn checked_url(url: &str) -> Result<Url> {
    if url.len() > 8192 || url.chars().any(char::is_control) {
        return Err(INVALID);
    }
    let u = Url::parse(url).map_err(|_| INVALID)?;
    if u.scheme() != "https"
        || !u.username().is_empty()
        || u.password().is_some()
        || u.port().is_some()
        || u.fragment().is_some()
        || u.domain().is_none()
    {
        return Err(INVALID);
    }
    Ok(u)
}
pub fn pds(origin: &str) -> bool {
    checked_url(origin).is_ok_and(|u| {
        u.path() == "/"
            && u.query().is_none()
            && u.origin().ascii_serialization() == origin
            && u.domain()
                .is_some_and(|d| d.ends_with(".host.bsky.network"))
    })
}
pub fn media_url(url: &str) -> bool {
    checked_url(url).is_ok_and(|u| {
        matches!(
            u.domain(),
            Some("cdn.bsky.app" | "video.bsky.app" | "av-cdn.bsky.app" | "cdn.bsky.social")
        )
    })
}

impl Transport for Https {
    fn send(&self, r: Request<'_>) -> Result<Reply> {
        let parsed = checked_url(r.url)?;
        if !(matches!(
            parsed.domain(),
            Some("bsky.social" | "public.api.bsky.app" | "plc.directory")
        ) || pds(&parsed.origin().ascii_serialization())
            || media_url(r.url))
        {
            return Err(INVALID);
        }
        if r.headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case("authorization"))
            && !pds(&parsed.origin().ascii_serialization())
            && parsed.domain() != Some("bsky.social")
        {
            return Err(INVALID);
        }
        let mut response = if let Some((mime, bytes)) = r.payload {
            let mut request = agent().post(r.url).header("Content-Type", mime);
            for (k, v) in r.headers {
                request = request.header(k, v)
            }
            request.send(bytes)
        } else {
            let mut request = agent().get(r.url);
            for (k, v) in r.headers {
                request = request.header(k, v)
            }
            request.call()
        }
        .map_err(|_| NETWORK)?;
        let status = response.status().as_u16();
        let nonce = response
            .headers()
            .get("DPoP-Nonce")
            .and_then(|v| v.to_str().ok())
            .filter(|s| !s.is_empty() && s.len() <= 1024)
            .map(str::to_owned);
        let body = response
            .body_mut()
            .with_config()
            .limit(r.limit as u64)
            .read_to_vec()
            .map_err(|_| Error("The download was interrupted or too large."))?;
        Ok(Reply {
            status,
            nonce,
            body,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn origins_are_exact() {
        assert!(pds("https://example.us-west.host.bsky.network"));
        for host in [
            "https://foo.host.bsky.network.bad",
            "http://foo.host.bsky.network",
            "https://u@foo.host.bsky.network",
            "https://foo.host.bsky.network/i",
            "https://bsky.network",
            "https://foo.host.bsky.network:8080",
        ] {
            assert!(!pds(host))
        }
        assert!(media_url("https://cdn.bsky.app/img/a.jpg"));
        assert!(!media_url("https://cdn.bsky.app@example.net/a"));
        assert!(!media_url("https://127.0.0.1/clip"));
    }
    #[test]
    fn errors_cannot_echo_private_text() {
        let r = Reply {
            status: 401,
            body: br#"{"error":"private","message":"private"}"#.to_vec(),
            nonce: None,
        };
        assert!(!r.json().unwrap_err().0.contains("private"));
    }
}

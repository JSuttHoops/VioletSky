//! Account and session handling for Bluesky-hosted accounts. No account password
//! is persisted. Credential-bearing requests only go to a verified resource server.
use crate::{epoch, http::*};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

pub mod browser;
mod oauth;
mod proof;
pub use oauth::Pending;
use proof::Proof;
pub const BAD_ACCOUNT: Error = Error("Use a handle hosted on Bluesky.");
const CHECK: Error = Error("Couldn’t verify this Bluesky account.");
pub const FACTOR: Error = Error("Enter the code Bluesky emailed you.");
pub const CANCELLED: Error = Error("Sign-in cancelled.");
pub const TIMEOUT: Error = Error("Sign-in timed out. Try again.");

pub fn handle(text: &str) -> Result<String> {
    let s = text.trim().trim_start_matches('@').to_ascii_lowercase();
    if s.is_empty() || s.len() > 253 || s.parse::<std::net::IpAddr>().is_ok() {
        return Err(BAD_ACCOUNT);
    }
    let s = if s.contains('.') {
        s
    } else {
        format!("{s}.bsky.social")
    };
    if s.len() > 253
        || s.split('.').any(|p| {
            p.is_empty()
                || p.len() > 63
                || p.starts_with('-')
                || p.ends_with('-')
                || !p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        || !s
            .rsplit('.')
            .next()
            .unwrap()
            .starts_with(|c: char| c.is_ascii_alphabetic())
    {
        return Err(BAD_ACCOUNT);
    }
    Ok(s)
}

pub fn field<'s>(v: &'s Value, name: &str) -> Result<&'s str> {
    v[name]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 8192 && !s.chars().any(char::is_control))
        .ok_or(INVALID)
}
#[derive(Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct Account {
    pub did: String,
    pub handle: String,
    pub pds: String,
}
impl Account {
    pub fn resolve(t: &dyn Transport, user: &str) -> Result<Self> {
        let name = handle(user)?;
        let v = t.read(&format!(
            "{PUBLIC}/xrpc/com.atproto.identity.resolveHandle?handle={name}"
        ))?;
        let owner = Self::by_did(t, field(&v, "did")?)?;
        if owner.handle != name {
            return Err(CHECK);
        }
        Ok(owner)
    }
    pub fn by_did(t: &dyn Transport, did: &str) -> Result<Self> {
        let doc = if let Some(id) = did.strip_prefix("did:plc:") {
            if id.len() != 24
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || matches!(b, b'2'..=b'7'))
            {
                return Err(BAD_ACCOUNT);
            }
            t.read(&format!("https://plc.directory/{did}"))?
        } else if did.starts_with("did:web:") && did.len() < 300 {
            let v = t.read(&format!(
                "{ISSUER}/xrpc/com.atproto.identity.resolveIdentity?{}",
                form(&[("identifier", did)])
            ))?;
            v["didDoc"].clone()
        } else {
            return Err(BAD_ACCOUNT);
        };
        if doc["id"] != did {
            return Err(CHECK);
        }
        let srv = doc["service"]
            .as_array()
            .and_then(|l| {
                l.iter().find(|v| {
                    v["type"] == "AtprotoPersonalDataServer"
                        && (v["id"] == "#atproto_pds" || v["id"] == format!("{did}#atproto_pds"))
                })
            })
            .ok_or(CHECK)?;
        let origin = field(srv, "serviceEndpoint")?.trim_end_matches('/');
        if !pds(origin) {
            return Err(BAD_ACCOUNT);
        }
        let h = doc["alsoKnownAs"]
            .as_array()
            .and_then(|v| {
                v.iter()
                    .filter_map(Value::as_str)
                    .find_map(|s| s.strip_prefix("at://"))
            })
            .ok_or(CHECK)?;
        let name = handle(h)?;
        if h != name {
            return Err(CHECK);
        }
        Ok(Self {
            did: did.into(),
            handle: name,
            pds: origin.into(),
        })
    }
    fn verify_issuer(&self, t: &dyn Transport) -> Result<()> {
        let meta = t.read(&format!(
            "{}/.well-known/oauth-protected-resource",
            self.pds
        ))?;
        if meta["resource"] != self.pds
            || !meta["authorization_servers"]
                .as_array()
                .is_some_and(|l| l.iter().any(|v| v == ISSUER))
        {
            return Err(CHECK);
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Session {
    #[zeroize(skip)]
    pub account: Account,
    access: String,
    refresh: String,
    #[zeroize(skip)]
    proof: Option<Proof>,
    expires: i64,
    pub chat: bool,
    #[serde(default)]
    pub chat_granted: bool,
    #[serde(default)]
    pub revision: u64,
}
impl Session {
    pub fn oauth(&self) -> bool {
        self.proof.is_some()
    }
    pub fn valid(&self) -> bool {
        !self.access.is_empty() && !self.account.did.is_empty() && pds(&self.account.pds)
    }
    /// Direct sign-in uses Bluesky's entryway only, never a handle-supplied host.
    pub fn password(
        t: &dyn Transport,
        user: &str,
        password: &str,
        factor: &str,
        chat: bool,
    ) -> Result<Self> {
        #[derive(Serialize)]
        struct SignIn<'a> {
            identifier: &'a str,
            password: &'a str,
            #[serde(rename = "authFactorToken", skip_serializing_if = "str::is_empty")]
            code: &'a str,
        }
        let id = user.trim();
        let email = id.trim_start_matches('@').contains('@');
        let identifier = if email {
            let (local, domain) = id.split_once('@').ok_or(BAD_ACCOUNT)?;
            if local.is_empty()
                || domain.contains('@')
                || !domain.contains('.')
                || id.len() > 254
                || id.chars().any(|c| c.is_whitespace() || c.is_control())
            {
                return Err(Error("Check your email address."));
            }
            id.to_owned()
        } else {
            handle(id)?
        };
        if password.is_empty() || password.len() > 512 {
            return Err(Error("Enter your Bluesky password."));
        }
        if factor.len() > 64 {
            return Err(FACTOR);
        }
        let bytes = Zeroizing::new(
            serde_json::to_vec(&SignIn {
                identifier: &identifier,
                password,
                code: factor.trim(),
            })
            .map_err(|_| INVALID)?,
        );
        let reply = t.send(Request::post(
            &format!("{ISSUER}/xrpc/com.atproto.server.createSession"),
            "application/json",
            &bytes,
        ))?;
        drop(bytes);
        if reply.status == 401 && reply.fault() != "AccountFactorTokenRequired" {
            return Err(Error("Check your account and password."));
        }
        let response = TokenReply::read(reply)?;
        let account = Account::by_did(t, field(&response, "did")?)?;
        if !email && account.handle != identifier || response["handle"] != account.handle {
            return Err(CHECK);
        }
        let mut session = Self {
            account,
            access: String::new(),
            refresh: String::new(),
            proof: None,
            expires: 0,
            chat,
            chat_granted: true,
            revision: 0,
        };
        session.replace_password_tokens(&response)?;
        Ok(session)
    }
    fn replace_password_tokens(&mut self, response: &Value) -> Result<()> {
        if response["did"] != self.account.did || response["active"] == false {
            return Err(CHECK);
        }
        let access = field(response, "accessJwt")?;
        let refresh = field(response, "refreshJwt")?;
        self.access.zeroize();
        self.refresh.zeroize();
        self.access = access.into();
        self.refresh = refresh.into();
        self.expires = 0;
        self.revision += 1;
        Ok(())
    }
    fn refresh(&mut self, t: &dyn Transport) -> Result<()> {
        if !self.valid() || self.refresh.is_empty() {
            return Err(EXPIRED);
        }
        if self.proof.is_some() {
            return self.refresh_oauth(t);
        }
        let r = t.send(
            Request::post(
                &format!(
                    "{}/xrpc/com.atproto.server.refreshSession",
                    self.account.pds
                ),
                "application/json",
                b"{}",
            )
            .header("Authorization", format!("Bearer {}", self.refresh)),
        )?;
        if r.status == 401 {
            return Err(EXPIRED);
        }
        let data = TokenReply::read(r)?;
        self.replace_password_tokens(&data)
    }
    /// Serialize requests per account so rotated refresh credentials are single use.
    pub fn request<'a>(
        &mut self,
        t: &dyn Transport,
        req: impl Fn() -> Request<'a>,
    ) -> Result<Value> {
        if !self.valid() {
            return Err(EXPIRED);
        }
        let mut renewed = false;
        if self.expires != 0 && epoch() + 45 >= self.expires {
            self.refresh(t)?;
            renewed = true
        }
        loop {
            let checked = || {
                let r = req();
                if !r
                    .url
                    .strip_prefix(&self.account.pds)
                    .is_some_and(|p| p.starts_with("/xrpc/"))
                {
                    return Err(CHECK);
                }
                if !self.chat
                    && r.url
                        .strip_prefix(&self.account.pds)
                        .is_some_and(|p| p.starts_with("/xrpc/chat.bsky."))
                {
                    return Err(Error("Message access is off."));
                }
                Ok(r)
            };
            let reply = if let Some(proof) = self.proof.as_mut() {
                proof.send(t, checked, Some(&self.access))?
            } else {
                t.send(checked()?.header("Authorization", format!("Bearer {}", self.access)))?
            };
            if !renewed
                && (reply.status == 401 || reply.status == 400 && reply.fault() == "ExpiredToken")
            {
                self.refresh(t)?;
                renewed = true;
                continue;
            }
            return reply.json();
        }
    }
    pub fn revoke(&mut self, t: &dyn Transport) -> Result<()> {
        if !self.valid() {
            return Err(EXPIRED);
        }
        if self.proof.is_some() {
            return self.revoke_oauth(t);
        }
        t.send(
            Request::post(
                &format!("{}/xrpc/com.atproto.server.deleteSession", self.account.pds),
                "application/json",
                b"{}",
            )
            .header("Authorization", format!("Bearer {}", self.refresh)),
        )?
        .json()?;
        Ok(())
    }
}
/// Clear raw and decoded credential fields on every exit, including failed identity checks.
struct TokenReply(Value);
impl TokenReply {
    fn read(mut reply: Reply) -> Result<Self> {
        let parsed = reply.json();
        reply.body.zeroize();
        parsed.map(Self)
    }
}
impl std::ops::Deref for TokenReply {
    type Target = Value;
    fn deref(&self) -> &Value {
        &self.0
    }
}
impl Drop for TokenReply {
    fn drop(&mut self) {
        for name in ["accessJwt", "refreshJwt", "access_token", "refresh_token"] {
            if let Some(Value::String(s)) = self.0.get_mut(name) {
                s.zeroize()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validate_handles() {
        assert_eq!(handle(" @Sample ").unwrap(), "sample.bsky.social");
        for s in [
            "a..com",
            "a-.-test",
            "not email",
            "name@example.org",
            "http://a.b",
            "127.0.0.1",
            "x.test?other",
            "user/ok",
        ] {
            assert!(handle(s).is_err())
        }
    }

    struct Renewal {
        denied: u16,
        refresh_status: u16,
        seen: std::sync::Mutex<Vec<String>>,
    }
    impl Transport for Renewal {
        fn send(&self, r: Request<'_>) -> Result<Reply> {
            let endpoint = r.url.rsplit('/').next().unwrap();
            let mut seen = self.seen.lock().unwrap();
            seen.push(endpoint.to_owned());
            let auth = r
                .headers
                .iter()
                .find(|(k, _)| *k == "Authorization")
                .unwrap()
                .1
                .as_str();
            let (status, body) = if endpoint == "com.atproto.server.refreshSession" {
                assert_eq!(auth, "Bearer demo_refresh");
                assert_eq!(r.method(), "POST");
                (
                    self.refresh_status,
                    json!({"did":crate::fixtures::ME,"accessJwt":"rotated","refreshJwt":"second"}),
                )
            } else if seen.len() == 1 {
                assert_eq!(auth, "Bearer demo_access");
                (self.denied, json!({"error":"ExpiredToken"}))
            } else {
                assert_eq!(auth, "Bearer rotated");
                (200, json!({"ok":true}))
            };
            Ok(Reply {
                status,
                body: serde_json::to_vec(&body).unwrap(),
                nonce: None,
            })
        }
    }
    #[test]
    fn password_session_refresh_is_scoped_and_retried_once() {
        for (denied, refresh_status) in [(401, 200), (400, 200), (401, 401)] {
            let mut s = Session::password(
                &crate::fixtures::Demo::default(),
                "sky.example",
                "sample",
                "",
                false,
            )
            .unwrap();
            let base = s.account.pds.clone();
            let t = Renewal {
                denied,
                refresh_status,
                seen: Default::default(),
            };
            for url in [
                format!("{base}.example/xrpc/list"),
                format!("{base}/xrpc/chat.bsky.convo.listConvos"),
                format!("{base}/other"),
            ] {
                assert!(s.request(&t, || Request::get(&url, 1024)).is_err())
            }
            assert!(t.seen.lock().unwrap().is_empty());
            let url = format!("{base}/xrpc/app.bsky.feed.getTimeline");
            let res = s.request(&t, || Request::get(&url, 1024));
            let seen = t.seen.lock().unwrap();
            assert_eq!(
                seen.iter()
                    .filter(|s| s.ends_with("refreshSession"))
                    .count(),
                1
            );
            if refresh_status == 200 {
                assert_eq!(res.unwrap()["ok"], true);
                assert_eq!(s.refresh, "second");
                assert_eq!(seen.len(), 3)
            } else {
                assert_eq!(res.unwrap_err(), EXPIRED);
                assert_eq!(seen.len(), 2)
            }
        }
    }
}

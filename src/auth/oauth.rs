use super::*;
use std::time::{Duration, Instant};
use url::Url;

const AUTH: &str = "https://bsky.social/oauth/authorize";
const PAR: &str = "https://bsky.social/oauth/par";
const TOKEN: &str = "https://bsky.social/oauth/token";
const REVOKE: &str = "https://bsky.social/oauth/revoke";
const FORM: &str = "application/x-www-form-urlencoded";
const SCOPE: &str = "atproto transition:generic";
const CHAT_SCOPE: &str = "atproto transition:generic transition:chat.bsky";
pub const INVALID_CALLBACK: Error =
    Error("The browser response didn’t match. Try signing in again.");

/// A pending request lives only in memory. Dropping it invalidates the callback.
pub struct Pending {
    owner: Option<Account>,
    proof: Proof,
    verifier: Zeroizing<String>,
    state: Zeroizing<String>,
    redirect: String,
    pub authorize: String,
    until: Instant,
}
impl Pending {
    pub fn start(t: &dyn Transport, name: &str, port: u16, chat: bool) -> Result<Self> {
        if port < 1024 {
            return Err(INVALID);
        }
        let owner = if name.trim().is_empty() {
            None
        } else {
            let a = Account::resolve(t, name)?;
            a.verify_issuer(t)?;
            Some(a)
        };
        let metadata = t.read("https://bsky.social/.well-known/oauth-authorization-server")?;
        for (k, u) in [
            ("issuer", ISSUER),
            ("authorization_endpoint", AUTH),
            ("token_endpoint", TOKEN),
            ("pushed_authorization_request_endpoint", PAR),
        ] {
            if metadata[k] != u {
                return Err(CHECK);
            }
        }
        if !metadata["dpop_signing_alg_values_supported"]
            .as_array()
            .is_some_and(|l| l.iter().any(|v| v == "ES256"))
        {
            return Err(CHECK);
        }
        // AT Protocol's localhost exception registers no client secret or hosted JSON.
        // The server compares callback paths, ignoring the ephemeral port.
        let redirect = format!("http://127.0.0.1:{port}/callback");
        let scope = if chat { CHAT_SCOPE } else { SCOPE };
        let client_id = format!(
            "http://localhost?{}",
            form(&[
                ("redirect_uri", "http://127.0.0.1/callback"),
                ("scope", scope)
            ])
        );
        let mut proof = Proof::new(client_id.clone())?;
        let verifier = Zeroizing::new(proof::random()?);
        let state = Zeroizing::new(proof::random()?);
        let challenge = proof::hash(verifier.as_bytes());
        let mut fields = vec![
            ("client_id", client_id.as_str()),
            ("redirect_uri", &redirect),
            ("scope", scope),
            ("state", &state),
            ("response_type", "code"),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
        ];
        if let Some(ref a) = owner {
            fields.push(("login_hint", &a.handle))
        }
        let body = form(&fields);
        let result = proof
            .send(t, || Ok(Request::post(PAR, FORM, body.as_bytes())), None)?
            .json()?;
        let uri = field(&result, "request_uri")?;
        let authorize = format!(
            "{AUTH}?{}",
            form(&[("client_id", &client_id), ("request_uri", uri)])
        );
        let duration = result["expires_in"].as_u64().unwrap_or(90).clamp(1, 600);
        Ok(Self {
            owner,
            proof,
            verifier,
            state,
            redirect,
            authorize,
            until: Instant::now() + Duration::from_secs(duration),
        })
    }
    pub fn remaining(&self) -> u64 {
        self.until
            .saturating_duration_since(Instant::now())
            .as_secs()
    }
    pub fn callback(&self, target: &str) -> Result<String> {
        if Instant::now() >= self.until {
            return Err(TIMEOUT);
        }
        if target.len() > 8192
            || !target.starts_with("/callback?")
            || target.contains('#')
            || target.chars().any(char::is_control)
        {
            return Err(INVALID_CALLBACK);
        }
        let url = Url::parse(&format!("http://127.0.0.1{target}")).map_err(|_| INVALID_CALLBACK)?;
        let param = |name: &str| -> Result<Option<String>> {
            let mut matches = url.query_pairs().filter(|(k, _)| k == name);
            let value = matches.next().map(|(_, v)| v.into_owned());
            if matches.next().is_some() {
                return Err(INVALID_CALLBACK);
            }
            Ok(value)
        };
        if param("state")?.as_deref() != Some(self.state.as_str())
            || param("iss")?.as_deref() != Some(ISSUER)
        {
            return Err(INVALID_CALLBACK);
        }
        if param("error")?.is_some() {
            return Err(CANCELLED);
        }
        param("code")?
            .filter(|s| !s.is_empty() && s.len() <= 4096 && !s.chars().any(char::is_control))
            .ok_or(INVALID_CALLBACK)
    }
    pub fn finish(mut self, t: &dyn Transport, target: &str) -> Result<Session> {
        let code = Zeroizing::new(self.callback(target)?);
        let body = Zeroizing::new(form(&[
            ("grant_type", "authorization_code"),
            ("client_id", &self.proof.client_id),
            ("code", &code),
            ("code_verifier", &self.verifier),
            ("redirect_uri", &self.redirect),
        ]));
        let data = TokenReply::read(self.proof.send(
            t,
            || Ok(Request::post(TOKEN, FORM, body.as_bytes())),
            None,
        )?)?;
        let sub = field(&data, "sub")?;
        if self.owner.as_ref().is_some_and(|a| a.did != sub) {
            return Err(CHECK);
        }
        // Independently verify the subject even when the login began at the service.
        let account = Account::by_did(t, sub)?;
        account.verify_issuer(t)?;
        if self.owner.as_ref().is_some_and(|a| a.pds != account.pds) {
            return Err(CHECK);
        }
        let mut session = Session {
            account,
            access: String::new(),
            refresh: String::new(),
            proof: Some(self.proof),
            expires: 0,
            chat: false,
            chat_granted: false,
            revision: 0,
        };
        session.tokens(&data)?;
        Ok(session)
    }
}

impl Session {
    fn tokens(&mut self, v: &Value) -> Result<()> {
        if v["sub"] != self.account.did || !field(v, "token_type")?.eq_ignore_ascii_case("DPoP") {
            return Err(CHECK);
        }
        let scopes = field(v, "scope")?
            .split_ascii_whitespace()
            .collect::<Vec<_>>();
        if !scopes.contains(&"atproto") || !scopes.contains(&"transition:generic") {
            return Err(CHECK);
        }
        let access = field(v, "access_token")?;
        let refresh = field(v, "refresh_token")?;
        let ttl = v["expires_in"].as_i64().filter(|s| *s > 0).ok_or(INVALID)?;
        self.access.zeroize();
        self.refresh.zeroize();
        self.access = access.into();
        self.refresh = refresh.into();
        self.expires = epoch() + ttl.min(86400);
        self.chat_granted = (self.revision == 0 || self.chat_granted)
            && scopes.contains(&"transition:chat.bsky")
            && Url::parse(&self.proof.as_ref().ok_or(CHECK)?.client_id)
                .map_err(|_| CHECK)?
                .query_pairs()
                .any(|(k, v)| k == "scope" && v == CHAT_SCOPE);
        self.chat = (self.revision == 0 || self.chat) && self.chat_granted;
        self.revision += 1;
        Ok(())
    }
    pub(super) fn refresh_oauth(&mut self, t: &dyn Transport) -> Result<()> {
        let proof = self.proof.as_mut().ok_or(EXPIRED)?;
        let body = Zeroizing::new(form(&[
            ("client_id", &proof.client_id),
            ("grant_type", "refresh_token"),
            ("refresh_token", &self.refresh),
        ]));
        let data = TokenReply::read(proof.send(
            t,
            || Ok(Request::post(TOKEN, FORM, body.as_bytes())),
            None,
        )?)?;
        self.tokens(&data)
    }
    pub(super) fn revoke_oauth(&mut self, t: &dyn Transport) -> Result<()> {
        let proof = self.proof.as_mut().ok_or(EXPIRED)?;
        let body = Zeroizing::new(form(&[
            ("client_id", &proof.client_id),
            ("token", &self.refresh),
            ("token_type_hint", "refresh_token"),
        ]));
        let reply = proof.send(t, || Ok(Request::post(REVOKE, FORM, body.as_bytes())), None)?;
        if !reply.ok() {
            reply.json()?;
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn request() -> Pending {
        Pending {
            owner: None,
            proof: Proof::new("client".into()).unwrap(),
            verifier: Zeroizing::new("verifier".into()),
            state: Zeroizing::new("valid".into()),
            authorize: "".into(),
            redirect: "".into(),
            until: Instant::now() + Duration::from_secs(10),
        }
    }
    #[test]
    fn callbacks_are_one_origin_single_values_and_short_lived() {
        let mut p = request();
        let good = "/callback?state=valid&iss=https%3A%2F%2Fbsky.social&code=a%2Bb";
        assert_eq!(p.callback(good).unwrap(), "a+b");
        for bad in [
            good.replace("valid", "bad"),
            good.replace("social", "other"),
            good.replace("iss", "miss"),
            format!("{good}&state=valid"),
            format!("{good}&code=two"),
            good.replace("callback", "another"),
        ] {
            assert_eq!(p.callback(&bad), Err(INVALID_CALLBACK))
        }
        assert_eq!(p.callback(&good.replace("code=", "error=")), Err(CANCELLED));
        p.until = Instant::now();
        assert_eq!(p.callback(good), Err(TIMEOUT));
    }
}
#[cfg(test)]
mod exchange;

//! Exercise a complete authorization without a live account, browser or network.
use super::*;
use crate::fixtures::{Demo, ME, SERVER};
use std::{collections::HashMap, sync::Mutex};

#[derive(Default)]
struct Service {
    par: Mutex<HashMap<String, String>>,
    count: Mutex<u32>,
    resources: Mutex<u32>,
    demo: Demo,
}
fn response(status: u16, body: Value) -> Result<Reply> {
    Ok(Reply {
        status,
        nonce: Some(format!("nonce{status}")),
        body: body.to_string().into_bytes(),
    })
}
impl Transport for Service {
    fn send(&self, r: Request<'_>) -> Result<Reply> {
        let fields = || {
            url::form_urlencoded::parse(r.payload.unwrap().1)
                .into_owned()
                .collect::<HashMap<String, String>>()
        };
        let header = |k: &str| {
            r.headers
                .iter()
                .find(|(name, _)| *name == k)
                .map(|x| x.1.as_str())
                .unwrap()
        };
        match r.url {
            "https://bsky.social/.well-known/oauth-authorization-server" => response(
                200,
                json!({
                    "issuer":ISSUER,"authorization_endpoint":AUTH,"token_endpoint":TOKEN,
                    "pushed_authorization_request_endpoint":PAR,"dpop_signing_alg_values_supported":["ES256"]
                }),
            ),
            PAR => {
                assert_eq!(header("DPoP").split('.').count(), 3);
                let mut saved = self.par.lock().unwrap();
                if saved.is_empty() {
                    *saved = fields();
                    return response(400, json!({"error":"use_dpop_nonce"}));
                }
                assert_eq!(&*saved, &fields());
                assert_eq!(saved["code_challenge_method"], "S256");
                assert!(saved["client_id"].starts_with("http://localhost?"));
                response(
                    201,
                    json!({"expires_in":290,"request_uri":"urn:ietf:params:oauth:request_uri:fixture"}),
                )
            }
            TOKEN => {
                assert_eq!(header("DPoP").split('.').count(), 3);
                let mut n = self.count.lock().unwrap();
                let f = fields();
                let par = self.par.lock().unwrap();
                assert_eq!(f["client_id"], par["client_id"]);
                if *n == 0 {
                    assert_eq!(f["grant_type"], "authorization_code");
                    assert_eq!(f["code"], "unit-test");
                    assert_eq!(f["redirect_uri"], par["redirect_uri"]);
                    assert_eq!(
                        proof::hash(f["code_verifier"].as_bytes()),
                        par["code_challenge"]
                    );
                } else {
                    assert_eq!(f["grant_type"], "refresh_token");
                    assert_eq!(f["refresh_token"], format!("refresh{n}", n = *n))
                }
                *n += 1;
                let scope = if *n > 1 { SCOPE } else { CHAT_SCOPE };
                response(
                    200,
                    json!({"sub":ME,"access_token":format!("access{}",*n),"refresh_token":format!("refresh{}",*n),
                    "expires_in":1800,"scope":scope,"token_type":"DPoP"}),
                )
            }
            REVOKE => {
                assert_eq!(fields()["token"], "refresh2");
                response(200, Value::Null)
            }
            x if x == format!("{SERVER}/.well-known/oauth-protected-resource") => response(
                200,
                json!({
                    "resource":SERVER,"authorization_servers":[ISSUER]
                }),
            ),
            x if x.starts_with(&format!("{SERVER}/xrpc/")) => {
                let mut n = self.resources.lock().unwrap();
                *n += 1;
                assert_eq!(header("DPoP").split('.').count(), 3);
                assert_eq!(header("Authorization"), format!("DPoP access{}", *n));
                if *n == 1 {
                    return response(401, json!({"error":"ExpiredToken"}));
                }
                response(200, json!({"did":ME}))
            }
            _ => self.demo.send(r),
        }
    }
}
fn finish(s: &Service, chat: bool) -> Session {
    let req = Pending::start(s, "", 50505, chat).unwrap();
    assert_eq!(
        s.par.lock().unwrap()["scope"],
        if chat { CHAT_SCOPE } else { SCOPE }
    );
    let callback = format!(
        "/callback?state={}&iss=https%3A%2F%2Fbsky.social&code=unit-test",
        req.state.as_str()
    );
    req.finish(s, &callback).unwrap()
}
#[test]
fn loopback_pkce_nonce_token_rotation_reduced_scope_and_logout() {
    let s = Service::default();
    let mut session = finish(&s, true);
    assert!(session.oauth() && session.chat && session.chat_granted);
    let url = format!("{SERVER}/xrpc/com.atproto.server.getSession");
    let res = session.request(&s, || Request::get(&url, 8192)).unwrap();
    assert_eq!(res["did"], ME);
    assert!(!session.chat && !session.chat_granted);
    assert_eq!(session.revision, 2);
    session.revoke(&s).unwrap();
}
#[test]
fn chat_stays_off_if_issuer_returns_more_than_requested() {
    let s = Service::default();
    let mut session = finish(&s, false);
    assert!(!session.chat && !session.chat_granted);
    let url = format!("{SERVER}/xrpc/chat.bsky.convo.listConvos");
    assert!(session.request(&s, || Request::get(&url, 8192)).is_err());
    assert_eq!(*s.resources.lock().unwrap(), 0);
}

//! Reads and writes use the signed-in user's PDS. Only the explicit public
//! preview and the opt-in connectivity tests can use the public AppView.
use crate::{
    auth::{field, Session},
    epoch,
    http::*,
    model::*,
    moderation::{Policy, Visibility},
};
use serde_json::Value;
mod parse;
mod publish;
mod read;
mod write;
pub use write::*;

pub struct Api<'a> {
    pub transport: &'a dyn Transport,
    pub session: Option<&'a mut Session>,
}
impl<'a> Api<'a> {
    pub fn new(transport: &'a dyn Transport, session: Option<&'a mut Session>) -> Self {
        Self { transport, session }
    }
    pub fn did(&self) -> Result<&str> {
        self.session
            .as_ref()
            .map(|a| a.account.did.as_str())
            .ok_or(SIGN_IN)
    }
    fn call(
        &mut self,
        op: &'static str,
        query: &[(&str, &str)],
        payload: Option<(&'static str, &[u8])>,
    ) -> Result<Value> {
        let auth = self.session.is_some();
        let base = self.session.as_ref().map_or(PUBLIC, |a| &a.account.pds);
        let mut url = format!("{base}/xrpc/{op}");
        if !query.is_empty() {
            url.push('?');
            url.push_str(&form(query))
        }
        let proxy = if op.starts_with("chat.bsky.") {
            if !self.session.as_ref().is_some_and(|a| a.chat) {
                return Err(Error("Sign in with message access to use chat."));
            }
            Some("did:web:api.bsky.chat#bsky_chat")
        } else if op == "com.atproto.moderation.createReport" {
            Some("did:plc:ar7c4by46qjdydhdevvrndac#atproto_labeler")
        } else {
            None
        };
        let make = || {
            let mut r = match payload {
                Some((mime, bytes)) => Request::post(&url, mime, bytes),
                None => Request::get(
                    &url,
                    if op == "app.bsky.feed.getPostThread" {
                        4 << 20
                    } else {
                        2 << 20
                    },
                ),
            };
            if let Some(proxy) = proxy {
                r = r.header("atproto-proxy", proxy)
            }
            if op.starts_with("app.bsky.") && auth {
                r = r.header("atproto-accept-labelers", LABELER)
            }
            r
        };
        if let Some(session) = self.session.as_mut() {
            let response = session.request(self.transport, make);
            if op.starts_with("chat.bsky.")
                && matches!(response, Err(Error("Bluesky didn’t allow this request.")))
            {
                return Err(Error("Sign in again with a password that allows chat."));
            }
            return response;
        }
        if payload.is_some() || !op.starts_with("app.bsky.") {
            return Err(SIGN_IN);
        }
        let reply = self.transport.send(make())?;
        if matches!(reply.status, 401 | 403) {
            return Err(SIGN_IN);
        }
        reply.json()
    }
    fn get(&mut self, op: &'static str, args: &[(&str, &str)]) -> Result<Value> {
        self.call(op, args, None)
    }
    fn post(&mut self, op: &'static str, value: Value) -> Result<Value> {
        let body = serde_json::to_vec(&value).map_err(|_| INVALID)?;
        self.call(op, &[], Some(("application/json", &body)))
    }
    pub fn profile(&mut self, actor: &str) -> Result<Person> {
        let v = self.get("app.bsky.actor.getProfile", &[("actor", actor)])?;
        field(&v, "did")?;
        Ok(Person::from(&v))
    }
    pub fn preferences(&mut self) -> Result<Vec<Value>> {
        self.did()?;
        let mut reply = self.get("app.bsky.actor.getPreferences", &[])?;
        match reply["preferences"].take() {
            Value::Array(v) => Ok(v),
            _ => Err(INVALID),
        }
    }
    pub fn titles(&mut self, feeds: &mut [Feed]) -> Result<()> {
        let params = feeds
            .iter()
            .filter(|f| f.uri.contains("/app.bsky.feed.generator/") && f.uri != DISCOVER)
            .map(|f| ("feeds", f.uri.as_str()))
            .take(24)
            .collect::<Vec<_>>();
        if !params.is_empty() {
            let result = self.get("app.bsky.feed.getFeedGenerators", &params)?;
            for f in arr(&result["feeds"]) {
                if let Some(i) = feeds.iter_mut().find(|i| i.uri == f["uri"]) {
                    i.name = text(&f["displayName"])
                }
            }
        }
        for item in feeds
            .iter_mut()
            .filter(|i| i.uri.contains("/app.bsky.graph.list/"))
            .take(4)
        {
            if let Ok(res) = self.get(
                "app.bsky.graph.getList",
                &[("list", &item.uri), ("limit", "1")],
            ) {
                item.name = text(&res["list"]["name"])
            }
        }
        Ok(())
    }
    pub fn unread(&mut self) -> Result<u32> {
        self.did()?;
        Ok(num(&self
            .get("app.bsky.notification.getUnreadCount", &[])?
            ["count"]))
    }
    pub fn suggestions(&mut self, term: &str) -> Result<Vec<Person>> {
        let v = self.get(
            "app.bsky.actor.searchActorsTypeahead",
            &[("q", term), ("limit", "5")],
        )?;
        Ok(arr(&v["actors"])
            .iter()
            .map(Person::from)
            .filter(|p| !p.hidden() && !p.muted && !p.did.is_empty())
            .collect())
    }
}

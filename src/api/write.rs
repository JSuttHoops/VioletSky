use super::*;
use crate::{
    compose::{self, Attachment, Part},
    timestamp,
};
use serde_json::json;

const LIKE: &str = "app.bsky.feed.like";
const REPOST: &str = "app.bsky.feed.repost";
const FOLLOW: &str = "app.bsky.graph.follow";
const BLOCK: &str = "app.bsky.graph.block";
pub(super) const POST: &str = "app.bsky.feed.post";
const PROFILE: &str = "app.bsky.actor.profile";

/// Changes are explicit. A page read cannot produce one of these.
pub enum Change {
    Like(Subject, String),
    Repost(Subject, String),
    Bookmark(Subject, bool),
    Delete(Subject),
    Follow(String, String),
    Block(String, String),
    Mute(String, bool),
    Thread(String, bool),
    Report(Subject, u8, String),
    Seen(String),
    Profile {
        display: String,
        bio: String,
        avatar: Option<Attachment>,
    },
    Publish {
        part: Box<Part>,
        reply: Option<(Subject, Subject)>,
    },
    StartChat(String),
    Send(String, String, Option<Subject>),
    Chat(String, ChatAction),
    React {
        chat: String,
        id: String,
        value: String,
        remove: bool,
    },
    DeleteMessage(String, String),
    NewList(String),
    AddMember(String, String),
    RemoveMember(String, String, String),
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChatAction {
    Read,
    Mute,
    Unmute,
    Accept,
    Leave,
}
pub enum Outcome {
    Like(String, String),
    Repost(String, String),
    Bookmark(String, bool),
    Deleted(String),
    Follow(String, String),
    Block(String, String),
    Mute(String, bool),
    Thread(String, bool),
    Reported,
    Seen,
    Profile(String, String),
    Published(Subject),
    Conversation(Box<Chat>),
    Message(String, Box<Message>, bool),
    Chat(String, ChatAction),
    NewList(Card),
    Member(String, String, String),
}
pub const REASONS: [(&str, &str); 6] = [
    ("Spam", "reasonSpam"),
    ("Harassment", "reasonRude"),
    ("Misleading", "reasonMisleading"),
    ("Sexual content", "reasonSexual"),
    ("Rule violation", "reasonViolation"),
    ("Other", "reasonOther"),
];

/// The remote response is untrusted. Never delete a URI outside the current
/// account and requested record type. The optional swap protects post edits.
fn record_key<'a>(uri: &'a str, owner: &str, collection: &str) -> Result<&'a str> {
    let key = uri
        .strip_prefix(&format!("at://{owner}/{collection}/"))
        .ok_or(INVALID)?;
    if key.is_empty()
        || key.len() > 512
        || matches!(key, "." | "..")
        || !key
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-_:~".contains(&c))
    {
        return Err(INVALID);
    }
    Ok(key)
}
impl Api<'_> {
    pub(super) fn create_record(
        &mut self,
        collection: &str,
        mut value: Value,
        key: Option<&str>,
    ) -> Result<Subject> {
        value["$type"] = json!(collection);
        value["createdAt"] = json!(timestamp());
        let me = self.did()?.to_owned();
        let mut input = json!({"repo":me,"collection":collection,"record":value});
        if let Some(key) = key {
            input["rkey"] = json!(key)
        }
        let r = self.post("com.atproto.repo.createRecord", input)?;
        let id = Subject::from(&r);
        let actual = record_key(&id.uri, &me, collection)?;
        if !id.valid() || key.is_some_and(|k| k != actual) {
            return Err(INVALID);
        }
        Ok(id)
    }
    fn delete_record(&mut self, collection: &str, uri: &str, cid: Option<&str>) -> Result<()> {
        let me = self.did()?;
        let key = record_key(uri, me, collection)?;
        let mut arg = json!({"repo":me,"collection":collection,"rkey":key});
        if let Some(cid) = cid {
            arg["swapRecord"] = json!(cid)
        }
        self.post("com.atproto.repo.deleteRecord", arg)?;
        Ok(())
    }
    fn toggle_record(
        &mut self,
        collection: &str,
        subject: Value,
        existing: &str,
    ) -> Result<String> {
        if !existing.is_empty() {
            self.delete_record(collection, existing, None)?;
            return Ok(String::new());
        }
        Ok(self
            .create_record(collection, json!({"subject":subject}), None)?
            .uri)
    }
    pub fn write(&mut self, change: Change) -> Result<Outcome> {
        use Change as C;
        use Outcome as O;
        let me = self.did()?.to_owned();
        match change {
            C::Like(id, old) | C::Repost(id, old)
                if !id.valid() || !id.uri.contains("/app.bsky.feed.post/") || old.len() > 1024 =>
            {
                Err(INVALID)
            }
            C::Like(id, old) => Ok(O::Like(
                id.uri.clone(),
                self.toggle_record(LIKE, id.json(), &old)?,
            )),
            C::Repost(id, old) => Ok(O::Repost(
                id.uri.clone(),
                self.toggle_record(REPOST, id.json(), &old)?,
            )),
            C::Bookmark(id, on) => {
                if !id.valid() {
                    return Err(INVALID);
                }
                if on {
                    self.post("app.bsky.bookmark.createBookmark", id.json())?
                } else {
                    self.post("app.bsky.bookmark.deleteBookmark", json!({"uri":id.uri}))?
                };
                Ok(O::Bookmark(id.uri, on))
            }
            C::Delete(post) => {
                if !post.valid() {
                    return Err(INVALID);
                }
                self.delete_record(POST, &post.uri, Some(&post.cid))?;
                Ok(O::Deleted(post.uri))
            }
            C::Follow(who, _) | C::Block(who, _) | C::Mute(who, _)
                if who == me || !who.starts_with("did:") =>
            {
                Err(INVALID)
            }
            C::Follow(who, old) => Ok(O::Follow(
                who.clone(),
                self.toggle_record(FOLLOW, json!(who), &old)?,
            )),
            C::Block(who, old) => Ok(O::Block(
                who.clone(),
                self.toggle_record(BLOCK, json!(who), &old)?,
            )),
            C::Mute(who, on) => {
                self.post(
                    if on {
                        "app.bsky.graph.muteActor"
                    } else {
                        "app.bsky.graph.unmuteActor"
                    },
                    json!({"actor":who}),
                )?;
                Ok(O::Mute(who, on))
            }
            C::Thread(root, on) => {
                self.post(
                    if on {
                        "app.bsky.graph.muteThread"
                    } else {
                        "app.bsky.graph.unmuteThread"
                    },
                    json!({"root":root}),
                )?;
                Ok(O::Thread(root, on))
            }
            C::Report(id, index, reason) => {
                let subject = if id.uri.starts_with("did:") {
                    json!({"$type":"com.atproto.admin.defs#repoRef","did":id.uri})
                } else if id.valid() {
                    json!({"$type":"com.atproto.repo.strongRef","uri":id.uri,"cid":id.cid})
                } else {
                    return Err(INVALID);
                };
                let (_, kind) = REASONS.get(index as usize).ok_or(INVALID)?;
                let mut args = json!({"reasonType":format!("com.atproto.moderation.defs#{kind}"),"subject":subject});
                if !reason.trim().is_empty() {
                    args["reason"] = json!(reason.trim())
                }
                self.post("com.atproto.moderation.createReport", args)?;
                Ok(O::Reported)
            }
            C::Seen(at) => {
                self.post("app.bsky.notification.updateSeen", json!({"seenAt":at}))?;
                Ok(O::Seen)
            }
            C::Profile {
                display,
                bio,
                avatar,
            } => {
                if compose::count(&display) > 64
                    || display.len() > 640
                    || compose::count(&bio) > 256
                    || bio.len() > 2560
                {
                    return Err(Error(
                        "Use up to 64 characters for a name and 256 for a bio.",
                    ));
                }
                let previous = self.get(
                    "com.atproto.repo.getRecord",
                    &[("repo", &me), ("collection", PROFILE), ("rkey", "self")],
                )?;
                let mut record = previous["value"].clone();
                if !record.is_object() || record["$type"] != PROFILE {
                    return Err(INVALID);
                }
                record["displayName"] = json!(display);
                record["description"] = json!(bio);
                if let Some(img) = avatar {
                    record["avatar"] = self.upload(&img)?
                }
                self.post(
                    "com.atproto.repo.putRecord",
                    json!({"repo":me,"collection":PROFILE,"rkey":"self",
                    "record":record,"swapRecord":field(&previous,"cid")?}),
                )?;
                Ok(O::Profile(display, bio))
            }
            C::Publish { part, reply } => self.publish(*part, reply).map(O::Published),
            C::NewList(name) => {
                if name.trim().is_empty() || compose::count(&name) > 64 {
                    return Err(Error("Choose a name up to 64 characters."));
                }
                let id = self.create_record(
                    "app.bsky.graph.list",
                    json!({"name":name.trim(),"purpose":"app.bsky.graph.defs#curatelist"}),
                    None,
                )?;
                Ok(O::NewList(Card {
                    uri: id.uri,
                    title: name,
                    ..Default::default()
                }))
            }
            C::AddMember(list, did) => {
                record_key(&list, &me, "app.bsky.graph.list")?;
                let item = self.create_record(
                    "app.bsky.graph.listitem",
                    json!({"subject":did,"list":list}),
                    None,
                )?;
                Ok(O::Member(list, did, item.uri))
            }
            C::RemoveMember(list, did, item) => {
                record_key(&list, &me, "app.bsky.graph.list")?;
                self.delete_record("app.bsky.graph.listitem", &item, None)?;
                Ok(O::Member(list, did, String::new()))
            }
            c => self.write_chat(c, &me),
        }
    }
    fn write_chat(&mut self, change: Change, me: &str) -> Result<Outcome> {
        use Change as C;
        use Outcome as O;
        if !self.session.as_ref().is_some_and(|s| s.chat) {
            return Err(Error("Direct messages are turned off."));
        }
        match change {
            C::StartChat(actor) => {
                if actor == me || !actor.starts_with("did:") {
                    return Err(INVALID);
                }
                let v = self.get("chat.bsky.convo.getConvoForMembers", &[("members", &actor)])?;
                let c = parse::chat(&v["convo"], me)
                    .filter(|c| c.peer.did == actor)
                    .ok_or(INVALID)?;
                Ok(O::Conversation(Box::new(c)))
            }
            C::Send(chat, body, shared) => {
                if body.trim().is_empty() && shared.is_none() {
                    return Err(Error("Write a message first."));
                }
                if body.len() > 10000 || compose::count(&body) > 1000 {
                    return Err(Error("Keep the message to 1,000 characters."));
                }
                let mut message = json!({"text":body,"facets":compose::facets(&body,|_|None)});
                if let Some(post) = shared {
                    message["embed"] = json!({"$type":"app.bsky.embed.record","record":post.json()})
                }
                let v = self.post(
                    "chat.bsky.convo.sendMessage",
                    json!({"convoId":chat,"message":message}),
                )?;
                let m = parse::message(&v, me);
                if m.id.is_empty() || m.sender != me {
                    return Err(INVALID);
                }
                Ok(O::Message(chat, Box::new(m), true))
            }
            C::Chat(id, op) => {
                let name = match op {
                    ChatAction::Read => "chat.bsky.convo.updateRead",
                    ChatAction::Accept => "chat.bsky.convo.acceptConvo",
                    ChatAction::Leave => "chat.bsky.convo.leaveConvo",
                    ChatAction::Mute => "chat.bsky.convo.muteConvo",
                    ChatAction::Unmute => "chat.bsky.convo.unmuteConvo",
                };
                self.post(name, json!({"convoId":id}))?;
                Ok(O::Chat(id, op))
            }
            C::React {
                chat,
                id,
                value,
                remove,
            } => {
                let method = if remove {
                    "chat.bsky.convo.removeReaction"
                } else {
                    "chat.bsky.convo.addReaction"
                };
                let v = self.post(method, json!({"convoId":chat,"messageId":id,"value":value}))?;
                let m = parse::message(&v["message"], me);
                if m.id != id {
                    return Err(INVALID);
                }
                Ok(O::Message(chat, Box::new(m), false))
            }
            C::DeleteMessage(chat, id) => {
                self.post(
                    "chat.bsky.convo.deleteMessageForSelf",
                    json!({"convoId":chat,"messageId":id}),
                )?;
                Ok(O::Message(
                    chat,
                    Box::new(Message {
                        id,
                        deleted: true,
                        body: "Message deleted".into(),
                        ..Default::default()
                    }),
                    false,
                ))
            }
            _ => Err(INVALID),
        }
    }
}

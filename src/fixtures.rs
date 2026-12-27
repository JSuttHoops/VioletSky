//! Network-free transport used by the emulator fixture and host tests only.
use crate::{http::*, model::s, timestamp};
use serde_json::{json, Value};
use std::sync::Mutex;

pub const ME: &str = "did:plc:aaaaaaaaaaaaaaaaaaaaaaaa";
pub const FRIEND: &str = "did:plc:bbbbbbbbbbbbbbbbbbbbbbbb";
pub const SERVER: &str = "https://test.us-west.host.bsky.network";
pub const URI: &str = "at://did:plc:bbbbbbbbbbbbbbbbbbbbbbbb/app.bsky.feed.post/3k5example222";

#[derive(Default)]
pub struct Demo {
    pub calls: Mutex<Vec<String>>,
    posts: Mutex<Vec<Value>>,
    messages: Mutex<Vec<Value>>,
}
pub fn actor(did: &str) -> Value {
    if did == ME {
        json!({"did":ME,"handle":"sky.example","displayName":"Sky","followersCount":182,"followsCount":91,"postsCount":203,"description":"Collecting good news, one walk at a time."})
    } else {
        json!({"did":FRIEND,"handle":"lin.example","displayName":"Lin Park","followersCount":334,"followsCount":177,"postsCount":192,"viewer":{"followedBy":"at://demo"}})
    }
}
pub fn post() -> Value {
    json!({"uri":URI,"cid":"fixture-ref","author":actor(FRIEND),"record":{"$type":"app.bsky.feed.post","text":"First light over the ridge. 🌿\n\nおはよう、東京！","createdAt":timestamp()},"likeCount":24,"replyCount":4,"repostCount":7})
}
pub fn message(text: &str, from: &str, id: &str) -> Value {
    json!({"$type":"chat.bsky.convo.defs#messageView","text":text,"id":id,"sender":{"did":from},"sentAt":timestamp()})
}
fn conversation() -> Value {
    json!({"id":"chatone","members":[actor(ME),actor(FRIEND)],"lastMessage":message("See you by the lake 🌿",FRIEND,"c"),"unreadCount":1,"status":"accepted"})
}
fn response(v: Value, status: u16) -> Result<Reply> {
    Ok(Reply {
        status,
        nonce: None,
        body: serde_json::to_vec(&v).unwrap(),
    })
}
impl Transport for Demo {
    fn send(&self, r: Request<'_>) -> Result<Reply> {
        if r.url == format!("https://plc.directory/{ME}") {
            return response(
                json!({"id":ME,"alsoKnownAs":["at://sky.example"],"service":[{"id":"#atproto_pds","type":"AtprotoPersonalDataServer","serviceEndpoint":SERVER}]}),
                200,
            );
        }
        let url = checked_url(r.url)?;
        let method = url.path().strip_prefix("/xrpc/").ok_or(INVALID)?;
        let first = |k: &str| {
            url.query_pairs()
                .find(|(key, _)| key == k)
                .map(|(_, v)| v.into_owned())
                .unwrap_or_default()
        };
        let v = r
            .payload
            .and_then(|(_, bytes)| serde_json::from_slice(bytes).ok())
            .unwrap_or(Value::Null);
        let mut calls = self.calls.lock().unwrap();
        calls.push(method.to_owned());
        if calls.len() > 128 {
            calls.remove(0);
        }
        let n = calls.len();
        drop(calls);
        let data = match method {
            "com.atproto.server.createSession" => {
                if url.origin().ascii_serialization() != ISSUER || v["identifier"] != "sky.example"
                {
                    return Err(INVALID);
                }
                if v["password"] == "factor" && v["authFactorToken"] != "ABCD" {
                    return response(json!({"error":"AccountFactorTokenRequired"}), 401);
                }
                if v["password"] == "reject" {
                    return response(json!({"error":"AuthenticationRequired"}), 401);
                }
                json!({"did":ME,"handle":"sky.example","accessJwt":"demo_access","refreshJwt":"demo_refresh"})
            }
            "com.atproto.server.refreshSession" => {
                json!({"did":ME,"accessJwt":"new_access","refreshJwt":"new_refresh"})
            }
            "app.bsky.actor.getPreferences" => json!({"preferences":[]}),
            "app.bsky.actor.getProfile" => actor(&first("actor")),
            "app.bsky.feed.getTimeline"
            | "app.bsky.feed.getFeed"
            | "app.bsky.feed.getAuthorFeed" => {
                let mut posts: Vec<_> = self
                    .posts
                    .lock()
                    .unwrap()
                    .iter()
                    .map(|v| json!({"post":v}))
                    .collect();
                for (i, body) in [
                    "First light over the ridge. 🌿\n\nおはよう、東京！",
                    "Who wants to join us for a sketch walk on Sunday?",
                    "Finally caught the moon before it slipped behind the trees. 🌙",
                    "The city sounds different before the trains start running.",
                ]
                .iter()
                .enumerate()
                {
                    let mut p = post();
                    p["record"]["text"] = json!(body);
                    if matches!(i, 1 | 2) {
                        let mode = if i == 1 { "mpegts" } else { "fmp4" };
                        p["record"]["text"] = json!(format!("Motion study · {mode}"));
                        p["embed"] = json!({"$type":"app.bsky.embed.video#view","playlist":format!("https://video.bsky.app/test/{mode}/index.m3u8"),"aspectRatio":{"width":16,"height":9},"alt":"Moving color bars for the offline player test."});
                    }
                    if i > 0 {
                        p["uri"] = json!(format!("{URI}{i}"))
                    }
                    if i % 2 == 1 {
                        p["author"] = actor(ME)
                    }
                    posts.push(json!({"post":p}))
                }
                json!({"feed":posts})
            }
            "app.bsky.feed.getPostThread" => json!({"thread":{"post":post(),"replies":[]}}),
            "app.bsky.feed.getPosts" | "app.bsky.feed.searchPosts" => json!({"posts":[post()]}),
            "app.bsky.actor.searchActorsTypeahead" | "app.bsky.actor.searchActors" => {
                json!({"actors":[actor(FRIEND)]})
            }
            "app.bsky.unspecced.getTrendingTopics" => {
                json!({"topics":[{"topic":"#Hiking"},{"topic":"#Photography"}]})
            }
            "app.bsky.notification.getUnreadCount" => json!({"count":1}),
            "app.bsky.notification.listNotifications" => {
                json!({"notifications":[{"author":actor(FRIEND),"reason":"like","reasonSubject":URI,"uri":"at://notice","indexedAt":timestamp(),"isRead":false}]})
            }
            "chat.bsky.convo.listConvos" => json!({"convos":[conversation()]}),
            "chat.bsky.convo.getConvoForMembers" => json!({"convo":conversation()}),
            "chat.bsky.convo.getMessages" => {
                let mut msgs = self.messages.lock().unwrap().clone();
                msgs.extend([
                    message("See you by the lake 🌿", FRIEND, "c"),
                    message("I’ll bring coffee.", ME, "b"),
                    message("Sunrise walk tomorrow?", FRIEND, "a"),
                ]);
                json!({"messages":msgs})
            }
            "chat.bsky.convo.sendMessage" => {
                let msg = message(s(&v["message"]["text"]), ME, &format!("test{n}"));
                self.messages.lock().unwrap().insert(0, msg.clone());
                msg
            }
            "chat.bsky.convo.addReaction" | "chat.bsky.convo.removeReaction" => {
                let mut m = message("See you by the lake 🌿", FRIEND, s(&v["messageId"]));
                if method.ends_with("addReaction") {
                    m["reactions"] = json!([{"value":v["value"],"sender":{"did":ME}}])
                }
                json!({"message":m})
            }
            "com.atproto.repo.uploadBlob" => {
                json!({"blob":{"$type":"blob","ref":{"$link":"offline"},"mimeType":"image/jpeg","size":r.payload.unwrap().1.len()}})
            }
            "com.atproto.repo.createRecord" => {
                let col = s(&v["collection"]);
                let key = v["rkey"].as_str().unwrap_or("3k5example222");
                let uri = format!("at://{ME}/{col}/{key}");
                if col == "app.bsky.feed.post" {
                    self.posts.lock().unwrap().insert(
                        0,
                        json!({"uri":uri,"cid":"sample","author":actor(ME),"record":v["record"]}),
                    )
                }
                json!({"uri":uri,"cid":"sample"})
            }
            "com.atproto.repo.getRecord" => {
                json!({"cid":"profile-v1","value":{"$type":"app.bsky.actor.profile","displayName":"Sky","pronouns":"she/her"}})
            }
            "com.atproto.identity.resolveHandle" => json!({"did":FRIEND}),
            "app.bsky.bookmark.getBookmarks" => json!({"bookmarks":[{"item":post()}]}),
            _ => json!({}),
        };
        response(data, 200)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::{Api, Change, ChatAction, Outcome},
        auth::{Session, FACTOR},
        compose::{Attachment, Part},
        model::{Item, Stream, Subject},
        moderation::Policy,
    };
    fn session(w: &Demo, chat: bool) -> Session {
        Session::password(w, "@sky.example", "private test value", "", chat).unwrap()
    }
    fn subject() -> Subject {
        Subject {
            uri: URI.into(),
            cid: "fixture-ref".into(),
        }
    }
    #[test]
    fn direct_password_and_challenge() {
        let wire = Demo::default();
        assert!(matches!(
            Session::password(&wire, "sky.example", "factor", "", false),
            Err(FACTOR)
        ));
        let user = Session::password(&wire, "sky.example", "factor", "ABCD", false).unwrap();
        assert!(!user.chat);
        assert!(!user.oauth());
        assert_eq!(user.account.did, ME);
        let cached = serde_json::to_string(&user).unwrap();
        assert!(!cached.contains("factor") && !cached.contains("ABCD"));
        assert!(Session::password(&wire, "sky.example", "reject", "", false).is_err());
    }
    #[test]
    fn no_messages_while_switched_off() {
        let wire = Demo::default();
        let mut user = session(&wire, false);
        let mut api = Api::new(&wire, Some(&mut user));
        for stream in [
            Stream::Inbox(false),
            Stream::Inbox(true),
            Stream::Messages("one".into()),
        ] {
            assert!(api.page(&stream, "", &Policy::default(), &[]).is_err())
        }
        assert!(api
            .write(Change::Send("one".into(), "hi".into(), None))
            .is_err());
        assert!(api.write(Change::StartChat(FRIEND.into())).is_err());
        assert!(!wire
            .calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.starts_with("chat.")));
    }
    #[test]
    fn viewing_conversations_does_not_mark_as_read() {
        let wire = Demo::default();
        let mut user = session(&wire, true);
        let mut api = Api::new(&wire, Some(&mut user));
        let mut page = api
            .page(&Stream::Inbox(false), "", &Policy::default(), &[])
            .unwrap();
        let Item::Chat(chat) = page.rows.pop().unwrap() else {
            panic!()
        };
        assert_eq!(chat.unread, 1);
        let page = api
            .page(
                &Stream::Messages(chat.id.clone()),
                "",
                &Policy::default(),
                &[],
            )
            .unwrap();
        assert_eq!(page.rows.len(), 3);
        assert!(!wire
            .calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.ends_with("updateRead")));
        let msg = "Hello from the offline test";
        let Outcome::Message(_, reply, true) = api
            .write(Change::Send(chat.id.clone(), msg.into(), Some(subject())))
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(reply.body, msg);
        api.write(Change::Chat(chat.id, ChatAction::Read)).unwrap();
    }
    #[test]
    fn only_remove_owned_records_of_the_expected_kind() {
        let wire = Demo::default();
        let mut user = session(&wire, true);
        let mut api = Api::new(&wire, Some(&mut user));
        let Outcome::Like(_, like) = api.write(Change::Like(subject(), String::new())).unwrap()
        else {
            panic!()
        };
        assert!(like.starts_with(&format!("at://{ME}/app.bsky.feed.like/")));
        assert!(api.write(Change::Delete(subject())).is_err());
        for uri in [
            like.replace(ME, FRIEND),
            like.replace("like", "post"),
            format!("{like}/other"),
        ] {
            assert!(api.write(Change::Like(subject(), uri)).is_err())
        }
        assert!(!wire
            .calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.ends_with("deleteRecord")));
        api.write(Change::Like(subject(), like)).unwrap();
        assert_eq!(
            wire.calls
                .lock()
                .unwrap()
                .iter()
                .filter(|c| c.ends_with("deleteRecord"))
                .count(),
            1
        )
    }
    #[test]
    fn upload_and_reply_keep_root_alt_and_byte_offsets() {
        let wire = Demo::default();
        let mut user = session(&wire, true);
        let mut api = Api::new(&wire, Some(&mut user));
        let mut part = Part::new().unwrap();
        part.text = "🌙 @lin.example!".into();
        let photo = crate::image::Photo {
            w: 12,
            h: 17,
            px: vec![0xff654eb5; 12 * 17],
        };
        let mut image = Attachment::photo(&photo, 1_000_000).unwrap();
        image.alt = "Violet".into();
        part.photos.push(image);
        let reply = Some((subject(), subject()));
        api.write(Change::Publish {
            part: Box::new(part),
            reply,
        })
        .unwrap();
        let saved = wire.posts.lock().unwrap();
        let record = &saved[0]["record"];
        assert_eq!(record["reply"]["root"]["uri"], URI);
        assert_eq!(record["embed"]["images"][0]["alt"], "Violet");
        assert_eq!(record["embed"]["images"][0]["aspectRatio"]["height"], 17);
        assert_eq!(record["facets"][0]["index"]["byteStart"], 5);
        assert_eq!(record["facets"][0]["features"][0]["did"], FRIEND);
    }
    #[test]
    fn public_client_cannot_mutate() {
        let wire = Demo::default();
        let mut api = Api::new(&wire, None);
        assert!(api
            .write(Change::Follow(FRIEND.into(), String::new()))
            .is_err());
        assert!(wire.calls.lock().unwrap().is_empty())
    }
}

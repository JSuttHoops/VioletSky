use super::*;
use std::collections::HashSet;

pub(super) fn chunk(
    stream: &Stream,
    res: &Value,
    me: &str,
    policy: &Policy,
    local: &[String],
) -> Result<Chunk> {
    use Stream::*;
    if !res.is_object() {
        return Err(INVALID);
    }
    let mut rows = vec![];
    let mut members = std::collections::HashMap::new();
    match stream {
        Thread(_) => {
            let focus = &res["thread"];
            let mut list = vec![];
            let mut cur = &focus["parent"];
            while cur.is_object() && list.len() < 6 {
                list.push(cur);
                cur = &cur["parent"]
            }
            for parent in list.into_iter().rev() {
                thread(&mut rows, parent, 0, false)
            }
            thread(&mut rows, focus, 0, true);
        }
        Saved => rows.extend(
            arr(&res["bookmarks"])
                .iter()
                .filter_map(|v| Post::parse(&v["item"]))
                .map(|mut p| {
                    p.saved = true;
                    Item::post(p)
                }),
        ),
        Alerts(_) => rows = alerts(arr(&res["notifications"]), policy),
        Messages(_) => rows.extend(
            arr(&res["messages"])
                .iter()
                .map(|v| Item::Message(message(v, me))),
        ),
        Inbox(_) => rows.extend(
            arr(&res["convos"])
                .iter()
                .filter_map(|v| chat(v, me))
                .map(Item::Chat),
        ),
        Explore => {
            for v in arr(&res["topics"]).iter().chain(arr(&res["suggested"])) {
                let topic = text(&v["topic"]);
                if !topic.is_empty() {
                    rows.push(Item::Card(Card {
                        uri: format!("search:{topic}"),
                        title: topic,
                        detail: text(&v["description"]),
                        ..Default::default()
                    }))
                }
            }
        }
        Starter(_) => {
            let data = &res["starterPack"];
            if data["list"].is_object() {
                rows.push(Item::Card(Card::resource(&data["list"])))
            }
            rows.extend(
                arr(&data["feeds"])
                    .iter()
                    .map(|v| Item::Card(Card::resource(v))),
            );
            rows.extend(
                arr(&data["listItemsSample"])
                    .iter()
                    .map(|v| Item::Person(Person::from(&v["subject"]))),
            )
        }
        List(uri) => {
            for item in arr(&res["items"]) {
                members.insert(text(&item["subject"]["did"]), text(&item["uri"]));
            }
            if res["list"]["purpose"] == "app.bsky.graph.defs#curatelist" {
                rows.push(Item::Card(Card {
                    uri: format!("feed:{uri}"),
                    title: "See posts from this list".into(),
                    ..Default::default()
                }))
            }
            rows.extend(
                arr(&res["items"])
                    .iter()
                    .map(|v| Item::Person(Person::from(&v["subject"]))),
            )
        }
        Likes(_) => rows.extend(
            arr(&res["likes"])
                .iter()
                .map(|v| Item::Person(Person::from(&v["actor"]))),
        ),
        _ => {
            for key in [
                "actors",
                "followers",
                "follows",
                "repostedBy",
                "mutes",
                "blocks",
            ] {
                rows.extend(arr(&res[key]).iter().map(|v| Item::Person(Person::from(v))))
            }
            for key in ["lists", "feeds", "starterPacks"] {
                rows.extend(arr(&res[key]).iter().map(|v| Item::Card(Card::resource(v))))
            }
            rows.extend(
                arr(&res["posts"])
                    .iter()
                    .filter_map(Post::parse)
                    .map(Item::post),
            );
            for item in arr(&res["feed"]) {
                if let Some(p) = Post::feed(item) {
                    if matches!(stream,Home(id) if id=="following") && policy.hide_home(&p) {
                        continue;
                    }
                    rows.push(Item::post(p))
                }
            }
        }
    }
    let mut ids = HashSet::new();
    rows.retain(|row| {
        if row.key().is_empty() || !ids.insert(row.key().to_owned()) {
            return false;
        }
        match row {
            Item::Post(p) => policy.evaluate(p, local) != Visibility::Hide,
            Item::Person(p) => {
                matches!(stream, Mutes | Blocks)
                    || (!p.hidden() && !p.muted && policy.labels(&p.labels) != Visibility::Hide)
            }
            _ => true,
        }
    });
    rows.truncate(MAX_ROWS);
    let cursor = if stream.pageable() {
        text(&res["cursor"])
    } else {
        String::new()
    };
    Ok(Chunk {
        focus: if matches!(stream, Thread(_)) {
            text(&res["thread"]["post"]["uri"])
        } else {
            String::new()
        },
        profile: None,
        members,
        rows,
        cursor,
        fetched: epoch(),
    })
}
fn thread(rows: &mut Vec<Item>, v: &Value, depth: u8, replies: bool) {
    if rows.len() >= MAX_ROWS {
        return;
    }
    if let Some(mut p) = Post::parse(&v["post"]) {
        p.depth = depth;
        rows.push(Item::post(p));
    } else if depth == 0 {
        rows.push(Item::Notice(
            if flag(&v["blocked"]) {
                "Post blocked"
            } else {
                "Post unavailable"
            }
            .into(),
        ))
    }
    if replies && depth < 3 {
        for reply in arr(&v["replies"]) {
            if rows.len() >= MAX_ROWS {
                break;
            }
            thread(rows, reply, depth + 1, true)
        }
    }
}
fn alerts(all: &[Value], policy: &Policy) -> Vec<Item> {
    let mut out = vec![];
    for v in all {
        let person = Person::from(&v["author"]);
        if person.hidden() || person.muted || policy.labels(&person.labels) == Visibility::Hide {
            continue;
        }
        let reason = text(&v["reason"]);
        let when = stamp(&v["indexedAt"]);
        let subject = match reason.as_str() {
            "like" | "repost" | "like-via-repost" | "repost-via-repost" => {
                text(&v["reasonSubject"])
            }
            "follow" => person.did.clone(),
            _ => text(&v["uri"]),
        };
        if matches!(reason.as_str(), "like" | "repost" | "follow") {
            if let Some(Item::Alert(a))=out.iter_mut().find(|row|matches!(row,Item::Alert(a) if a.reason==reason&&(a.subject==subject||reason=="follow")&&a.when.abs_diff(when)<21600)){
                a.count+=1;a.seen&=flag(&v["isRead"]);continue
            }
        }
        let item = Alert {
            key: text(&v["uri"]),
            reason,
            when,
            subject,
            person,
            seen: flag(&v["isRead"]),
            count: 1,
            preview: String::new(),
        };
        out.push(Item::Alert(Box::new(item)))
    }
    out
}
pub(super) fn chat(v: &Value, me: &str) -> Option<Chat> {
    let peer = arr(&v["members"])
        .iter()
        .find(|m| m["did"] != me)
        .map(Person::from)?;
    if peer.hidden() || s(&v["id"]).is_empty() {
        return None;
    }
    let m = message(&v["lastMessage"], me);
    Some(Chat {
        id: text(&v["id"]),
        peer,
        text: m.body,
        at: m.at,
        unread: num(&v["unreadCount"]),
        muted: flag(&v["muted"]),
        request: v["status"] == "request",
    })
}
pub(super) fn message(v: &Value, me: &str) -> Message {
    let deleted = s(&v["$type"]).ends_with("#deletedMessageView");
    let mut own_reaction = String::new();
    let mut reactions = vec![];
    for r in arr(&v["reactions"]) {
        if r["sender"]["did"] == me {
            own_reaction = text(&r["value"])
        }
        if reactions.len() < 6 {
            reactions.push(text(&r["value"]))
        }
    }
    Message {
        id: text(&v["id"]),
        sender: text(&v["sender"]["did"]),
        at: stamp(&v["sentAt"]),
        deleted,
        body: if deleted {
            "Message deleted".into()
        } else {
            text(&v["text"])
        },
        quote: text(&v["embed"]["record"]["uri"]),
        reactions,
        own_reaction,
    }
}

//! Small view models shared by the UI, encrypted feed snapshot and RPC worker.
//! Discard unused protocol fields before adding rows to a scrolling window.
use crate::epoch;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const DISCOVER: &str =
    "at://did:plc:z72i7hdynmk6r22z27h6tvur/app.bsky.feed.generator/whats-hot";
pub const LABELER: &str = "did:plc:ar7c4by46qjdydhdevvrndac";
pub const PAGE: usize = 20;
pub const MAX_ROWS: usize = 120;
pub fn arr(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or(&[])
}
pub fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
pub fn text(v: &Value) -> String {
    s(v).chars()
        .filter(|c| {
            (!c.is_control() || matches!(c, '\n' | '\t'))
                && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
        .take(6000)
        .collect()
}
pub fn flag(v: &Value) -> bool {
    v.as_bool().unwrap_or(false)
}
pub fn num(v: &Value) -> u32 {
    v.as_u64().unwrap_or(0).min(u32::MAX as u64) as u32
}
pub fn stamp(v: &Value) -> i64 {
    chrono::DateTime::parse_from_rfc3339(s(v))
        .map(|d| d.timestamp())
        .unwrap_or(0)
}
pub fn compact(n: u32) -> String {
    let (d, suffix) = match n {
        0..=999 => return n.to_string(),
        1000..=999999 => (1000, "K"),
        _ => (1000000, "M"),
    };
    let b = n / d;
    let f = (n % d) / (d / 10);
    if f == 0 || b >= 100 {
        format!("{b}{suffix}")
    } else {
        format!("{b}.{f}{suffix}")
    }
}
pub fn age(time: i64, now: i64) -> String {
    if time <= 0 {
        return String::new();
    }
    let t = (now - time).max(0);
    match t {
        0..=59 => "now".into(),
        60..=3599 => format!("{}m", t / 60),
        3600..=86399 => format!("{}h", t / 3600),
        86400..=604799 => format!("{}d", t / 86400),
        _ => chrono::DateTime::from_timestamp(time, 0)
            .map(|d| {
                d.format(if t < 31536000 { "%b %-d" } else { "%b %Y" })
                    .to_string()
            })
            .unwrap_or_default(),
    }
}
#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subject {
    pub uri: String,
    pub cid: String,
}
impl Subject {
    pub fn from(v: &Value) -> Self {
        Self {
            uri: text(&v["uri"]),
            cid: text(&v["cid"]),
        }
    }
    pub fn json(&self) -> Value {
        json!({"uri":self.uri,"cid":self.cid})
    }
    pub fn valid(&self) -> bool {
        self.uri.starts_with("at://") && !self.cid.is_empty()
    }
    pub fn link(&self) -> String {
        let mut it = self.uri.trim_start_matches("at://").split('/');
        let did = it.next().unwrap_or("");
        let kind = match it.next() {
            Some("app.bsky.feed.post") => "post",
            Some("app.bsky.graph.list") => "lists",
            Some("app.bsky.feed.generator") => "feed",
            Some("app.bsky.graph.starterpack") => "starter-pack",
            _ => return String::new(),
        };
        let id = it.next().unwrap_or("");
        if kind == "starter-pack" {
            format!("https://bsky.app/starter-pack/{did}/{id}")
        } else {
            format!("https://bsky.app/profile/{did}/{kind}/{id}")
        }
    }
}
#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub did: String,
    pub name: String,
    pub handle: String,
    pub avatar: String,
    pub banner: String,
    pub bio: String,
    pub verified: bool,
    pub followers: u32,
    pub follows: u32,
    pub posts: u32,
    pub created: i64,
    pub following: String,
    pub followed_by: bool,
    pub muted: bool,
    pub blocking: String,
    pub blocked: bool,
    pub labels: Vec<String>,
}
fn labels(v: &Value) -> Vec<String> {
    arr(&v["labels"])
        .iter()
        .filter(|l| !flag(&l["neg"]) && (stamp(&l["exp"]) == 0 || stamp(&l["exp"]) > epoch()))
        .map(|l| text(&l["val"]))
        .filter(|s| !s.is_empty())
        .take(48)
        .collect()
}
impl Person {
    pub fn from(v: &Value) -> Self {
        let viewer = &v["viewer"];
        let mut p = Self {
            did: text(&v["did"]),
            name: text(&v["displayName"]),
            handle: text(&v["handle"]),
            avatar: text(&v["avatar"]),
            banner: text(&v["banner"]),
            bio: text(&v["description"]),
            verified: v["verification"]["verifiedStatus"] == "valid",
            followers: num(&v["followersCount"]),
            follows: num(&v["followsCount"]),
            posts: num(&v["postsCount"]),
            created: stamp(&v["createdAt"]),
            following: text(&viewer["following"]),
            followed_by: !s(&viewer["followedBy"]).is_empty(),
            muted: flag(&viewer["muted"]),
            blocking: text(&viewer["blocking"]),
            blocked: flag(&viewer["blockedBy"]) || viewer["blockingByList"].is_object(),
            labels: labels(v),
        };
        if p.name.trim().is_empty() {
            p.name = p.handle.clone()
        }
        p.name = p.name.replace(['\n', '\t'], " ");
        if p.hidden()
            || p.labels.iter().any(|l| {
                matches!(
                    l.as_str(),
                    "porn" | "sexual" | "nudity" | "graphic-media" | "!warn"
                )
            })
        {
            p.avatar.clear();
            p.banner.clear();
            p.bio.clear();
        }
        p
    }
    pub fn hidden(&self) -> bool {
        self.blocked || !self.blocking.is_empty() || self.labels.iter().any(|l| l == "!hide")
    }
}
#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Picture {
    pub thumb: String,
    pub full: String,
    pub alt: String,
    pub width: u32,
    pub height: u32,
}
impl Picture {
    pub fn from(v: &Value) -> Self {
        let thumb = text(&v["thumb"]);
        let full = if s(&v["fullsize"]).is_empty() {
            thumb.clone()
        } else {
            text(&v["fullsize"])
        };
        Self {
            thumb,
            full,
            alt: text(&v["alt"]),
            width: num(&v["aspectRatio"]["width"]),
            height: num(&v["aspectRatio"]["height"]),
        }
    }
}
#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    pub uri: String,
    pub title: String,
    pub image: String,
    pub detail: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub target: String,
}
pub fn facets(body: &str, values: &Value) -> Vec<Span> {
    let mut spans = vec![];
    for v in arr(values).iter().take(128) {
        let start = num(&v["index"]["byteStart"]) as usize;
        let end = num(&v["index"]["byteEnd"]) as usize;
        if start >= end || body.get(start..end).is_none() {
            continue;
        }
        let Some(target) = arr(&v["features"])
            .iter()
            .find_map(|f| match s(&f["$type"]) {
                "app.bsky.richtext.facet#link" if s(&f["uri"]).starts_with("https://") => {
                    Some(text(&f["uri"]))
                }
                "app.bsky.richtext.facet#mention" if s(&f["did"]).starts_with("did:") => {
                    Some(text(&f["did"]))
                }
                "app.bsky.richtext.facet#tag" if !s(&f["tag"]).is_empty() => {
                    Some(format!("#{}", s(&f["tag"])))
                }
                _ => None,
            })
        else {
            continue;
        };
        spans.push(Span { start, end, target })
    }
    spans.sort_by_key(|span| span.start);
    let mut last = 0;
    spans.retain(|span| {
        if span.start >= last {
            last = span.end;
            true
        } else {
            false
        }
    });
    spans
}
#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Post {
    pub id: Subject,
    pub root: Subject,
    pub author: Person,
    pub body: String,
    pub at: i64,
    pub spans: Vec<Span>,
    pub parent: String,
    pub context: String,
    pub images: Vec<Picture>,
    pub video: String,
    pub card: Option<Card>,
    pub quote: Option<Box<Post>>,
    pub likes: u32,
    pub reposts: u32,
    pub quotes: u32,
    pub replies: u32,
    pub liked: String,
    pub reposted: String,
    pub saved: bool,
    pub reply_disabled: bool,
    pub quote_disabled: bool,
    pub thread_muted: bool,
    pub labels: Vec<String>,
    pub tags: Vec<String>,
    pub depth: u8,
}
impl Post {
    pub fn parse(v: &Value) -> Option<Self> {
        Self::parse_at(v, 0)
    }
    fn parse_at(v: &Value, depth: u8) -> Option<Self> {
        let id = Subject::from(v);
        let author = Person::from(&v["author"]);
        if !id.valid() || author.did.is_empty() || author.hidden() {
            return None;
        }
        let r = if v["record"].is_object() {
            &v["record"]
        } else {
            &v["value"]
        };
        let viewer = &v["viewer"];
        let body = text(&r["text"]);
        let spans = if body == s(&r["text"]) {
            facets(&body, &r["facets"])
        } else {
            vec![]
        };
        let mut tags = arr(&r["tags"]).iter().map(text).take(8).collect::<Vec<_>>();
        tags.extend(
            spans
                .iter()
                .filter_map(|f| f.target.strip_prefix('#').map(str::to_owned)),
        );
        let mut post = Self {
            id,
            author,
            body,
            spans,
            tags,
            at: stamp(&r["createdAt"]).max(0),
            root: Subject::from(&r["reply"]["root"]),
            parent: text(&r["reply"]["parent"]["uri"]),
            replies: num(&v["replyCount"]),
            likes: num(&v["likeCount"]),
            reposts: num(&v["repostCount"]),
            quotes: num(&v["quoteCount"]),
            liked: text(&viewer["like"]),
            reposted: text(&viewer["repost"]),
            saved: flag(&viewer["bookmarked"]),
            reply_disabled: flag(&viewer["replyDisabled"]),
            quote_disabled: flag(&viewer["embeddingDisabled"]),
            thread_muted: flag(&viewer["threadMuted"]),
            labels: labels(v),
            ..Self::default()
        };
        post.labels.extend(post.author.labels.clone());
        post.labels.extend(
            arr(&r["labels"]["values"])
                .iter()
                .take(32)
                .map(|l| text(&l["val"])),
        );
        if post.at == 0 {
            post.at = stamp(&v["indexedAt"])
        }
        if !post.root.valid() {
            post.root = post.id.clone()
        }
        let embed = if v["embed"].is_object() {
            &v["embed"]
        } else {
            &v["embeds"][0]
        };
        let media = if embed["media"].is_object() {
            &embed["media"]
        } else {
            embed
        };
        for img in arr(&media["images"])
            .iter()
            .chain(arr(&media["items"]))
            .take(4)
        {
            let image = Picture::from(img);
            if !image.thumb.is_empty() {
                post.images.push(image)
            }
        }
        if !s(&media["playlist"]).is_empty() {
            post.video = text(&media["playlist"]);
            post.images = vec![Picture {
                thumb: text(&media["thumbnail"]),
                full: text(&media["thumbnail"]),
                ..Picture::from(media)
            }]
        }
        let ext = &media["external"];
        if let Some(uri) = ext["uri"].as_str() {
            post.card = Some(Card {
                uri: uri.into(),
                image: text(&ext["thumb"]),
                title: text(&ext["title"]),
                detail: text(&ext["description"]),
            });
        }
        let q = if embed["record"]["record"].is_object() {
            &embed["record"]["record"]
        } else {
            &embed["record"]
        };
        if q.is_object() && depth == 0 {
            if s(&q["uri"]).contains("/app.bsky.feed.post/") {
                post.quote = Self::parse_at(q, 1).map(Box::new);
                if post.quote.is_none() {
                    post.card = Some(Card {
                        title: "Quoted post unavailable".into(),
                        ..Card::default()
                    })
                }
            } else if !s(&q["uri"]).is_empty() {
                post.card = Some(Card::resource(q));
            }
        }
        Some(post)
    }
    pub fn feed(v: &Value) -> Option<Self> {
        let mut p = Self::parse(&v["post"])?;
        let by = Person::from(&v["reason"]["by"]);
        if by.hidden() || by.muted {
            return None;
        }
        if !by.did.is_empty() {
            p.context = format!("{} reposted", by.name)
        } else if s(&v["reason"]["$type"]).ends_with("#reasonPin") {
            p.context = "Pinned".into()
        } else if let Some(h) = v["reply"]["parent"]["author"]["handle"].as_str() {
            p.context = format!("Replying to @{h}")
        }
        Some(p)
    }
}
impl Card {
    pub fn resource(v: &Value) -> Self {
        let title = ["displayName", "name"]
            .iter()
            .find_map(|k| v[*k].as_str())
            .or_else(|| v["record"]["name"].as_str())
            .unwrap_or("Open on Bluesky");
        let owner = Person::from(&v["creator"]);
        Self {
            uri: text(&v["uri"]),
            title: title.into(),
            image: text(&v["avatar"]),
            detail: if !owner.handle.is_empty() {
                format!("By @{}", owner.handle)
            } else {
                text(&v["description"])
            },
        }
    }
}
#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Alert {
    pub key: String,
    pub person: Person,
    pub reason: String,
    pub subject: String,
    pub when: i64,
    pub seen: bool,
    pub count: usize,
    pub preview: String,
}
#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chat {
    pub id: String,
    pub peer: Person,
    pub text: String,
    pub at: i64,
    pub unread: u32,
    pub muted: bool,
    pub request: bool,
}
#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub sender: String,
    pub body: String,
    pub at: i64,
    pub reactions: Vec<String>,
    pub own_reaction: String,
    pub quote: String,
    pub deleted: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Item {
    Post(Box<Post>),
    Person(Person),
    Card(Card),
    Alert(Box<Alert>),
    Chat(Chat),
    Message(Message),
    Notice(String),
}
impl Item {
    pub fn key(&self) -> &str {
        match self {
            Self::Post(p) => &p.id.uri,
            Self::Person(p) => &p.did,
            Self::Card(c) => &c.uri,
            Self::Alert(a) => &a.key,
            Self::Chat(c) => &c.id,
            Self::Message(m) => &m.id,
            Self::Notice(s) => s,
        }
    }
    pub fn post(p: Post) -> Self {
        Self::Post(Box::new(p))
    }
}
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct Chunk {
    #[serde(default)]
    pub focus: String,
    pub profile: Option<Person>,
    #[serde(default)]
    pub members: std::collections::HashMap<String, String>,
    pub rows: Vec<Item>,
    pub cursor: String,
    pub fetched: i64,
}
impl Chunk {
    /// Return the number of evicted rows so the reader's visible position
    /// can be adjusted by their measured heights. Keep paging after 120.
    pub fn merge(&mut self, more: Self) -> usize {
        let mut existing = self
            .rows
            .iter()
            .map(|r| r.key().to_owned())
            .collect::<std::collections::HashSet<_>>();
        self.members.extend(more.members);
        let end = more.cursor.is_empty() || more.cursor == self.cursor;
        self.rows.extend(
            more.rows
                .into_iter()
                .filter(|row| existing.insert(row.key().to_owned())),
        );
        self.cursor = if end { String::new() } else { more.cursor };
        let dropped = self.rows.len().saturating_sub(MAX_ROWS);
        if dropped > 0 {
            self.rows.drain(..dropped);
            if !self.members.is_empty() {
                let keep = self
                    .rows
                    .iter()
                    .map(Item::key)
                    .collect::<std::collections::HashSet<_>>();
                self.members.retain(|id, _| keep.contains(id.as_str()))
            }
        }
        dropped
    }
}
#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Feed {
    pub name: String,
    pub uri: String,
}
impl Feed {
    pub fn following() -> Self {
        Self {
            name: "Following".into(),
            uri: "following".into(),
        }
    }
    pub fn discover() -> Self {
        Self {
            name: "Discover".into(),
            uri: DISCOVER.into(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stream {
    Home(String),
    Author(String, u8),
    Thread(String),
    Search(String, u8),
    Explore,
    Alerts(u8),
    Inbox(bool),
    Messages(String),
    Saved,
    Feeds(String),
    List(String),
    Starter(String),
    Lists(String),
    Packs(String),
    Followers(String),
    Following(String),
    Likes(String),
    Reposted(String),
    Quotes(String),
    Blocks,
    Mutes,
    Picks,
}
impl Stream {
    pub fn pageable(&self) -> bool {
        !matches!(
            self,
            Self::Thread(_) | Self::Explore | Self::Starter(_) | Self::Picks
        )
    }
}

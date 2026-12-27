//! Post drafts, upload-sized photos and byte-indexed rich text.
use crate::{
    http::{checked_url, Error, Result, INVALID},
    image::{self, Photo},
    model::{Person, Post, Subject},
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
use unicode_segmentation::UnicodeSegmentation;

pub const MAX_PHOTOS: usize = 4;
pub const MAX_PARTS: usize = 12;
pub const MAX_DRAFTS: usize = 24;
pub const TOO_LONG: Error = Error("Keep each post to 300 characters.");
pub fn count(text: &str) -> usize {
    text.graphemes(true).count()
}

pub fn tid() -> Result<String> {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let mut random = [0; 2];
    SystemRandom::new().fill(&mut random).map_err(|_| INVALID)?;
    let micros = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| INVALID)?
        .as_micros() as u64;
    let before = LAST
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |t| {
            Some((t + 1).max(micros))
        })
        .unwrap();
    let t = micros.max(before + 1);
    if t >= (1 << 53) {
        return Err(INVALID);
    }
    let id = (t << 10) | (u16::from_be_bytes(random) as u64 & 1023);
    Ok((0..13)
        .rev()
        .map(|i| b"234567abcdefghijklmnopqrstuvwxyz"[((id >> (i * 5)) & 31) as usize] as char)
        .collect())
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Attachment {
    pub jpg: String,
    pub width: usize,
    pub height: usize,
    pub alt: String,
}
impl Attachment {
    pub fn photo(photo: &Photo, limit: usize) -> Result<Self> {
        let bytes = photo
            .encode(limit)
            .map_err(|_| Error("That photo is too large. Try a smaller one."))?;
        Ok(Self {
            jpg: STANDARD.encode(bytes),
            width: photo.w,
            height: photo.h,
            alt: String::new(),
        })
    }
    pub fn bytes(&self) -> Result<Vec<u8>> {
        let data = STANDARD.decode(&self.jpg).map_err(|_| INVALID)?;
        if !data.starts_with(&[255, 216]) || data.len() > 1_000_000 {
            return Err(INVALID);
        }
        Ok(data)
    }
    pub fn preview(&self) -> Result<Photo> {
        image::decode(&self.bytes()?, 480).map_err(|_| INVALID)
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct LinkToPost {
    pub id: Subject,
    pub root: Subject,
    pub author: Person,
    pub body: String,
}
impl From<&Post> for LinkToPost {
    fn from(p: &Post) -> Self {
        Self {
            id: p.id.clone(),
            root: p.root.clone(),
            author: p.author.clone(),
            body: p.body.clone(),
        }
    }
}
#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Part {
    pub key: String,
    pub text: String,
    pub photos: Vec<Attachment>,
    pub quote: Option<LinkToPost>,
    pub warning: String,
}
impl Part {
    pub fn new() -> Result<Self> {
        Ok(Self {
            key: tid()?,
            ..Default::default()
        })
    }
    pub fn empty(&self) -> bool {
        self.text.trim().is_empty() && self.photos.is_empty() && self.quote.is_none()
    }
    pub fn validate(&self) -> Result<()> {
        if self.empty() {
            return Err(Error("Add some text or a photo."));
        }
        if self.text.len() > 3000 || count(&self.text) > 300 {
            return Err(TOO_LONG);
        }
        if self.photos.len() > MAX_PHOTOS
            || self
                .photos
                .iter()
                .any(|p| count(&p.alt) > 2000 || p.alt.len() > 20000)
        {
            return Err(Error("Check the photos and their descriptions."));
        }
        if self.key.len() != 13
            || !self
                .key
                .bytes()
                .all(|b| b.is_ascii_lowercase() || matches!(b, b'2'..=b'7'))
        {
            return Err(INVALID);
        }
        if !matches!(
            self.warning.as_str(),
            "" | "sexual" | "nudity" | "graphic-media" | "porn"
        ) {
            return Err(INVALID);
        }
        Ok(())
    }
}
#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Draft {
    pub id: String,
    pub reply: Option<LinkToPost>,
    pub parts: Vec<Part>,
}
impl Draft {
    pub fn new() -> Result<Self> {
        let first = Part::new()?;
        Ok(Self {
            id: first.key.clone(),
            parts: vec![first],
            reply: None,
        })
    }
    pub fn validate(&self) -> Result<()> {
        if !(1..=MAX_PARTS).contains(&self.parts.len()) {
            return Err(INVALID);
        }
        for part in &self.parts {
            part.validate()?
        }
        Ok(())
    }
    pub fn empty(&self) -> bool {
        self.parts.iter().all(Part::empty)
    }
    pub fn title(&self) -> &str {
        self.parts
            .first()
            .map(|p| p.text.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or("Photo or quote")
    }
    pub fn bytes(&self) -> usize {
        self.parts
            .iter()
            .map(|p| p.photos.iter().map(|a| a.jpg.len()).sum::<usize>())
            .sum()
    }
}

/// AT Protocol indexes refer to UTF-8 byte offsets, including after emoji.
pub fn facets(text: &str, mut resolve: impl FnMut(&str) -> Option<String>) -> Vec<Value> {
    let mut list = vec![];
    let mut mentions = std::collections::HashMap::new();
    let mut cursor = 0;
    for raw in text.split_whitespace() {
        let trimmed = raw.trim_start_matches(['(', '[', '{', '“', '‘', '"', '\'']);
        let token =
            trimmed.trim_end_matches(['.', ',', ';', ':', '!', '?', '”', '’', '"', '\'', ']', '}']);
        let mut token = token;
        while token.ends_with(')') && token.matches(')').count() > token.matches('(').count() {
            token = &token[..token.len() - 1]
        }
        let pos = cursor + text[cursor..].find(raw).unwrap_or(0);
        cursor = pos + raw.len();
        let start = pos + raw.len() - trimmed.len();
        let feature = if token.starts_with("https://") && checked_url(token).is_ok() {
            json!({"$type":"app.bsky.richtext.facet#link","uri":token})
        } else if let Some(handle) = token
            .strip_prefix('@')
            .filter(|s| s.contains('.') && crate::auth::handle(s).is_ok())
        {
            if mentions.len() >= 12 && !mentions.contains_key(handle) {
                continue;
            }
            let Some(did) = mentions.entry(handle).or_insert_with(|| resolve(handle)) else {
                continue;
            };
            json!({"$type":"app.bsky.richtext.facet#mention","did":did})
        } else if let Some(tag) = token.strip_prefix(['#', '＃']).filter(|tag| {
            !tag.is_empty()
                && tag.len() <= 640
                && count(tag) <= 64
                && tag.chars().any(char::is_alphabetic)
        }) {
            json!({"$type":"app.bsky.richtext.facet#tag","tag":tag})
        } else {
            continue;
        };
        list.push(
            json!({"index":{"byteStart":start,"byteEnd":start+token.len()},"features":[feature]}),
        );
        if list.len() == 100 {
            break;
        }
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn utf8_tags() {
        let body = "👩🏽‍💻  Hi @ada.example! #植物 (https://example.org/w(x)). @ada.example #234";
        let mut n = 0;
        let f = facets(body, |_| {
            n += 1;
            Some("did:plc:test".into())
        });
        let slices: Vec<_> = f
            .iter()
            .map(|v| {
                &body[v["index"]["byteStart"].as_u64().unwrap() as usize
                    ..v["index"]["byteEnd"].as_u64().unwrap() as usize]
            })
            .collect();
        assert_eq!(
            slices,
            [
                "@ada.example",
                "#植物",
                "https://example.org/w(x)",
                "@ada.example"
            ]
        );
        assert_eq!(n, 1);
    }
    #[test]
    fn stable_shape_and_order() {
        let mut last = String::new();
        for _ in 0..1000 {
            let next = tid().unwrap();
            assert!(next > last);
            assert_eq!(next.len(), 13);
            last = next
        }
    }
    #[test]
    fn emoji_count() {
        let mut draft = Draft::new().unwrap();
        draft.parts[0].text = "👍🏽".repeat(300);
        assert!(draft.validate().is_ok());
        draft.parts[0].text.push('x');
        assert_eq!(draft.validate(), Err(TOO_LONG));
        draft.parts[0].text = "👨‍👧‍👧".repeat(299);
        assert_eq!(draft.validate(), Err(TOO_LONG))
    }
}

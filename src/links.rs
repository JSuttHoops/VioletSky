//! Accept public Bluesky routes from rich text and the search field. Only an
//! exact bsky.app URL can become an in-app route. Never request a pasted host.
use crate::{auth::handle, http::checked_url, model::Stream};

fn actor(value: &str) -> Option<String> {
    let value = value.replace("%3A", ":").replace("%3a", ":");
    if let Some(suffix) = value.strip_prefix("did:plc:") {
        return (suffix.len() == 24
            && suffix
                .bytes()
                .all(|c| c.is_ascii_lowercase() || (b'2'..=b'7').contains(&c)))
        .then_some(value);
    }
    if let Some(domain) = value.strip_prefix("did:web:") {
        return (handle(domain).ok()? == domain).then_some(value);
    }
    let name = handle(&value).ok()?;
    (name == value.to_ascii_lowercase()).then_some(name)
}

pub fn web(target: &str) -> Option<Stream> {
    let url = checked_url(target).ok()?;
    if url.domain()? != "bsky.app" {
        return None;
    }
    let parts = url
        .path()
        .trim_end_matches('/')
        .split('/')
        .skip(1)
        .collect::<Vec<_>>();
    let (who, kind, key) = match *parts.as_slice() {
        ["profile", id] => return Some(Stream::Author(actor(id)?, 0)),
        ["profile", id, path, rkey] => (actor(id)?, path, rkey),
        ["starter-pack", id, rkey] => (actor(id)?, "starter-pack", rkey),
        _ => return None,
    };
    if key.is_empty()
        || key.len() > 512
        || key == "."
        || key == ".."
        || !key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-_~:".contains(&b))
    {
        return None;
    }
    let uri = |collection: &str| format!("at://{who}/app.bsky.{collection}/{key}");
    Some(match kind {
        "post" => Stream::Thread(uri("feed.post")),
        "feed" => Stream::Home(uri("feed.generator")),
        "lists" => Stream::List(uri("graph.list")),
        "starter-pack" => Stream::Starter(uri("graph.starterpack")),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn links_ignore_tracking_and_keep_record_keys() {
        assert_eq!(
            web("https://bsky.app/profile/Bsky.app/post/xyz?ref=test"),
            Some(Stream::Thread(
                "at://bsky.app/app.bsky.feed.post/xyz".into()
            ))
        );
        assert_eq!(
            web("https://bsky.app/profile/did%3Aweb%3Absky.app/"),
            Some(Stream::Author("did:web:bsky.app".into(), 0))
        );
        for (path, kind) in [
            ("profile/example.com/feed/abc", "feed.generator"),
            ("profile/example.com/lists/abc", "graph.list"),
            ("starter-pack/example.com/abc", "graph.starterpack"),
        ] {
            let route = web(&format!("https://bsky.app/{path}")).unwrap();
            assert!(format!("{route:?}").contains(&format!("app.bsky.{kind}/abc")))
        }
    }
    #[test]
    fn links_are_strictly_scoped() {
        for bad in [
            "http://bsky.app/profile/example.com",
            "https://bsky.app.test/profile/example.com",
            "https://bsky.app@elsewhere.example/profile/example.com",
            "https://bsky.app/profile/example.com/post/r%2Fkey",
            "https://bsky.app/profile/127.0.0.1",
            "https://bsky.app/profile/test/post/rkey",
            "https://bsky.app/profile/example.com/post/key/path",
        ] {
            assert!(web(bad).is_none(), "{bad}")
        }
    }
}

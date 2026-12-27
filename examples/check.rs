//! Opt-in connectivity check. Creates an unused authorization request, never a session.
use violetsky::{
    auth::{browser::Browser, Account, Pending},
    http::*,
};
fn main() -> Result<()> {
    let wire = Https;
    let a = Account::resolve(&wire, "bsky.app")?;
    println!("Verified public identity: {}", a.handle);
    let listener = Browser::bind()?;
    let pending = Pending::start(&wire, "", listener.port, true)?;
    assert!(pending
        .authorize
        .starts_with("https://bsky.social/oauth/authorize?"));
    println!(
        "Bluesky accepted localhost OAuth. Sign-in window: {}s.",
        pending.remaining()
    );
    use violetsky::{
        api::Api,
        model::{Item, Stream, DISCOVER},
        moderation::Policy,
    };
    let mut api = Api::new(&wire, None);
    let mut thread = None;
    for feed in [
        Stream::Home(DISCOVER.into()),
        Stream::Author(a.did, 0),
        Stream::Search("bsky".into(), 2),
        Stream::Explore,
        Stream::Picks,
    ] {
        let page = api.page(&feed, "", &Policy::default(), &[])?;
        println!(
            "{feed:?}: {} rows, paged: {}",
            page.rows.len(),
            !page.cursor.is_empty()
        );
        assert!(!page.rows.is_empty());
        if let Stream::Author(did, _) = feed {
            thread = page.rows.iter().find_map(|i| match i {
                Item::Post(p) if p.author.did == did => Some(p.id.uri.clone()),
                _ => None,
            });
        }
    }
    let page = api.page(
        &Stream::Thread(thread.ok_or(INVALID)?),
        "",
        &Policy::default(),
        &[],
    )?;
    println!("Thread: {} rows", page.rows.len());
    assert!(!page.rows.is_empty());
    let link = violetsky::links::web("https://bsky.app/profile/bsky.app/post/3n4dlnvtgi22g")
        .ok_or(INVALID)?;
    let item = api.page(&link, "", &Policy::default(), &[])?;
    assert!(item.focus.starts_with("at://did:"));
    assert!(item.rows.iter().any(|row| row.key() == item.focus));
    println!("Shared post opened by handle.");
    Ok(())
}

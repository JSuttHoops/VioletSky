use crate::{epoch, model::*};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Word {
    pub value: String,
    pub tags_only: bool,
    pub except_follows: bool,
    pub until: i64,
}
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct Policy {
    pub signed: bool,
    pub words: Vec<Word>,
    pub hidden: Vec<String>,
    pub warnings: Vec<String>,
    pub replies_off: bool,
    pub reposts_off: bool,
    pub quotes_off: bool,
    pub min_likes: u32,
    pub hide_unfollowed: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    Show,
    Warn,
    Hide,
}

impl Policy {
    pub fn from(prefs: &[Value]) -> Self {
        let mut p = Self {
            signed: true,
            ..Self::default()
        };
        for pref in prefs {
            match s(&pref["$type"]).rsplit('#').next().unwrap_or("") {
                "contentLabelPref" => match s(&pref["visibility"]) {
                    "hide" => p.hidden.push(text(&pref["label"])),
                    "warn" => p.warnings.push(text(&pref["label"])),
                    _ => (),
                },
                "mutedWordsPref" => {
                    for w in arr(&pref["items"]).iter().take(1000) {
                        let word = text(&w["value"]).trim().to_lowercase();
                        if !word.is_empty() {
                            p.words.push(Word {
                                value: word,
                                tags_only: !arr(&w["targets"]).iter().any(|t| t == "content"),
                                except_follows: w["actorTarget"] == "exclude-following",
                                until: stamp(&w["expiresAt"]),
                            })
                        }
                    }
                }
                "feedViewPref" if pref["feed"] == "home" || pref["feed"] == "following" => {
                    p.replies_off = flag(&pref["hideReplies"]);
                    p.reposts_off = flag(&pref["hideReposts"]);
                    p.quotes_off = flag(&pref["hideQuotePosts"]);
                    p.min_likes = num(&pref["hideRepliesByLikeCount"]);
                    p.hide_unfollowed = pref["hideRepliesByUnfollowed"].as_bool().unwrap_or(true);
                }
                _ => (),
            }
        }
        p
    }
    pub fn labels(&self, labels: &[String]) -> Visibility {
        let mut result = Visibility::Show;
        for l in labels {
            // No age assurance in this client. Never allow a tap to reveal restricted adult media.
            if matches!(
                l.as_str(),
                "!hide" | "porn" | "sexual" | "graphic-media" | "gore" | "csam" | "!takedown"
            ) || self.hidden.contains(l)
                || (!self.signed && l == "!no-unauthenticated")
            {
                return Visibility::Hide;
            }
            if self.warnings.contains(l)
                || matches!(
                    l.as_str(),
                    "!warn"
                        | "nudity"
                        | "graphic"
                        | "sensitive"
                        | "violence"
                        | "self-harm"
                        | "spam"
                        | "misleading"
                        | "impersonation"
                        | "scam"
                        | "harassment"
                        | "intolerance"
                )
            {
                result = Visibility::Warn
            }
        }
        result
    }
    pub fn evaluate(&self, p: &Post, local: &[String]) -> Visibility {
        if p.author.hidden() || p.author.muted || self.labels(&p.labels) == Visibility::Hide {
            return Visibility::Hide;
        }
        if !self.words.is_empty() || !local.is_empty() {
            let mut body = p.body.to_lowercase();
            for img in &p.images {
                body.push(' ');
                body += &img.alt.to_lowercase()
            }
            if let Some(card) = &p.card {
                body.push(' ');
                body += &card.title.to_lowercase();
                body.push(' ');
                body += &card.detail.to_lowercase()
            }
            let tags = p.tags.iter().map(|t| t.to_lowercase()).collect::<Vec<_>>();
            if local
                .iter()
                .any(|w| !w.is_empty() && (body.contains(w) || tags.contains(w)))
            {
                return Visibility::Hide;
            }
            if self.words.iter().any(|w| {
                (w.until == 0 || w.until > epoch())
                    && (!w.except_follows || p.author.following.is_empty())
                    && (tags.contains(&w.value) || !w.tags_only && body.contains(&w.value))
            }) {
                return Visibility::Hide;
            }
        }
        if let Some(q) = &p.quote {
            let rule = self.evaluate(q, local);
            if rule != Visibility::Show {
                return rule;
            }
        }
        self.labels(&p.labels)
    }
    pub fn hide_home(&self, p: &Post) -> bool {
        (self.reposts_off && p.context.ends_with(" reposted"))
            || (self.quotes_off && p.quote.is_some())
            || (!p.parent.is_empty()
                && (self.replies_off
                    || p.likes < self.min_likes
                    || self.hide_unfollowed && p.author.following.is_empty()))
    }
}
pub fn feeds(prefs: &[Value]) -> Vec<Feed> {
    let mut out = vec![];
    if let Some(saved) = prefs
        .iter()
        .find(|v| s(&v["$type"]).ends_with("#savedFeedsPrefV2"))
    {
        for f in arr(&saved["items"])
            .iter()
            .filter(|f| flag(&f["pinned"]))
            .take(24)
        {
            let uri = s(&f["value"]);
            let feed = match s(&f["type"]) {
                "timeline" => Feed::following(),
                "feed" if uri == DISCOVER => Feed::discover(),
                "list" | "feed" if uri.starts_with("at://") => Feed {
                    uri: uri.into(),
                    name: uri.rsplit('/').next().unwrap_or("Feed").to_owned(),
                },
                _ => continue,
            };
            if !out.iter().any(|g: &Feed| g.uri == feed.uri) {
                out.push(feed)
            }
        }
    }
    if !out.iter().any(|f| f.uri == "following") {
        out.insert(0, Feed::following())
    }
    if out.len() == 1 {
        out.push(Feed::discover())
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn policy_covers_reposts_quotes_alt_and_non_revealable_labels() {
        let policy = Policy::from(&[
            json!({"$type":"app.bsky.actor.defs#mutedWordsPref","items":[{"value":"loud","targets":["content"]}]}),
        ]);
        let mut p = Post::default();
        p.labels.push("!warn".into());
        assert_eq!(policy.evaluate(&p, &[]), Visibility::Warn);
        p.labels.push("porn".into());
        assert_eq!(policy.evaluate(&p, &[]), Visibility::Hide);
        p.labels.clear();
        let mut q = Post::default();
        q.images.push(Picture {
            alt: "LOUD speaker".into(),
            ..Picture::default()
        });
        p.quote = Some(Box::new(q));
        assert_eq!(policy.evaluate(&p, &[]), Visibility::Hide);
    }
    #[test]
    fn saved_feeds_keep_server_order_and_ignore_duplicates() {
        let v = json!({"$type":"app.bsky.actor.defs#savedFeedsPrefV2","items":[{"type":"feed","value":DISCOVER,"pinned":true},{"type":"timeline","pinned":true},{"type":"timeline","pinned":true}]});
        assert_eq!(feeds(&[v]), vec![Feed::discover(), Feed::following()]);
    }
}

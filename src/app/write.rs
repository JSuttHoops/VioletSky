//! Apply confirmed writes to all open timelines, including nested quotes.
use super::*;
fn count_on_change(number: &mut u32, was: bool, now: bool) {
    match (was, now) {
        (false, true) => *number = number.saturating_add(1),
        (true, false) => *number = number.saturating_sub(1),
        _ => (),
    }
}
fn person_change(who: &mut Person, o: &Outcome, me: &str) {
    use Outcome::*;
    match o {
        Follow(did, uri) if *did == who.did => {
            count_on_change(
                &mut who.followers,
                !who.following.is_empty(),
                !uri.is_empty(),
            );
            who.following = uri.clone()
        }
        Mute(did, on) if *did == who.did => who.muted = *on,
        Block(did, uri) if *did == who.did => {
            who.blocking = uri.clone();
            if !uri.is_empty() {
                who.avatar.clear();
                who.banner.clear();
                who.bio.clear();
                who.following.clear()
            }
        }
        Profile(name, bio) if who.did == me => {
            who.name = if name.trim().is_empty() {
                who.handle.clone()
            } else {
                name.clone()
            };
            who.bio = bio.clone()
        }
        _ => (),
    }
}
fn post_change(p: &mut Post, o: &Outcome, me: &str) -> bool {
    use Outcome::*;
    person_change(&mut p.author, o, me);
    if p.author.hidden() || p.author.muted {
        return false;
    }
    if let Some(quote) = p.quote.as_mut() {
        if !post_change(quote, o, me) {
            p.quote = None
        }
    }
    match o {
        Like(uri, id) if *uri == p.id.uri => {
            count_on_change(&mut p.likes, !p.liked.is_empty(), !id.is_empty());
            p.liked = id.clone()
        }
        Repost(uri, id) if *uri == p.id.uri => {
            count_on_change(&mut p.reposts, !p.reposted.is_empty(), !id.is_empty());
            p.reposted = id.clone()
        }
        Bookmark(uri, on) if *uri == p.id.uri => p.saved = *on,
        Thread(root, on) if *root == p.root.uri => p.thread_muted = *on,
        Deleted(uri) if *uri == p.id.uri => return false,
        _ => (),
    }
    true
}
fn update(v: &mut View, o: &Outcome, me: &str) {
    use Outcome::*;
    if let Some(person) = v.content.profile.as_mut() {
        person_change(person, o, me)
    }
    let Page::Stream(s) = &v.page else { return };
    let count = v.content.rows.len();
    // Don't apply a delayed snapshot over a newer action or moderation choice.
    v.fresh = None;
    v.content.rows.retain_mut(|row| match row {
        Item::Post(p) => post_change(p, o, me) && (!matches!(s, Stream::Saved) || p.saved),
        Item::Person(p) => {
            person_change(p, o, me);
            if let Member(list, did, uri) = o {
                if matches!(s,Stream::List(l) if l==list) && *did == p.did && uri.is_empty() {
                    return false;
                }
            }
            match s {
                Stream::Mutes => p.muted,
                Stream::Blocks => !p.blocking.is_empty(),
                _ => !p.hidden() && !p.muted,
            }
        }
        Item::Alert(a) => {
            if matches!(o, Seen) {
                a.seen = true
            }
            person_change(&mut a.person, o, me);
            !a.person.hidden() && !a.person.muted && !matches!(o,Deleted(uri) if *uri==a.subject)
        }
        Item::Chat(c) => {
            person_change(&mut c.peer, o, me);
            match o {
                Chat(id, op) if *id == c.id => match op {
                    ChatAction::Read => c.unread = 0,
                    ChatAction::Mute => c.muted = true,
                    ChatAction::Unmute => c.muted = false,
                    ChatAction::Leave | ChatAction::Accept => return false,
                },
                Message(id, m, true) if *id == c.id => {
                    c.text = m.body.clone();
                    c.at = m.at;
                }
                _ => (),
            }
            !c.peer.hidden()
        }
        _ => true,
    });
    if count != v.content.rows.len()
        || matches!(
            o,
            Deleted(_) | Block(..) | Mute(..) | Profile(..) | Message(..)
        )
    {
        v.heights.clear()
    }
    if let (Message(id, m, sent), Stream::Messages(current)) = (o, s) {
        if current == id {
            if let Some(Item::Message(old)) = v.content.rows.iter_mut().find(|r| r.key() == m.id) {
                *old = (**m).clone()
            } else if *sent {
                v.content.rows.insert(0, Item::Message((**m).clone()));
                v.content.rows.truncate(MAX_ROWS)
            }
            if *sent {
                v.y = 0
            }
        }
    }
}
impl App {
    pub(super) fn applied(&mut self, o: Outcome) {
        use Outcome::*;
        let did = self.user.profile.did.clone();
        person_change(&mut self.user.profile, &o, &did);
        for p in &mut self.others {
            person_change(p, &o, &did)
        }
        for view in self
            .tabs
            .iter_mut()
            .flatten()
            .chain(self.saved_tabs.values_mut())
        {
            update(view, &o, &did)
        }
        match o {
            Follow(_, ref uri) => {
                if uri.is_empty() {
                    self.user.profile.follows = self.user.profile.follows.saturating_sub(1)
                } else {
                    self.user.profile.follows = self.user.profile.follows.saturating_add(1)
                }
            }
            Published(id) => self.published(id),
            Reported => {
                if matches!(self.view().page, Page::Report(_)) {
                    self.back()
                }
                self.report.zeroize();
                self.notify("Report sent to Bluesky")
            }
            Profile(..) => {
                if self.view().page == Page::ProfileEdit {
                    self.back();
                    self.load(false)
                }
                self.editor = Editor::default();
                self.profile_request = self.issue(Job::Profile);
                self.notify("Profile updated")
            }
            Conversation(c) => {
                if matches!(self.view().page, Page::Contacts(_)) {
                    self.back()
                }
                let post = self.share.take();
                self.open_chat(*c, post)
            }
            Message(_, _, true) => self.outbox = None,
            Chat(id, op) => {
                if let Some(c) = self.channel.as_mut().filter(|c| c.id == id) {
                    match op {
                        ChatAction::Leave => {
                            self.back();
                            self.notify("Left conversation")
                        }
                        ChatAction::Read => {
                            self.messages = self.messages.saturating_sub(c.unread);
                            c.unread = 0
                        }
                        ChatAction::Mute => c.muted = true,
                        ChatAction::Unmute => c.muted = false,
                        ChatAction::Accept => c.request = false,
                    }
                }
            }
            NewList(c) => {
                if self.view().page == Page::NewList {
                    self.back();
                    self.load(false);
                    self.go(&c.uri)
                }
                self.notify("List created")
            }
            Member(_, _, uri) => {
                if !uri.is_empty() && matches!(self.view().page, Page::Contacts(_)) {
                    self.back();
                    self.load(false)
                }
                self.notify(if uri.is_empty() {
                    "Removed from list"
                } else {
                    "Added to list"
                })
            }
            Seen => {
                self.unread = 0;
                self.notify("Notifications marked as read")
            }
            Bookmark(_, on) => self.notify(if on {
                "Post saved"
            } else {
                "Removed from saved posts"
            }),
            Deleted(uri) => {
                if matches!(&self.view().page,Page::Stream(Stream::Thread(id)) if id==&uri) {
                    self.back()
                }
                self.notify("Post deleted")
            }
            Block(_, uri) => {
                self.forget_media = true;
                if uri.is_empty() {
                    self.load(false)
                }
                self.notify(if uri.is_empty() {
                    "Account unblocked"
                } else {
                    "Account blocked"
                })
            }
            Mute(_, on) => {
                if !on {
                    self.load(false)
                }
                self.notify(if on {
                    "Account muted"
                } else {
                    "Account unmuted"
                })
            }
            Thread(_, on) => self.notify(if on { "Thread muted" } else { "Thread unmuted" }),
            _ => (),
        }
    }
}

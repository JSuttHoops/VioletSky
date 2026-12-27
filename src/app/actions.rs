use super::*;
pub const REACTIONS: [&str; 6] = ["❤️", "👍", "😂", "😮", "😢", "🔥"];
impl App {
    pub(super) fn change(&mut self, kind: Pending, action: Change) {
        self.sheet = None;
        if self.preview || self.user.profile.did.is_empty() {
            self.notify(SIGN_IN.0);
            return;
        }
        if self.pending(&kind) {
            return;
        }
        let id = self.issue(Job::Change {
            owner: self.user.profile.did.clone(),
            action: Box::new(action),
        });
        self.active.insert(id, kind);
    }
    pub(super) fn confirm(&mut self, label: &str, action: Action) {
        self.field = None;
        self.sheet = Some(Sheet::Confirm(label.into(), Box::new(action)))
    }
    fn reporting(&mut self, subject: Subject) {
        self.report.clear();
        self.report_kind = 0;
        self.push(Page::Report(subject))
    }
    pub(super) fn row(&mut self, i: usize, op: Op) {
        let Some(row) = self.view().content.rows.get(i).cloned() else {
            return;
        };
        self.sheet = None;
        if let Item::Post(p) = row {
            let key = Pending::Post(p.id.uri.clone());
            match op {
                Op::Open => self.go(&p.id.uri),
                Op::Menu => self.sheet = Some(Sheet::Post(i)),
                Op::Repost => self.sheet = Some(Sheet::Repost(i)),
                Op::Share => self.sheet = Some(Sheet::Share(i)),
                Op::Reveal => {
                    self.view_mut().revealed.insert(p.id.uri);
                    self.view_mut().heights.clear();
                }
                Op::Like => self.change(key, Change::Like(p.id, p.liked)),
                Op::Save => self.change(key, Change::Bookmark(p.id, !p.saved)),
                Op::ConfirmRepost => self.change(key, Change::Repost(p.id, p.reposted)),
                Op::Reply if !p.reply_disabled => self.compose(Some(p.as_ref().into()), None),
                Op::Quote if !p.quote_disabled => self.compose(None, Some(p.as_ref().into())),
                Op::Send => self.contacts(Contact::Share(p.id)),
                Op::Thread => self.change(key, Change::Thread(p.root.uri, !p.thread_muted)),
                Op::Delete if p.author.did == self.user.profile.did => {
                    self.change(key, Change::Delete(p.id))
                }
                Op::Mute | Op::Block => self.person(p.author, op),
                Op::Report => self.reporting(p.id),
                Op::Hide => {
                    self.view_mut().content.rows.remove(i);
                }
                _ => (),
            }
            return;
        }
        match (row, op) {
            (Item::Person(p), Op::Open) => self.go(&p.did),
            (Item::Person(p), Op::Unlist) => {
                if let Page::Stream(Stream::List(list)) = self.view().page.clone() {
                    if let Some(item) = self.view().content.members.get(&p.did).cloned() {
                        self.change(Pending::Lists, Change::RemoveMember(list, p.did, item))
                    }
                }
            }
            (Item::Person(p), op) => self.person(p, op),
            (Item::Card(c), Op::Open) => self.go(&c.uri),
            (Item::Card(c), Op::Pin) => self.pin(Feed {
                uri: c.uri,
                name: c.title,
            }),
            (Item::Chat(c), Op::Open) => self.open_chat(c, None),
            (Item::Alert(a), Op::Open) => self.go(&a.subject),
            (Item::Message(_), Op::Menu) => self.sheet = Some(Sheet::Message(i)),
            _ => (),
        }
    }
    pub(super) fn profile(&mut self, op: Op) {
        if let Some(person) = self.view().content.profile.clone() {
            self.sheet = None;
            self.person(person, op)
        }
    }
    fn person(&mut self, p: Person, op: Op) {
        let me = self.user.profile.did == p.did;
        let key = Pending::Actor(p.did.clone());
        match op {
            Op::Menu => self.sheet = Some(Sheet::Profile),
            Op::Share => {
                self.sheet = Some(Sheet::Link(format!(
                    "https://bsky.app/profile/{}",
                    p.handle
                )))
            }
            Op::Chat if !me => self.start_chat(p.did, None),
            Op::Follow if me => {
                self.name = p.name;
                self.bio = p.bio;
                self.editor = Editor::default();
                self.push(Page::ProfileEdit)
            }
            Op::Follow if !p.blocking.is_empty() => {
                self.change(key, Change::Block(p.did, p.blocking))
            }
            Op::Follow if p.muted && matches!(self.view().page, Page::Stream(Stream::Mutes)) => {
                self.change(key, Change::Mute(p.did, false))
            }
            Op::Follow => self.change(key, Change::Follow(p.did, p.following)),
            Op::Mute if !me => self.change(key, Change::Mute(p.did, !p.muted)),
            Op::Block if !me => self.change(key, Change::Block(p.did, p.blocking)),
            Op::Report if !me => self.reporting(Subject {
                uri: p.did,
                cid: String::new(),
            }),
            _ => (),
        }
    }
    pub(super) fn pin(&mut self, feed: Feed) {
        if feed.uri == "following" || !feed.uri.starts_with("at://") {
            return;
        }
        let pinned = self.feeds.iter().any(|f| f.uri == feed.uri);
        let settings = &mut self.user.settings;
        if pinned {
            settings.local_feeds.retain(|f| f.uri != feed.uri);
            settings.hidden_feeds.push(feed.uri.clone());
            settings.feed_order.retain(|id| id != &feed.uri);
        } else {
            if self.feeds.len() >= 32 {
                self.notify("Unpin a feed first.");
                return;
            }
            settings.hidden_feeds.retain(|id| id != &feed.uri);
            settings.local_feeds.push(feed);
        }
        self.reload_tabs();
        self.notify(if pinned {
            "Unpinned from Home"
        } else {
            "Pinned to Home"
        })
    }
    pub(super) fn reorder(&mut self, i: usize) {
        if i < 2 || i >= self.feeds.len() {
            return;
        }
        self.feeds.swap(i - 1, i);
        self.user.settings.feed_order = self.feeds.iter().map(|f| f.uri.clone()).collect();
        self.reload_tabs()
    }
    fn reload_tabs(&mut self) {
        self.feeds = self.user.feeds();
        self.saved_tabs.clear();
        let current = &self.tabs[0][0].page;
        if let Some(i) = self
            .feeds
            .iter()
            .position(|f| *current == Page::Stream(Stream::Home(f.uri.clone())))
        {
            self.feed_index = i
        } else {
            self.feed_index = 0;
            self.tabs[0][0] = View::stream(Stream::Home("following".into()));
            self.load_home_if_needed()
        }
        self.save_settings();
    }
    pub(super) fn toggle_access(&mut self) {
        self.sheet = None;
        if self.preview {
            self.notify(SIGN_IN.0);
            return;
        }
        if !self.user.chat && !self.user.chat_granted {
            self.act(Action::Login);
            self.handle = self.user.profile.handle.clone();
            self.chat = true;
            return;
        }
        if !self.pending(&Pending::Access) {
            let id = self.issue(Job::Messages(!self.user.chat));
            self.active.insert(id, Pending::Access);
        }
    }
    pub(super) fn contacts(&mut self, purpose: Contact) {
        if !matches!(purpose, Contact::List(_)) && !self.user.chat {
            self.sheet = Some(Sheet::ChatAccess);
            return;
        }
        self.recipient.clear();
        self.push(Page::Contacts(purpose));
        self.field = Some(Field::Recipient);
    }
    pub(super) fn contact(&mut self, i: usize) {
        let Some(p) = self.suggestions.get(i).cloned() else {
            return;
        };
        match self.view().page.clone() {
            Page::Contacts(Contact::Message) => self.start_chat(p.did, None),
            Page::Contacts(Contact::Share(id)) => self.start_chat(p.did, Some(id)),
            Page::Contacts(Contact::List(list)) => {
                self.change(Pending::Lists, Change::AddMember(list, p.did))
            }
            Page::Compose => {
                let start = self.input.rfind('@').unwrap_or(self.input.len());
                self.input.truncate(start);
                self.input.push_str(&format!("@{} ", p.handle));
                self.suggestions.clear();
                self.edited()
            }
            _ => self.go(&p.did),
        }
    }
    fn start_chat(&mut self, did: String, post: Option<Subject>) {
        if !self.user.chat {
            self.sheet = Some(Sheet::ChatAccess);
            return;
        }
        if self.pending(&Pending::Chat) {
            return;
        }
        self.share = post;
        self.change(Pending::Chat, Change::StartChat(did))
    }
    pub(super) fn open_chat(&mut self, chat: Chat, post: Option<Subject>) {
        if !self.user.chat {
            return;
        }
        // Input, pending shares and the active DM recipient are owned together.
        // Keep only one conversation page, even when opened from another tab.
        for stack in &mut self.tabs {
            if let Some(i) = stack
                .iter()
                .position(|v| matches!(v.page, Page::Stream(Stream::Messages(_))))
            {
                stack.truncate(i.max(1));
            }
        }
        self.message.zeroize();
        self.share = post;
        self.push(Page::Stream(Stream::Messages(chat.id.clone())));
        self.channel = Some(chat)
    }
    pub(super) fn send(&mut self) {
        let Some(c) = &self.channel else { return };
        if c.request || self.message.trim().is_empty() && self.share.is_none() {
            return;
        }
        if self.preview || self.pending(&Pending::Send) || !self.user.chat {
            return;
        }
        let id = c.id.clone();
        if !matches!(&self.view().page,Page::Stream(Stream::Messages(current)) if current==&id) {
            return;
        }
        let line = Zeroizing::new(std::mem::take(&mut self.message));
        let attachment = self.share.take();
        self.change(
            Pending::Send,
            Change::Send(id.clone(), line.to_string(), attachment.clone()),
        );
        self.outbox = Some((id, line, attachment));
        self.view_mut().y = 0;
    }
    pub(super) fn chat_action(&mut self, op: ChatAction) {
        if let Some(c) = &self.channel {
            self.change(Pending::Chat, Change::Chat(c.id.clone(), op))
        }
    }
    pub(super) fn react(&mut self, i: usize, k: u8) {
        if let (Some(c), Some(Item::Message(m)), Some(emoji)) = (
            &self.channel,
            self.view().content.rows.get(i),
            REACTIONS.get(k as usize),
        ) {
            if !m.deleted {
                self.change(
                    Pending::Chat,
                    Change::React {
                        chat: c.id.clone(),
                        id: m.id.clone(),
                        value: emoji.to_string(),
                        remove: m.own_reaction == *emoji,
                    },
                )
            }
        }
    }
    pub(super) fn delete_message(&mut self, i: usize) {
        if let (Some(c), Some(Item::Message(m))) = (&self.channel, self.view().content.rows.get(i))
        {
            self.change(
                Pending::Chat,
                Change::DeleteMessage(c.id.clone(), m.id.clone()),
            )
        }
    }
    pub(super) fn new_list(&mut self) {
        self.change(Pending::Lists, Change::NewList(self.list.trim().to_owned()))
    }
}

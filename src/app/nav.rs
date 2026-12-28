use super::*;
impl App {
    pub(super) fn load(&mut self, more: bool) {
        let v = self.view();
        if v.loading.is_some() {
            return;
        }
        let Page::Stream(s) = &v.page else { return };
        if matches!(s, Stream::Inbox(_) | Stream::Messages(_)) && !self.user.chat {
            return;
        }
        let stream = s.clone();
        let cursor = if more {
            if v.content.cursor.is_empty() {
                return;
            }
            v.content.cursor.clone()
        } else {
            String::new()
        };
        if matches!(&stream, Stream::Inbox(_) | Stream::Messages(_)) {
            self.next_chat = self.now
                + if self.settings().data_saver {
                    60_000
                } else {
                    18_000
                }
        }
        let id = self.issue(Job::Page(stream, cursor));
        self.view_mut().error = None;
        self.view_mut().loading = Some(id);
        self.dirty = true;
    }
    pub(super) fn load_home_if_needed(&mut self) {
        let v = &self.tabs[0][0];
        if self.feed_index != 0 || v.loading.is_some() || v.last > 0 {
            return;
        }
        let id = self.issue(Job::Page(Stream::Home("following".into()), String::new()));
        self.tabs[0][0].loading = Some(id);
    }
    pub(super) fn push(&mut self, page: Page) {
        self.sheet = None;
        self.field = None;
        self.slide = 1;
        self.suggestions.clear();
        self.suggest_request = 0;
        self.suggest_at = 0;
        if self.view().page == page {
            self.view_mut().y = 0;
            return;
        }
        let stack = &mut self.tabs[self.tab];
        if stack.len() >= 8 {
            stack.remove(1);
        }
        stack.push(View::new(page));
        self.load(false)
    }
    fn replace(&mut self, stream: Stream) {
        self.sheet = None;
        self.field = None;
        self.suggestions.clear();
        *self.view_mut() = View::stream(stream);
        self.load(false)
    }
    pub(super) fn back(&mut self) {
        if self.sheet.is_some() {
            self.scrub = None;
            self.sheet = None;
            return;
        }
        if let Some(gate) = self.gate {
            self.error = None;
            match gate {
                Gate::Waiting => self.cancel_auth(),
                Gate::Recover => {
                    self.gate = Some(Gate::Loading);
                    self.gate_job(Job::Boot)
                }
                Gate::Welcome if self.challenge && !self.occupied => {
                    self.challenge = false;
                    self.clean_secrets();
                    self.field = None
                }
                Gate::Remember if !self.occupied => {
                    self.clean_secrets();
                    self.gate = None;
                    self.field = None
                }
                Gate::Welcome if !self.others.is_empty() && !self.occupied => {
                    self.clean_secrets();
                    self.field = None;
                    self.gate = None
                }
                _ => self.field = None,
            }
            return;
        }
        if self.view().page == Page::ThemeEditor {
            if self.studio.busy() {
                return;
            }
            if self.field.take().is_some() {
                return;
            }
            if self.studio.modified() {
                self.sheet = Some(Sheet::Confirm(
                    "Discard changes".into(),
                    Box::new(Action::Theme(ThemeAction::Discard)),
                ));
                return;
            }
        }
        if self.view().page == Page::ThemeImport {
            if self.field.take().is_some() {
                return;
            }
            if !self.studio.document.is_empty() {
                self.sheet = Some(Sheet::Confirm(
                    "Discard theme JSON".into(),
                    Box::new(Action::Theme(ThemeAction::Discard)),
                ));
                return;
            }
        }
        if self.view().page == Page::Themes {
            self.studio = Studio::default()
        }
        if self.view().page == Page::Camera {
            self.editor.live = None;
            self.editor.flip = false;
            self.editor.camera_error = None
        }
        if self.view().page == Page::Compose && self.pending(&Pending::Publish) {
            self.notify("Sending your post…");
            return;
        }
        if self.view().page == Page::Compose && self.field == Some(Field::Alt) {
            self.edit_action(Edit::SaveAlt);
            return;
        }
        if self.view().page == Page::Compose && !self.editor.draft.parts.is_empty() {
            self.sync_part();
            if !self.editor.draft.empty() {
                self.sheet = Some(Sheet::Discard);
                self.field = None;
                return;
            }
            self.editor = Editor::default();
        }
        if matches!(self.view().page, Page::Stream(Stream::Messages(_))) {
            self.message.zeroize();
            self.share = None;
            self.channel = None;
        }
        self.field = None;
        self.suggestions.clear();
        self.suggest_request = 0;
        if self.tabs[self.tab].len() > 1 {
            self.tabs[self.tab].pop();
            self.slide = -1
        } else if self.tab != 0 {
            self.tab = 0
        }
    }
    fn choose_feed(&mut self, i: usize) {
        if i >= self.feeds.len() {
            return;
        }
        self.sheet = None;
        self.field = None;
        self.tab = 0;
        self.tabs[0].truncate(1);
        if self.feed_index == i {
            self.view_mut().y = 0;
            self.load(false);
            return;
        }
        let f = &self.feeds[i];
        let s = if f.uri == "preview:official" {
            Stream::Author("bsky.app".into(), 0)
        } else {
            Stream::Home(f.uri.clone())
        };
        let view = self
            .saved_tabs
            .remove(&i)
            .filter(|v| v.page == Page::Stream(s.clone()))
            .unwrap_or_else(|| View::stream(s));
        let old = std::mem::replace(&mut self.tabs[0][0], view);
        if self.saved_tabs.len() >= 3 {
            self.saved_tabs.clear()
        }
        self.saved_tabs.insert(self.feed_index, old);
        self.feed_index = i;
        if self.view().last == 0 || self.now.saturating_sub(self.view().last) > 180_000 {
            self.load(false)
        }
    }
    pub(super) fn choose_tab(&mut self, i: usize) {
        if i >= 5 {
            return;
        }
        self.sheet = None;
        self.field = None;
        self.suggestions.clear();
        if self.tab == i {
            if self.tabs[i].len() > 1 {
                self.tabs[i].truncate(1);
                return;
            }
            if i == 1 {
                self.field = Some(Field::Search);
                return;
            }
            self.view_mut().y = 0;
            self.load(false);
            return;
        }
        self.tab = i;
        if self.view().last == 0
            || self.now.saturating_sub(self.view().last)
                > if matches!(i, 2 | 3) { 30_000 } else { 180_000 }
        {
            self.load(false)
        }
    }
    fn choose_view(&mut self, k: u8) {
        let Page::Stream(s) = self.view().page.clone() else {
            return;
        };
        self.replace(match s {
            Stream::Author(a, _) => Stream::Author(a, k),
            Stream::Search(q, _) => Stream::Search(q, k),
            Stream::Alerts(_) => Stream::Alerts(k),
            Stream::Inbox(_) => Stream::Inbox(k != 0),
            _ => return,
        })
    }
    pub(super) fn go(&mut self, target: &str) {
        self.sheet = None;
        if let Some(stream) = crate::links::web(target) {
            self.push(Page::Stream(stream))
        } else if target.starts_with("did:") {
            self.push(Page::Stream(Stream::Author(target.into(), 0)))
        } else if let Some(q) = target
            .strip_prefix("search:")
            .or_else(|| target.strip_prefix('#').map(|_| target))
        {
            self.query = q.into();
            self.push(Page::Stream(Stream::Search(q.into(), 0)))
        } else if let Some(uri) = target.strip_prefix("feed:") {
            self.push(Page::Stream(Stream::Home(uri.into())))
        } else if target.starts_with("at://") {
            let s = if target.contains("/app.bsky.feed.post/") {
                Stream::Thread(target.into())
            } else if target.contains("/app.bsky.graph.list/") {
                Stream::List(target.into())
            } else if target.contains("/app.bsky.graph.starterpack/") {
                Stream::Starter(target.into())
            } else if target.contains("/app.bsky.feed.generator/") {
                Stream::Home(target.into())
            } else {
                return;
            };
            self.push(Page::Stream(s))
        } else if crate::http::checked_url(target).is_ok() {
            self.sheet = Some(Sheet::Link(target.into()))
        }
    }
    pub fn submit(&mut self) {
        if self.occupied {
            return;
        }
        if let Some(gate) = self.gate {
            match gate {
                Gate::Welcome => {
                    if self.handle.trim().is_empty() {
                        self.field = Some(Field::Handle);
                        self.error = Some(Error("Enter your handle or email."));
                        return;
                    }
                    if self.password.is_empty() {
                        self.challenge = false;
                        self.field = Some(Field::Password);
                        self.error = Some(Error("Enter your Bluesky password."));
                        return;
                    }
                    if self.challenge && self.factor.trim().is_empty() {
                        self.field = Some(Field::Factor);
                        return;
                    }
                    self.challenge_until = 0;
                    let factor = std::mem::take(&mut self.factor);
                    let pass = std::mem::take(&mut self.password);
                    self.challenge = false;
                    self.gate_job(Job::Password {
                        handle: self.handle.trim().into(),
                        pass,
                        factor,
                        chat: self.chat,
                    });
                }
                Gate::Remember => {
                    if self.field == Some(Field::Local) {
                        self.field = Some(Field::Confirm);
                        return;
                    }
                    if self.pass.as_str() != self.confirm.as_str() {
                        self.error = Some(Error("The passphrases don’t match."));
                        self.confirm.zeroize();
                        return;
                    }
                    self.confirm.zeroize();
                    let pass = std::mem::take(&mut self.pass);
                    self.gate_job(Job::Remember(pass));
                }
                Gate::Unlock => {
                    let pass = std::mem::take(&mut self.pass);
                    self.gate_job(Job::Unlock(pass))
                }
                Gate::Failed => {
                    self.gate = Some(Gate::Loading);
                    self.gate_job(Job::Boot)
                }
                _ => (),
            }
            return;
        }
        match self.field {
            Some(Field::ThemeName | Field::ThemeHex | Field::ThemeDocument) => self.theme_input(),
            Some(Field::Message) => self.send(),
            Some(Field::Recipient) => {
                if !self.suggestions.is_empty() {
                    self.contact(0)
                }
            }
            Some(Field::Alt) => self.edit_action(Edit::SaveAlt),
            Some(Field::List) => self.new_list(),
            Some(Field::Search) => {
                let q = self.query.trim().to_string();
                if q.is_empty() {
                    self.replace(Stream::Explore)
                } else if let Some(stream) = crate::links::web(&q) {
                    self.push(Page::Stream(stream))
                } else {
                    self.replace(Stream::Search(q, if self.preview { 2 } else { 0 }))
                }
            }
            Some(Field::Word) => {
                let word = self.words.trim().to_lowercase();
                if !word.is_empty()
                    && self.user.settings.words.len() < 100
                    && !self.user.settings.words.contains(&word)
                {
                    self.user.settings.words.push(word);
                    self.save_settings()
                }
                self.words.clear();
                self.field = None
            }
            _ => self.field = None,
        }
    }
    pub fn act(&mut self, action: Action) {
        use Action as A;
        self.dirty = true;
        self.changed = self.now;
        self.pulse = Some((action.clone(), self.now));
        self.slide = 0;
        if self.occupied && !matches!(action, A::Back | A::Close | A::None) {
            return;
        }
        // State changes that need a network reply get feedback on confirmation.
        self.feedback = match &action {
            A::Setting(_) | A::ToggleChat | A::Theme(ThemeAction::Apply(_)) => Some("commit"),
            A::Tab(_) | A::View(_) | A::Feed(_) | A::Theme(ThemeAction::Select(_)) => Some("tick"),
            A::Submit
            | A::NewPost
            | A::NewChat
            | A::Video(_)
            | A::Play(_)
            | A::Refresh
            | A::Send => Some("press"),
            A::Sheet(sheet) if matches!(**sheet, Sheet::SignOut) => Some("warning"),
            _ => None,
        };
        match action {
            A::None => (),
            A::Back => self.back(),
            A::Play(clip) => self.play_clip(clip, false),
            A::Expand(clip) => self.play_clip(clip, true),
            A::Scrub(..) => (),
            A::Video(control) => {
                if let Some(p) = self.player.as_mut() {
                    self.scrub = None;
                    p.control(control)
                }
            }
            A::Close => {
                self.scrub = None;
                self.sheet = None;
                self.field = None
            }
            A::ToggleChat => self.chat = !self.chat,
            A::OAuth(computer) => self.start_auth(computer),
            A::CancelFactor => {
                self.challenge = false;
                self.error = None;
                self.clean_secrets();
                self.field = Some(Field::Password)
            }
            A::Submit => self.submit(),
            A::Later => {
                self.gate = None;
                self.clean_secrets();
                self.field = None
            }
            A::Focus(f) => {
                self.field = Some(f);
                self.error = None
            }
            A::HideKeys => {
                self.field = None;
                self.suggestions.clear();
                self.suggest_request = 0;
                self.suggest_at = 0
            }
            A::Refresh => {
                self.view_mut().y = 0;
                if let Some(ready) = self.view_mut().fresh.take() {
                    self.view_mut().first_page(*ready)
                } else {
                    self.load(false)
                }
            }
            A::More => self.load(true),
            A::Tab(i) => self.choose_tab(i),
            A::Feed(i) => self.choose_feed(i),
            A::View(k) => self.choose_view(k),
            A::Push(page) => {
                self.push(page);
                if self.view().page == Page::NewList {
                    self.list.clear();
                    self.field = Some(Field::List)
                }
            }
            A::Open(s) => self.push(Page::Stream(s)),
            A::Drawer => self.sheet = Some(Sheet::Drawer),
            A::Sheet(sheet) => {
                self.sheet = Some(*sheet);
                self.field = None
            }
            A::Go(uri) => self.go(&uri),
            A::Row(i, op) => self.row(i, op),
            A::Profile(op) => self.profile(op),
            A::Login => {
                self.clean_secrets();
                self.challenge = false;
                self.chat = true;
                self.gate = Some(Gate::Welcome);
                self.sheet = None;
                self.handle.clear();
                self.error = None
            }
            A::Switch(did) => {
                self.sheet = None;
                self.gate = Some(Gate::Loading);
                self.gate_job(Job::Switch(did))
            }
            A::Recover if matches!(self.gate, Some(Gate::Failed | Gate::Unlock)) => {
                self.clean_secrets();
                self.error = None;
                self.field = None;
                self.gate = Some(Gate::Recover)
            }
            A::Forget if self.gate == Some(Gate::Recover) => {
                self.gate = Some(Gate::Loading);
                self.gate_job(Job::Forget)
            }
            A::Forget | A::Recover => (),
            A::SignOut => {
                self.sheet = None;
                self.gate = Some(Gate::Loading);
                self.gate_job(Job::SignOut)
            }
            A::Remember => {
                self.gate = Some(Gate::Remember);
                self.field = Some(Field::Local);
                self.sheet = None
            }
            A::Theme(op) => self.theme_action(op),
            A::Setting(i) => {
                let pref = &mut self.user.settings;
                if pref.follow_system && matches!(i, 3..=6) {
                    return;
                }
                match i {
                    0..=2 => {
                        pref.follow_system = false;
                        pref.theme = i;
                        pref.custom_theme = None
                    }
                    3..=5 => pref.text_size = i - 3,
                    6 => pref.reduced = !pref.reduced,
                    7 => pref.data_saver = !pref.data_saver,
                    8 => pref.quiet = !pref.quiet,
                    9 => pref.hide_replies = !pref.hide_replies,
                    10 => pref.hide_reposts = !pref.hide_reposts,
                    11 => pref.disable_autoplay = !pref.disable_autoplay,
                    12 => pref.follow_system = !pref.follow_system,
                    _ => return,
                }
                if i == 11 {
                    self.autoplay_suspended = false;
                    self.stop_video()
                }
                self.save_settings();
                if matches!(i, 9 | 10) {
                    self.tabs[0][0].last = 0;
                    self.load_home_if_needed()
                }
            }
            A::RemoveWord(i) => {
                if i < self.user.settings.words.len() {
                    self.user.settings.words.remove(i);
                    self.save_settings()
                }
            }
            A::NewPost => self.compose(None, None),
            A::NewChat => self.contacts(Contact::Message),
            A::AddToList => {
                if let Page::Stream(Stream::List(uri)) = self.view().page.clone() {
                    self.contacts(Contact::List(uri))
                }
            }
            A::Contact(i) => self.contact(i),
            A::Edit(edit) => self.edit_action(edit),
            A::Send => self.send(),
            A::ClearSearch => {
                self.query.clear();
                self.replace(Stream::Explore);
                self.field = Some(Field::Search)
            }
            A::MarkSeen => self.change(Pending::Seen, Change::Seen(crate::timestamp())),
            A::EnableChat => self.toggle_access(),
            A::Chat(op) => self.chat_action(op),
            A::Emoji(i, k) => self.react(i, k),
            A::DeleteMessage(i) => self.delete_message(i),
            A::FileReport(i) => {
                self.report_kind = i;
                self.field = None
            }
            A::SubmitReport => {
                if let Page::Report(subject) = self.view().page.clone() {
                    self.change(
                        Pending::Report,
                        Change::Report(subject, self.report_kind, self.report.clone()),
                    )
                }
            }
            A::CreateList => self.new_list(),
            A::Unpin(i) => {
                if let Some(f) = self.feeds.get(i).cloned() {
                    self.pin(f)
                }
            }
            A::Reorder(i) => self.reorder(i),
            #[cfg(feature = "emulator-tests")]
            A::Preview => self.gate_job(Job::Preview),
        }
    }
}

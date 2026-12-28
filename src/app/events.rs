use super::*;
impl App {
    fn authenticated(&mut self, mut state: State) {
        let resume = self.returning && self.user.profile.did == state.current.profile.did;
        self.returning = false;
        self.preview = state.mode.is_none();
        self.mode = state.mode.unwrap_or(Mode::Memory);
        self.user = state.current;
        self.chat = self.user.chat;
        self.others = state.others;
        self.feeds = self.user.feeds();
        self.gate = None;
        self.occupied = false;
        self.error = None;
        self.cancel = None;
        self.browser = None;
        self.clean_secrets();
        self.challenge = false;
        self.field = None;
        if !resume {
            self.reset_account();
            self.drafts = state.drafts;
            if state.drafts_damaged {
                self.notify("Couldn’t read your drafts. Other data is intact.")
            }
            if let Some(cache) = state.cache.take() {
                self.view_mut().content = cache;
            }
        }
        if self.preview {
            self.feeds = vec![
                Feed::discover(),
                Feed {
                    name: "Bluesky".into(),
                    uri: "preview:official".into(),
                },
            ];
            self.tabs[0][0] = View::stream(Stream::Home(DISCOVER.into()));
            // The public test build starts at Search so the tester can open
            // a specific post without autoplaying an unrelated Discover clip.
            self.tab = 1;
            self.load(false);
        } else {
            if self.mode == Mode::Memory && !resume {
                self.notify("Session only  ·  Save in Accounts")
            }
            self.profile_request = self.issue(Job::Profile);
        }
        if self.hidden && self.gate.is_none() {
            self.background()
        }
        self.next_poll = self.now + 1800;
        self.changed = self.now;
    }
    fn reset_account(&mut self) {
        self.stop_video();
        self.autoplay_suspended = false;
        self.tab = 0;
        self.tabs = tabs(&self.user);
        self.feed_index = 0;
        self.saved_tabs.clear();
        self.sheet = None;
        self.query.clear();
        self.input.zeroize();
        self.message.zeroize();
        self.alt.zeroize();
        self.bio.clear();
        self.name.clear();
        self.report.zeroize();
        self.recipient.clear();
        self.words.clear();
        self.suggestions.clear();
        self.handle.clear();
        self.active.clear();
        self.outbox = None;
        self.editor = Editor::default();
        self.studio = Studio::default();
        self.drafts.clear();
        self.channel = None;
        self.share = None;
        self.list.clear();
        self.draft_seq = 0;
        self.unread = 0;
        self.messages = 0;
        self.suggest_request = 0;
        self.suggest_at = 0;
        self.profile_request = 0;
        self.generation = self.request;
        self.forget_media = true;
    }
    fn message_access(&mut self, on: bool) {
        self.user.chat = on;
        self.chat = on;
        self.tabs[2] = vec![View::stream(Stream::Inbox(false))];
        // A conversation can also have been opened from a profile, a search
        // result or a share sheet. No tab may retain it after disabling DMs.
        for stack in &mut self.tabs {
            if let Some(index) = stack.iter().position(|v| {
                matches!(
                    v.page,
                    Page::Contacts(Contact::Message | Contact::Share(_))
                        | Page::Stream(Stream::Messages(_))
                )
            }) {
                stack.truncate(index.max(1));
            }
        }
        self.sheet = None;
        self.pulse = None;
        self.channel = None;
        self.messages = 0;
        self.share = None;
        self.outbox = None;
        self.message.zeroize();
        if matches!(self.field, Some(Field::Message | Field::Recipient)) {
            self.field = None;
            self.recipient.clear();
            self.suggestions.clear();
            self.suggest_at = 0;
            self.suggest_request = 0;
        }
        if self.tab == 2 && on {
            self.load(false)
        }
    }
    pub fn receive(&mut self, seq: u64, event: Result<Event>) {
        self.dirty = true;
        if seq < self.generation {
            return;
        }
        if Some(seq) == self.studio.request {
            match event {
                Ok(Event::Themes {
                    update,
                    selection_saved,
                }) => {
                    self.theme_result(Ok(update));
                    if !selection_saved {
                        self.notify("Colors may reset when you reopen the app.");
                    }
                }
                Err(error) => self.theme_result(Err(error)),
                _ => (),
            }
            return;
        }
        let is_gate = seq == self.gate_request;
        if !matches!(event, Ok(Event::Warning(_) | Event::ScopeChanged)) {
            if let Some(kind) = self.active.remove(&seq) {
                if let Err(e) = &event {
                    if *e != crate::auth::CANCELLED {
                        self.feedback = Some("error");
                    }
                    if kind == Pending::Publish {
                        self.remember_draft(false);
                    }
                    if kind == Pending::Send {
                        if let Some((id, line, attachment)) = self.outbox.take() {
                            if self.channel.as_ref().is_some_and(|c| c.id == id) {
                                if !self.message.is_empty() {
                                    self.message.insert(0, '\n')
                                }
                                self.message.insert_str(0, &line);
                                if self.share.is_none() {
                                    self.share = attachment
                                }
                            }
                        }
                    }
                    if *e != EXPIRED {
                        self.notify(e.0);
                        return;
                    }
                }
            }
        }
        match event {
            Ok(Event::Browser {
                port,
                computer,
                seconds,
            }) if is_gate => {
                self.browser = Some(BrowserStep {
                    port,
                    computer,
                    expires: self.now + seconds * 1000,
                });
                self.changed = self.now;
            }
            Ok(Event::Factor(pass)) if is_gate => {
                self.occupied = false;
                self.error = None;
                self.challenge = !self.hidden;
                self.factor.zeroize();
                if !self.hidden {
                    self.password = pass;
                    self.challenge_until = self.now + 120_000;
                    self.field = Some(Field::Factor)
                }
            }
            Ok(Event::Ready(state)) if is_gate => self.authenticated(*state),
            Ok(Event::Welcome(mode)) if is_gate => {
                self.mode = mode;
                self.occupied = false;
                self.browser = None;
                if mode != Mode::Locked {
                    self.user = User::default();
                    self.others.clear();
                    self.reset_account()
                }
                self.clean_secrets();
                self.challenge = false;
                self.field = None;
                self.sheet = None;
                self.gate = Some(if mode == Mode::Locked {
                    self.field = Some(Field::Local);
                    Gate::Unlock
                } else {
                    Gate::Welcome
                });
                self.changed = self.now;
            }
            Ok(Event::Saved(mode)) => {
                self.mode = mode;
                if is_gate {
                    self.occupied = false;
                    self.field = None;
                    self.clean_secrets();
                    self.gate = None;
                    self.notify("Sign-in saved on this phone")
                }
            }
            Ok(Event::Changed(profile)) if seq == self.profile_request => {
                self.profile_request = 0;
                self.user.profile = profile.profile;
                self.user.feeds = profile.feeds;
                self.user.policy = profile.policy;
                self.feeds = self.user.feeds();
                self.load_home_if_needed()
            }
            Ok(Event::Page(stream, cursor, chunk)) => {
                let now = self.now;
                if matches!(&stream, Stream::Inbox(_) | Stream::Messages(_)) && !self.user.chat {
                    return;
                }
                let protect_menu = self.sheet.is_some() && self.view().loading == Some(seq);
                if cursor.is_empty() && matches!(&stream, Stream::Inbox(false)) {
                    self.messages = chunk
                        .rows
                        .iter()
                        .filter_map(|r| {
                            if let Item::Chat(c) = r {
                                if !c.muted {
                                    Some(c.unread)
                                } else {
                                    None
                                }
                            } else {
                                None
                            }
                        })
                        .fold(0u32, u32::saturating_add)
                }
                let Some(v) = self
                    .tabs
                    .iter_mut()
                    .flatten()
                    .chain(self.saved_tabs.values_mut())
                    .find(|v| v.loading == Some(seq))
                else {
                    return;
                };
                v.loading = None;
                if v.page != Page::Stream(stream) {
                    return;
                }
                if cursor.is_empty() {
                    if (v.y > 0 || protect_menu) && !v.content.rows.is_empty() {
                        if v.content.rows != chunk.rows {
                            v.fresh = Some(chunk)
                        }
                    } else {
                        v.first_page(*chunk)
                    }
                } else {
                    v.append_page(*chunk)
                }
                v.error = None;
                v.last = now.max(1);
            }
            Ok(Event::Applied(result)) => {
                use crate::api::Outcome::*;
                self.feedback = match result.as_ref() {
                    Published(_) | Reported | Message(_, _, true) => Some("success"),
                    Like(..) | Repost(..) | Bookmark(..) | Follow(..) | Mute(..) | Block(..)
                    | Deleted(_) => Some("commit"),
                    _ => None,
                };
                self.applied(*result)
            }
            Ok(Event::ScopeChanged) => {
                self.user.chat_granted = false;
                self.message_access(false);
                self.notify("Sign in again to re-enable messages")
            }
            Ok(Event::Messages(on)) => {
                self.message_access(on);
                self.notify(if on {
                    "Direct messages on"
                } else {
                    "Direct messages off"
                })
            }
            Ok(Event::DraftsSaved) => {
                if seq == self.draft_seq {
                    self.draft_seq = 0
                }
            }
            Err(_) if seq == self.draft_seq => {
                self.draft_seq = 0;
                self.notify("Draft kept in memory. Couldn’t save to disk.")
            }
            Ok(Event::Unread(n)) => self.unread = n,
            Ok(Event::Suggest(_, people)) if seq == self.suggest_request => {
                self.suggestions = people
            }
            Ok(Event::Warning(e)) => self.notify(e.0),
            Err(e) if is_gate => {
                self.browser = None;
                self.occupied = false;
                self.cancel = None;
                if self.gate == Some(Gate::Loading) {
                    self.gate = Some(Gate::Failed)
                }
                if self.gate == Some(Gate::Waiting) {
                    self.gate = Some(Gate::Welcome)
                }
                if self.challenge {
                    self.challenge = false;
                    self.field = Some(Field::Password)
                }
                if e != crate::auth::CANCELLED {
                    self.feedback = Some("error");
                    self.error = Some(e)
                }
                self.clean_secrets();
            }
            Err(e) if e == EXPIRED => {
                self.gate_request = 0;
                self.gate = Some(Gate::Welcome);
                self.error = Some(e);
                self.occupied = false;
                self.clean_secrets();
                self.field = None;
                self.sheet = None;
                self.browser = None;
                self.challenge = false;
                self.profile_request = 0;
                self.others.clear();
                self.suggest_request = 0;
                self.stop_video();
                self.outbox = None;
                self.active.clear();
                self.message.zeroize();
                self.generation = self.request + 1;
                self.forget_media = true;
                for v in self.tabs.iter_mut().flatten() {
                    v.loading = None
                }
            }
            Err(e) if seq == self.profile_request => {
                self.profile_request = 0;
                self.notify(e.0);
                self.load_home_if_needed();
            }
            Err(e) => {
                if let Some(v) = self
                    .tabs
                    .iter_mut()
                    .flatten()
                    .chain(self.saved_tabs.values_mut())
                    .find(|v| v.loading == Some(seq))
                {
                    v.loading = None;
                    v.error = Some(e);
                    if !v.content.rows.is_empty() {
                        self.notify("Couldn’t refresh. Showing saved posts.")
                    }
                }
            }
            _ => (),
        }
    }
    pub(super) fn save_settings(&mut self) {
        if !self.preview {
            self.issue(Job::Settings(Box::new(self.user.settings.clone())));
        }
    }
    pub(super) fn start_auth(&mut self, computer: bool) {
        let cancel = Arc::new(AtomicBool::new(false));
        self.sheet = None;
        self.clean_secrets();
        self.challenge = false;
        self.cancel = Some(cancel.clone());
        self.gate = Some(Gate::Waiting);
        self.browser = None;
        self.gate_job(Job::OAuth {
            computer,
            chat: self.chat,
            cancel,
        })
    }
    pub(super) fn cancel_auth(&mut self) {
        if let Some(token) = self.cancel.take() {
            token.store(true, Ordering::Release)
        }
        self.gate_request = 0;
        self.occupied = false;
        self.browser = None;
        self.gate = Some(Gate::Welcome);
        self.error = None
    }
}

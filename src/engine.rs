//! One owner for sessions and refresh rotation. The main thread handles only
//! view models, and the image worker receives no sign-in data.
use crate::{
    api::{Api, Change, Outcome},
    auth::{browser::Browser, Account, Pending, Session, CANCELLED, TIMEOUT},
    compose::Draft,
    http::*,
    model::*,
    moderation::{self, Policy},
    store::{self, Mode, Store},
};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    // A system appearance never replaces the user's saved palette.
    pub follow_system: bool,
    pub theme: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_theme: Option<crate::theme::Theme>,
    pub text_size: u8,
    pub reduced: bool,
    pub data_saver: bool,
    // The zero value also enables inline playback for existing saved settings.
    pub disable_autoplay: bool,
    pub quiet: bool,
    pub words: Vec<String>,
    pub local_feeds: Vec<Feed>,
    pub hidden_feeds: Vec<String>,
    pub feed_order: Vec<String>,
    pub hide_replies: bool,
    pub hide_reposts: bool,
}
impl Settings {
    pub fn palette(&self) -> crate::theme::Palette {
        match &self.custom_theme {
            Some(t) => t.palette(),
            None => crate::theme::Palette::get(self.theme),
        }
    }

    // Only these two non-identifying switches may outlive a temporary
    // sign-in. Never serialize the account or its feed choices here.
    fn media_defaults(store: &Store) -> Self {
        let (disable_autoplay, data_saver) = match store::read(&store.file("playback"), 2) {
            Ok(None) => (false, false),
            Ok(Some(bytes)) if matches!(bytes.as_slice(), [0..=1, 0..=1]) => {
                (bytes[0] == 1, bytes[1] == 1)
            }
            // Honor a possible opt-out if the saved value is unreadable.
            _ => (true, true),
        };
        Self {
            disable_autoplay,
            data_saver,
            ..Self::default()
        }
    }
    fn media_flags(&self) -> [u8; 2] {
        [u8::from(self.disable_autoplay), u8::from(self.data_saver)]
    }
    fn save_media_defaults(&self, store: &Store) -> Result<()> {
        store::replace(&store.file("playback"), &self.media_flags()).map_err(|_| STORAGE)
    }
}

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct User {
    pub profile: Person,
    pub feeds: Vec<Feed>,
    pub policy: Policy,
    pub settings: Settings,
    pub chat: bool,
    pub oauth: bool,
    pub chat_granted: bool,
}
impl User {
    pub fn feeds(&self) -> Vec<Feed> {
        let mut list = vec![Feed::following()];
        for f in self.feeds.iter().chain(&self.settings.local_feeds) {
            if !list.iter().any(|i| i.uri == f.uri) && !self.settings.hidden_feeds.contains(&f.uri)
            {
                list.push(f.clone())
            }
        }
        if !self.settings.feed_order.is_empty() {
            list[1..].sort_by_key(|f| {
                self.settings
                    .feed_order
                    .iter()
                    .position(|s| s == &f.uri)
                    .unwrap_or(usize::MAX)
            });
        }
        list
    }
}
#[derive(Serialize, Deserialize)]
struct Login {
    session: Session,
    user: User,
}
#[derive(Default, Serialize, Deserialize)]
struct Accounts {
    active: usize,
    entries: Vec<Login>,
}

pub enum Job {
    Change {
        owner: String,
        action: Box<Change>,
    },
    SaveDrafts(String, Vec<Draft>),
    Messages(bool),
    Boot,
    Forget,
    Unlock(Zeroizing<String>),
    Remember(Zeroizing<String>),
    Password {
        handle: String,
        pass: Zeroizing<String>,
        factor: Zeroizing<String>,
        chat: bool,
    },
    OAuth {
        computer: bool,
        chat: bool,
        cancel: Arc<AtomicBool>,
    },
    Switch(String),
    SignOut,
    Profile,
    Settings(Box<Settings>),
    Themes(crate::theme::files::Request),
    Unread,
    Page(Stream, String),
    Suggest(String),
    Lock,
    #[cfg(feature = "emulator-tests")]
    Preview,
}
pub enum Event {
    Applied(Box<Outcome>),
    DraftsSaved,
    Themes {
        update: crate::theme::files::Update,
        selection_saved: bool,
    },
    Messages(bool),
    ScopeChanged,
    Factor(Zeroizing<String>),
    Welcome(Mode),
    Ready(Box<State>),
    Changed(Box<User>),
    Saved(Mode),
    Browser {
        port: u16,
        computer: bool,
        seconds: u64,
    },
    Unread(u32),
    Page(Stream, String, Box<Chunk>),
    Suggest(String, Vec<Person>),
    Locked,
    Warning(Error),
}
#[derive(Default)]
pub struct State {
    pub drafts: Vec<Draft>,
    pub drafts_damaged: bool,
    pub current: User,
    pub others: Vec<Person>,
    pub cache: Option<Chunk>,
    pub mode: Option<Mode>,
}
pub type Response = (u64, Result<Event>);
pub struct Engine {
    pub send: mpsc::Sender<(u64, Job)>,
    pub receive: mpsc::Receiver<Response>,
}
impl Engine {
    pub fn start(path: PathBuf) -> std::io::Result<Self> {
        let (send, jobs) = mpsc::channel::<(u64, Job)>();
        let (deliver, receive) = mpsc::channel();
        std::thread::Builder::new()
            .name("bluesky".into())
            .stack_size(2 << 20)
            .spawn(move || {
                #[cfg(not(feature = "offline-fixtures"))]
                let wire = Https;
                #[cfg(feature = "offline-fixtures")]
                let wire = crate::fixtures::Demo::default();
                let mut agent = Agent {
                    store: Store::new(path),
                    accounts: Accounts::default(),
                    wire,
                };
                for (seq, job) in jobs {
                    let before = agent
                        .active()
                        .map(|m| (m.user.profile.did.clone(), m.session.revision));
                    let result = agent.run(job, |event| {
                        let _ = deliver.send((seq, Ok(event)));
                    });
                    if let Ok(l) = agent.active_mut() {
                        if l.user.chat_granted != l.session.chat_granted {
                            l.user.chat_granted = l.session.chat_granted;
                            l.user.chat = l.session.chat;
                            let _ = deliver.send((seq, Ok(Event::ScopeChanged)));
                        }
                    }
                    if let (Some((id, version)), Some(after)) = (before, agent.active()) {
                        if id == after.user.profile.did
                            && version != after.session.revision
                            && agent.persist().is_err()
                        {
                            let _ = deliver.send((seq, Ok(Event::Warning(STORAGE))));
                        }
                    }
                    if deliver.send((seq, result)).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self { send, receive })
    }
}
struct Agent<T: Transport> {
    store: Store,
    accounts: Accounts,
    wire: T,
}
fn draft_file(owner: &str) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, owner.as_bytes());
    let suffix: String = digest
        .as_ref()
        .iter()
        .take(12)
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("drafts-{suffix}")
}
impl<T: Transport> Agent<T> {
    fn active(&self) -> Option<&Login> {
        self.accounts.entries.get(self.accounts.active)
    }
    fn active_mut(&mut self) -> Result<&mut Login> {
        self.accounts
            .entries
            .get_mut(self.accounts.active)
            .ok_or(SIGN_IN)
    }
    fn api(&mut self) -> Api<'_> {
        Api::new(
            &self.wire,
            self.accounts
                .entries
                .get_mut(self.accounts.active)
                .map(|l| &mut l.session),
        )
    }
    fn persist(&self) -> Result<()> {
        if !self.store.unlocked() {
            return Ok(());
        }
        if self.accounts.entries.is_empty() {
            return self.store.remove("sessions");
        }
        self.store.save("sessions", &self.accounts)
    }
    fn show(&self) -> Result<Event> {
        let Some(m) = self.active() else {
            return Ok(Event::Welcome(self.store.mode));
        };
        let cache = if self.store.unlocked() {
            self.store
                .load::<(String, Chunk)>("timeline")
                .ok()
                .flatten()
                .filter(|(id, _)| id == &m.user.profile.did)
                .map(|(_, page)| page)
        } else {
            None
        };
        let draft_result = if self.store.unlocked() {
            self.store.load(&draft_file(&m.user.profile.did))
        } else {
            Ok(None)
        };
        let drafts_damaged = draft_result.is_err();
        let drafts = draft_result.ok().flatten().unwrap_or_default();
        Ok(Event::Ready(Box::new(State {
            current: m.user.clone(),
            drafts,
            drafts_damaged,
            others: self
                .accounts
                .entries
                .iter()
                .map(|l| l.user.profile.clone())
                .collect(),
            cache,
            mode: Some(self.store.mode),
        })))
    }
    fn restore(&mut self) -> Result<Event> {
        if self.store.unlocked() {
            self.accounts = self.store.load("sessions")?.unwrap_or_default();
            if self
                .accounts
                .entries
                .iter()
                .any(|l| !l.session.valid() || l.session.account.did != l.user.profile.did)
                || !self.accounts.entries.is_empty() && self.active().is_none()
            {
                self.accounts = Accounts::default();
                return Err(STORAGE);
            }
        }
        self.show()
    }
    fn login(&mut self, session: Session, notify: &impl Fn(Event)) -> Result<Event> {
        let Account { did, handle, .. } = &session.account;
        let mut user = User {
            chat: session.chat,
            oauth: session.oauth(),
            chat_granted: session.chat_granted,
            profile: Person {
                did: did.clone(),
                handle: handle.clone(),
                name: handle.clone(),
                ..Default::default()
            },
            feeds: vec![Feed::following(), Feed::discover()],
            policy: Policy {
                signed: true,
                ..Default::default()
            },
            ..Default::default()
        };
        if let Some(index) = self
            .accounts
            .entries
            .iter()
            .position(|l| l.user.profile.did == *did)
        {
            let old = self.accounts.entries.remove(index);
            user.settings = old.user.settings;
        } else if self.accounts.entries.len() >= 5 {
            return Err(Error("Sign out of an account before adding another."));
        } else {
            user.settings = Settings::media_defaults(&self.store);
        }
        self.accounts.entries.insert(0, Login { session, user });
        self.accounts.active = 0;
        if self.persist().is_err() {
            notify(Event::Warning(STORAGE))
        }
        self.show()
    }
    fn run(&mut self, job: Job, notify: impl Fn(Event)) -> Result<Event> {
        match job {
            Job::Change { owner, action } => {
                if self.api().did()? != owner {
                    return Err(SIGN_IN);
                }
                let result = self.api().write(*action)?;
                if let Outcome::Profile(name, bio) = &result {
                    let user = &mut self.active_mut()?.user;
                    user.profile.name = name.clone();
                    user.profile.bio = bio.clone();
                    if self.persist().is_err() {
                        notify(Event::Warning(STORAGE))
                    }
                }
                if let Outcome::Mute(_, true) | Outcome::Block(_, _) | Outcome::Deleted(_) = &result
                {
                    let _ = self.store.remove("timeline");
                }
                Ok(Event::Applied(Box::new(result)))
            }
            Job::SaveDrafts(owner, drafts) => {
                if self.api().did()? != owner {
                    return Err(SIGN_IN);
                }
                if self.store.unlocked() {
                    let name = draft_file(&owner);
                    if drafts.is_empty() {
                        self.store.remove(&name)?
                    } else {
                        self.store.save(&name, &drafts)?
                    }
                }
                Ok(Event::DraftsSaved)
            }
            Job::Messages(on) => {
                let login = self.active_mut()?;
                if on && !login.user.chat_granted {
                    return Err(Error("Sign in again with direct messages on."));
                }
                let was = login.user.chat;
                login.user.chat = on;
                login.session.chat = on;
                if let Err(e) = self.persist() {
                    let login = self.active_mut()?;
                    login.user.chat = was;
                    login.session.chat = was;
                    return Err(e);
                }
                Ok(Event::Messages(on))
            }
            Job::Forget => {
                self.accounts = Accounts::default();
                self.store.forget()?;
                self.store.boot()?;
                self.restore()
            }
            Job::Boot => {
                let _ = self.store.remove("signin");
                let _ = self.store.remove("return");
                self.store.boot()?;
                self.restore()
            }
            Job::Unlock(pass) => {
                self.store.unlock(&pass)?;
                self.restore()
            }
            Job::Remember(pass) => {
                self.store.enable(&pass)?;
                self.persist()?;
                Ok(Event::Saved(self.store.mode))
            }
            Job::Password {
                handle,
                pass,
                factor,
                chat,
            } => {
                let session = match Session::password(&self.wire, &handle, &pass, &factor, chat) {
                    Err(crate::auth::FACTOR) => return Ok(Event::Factor(pass)),
                    other => other?,
                };
                drop(pass);
                drop(factor);
                self.login(session, &notify)
            }
            Job::OAuth {
                computer,
                chat,
                cancel,
            } => {
                let session = self.authorize(computer, chat, &cancel, &notify)?;
                if cancel.load(Ordering::Acquire) {
                    return Err(CANCELLED);
                }
                self.login(session, &notify)
            }
            Job::Switch(id) => {
                let previous = self.accounts.active;
                self.accounts.active = self
                    .accounts
                    .entries
                    .iter()
                    .position(|l| l.user.profile.did == id)
                    .ok_or(SIGN_IN)?;
                if let Err(e) = self.persist() {
                    self.accounts.active = previous;
                    return Err(e);
                }
                self.show()
            }
            Job::SignOut => {
                self.active_mut()?;
                let mut gone = self.accounts.entries.remove(self.accounts.active);
                let previous = self.accounts.active;
                self.accounts.active = 0;
                if let Err(e) = self.persist() {
                    self.accounts.entries.insert(previous, gone);
                    self.accounts.active = previous;
                    return Err(e);
                }
                let _ = self.store.remove("timeline");
                let _ = self.store.remove(&draft_file(&gone.user.profile.did));
                if gone.session.revoke(&self.wire).is_err() {
                    notify(Event::Warning(Error(
                        "Signed out here. Check your Bluesky sessions.",
                    )))
                }
                self.show()
            }
            Job::Profile => {
                let did = self.api().did()?.to_string();
                let prefs = match self.api().preferences() {
                    Ok(p) => p,
                    Err(EXPIRED) => return Err(EXPIRED),
                    Err(_) => {
                        notify(Event::Warning(Error("Using saved feed preferences")));
                        return Ok(Event::Changed(Box::new(self.active_mut()?.user.clone())));
                    }
                };
                let mut feeds = moderation::feeds(&prefs);
                let policy = Policy::from(&prefs);
                if let Ok(person) = self.api().profile(&did) {
                    if person.did == did {
                        self.active_mut()?.user.profile = person
                    }
                }
                let _ = self.api().titles(&mut feeds);
                let user = &mut self.active_mut()?.user;
                user.feeds = feeds;
                user.policy = policy;
                let updated = user.clone();
                self.persist()?;
                Ok(Event::Changed(Box::new(updated)))
            }
            Job::Themes(request) => {
                let update = crate::theme::files::Library::run(self.store.directory(), request)?;
                // Save the active preference before the next job. Lock can
                // already be queued when the UI receives the file receipt.
                let changed = self.active_mut().is_ok_and(|l| {
                    let prefs = &mut l.user.settings;
                    let changed = update.change.select(&mut prefs.custom_theme);
                    if matches!(update.change, crate::theme::files::Change::Saved(_))
                        && prefs.follow_system
                    {
                        prefs.follow_system = false;
                        return true;
                    }
                    changed
                });
                let selection_saved = !changed || self.persist().is_ok();
                Ok(Event::Themes {
                    update,
                    selection_saved,
                })
            }
            Job::Settings(settings) => {
                let temporary = self.store.mode == Mode::Memory;
                let old = &mut self.active_mut()?.user.settings;
                let changed = old.media_flags() != settings.media_flags();
                *old = *settings;
                let saved = if temporary && changed {
                    self.active()
                        .ok_or(SIGN_IN)?
                        .user
                        .settings
                        .save_media_defaults(&self.store)
                } else {
                    self.persist()
                };
                if saved.is_err() {
                    return Ok(Event::Warning(Error(
                        "Settings may reset. Storage is unavailable.",
                    )));
                }
                Ok(Event::Saved(self.store.mode))
            }
            Job::Page(feed, cursor) => {
                let (policy, words) = self
                    .active()
                    .map(|a| (a.user.policy.clone(), a.user.settings.words.clone()))
                    .unwrap_or_default();
                let mut page = self.api().page(&feed, &cursor, &policy, &words)?;
                if let Some(l) = self.active() {
                    if matches!(feed, Stream::Home(_)) {
                        let pref = &l.user.settings;
                        page.rows.retain(|r|!matches!(r,Item::Post(p) if pref.hide_replies&&!p.parent.is_empty()||pref.hide_reposts&&p.context.ends_with(" reposted")));
                    }
                    if matches!(&feed,Stream::Home(id) if id=="following")
                        && cursor.is_empty()
                        && self.store.unlocked()
                    {
                        let _ = self.store.save("timeline", &(&l.user.profile.did, &page));
                    }
                }
                Ok(Event::Page(feed, cursor, Box::new(page)))
            }
            Job::Unread => Ok(Event::Unread(self.api().unread()?)),
            Job::Suggest(q) => Ok(Event::Suggest(q.clone(), self.api().suggestions(&q)?)),
            Job::Lock => {
                if self.store.unlocked() {
                    self.accounts = Accounts::default();
                    self.store.lock()
                }
                Ok(Event::Locked)
            }
            #[cfg(feature = "emulator-tests")]
            Job::Preview => {
                if !self.accounts.entries.is_empty() {
                    return Err(INVALID);
                }
                let profile = self.api().profile("bsky.app")?;
                Ok(Event::Ready(Box::new(State {
                    current: User {
                        profile,
                        feeds: vec![Feed::discover()],
                        ..User::default()
                    },
                    ..Default::default()
                })))
            }
        }
    }
    fn authorize(
        &self,
        computer: bool,
        chat: bool,
        cancel: &AtomicBool,
        notify: &impl Fn(Event),
    ) -> Result<Session> {
        let mut browser = if computer {
            None
        } else {
            Some(Browser::bind()?)
        };
        let port = if let Some(b) = &browser {
            b.port
        } else {
            use ring::rand::{SecureRandom, SystemRandom};
            let mut n = [0; 2];
            SystemRandom::new().fill(&mut n).map_err(|_| INVALID)?;
            49152 + u16::from_be_bytes(n) % 16384
        };
        let pending = Pending::start(&self.wire, "", port, chat)?;
        if cancel.load(Ordering::Acquire) {
            return Err(CANCELLED);
        }
        if computer {
            self.store.remove("return")?;
            let packet = format!("{port}\n{}", pending.authorize);
            store::replace(&self.store.file("signin"), packet.as_bytes()).map_err(|_| STORAGE)?;
        }
        notify(Event::Browser {
            port,
            computer,
            seconds: pending.remaining(),
        });
        let start = Instant::now();
        let path = (|| -> Result<Zeroizing<String>> {
            while pending.remaining() > 0 {
                if cancel.load(Ordering::Acquire) {
                    return Err(CANCELLED);
                }
                if let Some(listener) = browser.as_mut() {
                    if let Some(path) = listener.poll(&pending)? {
                        return Ok(Zeroizing::new(path));
                    }
                } else if let Some(packet) = store::read(&self.store.file("return"), 8192)? {
                    self.store.remove("return")?;
                    let path = Zeroizing::new(String::from_utf8(packet).map_err(|_| INVALID)?);
                    pending.callback(&path)?;
                    return Ok(path);
                }
                std::thread::sleep(Duration::from_millis(if computer {
                    350
                } else if start.elapsed().as_secs() < 10 {
                    30
                } else {
                    75
                }));
            }
            Err(TIMEOUT)
        })();
        drop(browser);
        if computer {
            let _ = self.store.remove("signin");
            let _ = self.store.remove("return");
        }
        pending.finish(&self.wire, &path?)
    }
}

#[cfg(test)]
mod preference_tests {
    use super::*;

    #[test]
    fn a_failed_settings_write_is_visible_and_preserves_the_running_choice() {
        let dir = std::env::temp_dir().join(format!(
            "sky-missing-{}-{}",
            std::process::id(),
            crate::epoch()
        ));
        assert!(!dir.exists());
        let mut agent = Agent {
            store: Store::new(dir),
            accounts: Accounts::default(),
            wire: crate::fixtures::Demo::default(),
        };
        agent.run(Job::Boot, |_| {}).unwrap();
        agent
            .run(
                Job::Password {
                    handle: "sky.example".into(),
                    pass: Zeroizing::new("fixture".into()),
                    factor: Zeroizing::default(),
                    chat: false,
                },
                |_| {},
            )
            .unwrap();
        let settings = Settings {
            disable_autoplay: true,
            ..Settings::default()
        };
        let saved = agent
            .run(Job::Settings(Box::new(settings)), |_| {})
            .unwrap();
        assert!(matches!(saved, Event::Warning(_)));
        assert!(agent.active().unwrap().user.settings.disable_autoplay);
    }

    #[test]
    fn temporary_logins_keep_only_the_two_anonymous_playback_flags() {
        let path = std::env::temp_dir().join(format!(
            "sky-media-{}-{}",
            std::process::id(),
            crate::epoch()
        ));
        std::fs::create_dir(&path).unwrap();
        let store = Store::new(&path);
        let mut settings = Settings::media_defaults(&store);
        assert_eq!(settings.media_flags(), [0, 0]);
        settings.disable_autoplay = true;
        settings.words.push("private".into());
        settings.save_media_defaults(&store).unwrap();
        let fresh = Store::new(&path);
        let file = fresh.file("playback");
        assert_eq!(std::fs::read(&file).unwrap(), [1, 0]);
        let restored = Settings::media_defaults(&fresh);
        assert!(restored.disable_autoplay && restored.words.is_empty());
        store::replace(&file, &[2]).unwrap();
        assert_eq!(Settings::media_defaults(&fresh).media_flags(), [1, 1]);
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(&path).unwrap();
    }

    #[test]
    fn existing_settings_keep_the_original_theme_and_autoplay() {
        let s: Settings = serde_json::from_str(r#"{"theme":2,"data_saver":true}"#).unwrap();
        assert_eq!(s.palette(), crate::theme::Palette::get(2));
        assert!(s.data_saver && !s.disable_autoplay && !s.follow_system);
        assert!(!serde_json::to_string(&s).unwrap().contains("custom_theme"));
    }

    #[test]
    fn immediate_lock_preserves_the_theme_and_delete_restores_the_builtin() {
        use crate::theme::{files::Request, Theme};
        let dir = std::env::temp_dir().join(format!(
            "sky-selection-{}-{}",
            std::process::id(),
            crate::epoch()
        ));
        std::fs::create_dir(&dir).unwrap();
        let start = || Agent {
            store: Store::new(&dir),
            accounts: Accounts::default(),
            wire: crate::fixtures::Demo::default(),
        };
        let mut a = start();
        a.run(Job::Boot, |_| {}).unwrap();
        a.run(
            Job::Password {
                handle: "sky.example".into(),
                pass: Zeroizing::new("fixture".into()),
                factor: Zeroizing::default(),
                chat: false,
            },
            |_| {},
        )
        .unwrap();
        a.run(Job::Remember(Zeroizing::new("offline test".into())), |_| {})
            .unwrap();
        a.run(
            Job::Settings(Box::new(Settings {
                theme: 1,
                ..Settings::default()
            })),
            |_| {},
        )
        .unwrap();
        let t = Theme::decode(include_bytes!("../themes/tidepool.theme")).unwrap();
        let result = a
            .run(Job::Themes(Request::Save(t.clone(), None)), |_| {})
            .unwrap();
        a.run(Job::Lock, |_| {}).unwrap();
        drop(a);
        let Event::Themes {
            update,
            selection_saved: true,
        } = result
        else {
            panic!("choice did not persist")
        };
        let entry = update.library.entries.into_iter().next().unwrap();
        assert_eq!(
            std::fs::read(dir.join(&entry.file)).unwrap(),
            serde_json::to_vec_pretty(&t).unwrap()
        );
        let reopen = || {
            let mut agent = start();
            agent.run(Job::Boot, |_| {}).unwrap();
            agent
                .run(Job::Unlock(Zeroizing::new("offline test".into())), |_| {})
                .unwrap();
            agent
        };
        let mut b = reopen();
        assert_eq!(b.active().unwrap().user.settings.custom_theme, Some(t));
        b.run(Job::Themes(Request::Delete(entry)), |_| {}).unwrap();
        b.run(Job::Lock, |_| {}).unwrap();
        let mut c = reopen();
        assert_eq!(
            c.active().unwrap().user.settings.palette(),
            crate::theme::Palette::get(1)
        );
        c.store.forget().unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}

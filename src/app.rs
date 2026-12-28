//! Platform-independent navigation and input. Each bottom tab owns its back stack.
use crate::{
    engine::{Event, Job, Settings, State, User},
    http::{Error, Result, EXPIRED, SIGN_IN},
    model::*,
    store::Mode,
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use zeroize::{Zeroize, Zeroizing};
mod actions;
mod events;
mod nav;
mod playback;
mod themes;
pub use actions::REACTIONS;
pub use themes::{Studio, ThemeAction, TRACK_LEFT, TRACK_WIDTH};
mod editor;
mod write;
use crate::{
    api::{Change, ChatAction, Outcome},
    compose::{self, Attachment, Draft, LinkToPost, Part},
};
pub use editor::{Edit, Editor, Target};
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Contact {
    Message,
    Share(Subject),
    List(String),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pending {
    Post(String),
    Actor(String),
    Publish,
    Profile,
    Chat,
    Send,
    Report,
    Seen,
    Access,
    Lists,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gate {
    Loading,
    Welcome,
    Waiting,
    Remember,
    Unlock,
    Failed,
    Recover,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    Handle,
    Factor,
    Password,
    Local,
    Confirm,
    Search,
    Post,
    Message,
    Alt,
    Word,
    ThemeName,
    ThemeHex,
    ThemeDocument,
    Reason,
    Bio,
    Name,
    Recipient,
    List,
}
impl Field {
    pub fn secret(self) -> bool {
        matches!(
            self,
            Self::Password | Self::Factor | Self::Local | Self::Confirm
        )
    }
    pub fn action(self) -> &'static str {
        match self {
            Self::Search | Self::Recipient => "search",
            Self::Handle | Self::Local => "next",
            Self::Password | Self::Factor | Self::Confirm => "go",
            Self::Post | Self::Bio => "return",
            _ => "done",
        }
    }
    pub fn limit(self) -> usize {
        match self {
            Self::Handle => 253,
            Self::Password => 512,
            Self::Factor => 64,
            Self::Local | Self::Confirm => 256,
            Self::Word => 100,
            Self::ThemeName => crate::theme::MAX_NAME * 4,
            Self::ThemeHex => 7,
            Self::ThemeDocument => crate::theme::MAX_BYTES,
            Self::List | Self::Name => 640,
            Self::Search | Self::Recipient => 256,
            Self::Post | Self::Bio => 5000,
            Self::Alt => 10000,
            Self::Message => 10000,
            Self::Reason => 1000,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Page {
    Stream(Stream),
    Settings,
    Themes,
    ThemeEditor,
    ThemeImport,
    Moderation,
    Description(String, String),
    Accounts,
    Drafts,
    ProfileEdit,
    Compose,
    Camera,
    Contacts(Contact),
    NewList,
    Report(Subject),
    FeedSettings,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sheet {
    Video,
    Drawer,
    Account,
    SignOut,
    Composer,
    Warning,
    Image,
    Alt(usize),
    Conversation,
    ChatAccess,
    Discard,
    Share(usize),
    PasswordHelp,
    Post(usize),
    Repost(usize),
    Profile,
    Link(String),
    Photo(Vec<Picture>, usize),
    Report(Subject),
    Confirm(String, Box<Action>),
    Message(usize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Open,
    Menu,
    Reply,
    Like,
    Repost,
    Quote,
    Save,
    Share,
    Reveal,
    Follow,
    Chat,
    Pin,
    Hide,
    ConfirmRepost,
    Delete,
    Mute,
    Block,
    Report,
    Thread,
    Send,
    Unlist,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Play(crate::video::Clip),
    Expand(crate::video::Clip),
    Scrub(i32, i32),
    Video(crate::video::Control),
    None,
    Back,
    Close,
    ToggleChat,
    OAuth(bool),
    CancelFactor,
    Submit,
    Later,
    Focus(Field),
    HideKeys,
    Refresh,
    More,
    Tab(usize),
    Feed(usize),
    View(u8),
    Push(Page),
    Open(Stream),
    Drawer,
    Sheet(Box<Sheet>),
    Go(String),
    Row(usize, Op),
    Profile(Op),
    Login,
    Switch(String),
    SignOut,
    Recover,
    Forget,
    Remember,
    Setting(u8),
    Theme(ThemeAction),
    RemoveWord(usize),
    NewPost,
    NewChat,
    AddToList,
    ClearSearch,
    Contact(usize),
    MarkSeen,
    Chat(ChatAction),
    Send,
    Emoji(usize, u8),
    DeleteMessage(usize),
    EnableChat,
    Edit(Edit),
    FileReport(u8),
    SubmitReport,
    CreateList,
    Unpin(usize),
    Reorder(usize),
    #[cfg(feature = "emulator-tests")]
    Preview,
}
impl Action {
    pub fn sheet(s: Sheet) -> Self {
        Self::Sheet(Box::new(s))
    }
}
pub struct View {
    pub page: Page,
    pub content: Chunk,
    pub y: i32,
    pub extent: i32,
    pub loading: Option<u64>,
    pub error: Option<Error>,
    pub revealed: HashSet<String>,
    pub last: u64,
    pub fresh: Option<Box<Chunk>>,
    pub heights: Vec<i32>,
    pub measured_size: i32,
    pub jump_to_post: bool,
    pub trimmed: bool,
}
impl View {
    pub fn new(page: Page) -> Self {
        Self {
            page,
            content: Chunk::default(),
            y: 0,
            extent: 0,
            loading: None,
            error: None,
            revealed: HashSet::new(),
            last: 0,
            fresh: None,
            heights: Vec::new(),
            measured_size: 0,
            jump_to_post: false,
            trimmed: false,
        }
    }
    fn first_page(&mut self, page: Chunk) {
        self.jump_to_post =
            matches!(self.page, Page::Stream(Stream::Thread(_))) && !page.focus.is_empty();
        self.content = page;
        self.y = 0;
        self.revealed.clear();
        self.heights.clear();
        self.fresh = None;
        self.trimmed = false;
    }
    fn append_page(&mut self, more: Chunk) {
        let count = self.content.merge(more);
        if count == 0 {
            return;
        }
        self.trimmed = true;
        // The page before this one has normally been laid out in full.
        // Keep an estimate only when a user skipped a screen during a fling.
        let moved = (0..count)
            .map(|i| {
                self.heights
                    .get(i)
                    .copied()
                    .filter(|n| *n >= 0)
                    .unwrap_or(210)
            })
            .sum::<i32>();
        self.heights.drain(..count.min(self.heights.len()));
        self.y = (self.y - moved).max(0);
        self.extent = (self.extent - moved).max(0);
        self.revealed
            .retain(|key| self.content.rows.iter().any(|r| r.key() == key))
    }
    pub fn stream(s: Stream) -> Self {
        Self::new(Page::Stream(s))
    }
}
#[derive(Default)]
pub struct BrowserStep {
    pub port: u16,
    pub computer: bool,
    pub expires: u64,
}
pub struct App {
    pub system: SystemAppearance,
    /// Draw-only displacement outside the timeline, never part of saved offsets.
    pub stretch: i32,
    pub feedback: Option<&'static str>,
    pub gate: Option<Gate>,
    pub occupied: bool,
    pub mode: Mode,
    pub chat: bool,
    pub browser: Option<BrowserStep>,
    cancel: Option<Arc<AtomicBool>>,
    pub handle: String,
    pub challenge: bool,
    pub challenge_until: u64,
    pub hidden: bool,
    pub factor: Zeroizing<String>,
    pub password: Zeroizing<String>,
    pub pass: Zeroizing<String>,
    pub confirm: Zeroizing<String>,
    pub user: User,
    pub others: Vec<Person>,
    pub preview: bool,
    pub feeds: Vec<Feed>,
    pub feed_index: usize,
    pub saved_tabs: HashMap<usize, View>,
    pub tab: usize,
    pub tabs: [Vec<View>; 5],
    pub sheet: Option<Sheet>,
    pub player: Option<crate::video::Player>,
    pub scrub: Option<u16>,
    pub pending_clip: Option<(crate::video::Clip, u64)>,
    pub video_dirty: bool,
    pub autoplay_suspended: bool,
    pub field: Option<Field>,
    pub query: String,
    pub words: String,
    pub report: String,
    pub recipient: String,
    pub bio: String,
    pub name: String,
    pub input: String,
    pub message: String,
    pub outbox: Option<(String, Zeroizing<String>, Option<Subject>)>,
    pub alt: String,
    pub suggestions: Vec<Person>,
    pub suggest_at: u64,
    pub unread: u32,
    pub messages: u32,
    pub next_chat: u64,
    pub now: u64,
    pub next_poll: u64,
    pub dirty: bool,
    pub toast: Option<(String, u64)>,
    pub error: Option<Error>,
    pub keys_top: i32,
    pub changed: u64,
    pub pulse: Option<(Action, u64)>,
    pub slide: i8,
    pub generation: u64,
    pub lock_pending: bool,
    pub forget_media: bool,
    pub returning: bool,
    request: u64,
    gate_request: u64,
    profile_request: u64,
    suggest_request: u64,
    pub outgoing: VecDeque<(u64, Job)>,
    pub active: HashMap<u64, Pending>,
    pub editor: Editor,
    pub studio: Studio,
    pub drafts: Vec<Draft>,
    pub report_kind: u8,
    pub channel: Option<Chat>,
    pub share: Option<Subject>,
    pub list: String,
    pub draft_seq: u64,
}
impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}
fn tabs(user: &User) -> [Vec<View>; 5] {
    [
        Stream::Home("following".into()),
        Stream::Explore,
        Stream::Inbox(false),
        Stream::Alerts(0),
        Stream::Author(user.profile.did.clone(), 0),
    ]
    .map(|s| vec![View::stream(s)])
}
impl App {
    pub fn new() -> Self {
        let mut a = Self {
            gate: Some(Gate::Loading),
            occupied: false,
            mode: Mode::Memory,
            chat: true,
            browser: None,
            cancel: None,
            handle: String::new(),
            challenge: false,
            challenge_until: 0,
            hidden: false,
            factor: Zeroizing::default(),
            password: Zeroizing::default(),
            pass: Zeroizing::default(),
            confirm: Zeroizing::default(),
            system: SystemAppearance::default(),
            stretch: 0,
            feedback: None,
            user: User::default(),
            others: vec![],
            preview: false,
            feeds: vec![],
            feed_index: 0,
            saved_tabs: HashMap::new(),
            tab: 0,
            tabs: tabs(&User::default()),
            sheet: None,
            player: None,
            scrub: None,
            pending_clip: None,
            video_dirty: false,
            autoplay_suspended: false,
            field: None,
            query: String::new(),
            words: String::new(),
            report: String::new(),
            recipient: String::new(),
            bio: String::new(),
            name: String::new(),
            input: String::new(),
            message: String::new(),
            outbox: None,
            alt: String::new(),
            suggestions: vec![],
            suggest_at: 0,
            unread: 0,
            messages: 0,
            next_chat: 0,
            now: 0,
            next_poll: 0,
            dirty: true,
            toast: None,
            error: None,
            keys_top: 1000,
            changed: 0,
            pulse: None,
            slide: 0,
            generation: 0,
            lock_pending: false,
            forget_media: false,
            returning: false,
            list: String::new(),
            editor: Editor::default(),
            studio: Studio::default(),
            drafts: vec![],
            draft_seq: 0,
            active: HashMap::new(),
            report_kind: 0,
            channel: None,
            share: None,
            request: 0,
            gate_request: 0,
            profile_request: 0,
            suggest_request: 0,
            outgoing: VecDeque::new(),
        };
        a.gate_job(Job::Boot);
        a
    }
    pub fn view(&self) -> &View {
        self.tabs[self.tab].last().expect("tab root")
    }
    pub fn view_mut(&mut self) -> &mut View {
        self.tabs[self.tab].last_mut().expect("tab root")
    }
    pub fn appearance(&self) -> SystemAppearance {
        let s = self.settings();
        if s.follow_system {
            self.system
        } else {
            SystemAppearance {
                theme: s.theme,
                text_size: s.text_size,
                reduced: s.reduced,
            }
        }
    }
    pub fn palette(&self) -> crate::theme::Palette {
        if self.settings().follow_system {
            crate::theme::Palette::get(self.system.theme)
        } else {
            self.settings().palette()
        }
    }
    pub fn settings(&self) -> &Settings {
        &self.user.settings
    }
    pub fn take_feedback(&mut self) -> Option<&'static str> {
        self.feedback
            .take()
            .filter(|_| !self.hidden && !self.settings().quiet)
    }
    pub fn profile_request_busy(&self) -> bool {
        self.profile_request != 0
    }
    pub fn pending(&self, key: &Pending) -> bool {
        self.active.values().any(|p| p == key)
    }
    pub fn busy(&self) -> bool {
        !self.active.is_empty()
            || self.occupied
            || self.studio.busy()
            || self.view().loading.is_some()
            || self.profile_request != 0
    }
    fn issue(&mut self, job: Job) -> u64 {
        self.request += 1;
        self.outgoing.push_back((self.request, job));
        self.request
    }
    fn gate_job(&mut self, job: Job) {
        self.error = None;
        self.occupied = true;
        self.field = None;
        self.gate_request = self.issue(job)
    }
    pub fn notify(&mut self, message: impl Into<String>) {
        self.toast = Some((message.into(), self.now + 3200));
        self.dirty = true
    }
    pub fn input_for(&self, f: Field) -> &str {
        match f {
            Field::List => &self.list,
            Field::ThemeName => &self.studio.draft.name,
            Field::ThemeHex => &self.studio.hex,
            Field::ThemeDocument => &self.studio.document,
            Field::Handle => &self.handle,
            Field::Factor => &self.factor,
            Field::Password => &self.password,
            Field::Local => &self.pass,
            Field::Confirm => &self.confirm,
            Field::Search => &self.query,
            Field::Word => &self.words,
            Field::Reason => &self.report,
            Field::Recipient => &self.recipient,
            Field::Post => &self.input,
            Field::Message => &self.message,
            Field::Alt => &self.alt,
            Field::Name => &self.name,
            Field::Bio => &self.bio,
        }
    }
    pub fn edit(&mut self, f: Field) -> &mut String {
        match f {
            Field::List => &mut self.list,
            Field::ThemeName => &mut self.studio.draft.name,
            Field::ThemeHex => &mut self.studio.hex,
            Field::ThemeDocument => &mut self.studio.document,
            Field::Handle => &mut self.handle,
            Field::Factor => &mut self.factor,
            Field::Password => &mut self.password,
            Field::Local => &mut self.pass,
            Field::Confirm => &mut self.confirm,
            Field::Search => &mut self.query,
            Field::Word => &mut self.words,
            Field::Reason => &mut self.report,
            Field::Recipient => &mut self.recipient,
            Field::Post => &mut self.input,
            Field::Message => &mut self.message,
            Field::Alt => &mut self.alt,
            Field::Name => &mut self.name,
            Field::Bio => &mut self.bio,
        }
    }
    pub fn edited(&mut self) {
        self.dirty = true;
        self.error = None;
        if self.field == Some(Field::ThemeName) {
            let name = &mut self.studio.draft.name;
            if let Some((end, _)) = name.char_indices().nth(crate::theme::MAX_NAME) {
                name.truncate(end);
            }
        }
        if self.challenge && self.field == Some(Field::Handle) {
            self.challenge = false;
            self.clean_secrets()
        }
        if matches!(
            self.field,
            Some(Field::Search | Field::Post | Field::Recipient)
        ) {
            self.suggest_at = self.now + 320;
            self.suggestions.clear();
            self.suggest_request = 0;
        }
    }
    pub fn scroll(&mut self, dy: i32) {
        if self.gate.is_some() || self.sheet.is_some() {
            return;
        }
        self.pending_clip = None;
        self.autoplay_suspended = false;
        let v = self.view_mut();
        let dy = if matches!(v.page, Page::Stream(Stream::Messages(_))) {
            -dy
        } else {
            dy
        };
        v.y = (v.y + dy).clamp(0, v.extent);
        let more =
            dy > 0 && v.y >= v.extent - 440 && !v.content.cursor.is_empty() && v.error.is_none();
        self.dirty = true;
        if more {
            self.load(true)
        }
    }
    pub fn tick(&mut self, now: u64) {
        self.now = now;
        self.video_tick();
        if self.toast.as_ref().is_some_and(|t| now >= t.1) {
            self.toast = None;
            self.dirty = true
        }
        if self.pulse.as_ref().is_some_and(|p| now >= p.1 + 240) {
            self.pulse = None;
            self.dirty = true
        }
        if self.challenge_until != 0 && now >= self.challenge_until {
            self.clean_secrets();
            self.challenge = false;
            self.error = Some(Error("Sign in again to get a new code."));
            self.field = Some(Field::Password);
            self.dirty = true
        }
        if self.gate.is_some() {
            return;
        }
        if self.suggest_at != 0 && now >= self.suggest_at {
            self.suggest_at = 0;
            let q = match self.field {
                Some(Field::Search) => self.query.trim(),
                Some(Field::Recipient) => self.recipient.trim(),
                Some(Field::Post) => self
                    .input
                    .rsplit(char::is_whitespace)
                    .next()
                    .and_then(|s| s.strip_prefix('@'))
                    .unwrap_or(""),
                _ => "",
            }
            .trim_start_matches('@')
            .to_string();
            if !q.is_empty() && !q.contains("://") {
                self.suggest_request = self.issue(Job::Suggest(q))
            }
        }
        if self.user.chat
            && !self.preview
            && now >= self.next_chat
            && self.sheet.is_none()
            && self.view().y == 0
            && matches!(
                self.view().page,
                Page::Stream(Stream::Inbox(_) | Stream::Messages(_))
            )
            && !self.busy()
            && now > self.changed + 1000
        {
            self.load(false)
        }
        if !self.preview
            && !self.user.profile.did.is_empty()
            && now >= self.next_poll
            && !self.busy()
        {
            self.issue(Job::Unread);
            self.next_poll = now + 65000;
        }
    }
    pub fn clean_secrets(&mut self) {
        self.challenge_until = 0;
        self.factor.zeroize();
        self.password.zeroize();
        self.pass.zeroize();
        self.confirm.zeroize()
    }
    pub fn background(&mut self) {
        self.stop_video();
        self.hidden = true;
        if self.gate.is_none()
            && self.view().page == Page::Compose
            && !self.pending(&Pending::Publish)
        {
            self.remember_draft(false);
        }
        self.field = None;
        self.clean_secrets();
        self.challenge = false;
        self.forget_media = true;
        self.sheet = None;
        self.toast = None;
        self.pulse = None;
        if self.gate == Some(Gate::Remember) && !self.occupied {
            self.gate = None
        }
        // Dismissing an unsubmitted add-account form must lock the old
        // account just like leaving its feed. A browser grant still in progress
        // owns its own cancellation and timeout.
        if !self.occupied && self.gate == Some(Gate::Welcome) && !self.others.is_empty() {
            self.gate = None;
            self.handle.clear()
        }
        if self.browser.is_none()
            && self.gate.is_none()
            && matches!(self.mode, Mode::Device | Mode::Passphrase)
        {
            self.returning = true;
            self.lock_pending = true;
            self.issue(Job::Lock);
            self.gate = Some(Gate::Loading);
            self.occupied = true;
        }
    }
    pub fn foreground(&mut self) {
        self.hidden = false;
        if self.lock_pending {
            self.lock_pending = false;
            self.gate_job(Job::Boot)
        }
        self.dirty = true;
        self.next_poll = self.now + 3000;
    }
}
#[cfg(test)]
mod tests;

/// Values are mapped onto the same supported stops as the manual controls.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct SystemAppearance {
    pub theme: u8,
    pub text_size: u8,
    pub reduced: bool,
}
impl SystemAppearance {
    pub fn new(dark: bool, scale: &str, reduced: bool) -> Self {
        Self {
            theme: u8::from(!dark),
            text_size: match scale {
                "90%" => 1,
                "large" | "125%" => 2,
                _ => 0,
            },
            reduced,
        }
    }
}

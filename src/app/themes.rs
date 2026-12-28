//! Custom themes are app files. The active colors are an account preference.
//! Keep a draft isolated from both until the local user taps Save & apply.
use super::*;
use crate::theme::{
    self,
    files::{self, Change as FileChange, Entry, Library, Request, Update},
    Hsv, Palette, Role, Theme,
};

pub const TRACK_LEFT: i32 = 60;
pub const TRACK_WIDTH: i32 = 600;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThemeAction {
    Open,
    Refresh,
    Import,
    Review,
    New,
    Edit(usize),
    Apply(usize),
    Duplicate,
    Select(Role),
    Hex,
    Swatch(u32),
    Slider(usize),
    Repair,
    Save,
    Delete,
    Discard,
}

pub struct Studio {
    pub library: Library,
    pub draft: Theme,
    pub original: Option<Entry>,
    pub role: Role,
    pub hsv: Hsv,
    pub hex: String,
    pub document: String,
    pub via_agent: bool,
    pub agent_available: bool,
    pub(super) request: Option<u64>,
    initial: Theme,
}

impl Default for Studio {
    fn default() -> Self {
        let draft = Theme::new(Palette::get(0));
        Self {
            hsv: Hsv::new(draft.accent),
            initial: draft.clone(),
            draft,
            original: None,
            role: Role::Accent,
            hex: String::new(),
            document: String::new(),
            via_agent: false,
            agent_available: false,
            request: None,
            library: Library::default(),
        }
    }
}

impl Studio {
    pub fn busy(&self) -> bool {
        self.request.is_some()
    }
    pub fn modified(&self) -> bool {
        self.draft != self.initial
    }
    fn select(&mut self, role: Role) {
        self.role = role;
        self.hsv = Hsv::new(self.draft.color(role));
    }
    fn set_color(&mut self, c: u32) {
        self.draft.set(self.role, c);
        self.select(self.role)
    }
}

impl App {
    /// Withdrawing an endpoint clears its pending response in VioletOS.
    /// Keep it advertised throughout the studio, but never accept a second
    /// draft while the editor, a keyboard or a modal is open.
    pub fn theme_endpoint(&self) -> bool {
        !self.hidden
            && self.gate.is_none()
            && matches!(
                self.view().page,
                Page::Themes | Page::ThemeImport | Page::ThemeEditor
            )
    }

    pub fn accepts_theme(&self) -> bool {
        !self.hidden
            && self.gate.is_none()
            && !self.occupied
            && self.sheet.is_none()
            && self.field.is_none()
            && self.studio.document.is_empty()
            && !self.studio.busy()
            && matches!(self.view().page, Page::Themes | Page::ThemeImport)
    }

    /// The entire paired Agent contract. Never expose profile, library or
    /// editor contents. A successful call opens an unsaved, editable preview.
    pub fn agent_theme(&mut self, method: &str, payload: &[u8]) -> &'static [u8] {
        if method != theme::METHOD || !self.accepts_theme() {
            return br#"{"status":"unavailable"}"#;
        }
        match Theme::decode(payload) {
            Ok(theme) => {
                self.open_theme_editor(theme, None, true);
                br#"{"status":"preview"}"#
            }
            Err(theme::LOW_CONTRAST) => br#"{"status":"low_contrast"}"#,
            Err(theme::BAD_NAME) => br#"{"status":"invalid_name"}"#,
            Err(_) => br#"{"status":"invalid_theme"}"#,
        }
    }

    fn open_theme_editor(&mut self, theme: Theme, original: Option<Entry>, via_agent: bool) {
        if self.view().page == Page::ThemeImport {
            self.field = None;
            self.studio.document.clear();
            self.back();
        }
        self.studio.original = original;
        self.studio.initial = theme.clone();
        self.studio.draft = theme;
        self.studio.via_agent = via_agent;
        self.studio.hex.clear();
        self.studio.select(Role::Accent);
        self.push(Page::ThemeEditor);
        self.dirty = true;
    }

    pub(super) fn theme_input(&mut self) {
        match self.field {
            Some(Field::ThemeHex) => {
                let value = self.studio.hex.trim();
                if !value.is_empty() {
                    let digits = value.strip_prefix('#').unwrap_or(value);
                    let Some(color) = theme::parse_hex(&format!("#{digits}")) else {
                        self.notify("Enter six hex digits, like 74E0CD.");
                        return;
                    };
                    self.studio.set_color(color);
                }
                self.field = None;
            }
            Some(Field::ThemeDocument) => self.theme_action(ThemeAction::Review),
            _ => self.field = None,
        }
    }

    pub fn slide_color(&mut self, component: usize, x: i32) {
        if self.view().page != Page::ThemeEditor
            || self.studio.busy()
            || self.field.is_some()
            || self.sheet.is_some()
            || self.gate.is_some()
            || component >= 3
        {
            return;
        }
        let s = &mut self.studio;
        s.hsv.0[component] = (x - TRACK_LEFT).clamp(0, TRACK_WIDTH) as f32 / TRACK_WIDTH as f32;
        s.draft.set(s.role, s.hsv.color());
        self.dirty = true;
    }

    fn theme_request(&mut self, request: Request) {
        self.studio.request = Some(self.issue(Job::Themes(request)));
    }

    pub(super) fn theme_action(&mut self, op: ThemeAction) {
        use ThemeAction as T;
        if self.gate.is_some() || self.studio.busy() {
            return;
        }
        let page = &self.view().page;
        match op {
            T::Open if *page == Page::Settings => {
                self.push(Page::Themes);
                self.theme_request(Request::Scan);
            }
            T::Refresh
                if matches!(page, Page::ThemeImport | Page::Themes)
                    && self.studio.document.is_empty() =>
            {
                if *page == Page::ThemeImport {
                    self.back();
                }
                self.theme_request(Request::Scan);
            }
            T::Import if *page == Page::Themes => {
                self.studio.document.clear();
                self.push(Page::ThemeImport);
            }
            T::Review if *page == Page::ThemeImport => {
                match Theme::decode(self.studio.document.as_bytes()) {
                    Ok(draft) => self.open_theme_editor(draft, None, false),
                    Err(e) => self.notify(e.0),
                }
            }
            T::New if *page == Page::Themes => {
                self.open_theme_editor(Theme::new(self.palette()), None, false)
            }
            T::Apply(i) | T::Edit(i) if *page == Page::Themes => {
                let Some(entry) = self.studio.library.entries.get(i).cloned() else {
                    return;
                };
                if op == T::Apply(i) {
                    self.user.settings.follow_system = false;
                    self.user.settings.custom_theme = Some(entry.theme);
                    self.save_settings();
                } else {
                    self.open_theme_editor(entry.theme.clone(), Some(entry), false);
                }
            }
            T::Discard if *page == Page::ThemeImport => {
                self.sheet = None;
                self.studio.document.clear();
                self.back();
            }
            _ if *page != Page::ThemeEditor => (),
            T::Duplicate if self.studio.original.is_some() => {
                self.studio.original = None;
                self.studio.draft.name.clear();
                self.field = Some(Field::ThemeName);
                self.sheet = None;
            }
            T::Select(role) => self.studio.select(role),
            T::Swatch(c) => self.studio.set_color(c),
            T::Hex => {
                self.studio.hex.clear();
                self.field = Some(Field::ThemeHex);
            }
            T::Repair => {
                self.studio.draft.repair();
                self.studio.select(self.studio.role);
            }
            T::Save => {
                let mut draft = self.studio.draft.clone();
                draft.name = draft.name.trim().to_string();
                if let Err(e) = draft.validate() {
                    if e == theme::BAD_NAME {
                        self.field = Some(Field::ThemeName);
                    }
                    self.notify(e.0);
                } else if self
                    .studio
                    .library
                    .taken(&draft.name, self.studio.original.as_ref())
                {
                    self.field = Some(Field::ThemeName);
                    self.notify(files::NAME_TAKEN.0);
                } else {
                    self.field = None;
                    self.theme_request(Request::Save(draft, self.studio.original.clone()));
                }
            }
            T::Delete => {
                self.sheet = None;
                if let Some(entry) = self.studio.original.clone() {
                    self.theme_request(Request::Delete(entry));
                }
            }
            T::Discard => {
                self.sheet = None;
                self.studio.draft = self.studio.initial.clone();
                self.back();
            }
            _ => (),
        }
    }

    pub(super) fn theme_result(&mut self, result: Result<Update>) {
        self.studio.request = None;
        let update = match result {
            Ok(update) => update,
            Err(e) => {
                self.notify(e.0);
                return;
            }
        };
        self.studio.library = update.library;
        self.view_mut().y = 0;
        update.change.select(&mut self.user.settings.custom_theme);
        let message = match update.change {
            FileChange::Scanned => return,
            FileChange::Saved(_) => {
                self.user.settings.follow_system = false;
                self.feedback = Some("success");
                "Theme saved and applied"
            }
            FileChange::Deleted(_) => "Theme deleted",
        };
        if !self.hidden {
            self.notify(message);
        }

        self.studio.initial = self.studio.draft.clone();
        self.studio.original = None;
        if self.view().page == Page::ThemeEditor {
            // A pending lock can cover the editor. Never send Back to
            // the sign-in gate when a file receipt arrives in the background.
            self.tabs[self.tab].pop();
            self.slide = -1;
        }
    }
}

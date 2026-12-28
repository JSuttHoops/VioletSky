use super::*;
impl Ui {
    pub(super) fn menu_line(&mut self, top: i32, icon: &str, label: &str, action: A, arrow: bool) {
        let fg = if matches!(icon, "trash-2" | "log-out") {
            self.p.alert
        } else {
            self.p.fg
        };
        self.icon(icon, 64, top + 53, 40, fg);
        self.fit(123, top + 52, label, Strong, 29, 482, fg);
        if arrow {
            self.icon("chevron-right", 653, top + 52, 31, self.p.muted)
        }
        self.d.hit(R(10, top, 700, 104), action)
    }
    pub(super) fn panel(&mut self, a: &App, s: &Sheet) {
        self.d.hits.clear();
        let p = self.p;
        self.d.fill(SCREEN, 0x85000000);
        self.d.hit(SCREEN, A::Close);
        if let Sheet::PasswordHelp = s {
            self.d.round(R(0, 458, 720, 1210), 55, p.bg);
            self.d.hit(R(0, 458, 720, 1142), A::None);
            self.d.round(R(310, 476, 100, 9), 4, p.line);
            self.d
                .label(43, 573, "Other ways to sign in", Strong, 44, p.fg);
            self.tool("x", 647, 571, 40, p.dim, A::Close);
            self.d
                .label(43, 690, "Sign in on Bluesky", Strong, 32, p.fg);
            self.lines(
                43,
                740,
                628,
                "Sign in on Bluesky’s website so only Bluesky sees your password.",
                28,
                p.dim,
                5,
            );
            self.button(R(42, 937, 636, 98), "Phone browser", true, A::OAuth(false));
            self.button(
                R(42, 1055, 636, 98),
                "Computer browser",
                false,
                A::OAuth(true),
            );
            self.d
                .label(43, 1247, "Already have an app password?", Strong, 32, p.fg);
            self.lines(43,1297,630,"Enter it in the Bluesky password field. App passwords are optional. You can revoke one without changing your account password.",28,p.dim,6);
            return;
        }
        if let Sheet::Drawer = s {
            let person = &a.user.profile;
            self.d.fill(R(0, 0, 581, 1600), p.bg);
            self.d.hit(R(0, 0, 581, 1600), A::None);
            self.portrait(person, 107, 182, 61);
            self.tool("chevron-down", 500, 182, 48, p.fg, A::Push(Page::Accounts));
            self.fit(44, 310, &person.name, Strong, 39, 500, p.fg);
            self.fit(
                44,
                365,
                &format!("@{}", person.handle),
                Sans,
                27,
                499,
                p.dim,
            );
            self.d.hit(R(29, 93, 410, 301), A::Tab(4));
            self.fit(
                44,
                444,
                &format!(
                    "{} followers   ·   {} following",
                    compact(person.followers),
                    compact(person.follows)
                ),
                Sans,
                26,
                511,
                p.dim,
            );
            self.d.fill(R(43, 510, 495, 1), p.line);
            let list = [
                ("house", "Home", A::Tab(0)),
                ("user", "Profile", A::Tab(4)),
                ("bookmark", "Saved", A::Open(Stream::Saved)),
                ("rss", "Feeds", A::Push(Page::FeedSettings)),
                ("list", "Lists", A::Open(Stream::Lists(person.did.clone()))),
                ("file-text", "Drafts", A::Push(Page::Drafts)),
                ("shield", "Moderation", A::Push(Page::Moderation)),
                ("settings", "Settings", A::Push(Page::Settings)),
            ];
            self.d.clip = R(0, 0, 581, 1600);
            for (i, (icon, label, act)) in list.into_iter().enumerate() {
                self.menu_line(541 + i as i32 * 109, icon, label, act, false)
            }
            self.d.clip = SCREEN;
            self.wings(78, 1503, 65, 0.);
            self.d.label(140, 1503, "VioletSky", Strong, 29, p.dim);
            return;
        }
        if let Sheet::Photo(photos, index) = s {
            self.d.fill(SCREEN, BLACK);
            if let Some(img) = photos.get(*index) {
                let photo = self
                    .images
                    .get(&img.full, 1050)
                    .or_else(|| self.images.get(&img.thumb, 600));
                if let Some(im) = photo {
                    self.d.photo(&im, R(0, 210, 720, 1120).fit(&im), 0)
                } else {
                    self.loading(360, 755)
                }
                self.d.center(
                    360,
                    138,
                    &format!("{} of {}", index + 1, photos.len()),
                    Strong,
                    28,
                    WHITE,
                );
                if !img.alt.is_empty() {
                    self.lines(37, 1360, 646, &img.alt, 26, WHITE, 5);
                }
            }
            self.tool("x", 63, 138, 42, WHITE, A::Close);
            return;
        }
        let list = self.menu_entries(a, s);
        let (top, intro) = super::motion::panel_top(s, list.len());
        self.d.round(R(0, top, 720, 1600 - top + 60), 57, p.bg);
        self.d.hit(R(0, top, 720, 1600 - top), A::None);
        self.d.round(R(312, top + 18, 96, 9), 4, p.line);
        if let Sheet::Message(i) = s {
            for (k, emoji) in REACTIONS.iter().enumerate() {
                let x = 91 + k as i32 * 107;
                if matches!(a.view().content.rows.get(*i),Some(Item::Message(m)) if m.own_reaction==*emoji)
                {
                    self.d.circle(x, top + 104, 44, p.tint)
                }
                self.d.center(x, top + 104, emoji, Sans, 43, p.fg);
                self.d
                    .hit(R::mid(x, top + 104, 103, 94), A::Emoji(*i, k as u8))
            }
        } else if matches!(s, Sheet::ChatAccess) {
            self.lines(42,top+73,630,"Allow VioletSky to read and send messages. Turning chat off stops message requests on this phone. Your Bluesky account settings stay the same.",28,p.dim,5);
        } else if matches!(s, Sheet::Image) {
            self.lines(
                42,
                top + 62,
                630,
                "Take a new photo or choose a photo you sent to VioletSky with Violet Agent.",
                28,
                p.dim,
                3,
            );
        }
        for (i, (icon, label, act)) in list.into_iter().enumerate() {
            self.menu_line(top + 60 + intro + i as i32 * 104, icon, label, act, false)
        }
        if let Sheet::Link(uri) = s {
            self.d.center(360, top + 90, "Share link", Strong, 35, p.fg);
            if let Ok(code) = qrcode::QrCode::new(uri.as_bytes()) {
                let count = code.width() as i32;
                let w = 421 / (count + 8);
                let rect = R::mid(360, top + 370, w * count, w * count);
                self.d.round(rect.inside(-4 * w), 18, WHITE);
                for (i, dark) in code.into_colors().iter().enumerate() {
                    if *dark == qrcode::Color::Dark {
                        self.d.fill(
                            R(
                                rect.0 + i as i32 % count * w,
                                rect.1 + i as i32 / count * w,
                                w,
                                w,
                            ),
                            BLACK,
                        )
                    }
                }
            }
            self.lines(49, top + 619, 622, uri, 24, p.dim, 4);
        }
        self.button(R(39, 1450, 642, 92), "Close", false, A::Close)
    }
    pub(super) fn local_view(&mut self, a: &mut App) {
        let p = self.p;
        match a.view().page {
            Page::Themes => self.theme_library(a),
            Page::ThemeEditor => self.theme_editor(a),
            Page::ThemeImport => self.theme_import(a),
            Page::Settings => {
                self.title("Settings");
                self.menu_line(
                    193,
                    "circle-user-round",
                    "Accounts",
                    A::Push(Page::Accounts),
                    true,
                );
                self.menu_line(296, "shield", "Moderation", A::Push(Page::Moderation), true);
                let sync = a.settings().follow_system;
                let look = a.appearance();
                self.rule(24, 407);
                self.d.label(34, 470, "Appearance", Strong, 31, p.fg);
                if sync {
                    self.d.right(681, 470, "System", Strong, 26, p.accent);
                } else if let Some(theme) = &a.settings().custom_theme {
                    let name = self.d.fit_text(&theme.name, Strong, 28, 398);
                    self.d.right(681, 470, &name, Strong, 28, p.accent);
                }
                self.tabs(
                    &["Dim", "Light", "Black", "Custom"],
                    505,
                    if !sync && a.settings().custom_theme.is_some() {
                        3
                    } else {
                        look.theme as usize
                    },
                    |i| {
                        if i == 3 {
                            A::Theme(crate::app::ThemeAction::Open)
                        } else {
                            A::Setting(i as u8)
                        }
                    },
                );
                self.d.label(34, 650, "Follow VioletOS", Sans, 31, p.fg);
                self.toggle(639, 650, sync);
                self.d.hit(R(14, 601, 692, 98), A::Setting(12));
                if sync {
                    self.d.label(
                        34,
                        735,
                        "Colors, text size and motion follow your phone.",
                        Sans,
                        27,
                        p.fg,
                    );
                    self.d.label(
                        34,
                        785,
                        "Choose a theme to switch to manual settings.",
                        Sans,
                        26,
                        p.dim,
                    );
                    self.rule(24, 844);
                } else {
                    self.d.label(34, 740, "Post text size", Strong, 31, p.fg);
                    self.tabs(
                        &["Standard", "Small", "Large"],
                        765,
                        look.text_size as usize,
                        |i| A::Setting(i as u8 + 3),
                    );
                }
                for (i, (name, on)) in [
                    ("Reduce motion", look.reduced),
                    ("Data saver", a.settings().data_saver),
                    ("Disable haptics", a.settings().quiet),
                    ("Hide replies on Home", a.settings().hide_replies),
                    ("Hide reposts on Home", a.settings().hide_reposts),
                    ("Autoplay videos", !a.settings().disable_autoplay),
                ]
                .into_iter()
                .enumerate()
                {
                    let y = 908 + i as i32 * 90;
                    if i == 0 && sync {
                        self.d.label(34, y, "Post text", Sans, 31, p.fg);
                        let size = ["Standard", "Small", "Large"][look.text_size as usize];
                        let status = if look.reduced {
                            format!("{size} · Reduced motion")
                        } else {
                            size.to_string()
                        };
                        self.d.right(681, y, &status, Sans, 28, p.dim);
                        continue;
                    }
                    self.d.label(34, y, name, Sans, 31, p.fg);
                    self.toggle(639, y, on);
                    self.d.hit(R(14, y - 45, 692, 90), A::Setting(i as u8 + 6))
                }
                self.menu_line(1420, "log-out", "Sign out", A::sheet(Sheet::SignOut), false)
            }
            Page::Description(ref title, ref body) => {
                self.title(title);
                self.d.clip = R(0, 178, 720, 1380);
                let offset = a.view().y;
                let bottom = self.lines(40, 220 - offset, 640, body, self.sz, p.fg, body.len() + 1);
                self.d.clip = SCREEN;
                a.view_mut().extent = (bottom + offset - 1480).max(0)
            }
            Page::Moderation => {
                self.title("Moderation");
                self.menu_line(
                    182,
                    "eye-off",
                    "Muted accounts",
                    A::Open(Stream::Mutes),
                    true,
                );
                self.menu_line(
                    286,
                    "shield",
                    "Blocked accounts",
                    A::Open(Stream::Blocks),
                    true,
                );
                self.d
                    .label(42, 446, "Muted words on this phone", Strong, 32, p.fg);
                self.input(a, Field::Word, 495, "Add a word or phrase");
                self.button(R(480, 618, 198, 71), "Add", true, A::Submit);
                let bottom = if a.field == Some(Field::Word) {
                    a.keys_top
                } else {
                    1550
                };
                let visible = (bottom - 710).max(0);
                let extent = (a.settings().words.len() as i32 * 90 - visible).max(0);
                a.view_mut().extent = extent;
                a.view_mut().y = a.view().y.min(extent);
                self.d.clip = R(0, 710, 720, visible);
                for (i, word) in a.settings().words.iter().enumerate() {
                    let y = 755 + i as i32 * 90 - a.view().y;
                    if y + 42 < 710 || y - 42 > bottom {
                        continue;
                    }
                    self.fit(42, y, word, Sans, 30, 536, p.fg);
                    self.tool("x", 649, y, 35, p.dim, A::RemoveWord(i));
                }
                self.d.clip = SCREEN;
            }
            Page::Accounts => {
                self.title("Accounts");
                let mut y = 244;
                for who in &a.others {
                    self.portrait(who, 84, y, 47);
                    self.fit(153, y - 21, &who.name, Strong, 32, 441, p.fg);
                    self.fit(
                        153,
                        y + 23,
                        &format!("@{}", who.handle),
                        Sans,
                        26,
                        462,
                        p.dim,
                    );
                    if who.did == a.user.profile.did {
                        self.icon("check", 650, y, 43, p.accent)
                    }
                    self.d
                        .hit(R(24, y - 60, 672, 120), A::Switch(who.did.clone()));
                    y += 134
                }
                self.menu_line(y, "plus", "Add account", A::Login, false);
                self.menu_line(
                    y + 213,
                    "message-circle",
                    if a.user.chat {
                        "Direct messages on"
                    } else {
                        "Direct messages off"
                    },
                    A::sheet(Sheet::ChatAccess),
                    true,
                );
                if a.mode == crate::store::Mode::Memory {
                    self.menu_line(
                        y + 106,
                        "lock-keyhole",
                        "Stay signed in",
                        A::Remember,
                        false,
                    )
                }
            }
            Page::Drafts => {
                self.title("Drafts");
                if a.drafts.is_empty() {
                    self.d.center(360, 747, "No drafts", Strong, 38, p.dim)
                }
                self.d.clip = R(0, 177, 720, 1395);
                for (i, draft) in a.drafts.iter().enumerate() {
                    let y = 210 + i as i32 * 150 - a.view().y;
                    self.fit(
                        36,
                        y + 31,
                        &draft.title().replace('\n', " "),
                        Strong,
                        30,
                        550,
                        p.fg,
                    );
                    let detail = if draft.parts.len() > 1 {
                        format!("{} posts", draft.parts.len())
                    } else if draft.reply.is_some() {
                        "Reply".into()
                    } else {
                        "Post".into()
                    };
                    self.d.label(36, y + 83, &detail, Sans, 26, p.muted);
                    self.d.hit(R(18, y, 562, 137), A::Edit(Edit::Resume(i)));
                    self.tool(
                        "trash-2",
                        650,
                        y + 57,
                        37,
                        p.dim,
                        A::sheet(Sheet::Confirm(
                            "Delete this draft".into(),
                            Box::new(A::Edit(Edit::Forget(i))),
                        )),
                    );
                    self.rule(34, y + 129)
                }
                self.d.clip = SCREEN;
                a.view_mut().extent = (a.drafts.len() as i32 * 150 - 1300).max(0)
            }
            Page::Compose => self.compose(a),
            Page::ProfileEdit => self.profile_edit(a),
            Page::Camera => self.finder(a),
            Page::Report(_) => self.report(a),
            Page::Contacts(ref purpose) => {
                self.title(if matches!(purpose, Contact::List(_)) {
                    "Add to list"
                } else {
                    "New message"
                });
                self.input(a, Field::Recipient, 208, "Find someone");
                self.suggest(a, 347);
                if a.pending(&Pending::Chat) || a.pending(&Pending::Lists) {
                    self.loading(360, 1074)
                }
            }
            Page::NewList => {
                self.title("New list");
                self.d.label(42, 273, "List name", Strong, 31, p.fg);
                self.input(a, Field::List, 319, "Add a name");
                self.lines(
                    42,
                    481,
                    627,
                    "Anyone on Bluesky can see this list and its members.",
                    28,
                    p.dim,
                    4,
                );
                self.button(R(42, 735, 636, 98), "Create list", true, A::CreateList)
            }
            Page::FeedSettings => {
                self.title("Home feeds");
                self.menu_line(186, "rss", "Discover feeds", A::Open(Stream::Picks), true);
                self.lines(
                    40,
                    326,
                    642,
                    "Pins and their order apply to this phone. Swipe between feeds on Home.",
                    27,
                    p.dim,
                    3,
                );
                self.d.clip = R(0, 470, 720, 1082);
                for (i, f) in a.feeds.iter().enumerate() {
                    let y = 529 + 114 * i as i32 - a.view().y;
                    self.fit(41, y, &f.name, Strong, 31, 440, p.fg);
                    self.d.hit(R(20, y - 51, 450, 100), A::Feed(i));
                    if i > 1 {
                        self.tool("arrow-up", 547, y, 42, p.dim, A::Reorder(i))
                    }
                    if i > 0 {
                        self.tool("pin-off", 651, y, 39, p.accent, A::Unpin(i))
                    }
                    self.rule(39, y + 56)
                }
                self.d.clip = SCREEN;
                a.view_mut().extent = (a.feeds.len() as i32 * 114 - 1014).max(0)
            }
            Page::Stream(_) => (),
        }
    }
}

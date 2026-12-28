use super::*;
impl Ui {
    pub(super) fn header(&mut self, a: &App, s: &Stream) -> i32 {
        use Stream::*;
        let p = self.p;
        let root = a.tabs[a.tab].len() == 1;
        let title = match s {
            Explore | Search(..) => {
                if !root {
                    self.tool("arrow-left", 46, 124, 41, p.fg, A::Back)
                }
                let x = if root { 23 } else { 91 };
                let r = R(x, 86, 694 - x, 78);
                self.d.round(r, 39, p.surface);
                self.icon("search", x + 45, 125, 36, p.muted);
                let showing = if a.query.is_empty() {
                    "Search Bluesky"
                } else {
                    &a.query
                };
                let width = self.fit(
                    x + 82,
                    125,
                    showing,
                    Sans,
                    29,
                    r.2 - 164,
                    if a.query.is_empty() { p.muted } else { p.fg },
                );
                self.d.hit(r, A::Focus(Field::Search));
                if a.field == Some(Field::Search) {
                    self.d.round(
                        R(
                            x + 82 + if a.query.is_empty() { 0 } else { width },
                            104,
                            3,
                            41,
                        ),
                        1,
                        p.accent,
                    );
                    self.tool("x", 650, 125, 33, p.dim, A::HideKeys)
                } else if !a.query.is_empty() {
                    self.tool("x", 650, 125, 33, p.dim, A::ClearSearch)
                }
                if let Search(_, k) = s {
                    self.tabs(
                        &["Top", "Latest", "People", "Feeds"],
                        178,
                        *k as usize,
                        |i| A::View(i as u8),
                    );
                    return 266;
                }
                self.d.label(
                    30,
                    239,
                    if a.field == Some(Field::Search) && !a.suggestions.is_empty() {
                        "People"
                    } else {
                        "Trending"
                    },
                    Strong,
                    40,
                    p.fg,
                );
                return 290;
            }
            Inbox(req) => {
                self.title("Messages");
                self.tabs(&["Chats", "Requests"], 175, usize::from(*req), |i| {
                    A::View(i as u8)
                });
                return 262;
            }
            Alerts(k) => {
                self.title("Notifications");
                self.tool("check-check", 661, 122, 40, p.dim, A::MarkSeen);
                self.tabs(&["All", "Mentions", "Replies"], 175, *k as usize, |i| {
                    A::View(i as u8)
                });
                return 262;
            }
            Author(..) => {
                let name = a
                    .view()
                    .content
                    .profile
                    .as_ref()
                    .map(|p| p.name.as_str())
                    .unwrap_or("Profile");
                self.title(name);
                if root {
                    self.d.fill(R(0, 68, 101, 101), p.bg);
                    self.tool("menu", 57, 121, 43, p.fg, A::Drawer)
                }
                self.tool("ellipsis", 662, 121, 43, p.fg, A::Profile(Op::Menu));
                return 174;
            }
            Lists(id) if *id == a.user.profile.did => {
                self.title("Lists");
                self.tool("plus", 658, 120, 43, p.accent, A::Push(Page::NewList));
                return 174;
            }
            List(uri) if uri.starts_with(&format!("at://{}/", a.user.profile.did)) => {
                self.title("List members");
                self.tool("user-plus", 658, 120, 42, p.accent, A::AddToList);
                return 174;
            }
            Messages(id) => {
                let name = a
                    .channel
                    .as_ref()
                    .filter(|c| c.id == *id)
                    .map(|c| c.peer.name.as_str())
                    .unwrap_or("Conversation");
                self.title(name);
                self.tool(
                    "ellipsis",
                    661,
                    121,
                    43,
                    p.fg,
                    A::sheet(Sheet::Conversation),
                );
                return 174;
            }
            Thread(_) => "Thread",
            Home(_) => "Feed",
            Saved => "Saved posts",
            Feeds(_) => "Feeds",
            List(_) => "List members",
            Starter(_) => "Starter pack",
            Lists(_) => "Lists",
            Packs(_) => "Starter packs",
            Followers(_) => "Followers",
            Following(_) => "Following",
            Likes(_) => "Liked by",
            Reposted(_) => "Reposted by",
            Quotes(_) => "Quotes",
            Blocks => "Blocked accounts",
            Mutes => "Muted accounts",
            Picks => "Discover feeds",
        };
        self.title(title);
        174
    }
    pub(super) fn profile_header(&mut self, a: &App, person: &Person, y: i32, s: &Stream) -> i32 {
        let p = self.p;
        let tab = if let Stream::Author(_, k) = s { *k } else { 0 };
        let r = R(0, y, W, 232);
        self.d.grad(r, 0, p.tint, p.surface);
        if r.bottom() > self.d.clip.1 {
            if let Some(im) = self.images.get(&person.banner, 720) {
                self.cover(&im, r, 0)
            }
        }
        self.d.circle(115, y + 222, 90, p.bg);
        self.portrait(person, 115, y + 222, 82);
        let own = person.did == a.user.profile.did && !a.preview;
        let follows = !person.following.is_empty();
        let label = if own {
            "Edit profile"
        } else if !person.blocking.is_empty() {
            "Unblock"
        } else if follows {
            "Following"
        } else {
            "Follow"
        };
        self.button(
            R(473, y + 255, 219, 68),
            label,
            !own && !follows,
            A::Profile(Op::Follow),
        );
        if !own && !person.hidden() {
            self.tool(
                "message-circle",
                407,
                y + 288,
                43,
                p.fg,
                A::Profile(Op::Chat),
            )
        }
        self.tool("share", 315, y + 288, 40, p.fg, A::Profile(Op::Share));
        let w = self.fit(27, y + 374, &person.name, Strong, 43, 608, p.fg);
        if person.verified {
            self.icon("badge-check", w + 60, y + 374, 40, p.accent)
        }
        self.fit(
            28,
            y + 427,
            &format!("@{}", person.handle),
            Sans,
            28,
            660,
            p.dim,
        );
        let mut x = 27;
        let mut at = y + 501;
        for (n, kind, action) in [
            (
                person.followers,
                "followers",
                A::Open(Stream::Followers(person.did.clone())),
            ),
            (
                person.follows,
                "following",
                A::Open(Stream::Following(person.did.clone())),
            ),
            (person.posts, "posts", A::None),
        ] {
            let old = x;
            let num = compact(n);
            x += self.fit(x, at, &num, Strong, 27, 108, p.fg) + 8;
            x += self.fit(x, at, kind, Sans, 25, 146, p.dim) + 26;
            self.d.hit(R(old, at - 36, x - old, 72), action)
        }
        at += 41;
        if person.followed_by || person.muted {
            self.d.label(
                28,
                at + 16,
                if person.muted { "Muted" } else { "Follows you" },
                Strong,
                24,
                p.dim,
            );
            at += 53
        }
        if !person.bio.is_empty() {
            at = self.lines(28, at, 658, &person.bio, 29, p.fg, 12) + 18
        }
        let labels = if own {
            &["Posts", "Replies", "Media", "Feeds", "Packs", "Likes"][..]
        } else {
            &["Posts", "Replies", "Media", "Feeds", "Packs"][..]
        };
        self.tabs(labels, at, tab as usize, |k| A::View(k as u8));
        at + 87
    }
    pub(super) fn row(&mut self, a: &App, i: usize, row: &Item, y: i32) -> i32 {
        let p = self.p;
        match row {
            Item::Person(person) => {
                let use_y = y + 65;
                self.portrait(person, 68, use_y, 43);
                self.fit(133, use_y - 21, &person.name, Strong, 30, 339, p.fg);
                self.fit(
                    133,
                    use_y + 21,
                    &format!("@{}", person.handle),
                    Sans,
                    26,
                    339,
                    p.dim,
                );
                if matches!(&a.view().page,Page::Stream(Stream::List(id)) if id.starts_with(&format!("at://{}/",a.user.profile.did)))
                {
                    self.tool(
                        "user-minus",
                        640,
                        y + 68,
                        39,
                        p.dim,
                        A::sheet(Sheet::Confirm(
                            "Remove from list".into(),
                            Box::new(A::Row(i, Op::Unlist)),
                        )),
                    )
                } else if person.did != a.user.profile.did {
                    let action = if !person.blocking.is_empty() {
                        "Unblock"
                    } else if person.muted {
                        "Unmute"
                    } else if person.following.is_empty() {
                        "Follow"
                    } else {
                        "Following"
                    };
                    self.button(
                        R(500, y + 32, 194, 66),
                        action,
                        action == "Follow",
                        A::Row(i, Op::Follow),
                    )
                }
                let at = y + 129;
                if !person.bio.is_empty() {
                    self.lines(130, at - 3, 554, &person.bio, 27, p.fg, 3) + 22
                } else {
                    at
                }
            }
            Item::Card(c) => {
                let topic = c.uri.starts_with("search:");
                let pin = c.uri.contains("/app.bsky.feed.generator/")
                    || c.uri.contains("/app.bsky.graph.list/");
                let yy = y + if topic { 55 } else { 72 };
                if topic {
                    self.icon("hash", 53, yy, 34, p.muted)
                } else if let Some(im) = (y + 146 >= self.d.clip.1)
                    .then(|| self.images.get(&c.image, 96))
                    .flatten()
                {
                    self.cover(&im, R(27, y + 27, 90, 90), 21)
                } else {
                    self.d.round(R(27, y + 27, 90, 90), 21, p.tint);
                    self.icon(if pin { "rss" } else { "users" }, 72, yy, 44, p.accent)
                }
                let x = if topic { 98 } else { 141 };
                self.fit(
                    x,
                    yy - if c.detail.is_empty() { 0 } else { 19 },
                    &c.title,
                    Strong,
                    30,
                    605 - x,
                    p.fg,
                );
                if !c.detail.is_empty() {
                    self.fit(x, yy + 25, &c.detail, Sans, 25, 605 - x, p.dim);
                }
                if pin {
                    let pinned = a.feeds.iter().any(|f| f.uri == c.uri);
                    self.tool(
                        if pinned { "pin-off" } else { "pin" },
                        656,
                        yy,
                        40,
                        if pinned { p.accent } else { p.dim },
                        A::Row(i, Op::Pin),
                    );
                } else {
                    self.icon("chevron-right", 661, yy, 36, p.muted)
                }
                y + if topic { 110 } else { 144 }
            }
            Item::Alert(alert) => {
                let (verb, icon, color) = match alert.reason.as_str() {
                    "like" | "like-via-repost" => ("liked your post", "heart", p.like),
                    "repost" | "repost-via-repost" => ("reposted your post", "repeat-2", p.repost),
                    "follow" => ("followed you", "user-plus", p.accent),
                    "mention" => ("mentioned you", "at-sign", p.accent),
                    "quote" => ("quoted your post", "quote", p.repost),
                    _ => ("replied to you", "message-circle", p.accent),
                };
                if !alert.seen {
                    self.d.circle(16, y + 48, 7, p.accent)
                }
                self.icon(icon, 64, y + 50, 41, color);
                self.portrait(&alert.person, 147, y + 56, 33);
                self.fit(198, y + 54, &alert.person.name, Strong, 30, 389, p.fg);
                self.d.right(
                    688,
                    y + 54,
                    &age(alert.when, crate::epoch()),
                    Sans,
                    25,
                    p.dim,
                );
                let phrase = if alert.count == 1 {
                    verb.into()
                } else {
                    format!("and {} more {verb}", alert.count - 1)
                };
                self.fit(115, y + 123, &phrase, Sans, 28, 574, p.fg);
                if alert.preview.is_empty() {
                    y + 170
                } else {
                    self.lines(115, y + 160, 575, &alert.preview, 28, p.dim, 4) + 28
                }
            }
            Item::Chat(c) => {
                self.portrait(&c.peer, 75, y + 83, 48);
                self.fit(148, y + 56, &c.peer.name, Strong, 31, 397, p.fg);
                self.d
                    .right(687, y + 56, &age(c.at, crate::epoch()), Sans, 24, p.muted);
                self.fit(
                    148,
                    y + 109,
                    &c.text,
                    Sans,
                    28,
                    465,
                    if c.unread > 0 { p.fg } else { p.muted },
                );
                if c.unread > 0 {
                    self.d.circle(660, y + 110, 11, p.accent)
                } else if c.muted {
                    self.icon("bell-off", 660, y + 110, 29, p.muted)
                }
                y + 166
            }
            Item::Notice(msg) => {
                self.center_fit(360, y + 65, msg, Sans, 29, 650, p.dim);
                y + 130
            }
            _ => y,
        }
    }
    pub(super) fn messages(&mut self, a: &App, top: i32, bottom: i32, heights: &mut [i32]) -> i32 {
        let mut y = bottom - 28 + a.view().y + a.stretch;
        if let Some((id, line, _)) = &a.outbox {
            if a.channel.as_ref().is_some_and(|c| &c.id == id) {
                let label = if line.is_empty() {
                    "Sharing post…"
                } else {
                    line.as_str()
                };
                let trimmed = self.d.fit_text(label, Sans, self.sz, 465);
                let w = self.d.width(&trimmed, Sans, self.sz) + 60;
                self.d.round(R(691 - w, y - 84, w, 84), 36, self.p.tint);
                self.d
                    .label(718 - w, y - 42, &trimmed, Sans, self.sz, self.p.accent);
                y -= 100;
            }
        }
        for (i, item) in a.view().content.rows.iter().enumerate() {
            if let Item::Message(m) = item {
                if heights[i] >= 0 && (y < top || y - heights[i] >= bottom) {
                    y -= heights[i];
                    continue;
                }
                let initial_y = y;
                let me = m.sender == a.user.profile.did;
                let body = if m.body.is_empty() {
                    "Shared post"
                } else {
                    &m.body
                };
                let lines = self.wrap(body, self.sz, 480, 1024);
                // Measure and draw the same ranges. Word-by-word rounding can otherwise
                // push the last glyph onto a new line outside a short bubble.
                let w = lines
                    .iter()
                    .map(|r| self.d.width(&body[r.clone()], Sans, self.sz))
                    .max()
                    .unwrap_or(90)
                    .clamp(82, 508)
                    + 56;
                let line_height = (self.sz * 13 + 5) / 10;
                let h = lines.len() as i32 * line_height + 42;
                let x = if me { 691 - w } else { 29 };
                if !m.reactions.is_empty() {
                    self.d
                        .label(x + 18, y - 17, &m.reactions.join(" "), Sans, 27, self.p.dim);
                    y -= 39
                }
                y -= h;
                if y + h >= top && y < bottom {
                    let r = R(x, y, w, h);
                    self.d
                        .round(r, 35, if me { self.p.accent } else { self.p.surface });
                    let color = if me { self.p.on } else { self.p.fg };
                    for (j, range) in lines.iter().enumerate() {
                        let baseline = y + 20 + j as i32 * line_height + line_height / 2;
                        if baseline + line_height > top && baseline - line_height < bottom {
                            self.d.label(
                                x + 28,
                                baseline,
                                &body[range.clone()],
                                Sans,
                                self.sz,
                                color,
                            )
                        }
                    }
                    self.d.hit(r, A::Row(i, Op::Menu))
                }
                y -= 16;
                // Group messages at gaps in a conversation instead of by row
                // number so evicting old pages never moves the separator.
                let newer = i.checked_sub(1).and_then(|k| a.view().content.rows.get(k));
                if !matches!(newer,Some(Item::Message(n)) if n.at.abs_diff(m.at)<900) {
                    self.d.center(
                        360,
                        y - 22,
                        &age(m.at, crate::epoch()),
                        Sans,
                        22,
                        self.p.muted,
                    );
                    y -= 60
                }
                heights[i] = initial_y - y
            }
        }
        (top - y + a.view().y + a.stretch).max(0)
    }
    pub(super) fn chat_field(&mut self, a: &App, top: i32) {
        if a.channel.as_ref().is_some_and(|c| c.request) {
            self.button(
                R(30, top + 10, 660, 88),
                "Accept chat",
                true,
                A::Chat(crate::api::ChatAction::Accept),
            );
            return;
        }
        if a.share.is_some() {
            self.d.round(R(22, top - 77, 676, 77), 22, self.p.tint);
            self.d
                .label(49, top - 39, "Post attached", Strong, 28, self.p.accent);
            self.tool(
                "x",
                640,
                top - 38,
                34,
                self.p.accent,
                A::Edit(Edit::CancelShare),
            )
        }
        let r = R(21, top + 12, 678, 88);
        self.d.round(r, 44, self.p.surface);
        if a.message.is_empty() {
            self.d.label(55, r.cy(), "Message", Sans, 30, self.p.muted)
        } else {
            self.tail(55, r.cy(), &a.message, 30, 510, self.p.fg)
        }
        self.d.hit(r, A::Focus(Field::Message));
        if a.pending(&crate::app::Pending::Send) {
            self.loading(651, r.cy());
            return;
        }
        self.d.circle(
            651,
            r.cy(),
            34,
            if a.message.trim().is_empty() && a.share.is_none() {
                self.p.muted
            } else {
                self.p.accent
            },
        );
        self.tool("arrow-up", 651, r.cy(), 37, self.p.on, A::Send);
    }
    pub(super) fn suggest(&mut self, a: &App, top: i32) {
        if a.suggestions.is_empty() {
            return;
        }
        self.d.fill(R(0, top, 720, a.keys_top - top), self.p.bg);
        for (i, who) in a.suggestions.iter().enumerate() {
            let y = top + 72 + i as i32 * 133;
            self.portrait(who, 70, y, 42);
            self.fit(137, y - 22, &who.name, Strong, 30, 519, self.p.fg);
            self.fit(
                137,
                y + 21,
                &format!("@{}", who.handle),
                Sans,
                26,
                534,
                self.p.dim,
            );
            self.d.hit(R(0, y - 63, 720, 128), A::Contact(i))
        }
    }
}

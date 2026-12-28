use super::*;
use crate::moderation::Visibility;
impl Ui {
    pub fn pull(&mut self, _a: &App, amount: i32) {
        let y = 245 + amount.min(128) / 2;
        self.d.circle(360, y, 34, self.p.surface);
        self.icon(
            if amount < 128 {
                "arrow-down"
            } else {
                "refresh-cw"
            },
            360,
            y,
            34,
            self.p.accent,
        );
    }
    pub(super) fn nav(&mut self, a: &App) {
        let y = 1508;
        self.d.fill(R(0, 1444, 720, 156), self.p.bg);
        self.rule(0, 1444);
        for (i, name) in ["house", "search", "message-circle", "bell", "user"]
            .into_iter()
            .enumerate()
        {
            let x = i as i32 * 144 + 72;
            let selected = i == a.tab;
            let fg = if selected { self.p.accent } else { self.p.dim };
            let scale = if !self.reduce && matches!(a.pulse,Some((A::Tab(n),_)) if i==n) {
                ((a.now.saturating_sub(a.changed) as f32 / 235.).min(1.) * std::f32::consts::PI)
                    .sin()
                    * 5.
            } else {
                0.
            };
            if i == 4 {
                if selected {
                    self.d.outline(R::mid(x, y, 64, 64), 32, 4, fg)
                }
                self.portrait(&a.user.profile, x, y, 25)
            } else {
                self.icon(name, x, y, 48 + scale as i32, fg)
            }
            let count = match i {
                2 => a.messages,
                3 => a.unread,
                _ => 0,
            };
            if count != 0 {
                self.d.circle(x + 23, y - 21, 23, self.p.bg);
                self.d.circle(x + 23, y - 21, 19, self.p.accent);
                self.d.center(
                    x + 23,
                    y - 21,
                    &count.min(99).to_string(),
                    Strong,
                    20,
                    self.p.on,
                )
            }
            self.d.hit(R(i as i32 * 144, 1446, 144, 130), A::Tab(i));
        }
    }
    fn feeds(&mut self, a: &App) {
        self.portrait(&a.user.profile, 58, 123, 33);
        self.d.hit(R(10, 72, 100, 102), A::Drawer);
        self.wings(360, 124, 69, 0.);
        self.d.hit(R(290, 73, 140, 96), A::Refresh);
        self.tool(
            "sliders-horizontal",
            661,
            123,
            44,
            self.p.fg,
            A::Push(Page::FeedSettings),
        );
        let n = a.feeds.len();
        if n == 0 {
            return;
        }
        let start = a.feed_index.saturating_sub(1).min(n.saturating_sub(3));
        let labels = a
            .feeds
            .iter()
            .skip(start)
            .take(3)
            .map(|f| f.name.as_str())
            .collect::<Vec<_>>();
        self.tabs(&labels, 169, a.feed_index - start, |i| A::Feed(i + start))
    }
    pub(super) fn timeline(&mut self, a: &mut App) {
        let Page::Stream(s) = a.view().page.clone() else {
            return;
        };
        let top = if a.tab == 0 && a.tabs[0].len() == 1 {
            self.feeds(a);
            256
        } else {
            self.header(a, &s)
        };
        if matches!(s, Stream::Inbox(_)) && !a.user.chat {
            self.icon("message-circle", 360, 567, 96, self.p.accent);
            self.d
                .center(360, 719, "Messages are off", Strong, 42, self.p.fg);
            self.d.center(
                360,
                810,
                "Allow VioletSky to read and send messages.",
                Sans,
                28,
                self.p.dim,
            );
            self.button(
                R(115, 919, 490, 94),
                "Message access",
                true,
                A::sheet(Sheet::ChatAccess),
            );
            self.nav(a);
            return;
        }
        let chat = matches!(s, Stream::Messages(_));
        let bottom = if a.field.is_some() {
            a.keys_top
        } else if chat {
            1545
        } else {
            1444
        };
        let bottom = if chat { bottom - 106 } else { bottom };
        self.d.clip = R(0, top, 720, (bottom - top).max(0));
        let mut heights = std::mem::take(&mut a.view_mut().heights);
        let v = a.view();
        if v.measured_size != self.sz {
            heights.clear()
        }
        heights.resize(v.content.rows.len(), -1);
        let mut jump = None;
        let mut y = top - v.y - a.stretch;
        if let Some(profile) = &v.content.profile {
            y = self.profile_header(a, profile, y, &s)
        }
        let focus = if let Stream::Thread(id) = &s {
            Some(if v.content.focus.is_empty() {
                id.as_str()
            } else {
                v.content.focus.as_str()
            })
        } else {
            None
        };
        let chat_height = if chat {
            self.messages(a, top, bottom, &mut heights)
        } else {
            0
        };
        if !chat {
            for (i, row) in v.content.rows.iter().enumerate() {
                if v.jump_to_post && focus == Some(row.key()) {
                    jump = Some((y - top).max(0))
                }
                let height = heights[i];
                // Measure rows above the viewport only once. Continue to the
                // focused post on the first layout of a long reply chain.
                if height >= 0 && y + height <= top {
                    y += height;
                    continue;
                }
                if y > bottom + 40 && (!v.jump_to_post || jump.is_some()) {
                    y += if height >= 0 { height } else { 210 };
                    continue;
                }
                let hit = self.d.hits.len();
                let start = y;
                y = match row {
                    Item::Post(post) => self.post(a, i, post, y, focus == Some(&post.id.uri)),
                    _ => self.row(a, i, row, y),
                };
                heights[i] = (y - start).max(0);
                if y > top && y > start && start < bottom {
                    self.d.hits.insert(
                        hit,
                        (
                            R(0, start, W, y - start).intersect(self.d.clip),
                            A::Row(i, Op::Open),
                        ),
                    );
                    self.rule(0, y - 1);
                }
            }
        }
        let blank = v.content.rows.is_empty();
        if v.loading.is_some() || a.profile_request_busy() {
            if blank && v.content.profile.is_none() && !chat {
                self.skeleton(top)
            } else {
                self.loading(360, y + 60);
            }
        } else if let Some(e) = v.error {
            let pos = if blank {
                (y + 210).min(bottom - 186)
            } else {
                y + 60
            };
            self.center_fit(360, pos, e.0, Sans, 28, 654, self.p.dim);
            self.button(
                R::mid(360, pos + 100, 254, 78),
                "Try again",
                false,
                A::Refresh,
            );
            y += 198;
        } else if blank && !chat {
            let (name, title, detail) = empty(&s);
            let yy = (y + 200).min(bottom - 255);
            self.icon(name, 360, yy, 72, self.p.muted);
            self.center_fit(360, yy + 97, title, Strong, 36, 642, self.p.fg);
            self.center_fit(360, yy + 161, detail, Sans, 27, 665, self.p.dim);
        } else if !v.content.cursor.is_empty() && !chat {
            self.button(R::mid(360, y + 78, 270, 78), "Load more", false, A::More);
            y += 155;
        }
        self.d.clip = SCREEN;
        let has_fresh = v.fresh.is_some();
        let trimmed = v.trimmed;
        a.view_mut().heights = heights;
        a.view_mut().measured_size = self.sz;
        a.view_mut().jump_to_post = false;
        a.view_mut().extent = if chat {
            chat_height
        } else {
            (y + a.view().y + a.stretch + 36 - bottom).max(0)
        };
        let max = a.view().extent;
        if let Some(offset) = jump {
            let target = offset.min(max);
            if a.view().y != target {
                a.view_mut().y = target;
                a.dirty = true
            }
        }
        if a.view().y > max {
            a.view_mut().y = max;
            a.dirty = true
        }
        if (has_fresh || (trimmed && a.view().y <= 24)) && a.sheet.is_none() && a.field.is_none() {
            let label = if chat {
                "Latest messages"
            } else if matches!(s, Stream::Home(_)) {
                "Latest posts"
            } else {
                "Back to latest"
            };
            let r = R::mid(360, if chat { bottom - 70 } else { top + 54 }, 300, 69);
            self.d.shadow(r, 34, 6, 0x25121b28);
            self.d.round(r, 34, self.p.accent);
            self.d.center(360, r.1 + 34, label, Strong, 26, self.p.on);
            self.d.hit(r, A::Refresh);
        }
        if chat {
            self.chat_field(a, bottom);
            return;
        }
        if a.field.is_none() {
            self.nav(a);
            if !self.videos.under_compose_button()
                && !matches!(
                    s,
                    Stream::Explore
                        | Stream::Search(..)
                        | Stream::Followers(_)
                        | Stream::Following(_)
                        | Stream::Mutes
                        | Stream::Blocks
                )
            {
                let talk = matches!(s, Stream::Inbox(_));
                let radius = if !self.reduce && matches!(a.pulse, Some((A::NewPost, _))) {
                    49
                } else {
                    54
                };
                let r = R::mid(636, 1352, 2 * radius, 2 * radius);
                self.d.shadow(r, radius, 14, 0x30000000);
                self.d.round(r, radius, self.p.accent);
                self.icon(
                    if talk { "square-pen" } else { "feather" },
                    636,
                    1352,
                    49,
                    self.p.on,
                );
                self.d.hit(r, if talk { A::NewChat } else { A::NewPost })
            }
        } else {
            self.suggest(a, top)
        }
    }
    fn skeleton(&mut self, top: i32) {
        for i in 0..4 {
            let y = top + i * 322 + 42;
            let c = lerp(
                self.p.surface,
                self.p.line,
                if self.reduce {
                    0.
                } else {
                    (self.now as f32 / 280. - i as f32).sin() * 0.24 + 0.3
                },
            );
            self.d.circle(66, y + 31, 41, c);
            for (dy, w) in [(0, 300), (65, 548), (112, 503), (159, 380)] {
                self.d.round(R(130, y + dy, w, 23), 11, c)
            }
            self.rule(0, y + 274);
        }
    }
    fn post(&mut self, a: &App, i: usize, post: &Post, top: i32, focus: bool) -> i32 {
        let p = self.p;
        let shown = a.view().revealed.contains(&post.id.uri);
        let policy = a.user.policy.evaluate(post, &a.settings().words);
        if policy == Visibility::Hide {
            return top;
        }
        let muted = policy == Visibility::Warn && !shown;
        let mut y = top + 26;
        let nested = post.depth.saturating_sub(1).min(2) as i32 * 30;
        let ax = 66 + nested;
        let left = ax + 63;
        if !post.context.is_empty() {
            self.icon(
                if post.context.ends_with("reposted") {
                    "repeat-2"
                } else if post.context == "Pinned" {
                    "pin"
                } else {
                    "undo-2"
                },
                left - 36,
                y + 12,
                29,
                p.muted,
            );
            self.fit(left, y + 12, &post.context, Strong, 24, 535, p.muted);
            y += 43;
        }
        let author = &post.author;
        if nested > 0 {
            self.d.round(R(64, y - 26, 3, 70), 1, p.line)
        }
        self.portrait(author, ax, y + 41, 42);
        self.d
            .hit(R::mid(ax, y + 41, 97, 100), A::Go(author.did.clone()));
        let age = age(post.at, crate::epoch());
        let aw = self.d.width(&age, Sans, 25);
        let edge = if focus { 621 } else { 610 - aw };
        let mut x = left
            + self.fit(
                left,
                y + 18,
                &author.name,
                Strong,
                30,
                (edge - left - 35).min(if focus { 439 } else { 313 }),
                p.fg,
            );
        if author.verified {
            self.icon("badge-check", x + 20, y + 18, 32, p.accent);
            x += 39
        }
        if focus {
            self.fit(
                left,
                y + 59,
                &format!("@{}", author.handle),
                Sans,
                27,
                472,
                p.dim,
            );
        } else {
            if edge - x > 78 {
                self.fit(
                    x + 11,
                    y + 18,
                    &format!("@{}", author.handle),
                    Sans,
                    25,
                    edge - x - 11,
                    p.muted,
                );
            }
            self.d.right(624, y + 18, &age, Sans, 25, p.muted)
        }
        self.d.hit(
            R(left, y - 10, edge - left, if focus { 91 } else { 50 }),
            A::Go(author.did.clone()),
        );
        self.tool("ellipsis", 670, y + 18, 40, p.dim, A::Row(i, Op::Menu));
        y += if focus { 107 } else { 47 };
        let x = if focus { 26 } else { left };
        let w = 694 - x;
        if muted {
            self.d.round(R(x, y, w, 102), 22, p.surface);
            self.d
                .label(x + 22, y + 50, "Sensitive content", Strong, 27, p.dim);
            self.button(
                R(x + w - 139, y + 18, 119, 66),
                "Show",
                false,
                A::Row(i, Op::Reveal),
            );
            y += 112;
        } else {
            if !post.body.is_empty() {
                y = self.rich(
                    x,
                    y,
                    w,
                    &post.body,
                    &post.spans,
                    if focus { self.sz + 6 } else { self.sz },
                    p.fg,
                    if focus { 330 } else { 16 },
                )
            }
            if !post.images.is_empty() {
                y = self.media(a, post, x, y + 18, w)
            }
            if let Some(q) = &post.quote {
                y = self.quote(a, post, q, x, y + 16, w)
            }
            if let Some(c) = &post.card {
                y = self.link_card(c, x, y + 15, w)
            }
        }
        if focus {
            y += 39;
            if let Some(d) = chrono::DateTime::from_timestamp(post.at, 0) {
                self.d.label(
                    27,
                    y,
                    &d.format("%b %-d, %Y  ·  %H:%M UTC").to_string(),
                    Sans,
                    25,
                    p.dim,
                )
            }
            y += 37;
            self.rule(26, y);
            y += 41;
            let mut pos = 26;
            for (n, title, dest) in [
                (
                    post.reposts,
                    "reposts",
                    Stream::Reposted(post.id.uri.clone()),
                ),
                (post.quotes, "quotes", Stream::Quotes(post.id.uri.clone())),
                (post.likes, "likes", Stream::Likes(post.id.uri.clone())),
            ] {
                let str = format!("{} {title}", compact(n));
                let width = self.fit(pos, y, &str, Strong, 25, 198, p.fg);
                self.d.hit(R(pos, y - 36, width + 18, 72), A::Open(dest));
                pos += width + 25
            }
            y += 40;
            self.rule(26, y)
        }
        y += 48;
        let span = w - 64;
        for (j, (icon, n, op, on, c)) in [
            ("message-circle", post.replies, Op::Reply, false, p.muted),
            (
                "repeat-2",
                post.reposts.saturating_add(post.quotes),
                Op::Repost,
                !post.reposted.is_empty(),
                p.repost,
            ),
            (
                "heart",
                post.likes,
                Op::Like,
                !post.liked.is_empty(),
                p.like,
            ),
            ("bookmark", 0, Op::Save, post.saved, p.accent),
            ("share", 0, Op::Share, false, p.accent),
        ]
        .into_iter()
        .enumerate()
        {
            let xx = x + 21 + span * j as i32 / 4;
            let color = if on { c } else { p.muted };
            let active =
                !self.reduce && matches!(a.pulse,Some((A::Row(index,k),_)) if index==i&&k==op);
            let pulse = if active {
                ((self.now.saturating_sub(a.changed) as f32 / 220.).min(1.) * std::f32::consts::PI)
                    .sin()
            } else {
                0.
            };
            self.icon(icon, xx, y, 36 + (pulse * 7.) as i32, color);
            if n > 0 {
                self.d.label(xx + 30, y, &compact(n), Sans, 23, color)
            }
            let act = if op == Op::Reply && post.reply_disabled {
                A::None
            } else {
                A::Row(i, op)
            };
            self.d.hit(R::mid(xx + 7, y, 96, 77), act)
        }
        y + 48
    }
}
fn empty(s: &Stream) -> (&'static str, &'static str, &'static str) {
    match s {
        Stream::Saved => (
            "bookmark",
            "No saved posts",
            "Tap the bookmark below a post to find it here.",
        ),
        Stream::Inbox(_) => (
            "message-circle",
            "No conversations",
            "Start a conversation with someone you follow.",
        ),
        Stream::Alerts(_) => (
            "bell",
            "All caught up",
            "Your notifications will appear here.",
        ),
        Stream::Search(..) => (
            "search",
            "No results",
            "Try a different name, handle or keyword.",
        ),
        Stream::Mutes | Stream::Blocks => (
            "shield-check",
            "No accounts here",
            "You can manage accounts from their profiles.",
        ),
        _ => ("feather", "No posts here yet", "Pull down to refresh."),
    }
}

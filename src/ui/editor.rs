use super::*;
use crate::compose::{count, LinkToPost};
impl Ui {
    pub(super) fn multiline(&mut self, a: &App, field: Field, hint: &str, r: R, size: i32) {
        let active = a.field == Some(field);
        let body = a.input_for(field);
        let gap = (size * 13 + 5) / 10;
        let limit = (r.3 / gap).max(1) as usize;
        let all = self.wrap(body, size, r.2 - 7, 5000);
        let first = all.len().saturating_sub(limit);
        let mut cursor = (r.0, r.1);
        if body.is_empty() {
            self.fit(
                r.0 + 3,
                r.1 + gap / 2,
                hint,
                Sans,
                size,
                r.2 - 6,
                self.p.muted,
            );
        }
        for (i, range) in all.iter().skip(first).enumerate() {
            let line = &body[range.clone()];
            let y = r.1 + i as i32 * gap;
            self.d.label(r.0, y + gap / 2, line, Sans, size, self.p.fg);
            cursor = (r.0 + self.d.width(line, Sans, size), y)
        }
        if active {
            self.d
                .round(R(cursor.0, cursor.1 + 3, 4, gap - 5), 2, self.p.accent)
        }
        self.d.hit(r, A::Focus(field));
    }
    fn quote_strip(&mut self, r: R, p: &LinkToPost, reply: bool) {
        self.d.round(r, 26, self.p.surface);
        self.portrait(&p.author, r.0 + 49, r.1 + 50, 28);
        self.fit(
            r.0 + 93,
            r.1 + 48,
            &p.author.name,
            Strong,
            27,
            r.2 - 178,
            self.p.fg,
        );
        self.fit(
            r.0 + 23,
            r.1 + 103,
            &p.body.replace('\n', " "),
            Sans,
            26,
            r.2 - 45,
            self.p.dim,
        );
        if !reply {
            self.tool(
                "x",
                r.right() - 41,
                r.1 + 45,
                32,
                self.p.dim,
                A::Edit(Edit::RemoveQuote),
            )
        }
    }
    pub(super) fn compose(&mut self, a: &App) {
        let p = self.p;
        let Some(part) = a.editor.part() else { return };
        let y = if a.field.is_some() {
            a.keys_top.min(1160)
        } else {
            1532
        };
        if let Some(i) = a.editor.alt {
            self.title("Image description");
            self.button(R(568, 84, 136, 70), "Done", true, A::Edit(Edit::SaveAlt));
            if let Some(img) = a.editor.thumbs.get(i).filter(|im| im.h > 0) {
                let r = R(40, 199, 640, 393).fit(img);
                self.d.photo(img, r, 23)
            }
            self.d.label(40, 663, "Alt text", Strong, 34, p.fg);
            self.multiline(
                a,
                Field::Alt,
                "Describe the photo for someone who can’t see it.",
                R(40, 720, 640, (y - 866).max(50)),
                30,
            );
            self.d.right(
                677,
                y - 73,
                &format!("{} / 2,000", count(&a.alt)),
                Sans,
                26,
                p.dim,
            );
            self.d
                .label(40, y - 73, "Remove photo", Strong, 27, p.alert);
            self.d
                .hit(R(24, y - 126, 274, 101), A::Edit(Edit::RemovePhoto(i)));
            return;
        }
        self.d.label(32, 122, "Cancel", Sans, 31, p.fg);
        self.d.hit(R(14, 74, 164, 92), A::Back);
        let len = a.editor.draft.parts.len();
        if len > 1 {
            self.d.center(
                337,
                122,
                &format!("{} of {len}", a.editor.at + 1),
                Strong,
                27,
                p.fg,
            );
            if a.editor.at > 0 {
                self.tool(
                    "chevron-left",
                    244,
                    122,
                    37,
                    p.dim,
                    A::Edit(Edit::Jump(a.editor.at - 1)),
                )
            }
            if a.editor.at + 1 < len {
                self.tool(
                    "chevron-right",
                    433,
                    122,
                    37,
                    p.dim,
                    A::Edit(Edit::Jump(a.editor.at + 1)),
                )
            }
        }
        let busy = a.pending(&Pending::Publish);
        let n = count(&a.input);
        let enabled = !busy
            && n <= 300
            && (!a.input.trim().is_empty() || !part.photos.is_empty() || part.quote.is_some());
        if busy {
            self.loading(610, 123)
        } else {
            self.button(
                R(532, 83, 161, 77),
                if len > 1 { "Post all" } else { "Post" },
                enabled,
                A::Edit(Edit::Submit),
            )
        }
        self.rule(0, 180);
        let mut top = 221;
        if let Some(reply) = a.editor.draft.reply.as_ref().filter(|_| a.editor.at == 0) {
            self.portrait(&reply.author, 69, 258, 38);
            self.fit(132, 237, &reply.author.name, Strong, 29, 509, p.fg);
            self.fit(
                132,
                290,
                &reply.body.replace('\n', " "),
                Sans,
                27,
                548,
                p.dim,
            );
            self.d.round(R(67, 313, 4, 83), 2, p.line);
            self.fit(
                132,
                358,
                &format!("Replying to @{}", reply.author.handle),
                Sans,
                26,
                540,
                p.accent,
            );
            top = 417
        }
        self.portrait(&a.user.profile, 69, top + 39, 40);
        let mut bottom = y - 157;
        if let Some(q) = &part.quote {
            bottom -= 164;
            self.quote_strip(R(126, bottom, 560, 144), q, false)
        }
        let images = a.editor.thumbs.len() as i32;
        if images > 0 {
            let (h, w) = if images == 1 {
                (240, 557)
            } else {
                (155, (561 - 7 * (images - 1)) / images)
            };
            let lines = self.wrap(&a.input, 34, 548, 18).len().clamp(1, 18) as i32;
            bottom = (bottom - h - 35).min(top + 65 + lines * 44).max(top + 94);
            for (j, img) in a.editor.thumbs.iter().enumerate() {
                let r = R(126 + j as i32 * (w + 7), bottom, w, h);
                self.cover(img, r, 24);
                self.d.hit(r, A::Edit(Edit::AddAlt(j)));
                self.d.circle(r.right() - 35, r.1 + 35, 25, 0xbe111116);
                self.tool(
                    "x",
                    r.right() - 35,
                    r.1 + 35,
                    29,
                    WHITE,
                    A::Edit(Edit::RemovePhoto(j)),
                );
                let has_alt = part
                    .photos
                    .get(j)
                    .is_some_and(|ph| !ph.alt.trim().is_empty());
                self.d
                    .round(R(r.0 + 10, r.bottom() - 57, 94, 45), 19, 0xe1111116);
                self.d.center(
                    r.0 + 57,
                    r.bottom() - 35,
                    if has_alt { "ALT" } else { "+ ALT" },
                    Strong,
                    22,
                    WHITE,
                )
            }
        }
        let hint = if a.editor.at > 0 {
            "Add to the thread"
        } else if a.editor.draft.reply.is_some() {
            "Write your reply"
        } else if part.quote.is_some() {
            "Add a comment"
        } else {
            "What’s up?"
        };
        self.multiline(
            a,
            Field::Post,
            hint,
            R(131, top + 13, 555, (bottom - top - 21).max(50)),
            34,
        );
        let active = y - 63;
        self.rule(0, y - 124);
        self.tool("image", 65, active, 45, p.accent, A::sheet(Sheet::Image));
        self.tool(
            "camera",
            167,
            active,
            45,
            p.accent,
            A::Edit(Edit::OpenCamera(Target::Post)),
        );
        self.tool(
            "shield",
            265,
            active,
            45,
            if part.warning.is_empty() {
                p.accent
            } else {
                p.alert
            },
            A::sheet(Sheet::Warning),
        );
        self.tool(
            "ellipsis",
            360,
            active,
            44,
            p.dim,
            A::sheet(Sheet::Composer),
        );
        self.d.right(
            526,
            active,
            &format!("{}", 300i64 - n as i64),
            Sans,
            27,
            if n > 300 { p.alert } else { p.dim },
        );
        self.d.outline(R::mid(565, active, 46, 46), 23, 4, p.line);
        for i in 0..(n.min(300) * 120 / 300) {
            let t = i as f32 * std::f32::consts::TAU / 120.;
            self.d.circle(
                565 + (21. * t.sin()) as i32,
                active - (21. * t.cos()) as i32,
                2,
                if n > 300 { p.alert } else { p.accent },
            )
        }
        self.d.circle(656, active, 33, p.accent);
        self.tool("plus", 656, active, 40, p.on, A::Edit(Edit::Append));
        if !a.suggestions.is_empty() && a.field == Some(Field::Post) {
            self.suggest(
                a,
                (y - 130 - a.suggestions.len() as i32 * 133).max(top + 95),
            )
        }
        if busy {
            self.d.hits.clear()
        }
    }
    pub(super) fn profile_edit(&mut self, a: &App) {
        let p = self.p;
        self.title("Edit profile");
        if a.pending(&Pending::Profile) {
            self.loading(639, 120)
        } else {
            self.button(R(571, 83, 130, 73), "Save", true, A::Edit(Edit::Profile))
        }
        if let Some(img) = &a.editor.avatar_thumb {
            self.cover(img, R(256, 213, 208, 208), 104)
        } else {
            self.portrait(&a.user.profile, 360, 317, 104)
        }
        self.d.circle(441, 388, 39, p.bg);
        self.d.circle(441, 388, 34, p.accent);
        self.icon("camera", 441, 388, 35, p.on);
        self.d.hit(R(219, 202, 282, 244), A::sheet(Sheet::Image));
        self.d.label(47, 495, "Display name", Strong, 28, p.dim);
        self.input(a, Field::Name, 532, "Display name");
        self.d.label(47, 701, "Bio", Strong, 28, p.dim);
        let r = R(42, 742, 636, 300);
        self.d.round(r, 24, p.surface);
        if a.field == Some(Field::Bio) {
            self.d.outline(r, 24, 3, p.accent)
        }
        self.multiline(a, Field::Bio, "A little about you", r.inside(25), 30);
        self.d.right(
            663,
            1084,
            &format!("{} / 256", count(&a.bio)),
            Sans,
            26,
            p.dim,
        );
    }
    pub(super) fn finder(&mut self, a: &App) {
        self.d.fill(SCREEN, BLACK);
        self.tool("x", 61, 125, 44, WHITE, A::Back);
        self.d.center(360, 126, "Camera", Strong, 33, WHITE);
        if let Some(image) = &a.editor.live {
            let r = R(12, 195, 696, 1094).fit(image);
            self.d.photo(image, r, 28)
        } else if let Some(message) = a.editor.camera_error {
            self.icon("camera-off", 360, 648, 86, self.p.muted);
            self.d.center(360, 762, message, Strong, 30, WHITE);
            self.button(R(192, 849, 336, 86), "Try again", true, A::Edit(Edit::Flip))
        } else {
            self.loading(360, 740)
        }
        self.d.outline(R::mid(360, 1421, 155, 155), 77, 7, WHITE);
        self.d.circle(
            360,
            1421,
            63,
            if a.editor.live.is_some() {
                WHITE
            } else {
                0xff313137
            },
        );
        self.d
            .hit(R::mid(360, 1421, 185, 185), A::Edit(Edit::Capture));
        if a.editor.live.is_some() {
            self.tool("refresh-cw", 607, 1421, 48, WHITE, A::Edit(Edit::Flip))
        }
    }
}

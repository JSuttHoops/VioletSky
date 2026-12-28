//! Appearance → Custom. Preview colors stay inside the sample post until saved.
use super::*;
use crate::{
    app::{ThemeAction as T, TRACK_LEFT, TRACK_WIDTH},
    theme::{self, Role},
};

impl Ui {
    fn sample_post(&mut self, p: Palette, editable: bool) {
        let card = R(32, 200, 656, 296);
        self.d.round(card, 36, p.bg);
        self.d.outline(card, 36, 2, lerp(p.line, self.p.line, 0.4));
        self.d.circle(104, 273, 44, p.surface);
        self.wing_mark(104, 273, 54, 0., (p.accent, lerp(p.accent, p.fg, 0.38)));
        self.d.label(173, 253, "VioletSky", Strong, 32, p.fg);
        self.d
            .label(173, 293, "@violetsky.example", Sans, 25, p.muted);
        self.d.round(R(483, 239, 169, 67), 34, p.accent);
        self.d.center(
            568,
            272,
            if editable { "Accent" } else { "Preview" },
            Strong,
            26,
            p.on,
        );
        let copy = "A break in the clouds. ";
        self.d.label(69, 359, copy, Sans, 32, p.fg);
        let x = 69 + self.d.width(copy, Sans, 32);
        self.d.label(x, 359, "#sky", Strong, 32, p.accent);
        self.d.fill(R(69, 401, 582, 1), p.line);
        if editable {
            for (area, role) in [
                (card, Role::Background),
                (R::mid(104, 273, 108, 108), Role::Surface),
                (R(160, 222, 308, 96), Role::Text),
                (R(465, 224, 202, 95), Role::Accent),
                (R(55, 319, x - 55, 82), Role::Text),
                (R(x, 319, 107, 82), Role::Accent),
            ] {
                self.d.hit(area, A::Theme(T::Select(role)));
            }
        }
        for (x, icon, color, count, role) in [
            (92, "message-circle", p.dim, "3", Role::Text),
            (244, "repeat-2", p.repost, "12", Role::Repost),
            (409, "heart", p.like, "84", Role::Like),
            (607, "bookmark", p.accent, "", Role::Accent),
        ] {
            self.icon(icon, x, 446, 36, color);
            self.d.label(x + 32, 446, count, Strong, 26, color);
            if editable {
                self.d
                    .hit(R::mid(x + 20, 446, 131, 88), A::Theme(T::Select(role)));
            }
        }
    }

    pub(super) fn theme_library(&mut self, a: &mut App) {
        let p = self.p;
        self.title("Custom themes");
        if a.studio.busy() {
            self.loading(655, 121);
        } else {
            self.tool("refresh-cw", 655, 121, 37, p.accent, A::Theme(T::Refresh));
        }
        self.sample_post(p, false);
        self.button(R(32, 532, 343, 91), "New theme", true, A::Theme(T::New));
        self.button(R(391, 532, 297, 91), "Import", false, A::Theme(T::Import));
        self.d.label(38, 697, "On this device", Strong, 32, p.fg);
        let lib = &a.studio.library;
        if lib.skipped > 0 {
            self.d.right(
                680,
                697,
                &format!("{} skipped", lib.skipped),
                Strong,
                26,
                p.alert,
            );
        }
        self.rule(38, 739);
        if lib.entries.is_empty() {
            if !a.studio.busy() {
                let colors = [0xfff29b9b, 0xfff5ca83, 0xff87d9ca, 0xff8ab8ff, 0xffba98ff];
                for (i, c) in colors.into_iter().enumerate() {
                    let x = 284 + i as i32 * 38;
                    self.d.circle(x, 992, 34, p.bg);
                    self.d.circle(x, 992, 29, c);
                }
                self.d
                    .center(360, 1090, "Your first theme", Strong, 37, p.fg);
                self.d.center(
                    360,
                    1150,
                    "Pick your colors or import a theme",
                    Sans,
                    28,
                    p.dim,
                );
                self.d
                    .center(360, 1192, "from Violet Agent or a file.", Sans, 28, p.dim);
            }
        } else {
            let extent = (lib.entries.len() as i32 * 157 - 795).max(0);
            let offset = a.view().y.min(extent);
            self.d.clip = R(0, 740, 720, 826);
            for (i, entry) in lib.entries.iter().enumerate() {
                let y = 819 + i as i32 * 157 - offset;
                if !(652..=1650).contains(&y) {
                    continue;
                }
                let t = &entry.theme;
                let active =
                    !a.settings().follow_system && Some(t) == a.settings().custom_theme.as_ref();
                let thumb = R::mid(101, y, 116, 104);
                self.d.round(thumb, 25, t.background);
                self.d.outline(thumb, 25, 2, p.line);
                self.d.round(R(61, y - 32, 79, 22), 11, t.surface);
                self.d.circle(73, y - 21, 7, t.accent);
                self.d.round(R(87, y - 24, 42, 6), 3, t.text);
                self.d.round(R(64, y + 2, 54, 6), 3, t.text);
                self.d.round(R(64, y + 19, 32, 6), 3, t.accent);
                self.d.circle(119, y + 22, 5, t.repost);
                self.d.circle(135, y + 22, 5, t.like);
                self.fit(191, y - 23, &t.name, Strong, 31, 328, p.fg);
                self.fit(192, y + 26, &entry.file, Mono, 21, 344, p.muted);
                if active {
                    self.icon("check", 548, y, 40, p.accent);
                }
                self.d.hit(R(20, y - 74, 560, 148), A::Theme(T::Apply(i)));
                self.tool("pen-line", 638, y, 37, p.dim, A::Theme(T::Edit(i)));
                self.rule(188, y + 78);
            }
            self.d.clip = SCREEN;
            a.view_mut().extent = extent;
            a.view_mut().y = offset;
        }
    }

    pub(super) fn theme_import(&mut self, a: &App) {
        let p = self.p;
        self.d.hit(SCREEN, A::HideKeys);
        self.title("Import theme");
        let typing = a.field == Some(Field::ThemeDocument);
        let writing = typing || !a.studio.document.is_empty();
        if !writing {
            self.icon("laptop", 65, 246, 44, p.accent);
            self.d.label(111, 246, "Violet Agent", Strong, 32, p.fg);
            let message = if a.studio.agent_available {
                "Ask your paired agent to send a theme while this screen is open. Review its colors before saving."
            } else {
                "Direct import needs a newer VioletOS build. You can still use a theme file or enter JSON."
            };
            self.lines(43, 302, 636, message, 28, p.dim, 4);
            self.rule(39, 463);
            self.icon("file-text", 65, 531, 43, p.accent);
            self.d.label(111, 531, "Theme files", Strong, 32, p.fg);
            self.lines(
                43,
                588,
                636,
                "After transferring a .theme file, refresh the list to see it under Custom.",
                28,
                p.dim,
                3,
            );
            self.button(
                R(42, 725, 636, 86),
                "Refresh files",
                false,
                A::Theme(T::Refresh),
            );
            self.rule(39, 860);
        }
        let y = if writing { 242 } else { 935 };
        self.d.label(43, y, "Theme JSON", Strong, 32, p.fg);
        self.d.right(
            675,
            y,
            &format!("{} / 1024", a.studio.document.len()),
            Mono,
            23,
            p.muted,
        );
        let r = R(42, y + 52, 636, 343);
        self.d.round(r, 28, p.surface);
        if typing {
            self.d.outline(r, 28, 3, p.accent);
        }
        self.d.hit(r, A::Focus(Field::ThemeDocument));
        self.multiline(
            a,
            Field::ThemeDocument,
            "Enter a VioletSky theme",
            r.inside(24),
            26,
        );
        self.button(
            R(42, y + 446, 636, 91),
            "Review theme",
            true,
            A::Theme(T::Review),
        );
    }

    pub(super) fn theme_editor(&mut self, a: &App) {
        let p = self.p;
        let s = &a.studio;
        self.d.hit(SCREEN, A::HideKeys);
        self.title(if s.original.is_some() {
            "Edit theme"
        } else if s.via_agent {
            "Agent preview"
        } else {
            "New theme"
        });
        if s.original.is_some() && a.field.is_none() {
            self.tool(
                "trash-2",
                650,
                120,
                38,
                p.alert,
                A::sheet(Sheet::Confirm(
                    "Delete this theme".into(),
                    Box::new(A::Theme(T::Delete)),
                )),
            );
        }
        let preview = s.draft.palette();
        self.sample_post(preview, a.field.is_none());
        let current = theme::hex(s.draft.color(s.role));
        if a.field == Some(Field::ThemeHex) {
            self.input(a, Field::ThemeHex, 524, &current);
        } else {
            self.input(a, Field::ThemeName, 524, "Theme name");
        }
        if let Some(field) = a.field {
            let hint = if field == Field::ThemeHex {
                format!("{} color, six hex digits", s.role.label())
            } else {
                format!(
                    "{} of {} characters",
                    s.draft.name.chars().count(),
                    theme::MAX_NAME
                )
            };
            self.d.center(360, 685, &hint, Sans, 27, p.dim);
            self.button(R(42, 746, 636, 94), "Done", true, A::Submit);
            return;
        }
        self.d.label(44, 692, s.role.label(), Strong, 34, p.fg);
        let chip = R(452, 657, 226, 72);
        self.d.round(chip, 36, p.surface);
        self.d.center(543, 692, &current, Mono, 28, p.fg);
        self.icon("pen-line", 630, 692, 29, p.dim);
        self.d.hit(chip, A::Theme(T::Hex));
        for (i, role) in Role::ALL.into_iter().enumerate() {
            let x = 95 + 106 * i as i32;
            let c = s.draft.color(role);
            self.d.circle(x, 789, 35, p.line);
            self.d.circle(x, 789, 33, c);
            if role == s.role {
                let ring = self.d.rails.follow(R::mid(x, 789, 87, 87));
                self.d.outline(ring, 43, 4, p.accent);
                self.icon("check", x, 789, 35, theme::contrasting(c));
            }
            let label = if role == Role::Background {
                "Base"
            } else {
                role.label()
            };
            self.d.center(
                x,
                852,
                label,
                Sans,
                21,
                if role == s.role { p.fg } else { p.dim },
            );
            self.d
                .hit(R::mid(x, 805, 105, 133), A::Theme(T::Select(role)));
        }
        for (i, label) in ["Hue", "Saturation", "Brightness"].into_iter().enumerate() {
            let y = 958 + 126 * i as i32;
            let value = s.hsv.0[i];
            let display = if i == 0 {
                format!("{:.0}°", 360. * value)
            } else {
                format!("{:.0}%", 100. * value)
            };
            self.d.label(45, y - 56, label, Strong, 27, p.fg);
            self.d.right(674, y - 56, &display, Mono, 25, p.dim);
            let rail = R(TRACK_LEFT, y - 13, TRACK_WIDTH, 26);
            // Draw::shade passes local coordinates. Each column has one
            // color, so avoid recalculating HSV for every row in the rail.
            let mut strip = [0u32; TRACK_WIDTH as usize];
            for (column, color) in strip.iter_mut().enumerate() {
                let mut hsv = s.hsv;
                if i == 0 {
                    // Keep the spectrum visible on grays and near-black.
                    hsv.0[1] = hsv.0[1].max(0.35);
                    hsv.0[2] = hsv.0[2].max(0.75);
                }
                hsv.0[i] = column as f32 / TRACK_WIDTH as f32;
                *color = hsv.color();
            }
            self.d.shade(rail, 13, |x, _| strip[x as usize]);
            self.d.outline(rail, 13, 1, 0x40989898);
            let x = TRACK_LEFT + (value * TRACK_WIDTH as f32).round() as i32;
            self.d.shadow(R::mid(x, y, 50, 50), 25, 10, 0x60000000);
            self.d.circle(x, y, 25, WHITE);
            self.d.circle(x, y, 18, s.draft.color(s.role));
            self.d.hit(R(20, y - 38, 680, 82), A::Theme(T::Slider(i)));
        }
        let swatches = if matches!(s.role, Role::Background | Role::Surface) {
            [
                0xff07080c, 0xff132036, 0xff142d31, 0xff261d32, 0xff30231c, 0xfffff4e4, 0xffe0f3ee,
                0xfffafafa,
            ]
        } else if preview.is_light() {
            [
                0xff1c2134, 0xffa63e2b, 0xff8c560c, 0xff026854, 0xff005990, 0xff5749b8, 0xff8f3483,
                0xffae2359,
            ]
        } else {
            [
                0xfffaf5ff, 0xffffa187, 0xfff9ce80, 0xff67e5ba, 0xff69d5ff, 0xff92a8ff, 0xffc79aff,
                0xffff88b4,
            ]
        };
        for (i, c) in swatches.into_iter().enumerate() {
            let x = 73 + 82 * i as i32;
            self.d.circle(x, 1332, 29, p.line);
            self.d.circle(x, 1332, 27, c);
            self.d.hit(R::mid(x, 1332, 82, 100), A::Theme(T::Swatch(c)));
        }
        let mut save = R(42, 1424, 636, 96);
        if s.original.is_some() {
            self.button(R(42, 1424, 194, 96), "Copy", false, A::Theme(T::Duplicate));
            save = R(254, 1424, 424, 96);
        }
        if s.draft.readable() {
            self.button(save, "Save & apply", true, A::Theme(T::Save));
        } else {
            self.button(save, "Fix contrast", true, A::Theme(T::Repair));
        }
        if s.busy() {
            self.d.hits.clear();
            self.loading(650, 120);
        }
    }
}

//! Geometry and hit testing share the same physical coordinates.
use crate::{
    app::{
        Action as A, App, Contact, Edit, Field, Gate, Op, Page, Pending, Sheet, Target, REACTIONS,
    },
    draw::*,
    image::{Images, Photo},
    model::*,
};
mod editor;
mod feed;
mod icons;
mod inline;
mod login;
mod media;
mod menus;
mod motion;
mod panels;
mod text;
mod video;
mod views;
#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color,
    pub fg: Color,
    pub dim: Color,
    pub muted: Color,
    pub line: Color,
    pub surface: Color,
    pub tint: Color,
    pub accent: Color,
    pub on: Color,
    pub like: Color,
    pub repost: Color,
    pub alert: Color,
}
impl Palette {
    pub fn get(theme: u8) -> Self {
        match theme {
            1 => Self {
                bg: 0xfffdfdff,
                fg: 0xff16141f,
                dim: 0xff5e5b70,
                muted: 0xff747185,
                line: 0xffe4e2ec,
                surface: 0xfff0eff6,
                tint: 0xffeae5ff,
                accent: 0xff6844c9,
                on: WHITE,
                like: 0xffd13568,
                repost: 0xff008657,
                alert: 0xffba304e,
            },
            n => Self {
                bg: if n == 2 { BLACK } else { 0xff111218 },
                fg: 0xfff5f4fb,
                dim: 0xffb1b2c3,
                muted: 0xff9295aa,
                line: 0xff2c2e3a,
                surface: if n == 2 { 0xff161619 } else { 0xff1e202b },
                tint: if n == 2 { 0xff211933 } else { 0xff2b2544 },
                accent: 0xffb499ff,
                on: 0xff1c1133,
                like: 0xffff6696,
                repost: 0xff65deb1,
                alert: 0xffff818a,
            },
        }
    }
}
pub struct Ui {
    anim: motion::Motion,
    videos: inline::Cards,
    pub d: Draw,
    pub images: Images,
    p: Palette,
    sz: i32,
    now: u64,
    reduce: bool,
    theme: u8,
}
impl Default for Ui {
    fn default() -> Self {
        Self::new()
    }
}
impl Ui {
    pub fn new() -> Self {
        Self {
            anim: motion::Motion::default(),
            videos: Default::default(),
            d: Draw::new(),
            images: Images::default(),
            p: Palette::get(0),
            sz: 31,
            now: 0,
            reduce: false,
            theme: 0,
        }
    }
    pub fn paint(&mut self, a: &mut App) {
        self.now = a.now;
        self.reduce = a.settings().reduced;
        self.theme = a.settings().theme;
        self.p = Palette::get(self.theme);
        self.sz = match a.settings().text_size {
            1 => 28,
            2 => 36,
            _ => 31,
        };
        self.videos = Default::default();
        self.begin_transition(a);
        a.video_dirty = false;
        a.dirty = false;
        self.images.begin();
        self.d.reset();
        self.d.px.fill(self.p.bg);
        self.d.rails.begin(self.now, !self.reduce);
        if a.gate.is_none() && a.sheet == Some(Sheet::Video) {
            if let Some(player) = &a.player {
                self.video(&player.view, a.scrub);
                return;
            }
        }
        if let Some(gate) = a.gate {
            self.login(a, gate)
        } else {
            match a.view().page {
                Page::Stream(_) => self.timeline(a),
                _ => self.local_view(a),
            }
        }
        a.visible_clip(self.videos.take());
        if let Some(sheet) = &a.sheet {
            self.panel(a, sheet)
        }
        if let Some((message, _)) = &a.toast {
            let y = if a.field.is_some() {
                a.keys_top - 70
            } else {
                1342
            };
            let w = (self.d.width(message, Strong, 25) + 60).min(650);
            let r = R::mid(360, y, w, 80);
            self.d.shadow(r, 40, 10, 0x30000000);
            self.d.round(r, 40, self.p.fg);
            let short = self.d.fit_text(message, Strong, 25, w - 38);
            self.d.center(360, y, &short, Strong, 25, self.p.bg);
        }
        self.anim.paint(&mut self.d, self.now);
        self.images.run();
    }
    fn icon(&mut self, name: &str, x: i32, y: i32, size: i32, c: Color) {
        let strokes = icons::strokes(name);
        debug_assert!(!strokes.is_empty(), "unknown icon: {name}");
        if name == "ellipsis" {
            for i in [-1, 0, 1] {
                self.d.circle(x + i * size / 3, y, (size / 13).max(3), c)
            }
            return;
        }
        let scale = size as f32 / 240.;
        let pt = |a: u8, b: u8| {
            (
                x as f32 + (a as f32 - 120.) * scale,
                y as f32 + (b as f32 - 120.) * scale,
            )
        };
        for p in strokes.as_chunks::<4>().0 {
            self.d.stroke(
                pt(p[0], p[1]),
                pt(p[2], p[3]),
                (size as f32 * 0.077).clamp(2.3, 5.0),
                c,
            )
        }
    }
    fn tool(&mut self, name: &str, x: i32, y: i32, size: i32, c: Color, action: A) {
        self.icon(name, x, y, size, c);
        self.d.hit(R::mid(x, y, 80, 80), action)
    }
    fn title(&mut self, text: &str) {
        self.d.fill(R(0, 68, 720, 106), self.p.bg);
        self.tool("arrow-left", 54, 120, 44, self.p.fg, A::Back);
        self.center_fit(360, 120, text, Strong, 35, 465, self.p.fg);
        self.rule(0, 172)
    }
    fn rule(&mut self, x: i32, y: i32) {
        self.d.fill(R(x, y, 720 - x, 1), self.p.line)
    }
    #[expect(
        clippy::too_many_arguments,
        reason = "Keep the text primitives consistent with the positional drawing API"
    )]
    fn fit(&mut self, x: i32, y: i32, text: &str, f: Face, size: i32, width: i32, c: Color) -> i32 {
        let label = self.d.fit_text(text, f, size, width.max(1));
        self.d.label(x, y, &label, f, size, c);
        self.d.width(&label, f, size)
    }
    #[expect(
        clippy::too_many_arguments,
        reason = "Match the left aligned text primitive"
    )]
    fn center_fit(&mut self, x: i32, y: i32, text: &str, f: Face, size: i32, width: i32, c: Color) {
        let label = self.d.fit_text(text, f, size, width);
        self.d.center(x, y, &label, f, size, c)
    }
    fn button(&mut self, r: R, text: &str, main: bool, action: A) {
        let (bg, fg) = if main {
            (self.p.accent, self.p.on)
        } else {
            (self.p.surface, self.p.fg)
        };
        self.d.round(r, r.3 / 2, bg);
        self.center_fit(
            r.cx(),
            r.cy(),
            text,
            Strong,
            if r.3 < 72 { 25 } else { 30 },
            r.2 - 20,
            fg,
        );
        self.d.hit(r, action);
    }
    fn toggle(&mut self, x: i32, y: i32, on: bool) {
        let c = if on { self.p.accent } else { self.p.muted };
        self.d.round(R::mid(x, y, 82, 46), 23, c);
        let knob = self
            .d
            .rails
            .follow(R::mid(x + if on { 18 } else { -18 }, y, 36, 36));
        self.d
            .round(knob, 18, if on { self.p.on } else { self.p.bg })
    }
    fn tabs(&mut self, labels: &[&str], top: i32, k: usize, actions: impl Fn(usize) -> A) {
        let n = labels.len() as i32;
        for (i, label) in labels.iter().enumerate() {
            let r = R(i as i32 * 720 / n, top, 720 / n, 86);
            self.center_fit(
                r.cx(),
                r.cy() - 4,
                label,
                Strong,
                if n > 4 { 25 } else { 29 },
                r.2 - 12,
                if i == k { self.p.fg } else { self.p.muted },
            );
            if i == k {
                let w = (self.d.width(label, Strong, 29) + 28).min(r.2 - 10);
                let underline = self.d.rails.follow(R::mid(r.cx(), r.bottom() - 5, w, 7));
                self.d.round(underline, 3, self.p.accent);
            }
            self.d.hit(r, actions(i))
        }
        self.rule(0, top + 86);
    }
    fn input(&mut self, a: &App, f: Field, y: i32, hint: &str) {
        let active = a.field == Some(f);
        let r = R(42, y, 636, 98);
        self.d.round(r, 26, self.p.surface);
        if active {
            self.d.outline(r, 26, 3, self.p.accent)
        }
        let actual = a.input_for(f);
        let mut text = if f.secret() {
            "•".repeat(actual.chars().count().min(29))
        } else {
            actual.to_owned()
        };
        while !text.is_empty() && self.d.width(&text, Sans, 31) > 570 {
            text.remove(0);
        }
        if text.is_empty() {
            self.d.label(r.0 + 28, r.cy(), hint, Sans, 30, self.p.muted)
        } else {
            self.d.label(r.0 + 28, r.cy(), &text, Sans, 31, self.p.fg)
        }
        if active {
            let cursor = r.0 + 28 + self.d.width(&text, Sans, 31);
            self.d
                .round(R(cursor, r.cy() - 20, 3, 40), 1, self.p.accent)
        }
        self.d.hit(r, A::Focus(f));
    }
    fn loading(&mut self, x: i32, y: i32) {
        let f = if self.reduce {
            0.0
        } else {
            self.now as f32 / 200.
        };
        for i in -1..=1 {
            let v = if self.reduce {
                0.75
            } else {
                (f - i as f32 * 0.8).cos() * 0.38 + 0.62
            };
            self.d
                .circle(x + i * 24, y, 7, lerp(self.p.tint, self.p.accent, v))
        }
    }
    fn portrait(&mut self, person: &Person, x: i32, y: i32, r: i32) {
        if y + r < self.d.clip.1 || y - r > self.d.clip.bottom() {
            return;
        }
        if let Some(im) = self
            .images
            .get(&person.avatar, if r >= 70 { 192 } else { 96 })
        {
            self.d.photo(&im, R::mid(x, y, 2 * r, 2 * r), r);
        } else {
            let hash = person
                .did
                .bytes()
                .fold(0usize, |n, b| n.wrapping_mul(31).wrapping_add(b as usize));
            let tint = [
                0xffa993ff, 0xff65cada, 0xff82b6ff, 0xffeb9baf, 0xffebbb83, 0xff78c293,
            ][hash % 6];
            self.d.circle(x, y, r, lerp(self.p.bg, tint, 0.28));
            if let Some(initial) = person.name.chars().next() {
                self.d.center(
                    x,
                    y,
                    &initial.to_uppercase().to_string(),
                    Strong,
                    (r as f32 * 0.95) as i32,
                    lerp(self.p.fg, tint, 0.46),
                )
            } else {
                self.icon("user", x, y, r, self.p.fg)
            }
        }
    }
    fn cover(&mut self, im: &Photo, r: R, rad: i32) {
        if im.w == 0 || im.h == 0 || r.2 <= 0 || r.3 <= 0 {
            return;
        }
        let w = im.w as i32;
        let h = im.h as i32;
        let sw = w.min(h * r.2 / r.3).max(1);
        let sh = h.min(w * r.3 / r.2).max(1);
        let clip = self.d.clip.intersect(r);
        if clip.2 <= 0 || clip.3 <= 0 {
            return;
        }
        let rad = rad.min(r.2 / 2).min(r.3 / 2);
        for y in clip.1..clip.bottom() {
            let dy = (rad - (y - r.1).min(r.bottom() - 1 - y)).max(0) as f32;
            let inset = rad - ((rad as f32 * rad as f32 - dy * dy).max(0.).sqrt().round() as i32);
            let sy = (h - sh) / 2 + (y - r.1) * sh / r.3;
            for x in clip.0.max(r.0 + inset)..clip.right().min(r.right() - inset) {
                let sx = (w - sw) / 2 + (x - r.0) * sw / r.2;
                self.d.px[(y * W + x) as usize] = im.pixel(sx as usize, sy as usize)
            }
        }
    }
}
#[cfg(test)]
mod tests;

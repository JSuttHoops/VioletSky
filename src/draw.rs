//! Small software display list rasterizer. Geometry is in the phone's native
//! 720 x 1600 pixels, colors are straight-alpha ARGB. Nothing is sent to
//! the encoder from this surface.
use crate::{app::Action, image::Photo};
mod rail;
mod typeface;
use typeface::Fonts;
use unicode_segmentation::UnicodeSegmentation;
pub type Color = u32;
pub const W: i32 = 720;
pub const H: i32 = 1600;
pub const SCREEN: R = R(0, 0, W, H);
pub const WHITE: Color = 0xffffffff;
pub const BLACK: Color = 0xff000000;
pub const LILAC: Color = 0xffc7acff;
pub const BG: Color = 0xff101013;
pub const INK: Color = 0xff19151e;
pub const MUTED: Color = 0xffacaab4;
pub const FG: Color = 0xfff7f6f8;
pub const PANEL: Color = 0xff242429;
pub const RULE: Color = 0xff38373f;
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub struct R(pub i32, pub i32, pub i32, pub i32);
impl R {
    pub fn mid(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self(x - w / 2, y - h / 2, w, h)
    }
    pub fn right(self) -> i32 {
        self.0 + self.2
    }
    pub fn bottom(self) -> i32 {
        self.1 + self.3
    }
    pub fn cx(self) -> i32 {
        self.0 + self.2 / 2
    }
    pub fn cy(self) -> i32 {
        self.1 + self.3 / 2
    }
    pub fn moved(self, x: i32, y: i32) -> Self {
        Self(self.0 + x, self.1 + y, self.2, self.3)
    }
    pub fn inside(self, p: i32) -> Self {
        Self(self.0 + p, self.1 + p, self.2 - 2 * p, self.3 - 2 * p)
    }
    pub fn intersect(self, b: Self) -> Self {
        let (x, y) = (self.0.max(b.0), self.1.max(b.1));
        Self(
            x,
            y,
            self.right().min(b.right()) - x,
            self.bottom().min(b.bottom()) - y,
        )
    }
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.0 && x < self.right() && y >= self.1 && y < self.bottom()
    }
    pub fn fit(self, im: &Photo) -> Self {
        let (w, h) = im.aspect_fit(self.2 as usize, self.3 as usize);
        Self::mid(self.cx(), self.cy(), w as i32, h as i32)
    }
}
#[inline(always)]
pub fn alpha(c: Color, n: u32) -> Color {
    (c & 0xffffff) | (n.min(255) << 24)
}
#[inline(always)]
pub fn lerp(a: Color, b: Color, t: f32) -> Color {
    blend(a, b, (t.clamp(0., 1.) * 256. + 0.5) as u32)
}
#[inline(always)]
pub fn blend(a: Color, b: Color, t: u32) -> Color {
    let r = 256 - t;
    0xff000000
        | (((((a & 0xff00ff) * r) + ((b & 0xff00ff) * t)) >> 8) & 0xff00ff)
        | (((((a & 0xff00) * r) + ((b & 0xff00) * t)) >> 8) & 0xff00)
}
#[inline(always)]
pub fn over(a: Color, b: Color) -> Color {
    let t = b >> 24;
    if t == 255 {
        b
    } else {
        blend(a, b, t + (t >> 7))
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    Sans,
    Strong,
    Mono,
    Stamp,
}
pub use Face::{Mono, Sans, Stamp, Strong};
pub struct Draw {
    pub px: Vec<Color>,
    pub clip: R,
    fonts: Fonts,
    pub hits: Vec<(R, Action)>,
    pub(crate) rails: rail::Rails,
}
impl Default for Draw {
    fn default() -> Self {
        Self::new()
    }
}
impl Draw {
    pub fn new() -> Self {
        Self {
            px: vec![BG; (W * H) as usize],
            clip: SCREEN,
            fonts: Fonts::default(),
            hits: Vec::new(),
            rails: rail::Rails::default(),
        }
    }
    pub fn reset(&mut self) {
        self.clip = SCREEN;
        self.hits.clear();
    }
    pub fn hit(&mut self, r: R, a: Action) {
        self.hits.push((r.intersect(self.clip), a))
    }
    pub fn at(&self, x: i32, y: i32) -> Option<Action> {
        self.hits
            .iter()
            .rev()
            .find(|(r, _)| r.contains(x, y))
            .map(|(_, a)| a.clone())
    }
    pub fn clear_sizes(&mut self) {
        self.fonts.clear_sizes();
    }
    pub fn trim(&mut self) {
        self.rails = rail::Rails::default();
        self.fonts = Fonts::default();
    }
    pub fn dot(&mut self, x: i32, y: i32, c: Color) {
        if self.clip.contains(x, y) {
            let p = &mut self.px[(y * W + x) as usize];
            *p = over(*p, c)
        }
    }
    pub fn fill(&mut self, r: R, c: Color) {
        let q = r.intersect(self.clip);
        if q.2 <= 0 {
            return;
        }
        for y in q.1..q.bottom() {
            let at = (y * W + q.0) as usize;
            let row = &mut self.px[at..at + q.2 as usize];
            if c >> 24 == 255 {
                row.fill(c)
            } else {
                for pixel in row {
                    *pixel = over(*pixel, c)
                }
            }
        }
    }
    pub fn round(&mut self, r: R, rad: i32, c: Color) {
        self.grad(r, rad, c, c)
    }
    pub fn grad(&mut self, r: R, rad: i32, top: Color, bot: Color) {
        let q = r.intersect(self.clip);
        if q.2 <= 0 || q.3 <= 0 {
            return;
        }
        for y in q.1..q.bottom() {
            let inset = edge(r, rad, y);
            let x0 = r.0 + inset as i32;
            let x1 = r.right() - inset as i32;
            let c = if top == bot {
                top
            } else {
                let n = ((y - r.1) * 256 / r.3) as u32;
                alpha(
                    blend(top, bot, n),
                    ((top >> 24) * (256 - n) + (bot >> 24) * n) >> 8,
                )
            };
            if inset.fract() > 0. {
                let edge = alpha(c, ((c >> 24) as f32 * (1. - inset.fract())) as u32);
                self.dot(x0, y, edge);
                self.dot(x1 - 1, y, edge);
                self.fill(R(x0 + 1, y, x1 - x0 - 2, 1), c)
            } else {
                self.fill(R(x0, y, x1 - x0, 1), c)
            }
        }
    }
    pub fn shade(&mut self, r: R, rad: i32, f: impl Fn(i32, i32) -> Color) {
        let q = r.intersect(self.clip);
        if q.2 <= 0 || q.3 <= 0 {
            return;
        }
        for y in q.1..q.bottom() {
            let dx = edge(r, rad, y);
            let x0 = r.0 + dx as i32;
            let x1 = r.right() - dx as i32;
            for x in x0.max(q.0)..x1.min(q.right()) {
                let p = &mut self.px[(y * W + x) as usize];
                let c = f(x - r.0, y - r.1);
                *p = if dx.fract() > 0. && (x == x0 || x + 1 == x1) {
                    lerp(over(*p, c), *p, dx.fract())
                } else {
                    over(*p, c)
                }
            }
        }
    }
    pub fn outline(&mut self, r: R, rad: i32, thick: i32, c: Color) {
        let inner = r.inside(thick);
        if inner.2 <= 0 || inner.3 <= 0 {
            self.round(r, rad, c);
            return;
        }
        let q = r.intersect(self.clip);
        for y in q.1..q.bottom() {
            let outer = edge(r, rad, y);
            let inside = if (inner.1..inner.bottom()).contains(&y) {
                thick as f32 + edge(inner, rad - thick, y)
            } else {
                r.2 as f32 / 2.
            };
            let cut = inside.ceil() as i32;
            for i in outer as i32..cut {
                let k = ((i + 1) as f32).min(inside) - (i as f32).max(outer);
                let v = alpha(c, ((c >> 24) as f32 * k) as u32);
                self.dot(r.0 + i, y, v);
                self.dot(r.right() - i - 1, y, v)
            }
        }
    }
    pub fn shadow(&mut self, r: R, rad: i32, size: i32, c: Color) {
        // Approximate a Gaussian falloff with concentric parallel outlines.
        // Painting only the outside keeps this independent of the face area.
        for i in (1..=size).rev() {
            let k = 1. - i as f32 / (size + 1) as f32;
            self.outline(
                r.inside(-i),
                rad + i,
                1,
                alpha(c, ((c >> 24) as f32 * k * k * (0.6 + 0.4 * k)) as u32),
            );
        }
        self.round(r, rad, c);
    }
    pub fn circle(&mut self, x: i32, y: i32, rad: i32, c: Color) {
        self.round(R::mid(x, y, rad * 2, rad * 2), rad, c)
    }
    pub fn stroke(&mut self, a: (f32, f32), b: (f32, f32), w: f32, c: Color) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = dx * dx + dy * dy;
        let pad = w * 0.5 + 0.65;
        let y0 = ((a.1.min(b.1) - pad).floor() as i32).max(self.clip.1);
        let y1 = ((a.1.max(b.1) + pad).ceil() as i32).min(self.clip.bottom());
        for y in y0..y1 {
            let yf = y as f32 + 0.5 - a.1;
            let x0 = ((a.0.min(b.0) - pad).floor() as i32).max(self.clip.0);
            let x1 = ((a.0.max(b.0) + pad).ceil() as i32).min(self.clip.right());
            for x in x0..x1 {
                let xf = x as f32 + 0.5 - a.0;
                let t = if len == 0. {
                    0.
                } else {
                    ((xf * dx + yf * dy) / len).clamp(0., 1.)
                };
                let d = ((xf - dx * t).powi(2) + (yf - dy * t).powi(2)).sqrt();
                if d < pad {
                    self.dot(
                        x,
                        y,
                        alpha(c, ((c >> 24) as f32 * (pad - d).min(1.)) as u32),
                    )
                }
            }
        }
    }
    pub fn line(&mut self, x: i32, y: i32, x2: i32, y2: i32, w: i32, c: Color) {
        if x == x2 || y == y2 {
            let r = R(
                x.min(x2) - w / 2,
                y.min(y2) - w / 2,
                (x - x2).abs() + w,
                (y - y2).abs() + w,
            );
            self.round(r, w / 2, c)
        } else {
            self.stroke((x as f32, y as f32), (x2 as f32, y2 as f32), w as f32, c)
        }
    }
    pub fn photo(&mut self, im: &Photo, r: R, rad: i32) {
        if im.w == 0 || im.h == 0 || r.2 <= 0 || r.3 <= 0 {
            return;
        }
        // A bilinear preview prevents Bayer cells looking like large pixels.
        let map = |i: i32, n: usize, len: i32| {
            let f = (((i * 2 + 1) as usize * n * 128) / (len as usize)).saturating_sub(128);
            let a = (f >> 8).min(n - 1);
            (a, (a + 1).min(n - 1), (f & 255) as u32)
        };
        let q = r.intersect(self.clip);
        if q.2 <= 0 || q.3 <= 0 {
            return;
        }
        let columns: Vec<_> = (0..r.2).map(|x| map(x, im.w, r.2)).collect();
        // Cache two horizontally resampled scanlines. In the finder a source
        // row is often used three or four times. The final pass works only
        // with packed pixels, and needs no alpha blend inside the rounded edge.
        let mut rows = [vec![0; r.2 as usize], vec![0; r.2 as usize]];
        let mut tags = [usize::MAX; 2];
        for y in q.1..q.bottom() {
            let (s, t, v) = map(y - r.1, im.h, r.3);
            for src in [s, t] {
                let slot = src % 2;
                if tags[slot] == src {
                    continue;
                }
                for (out, &(a, b, u)) in rows[slot].iter_mut().zip(&columns) {
                    *out = blend(im.pixel(a, src), im.pixel(b, src), u);
                }
                tags[slot] = src;
            }
            let dx = edge(r, rad, y);
            let left = r.0 + dx as i32;
            let right = r.right() - dx as i32;
            let x0 = left.max(q.0);
            let x1 = right.min(q.right());
            if x0 >= x1 {
                continue;
            }
            let a = (x0 - r.0) as usize;
            let b = (x1 - r.0) as usize;
            let out = &mut self.px[(y * W + x0) as usize..(y * W + x1) as usize];
            let last = out.len() - 1;
            let (l, r) = (out[0], out[last]);
            let top = &rows[s % 2][a..b];
            let bottom = &rows[t % 2][a..b];
            for ((o, &p), &q) in out.iter_mut().zip(top).zip(bottom) {
                *o = blend(p, q, v)
            }
            if dx.fract() > 0. {
                if x0 == left {
                    out[0] = lerp(out[0], l, dx.fract())
                }
                if x1 == right && last != 0 {
                    out[last] = lerp(out[last], r, dx.fract())
                }
            }
        }
    }
    fn system_unit(&mut self, text: &str, face: Face) -> bool {
        let Some(ch) = text.chars().next() else {
            return false;
        };
        !ch.is_control() && (!self.fonts.has(face, ch) || text.contains(['\u{fe0f}', '\u{200d}']))
    }
    fn advance(&mut self, unit: &str, face: Face, size: i32) -> f32 {
        if !unit.is_ascii() && self.system_unit(unit, face) {
            #[cfg(all(target_arch = "aarch64", target_os = "linux"))]
            {
                return self
                    .fonts
                    .device
                    .get_or_insert_with(violet::Fonts::load)
                    .regular(size as f32)
                    .width(unit) as f32;
            }
            #[cfg(not(all(target_arch = "aarch64", target_os = "linux")))]
            {
                return self.fonts.get(face, size, '?').m.advance_width;
            }
        }
        unit.chars()
            .map(|ch| self.fonts.get(face, size, ch).m.advance_width)
            .sum()
    }
    pub fn width(&mut self, text: &str, face: Face, size: i32) -> i32 {
        if text.is_ascii() {
            return text
                .bytes()
                .map(|b| self.fonts.get(face, size, b as char).m.advance_width)
                .sum::<f32>()
                .round() as i32;
        }
        text.graphemes(true)
            .map(|unit| self.advance(unit, face, size))
            .sum::<f32>()
            .round() as i32
    }
    pub fn fit_text(&mut self, text: &str, face: Face, size: i32, limit: i32) -> String {
        if self.width(text, face, size) <= limit {
            return text.to_string();
        }
        let free = limit - self.width("…", face, size);
        let mut fitted = String::new();
        let mut w = 0.;
        for unit in text.graphemes(true) {
            w += self.advance(unit, face, size);
            if w > free as f32 {
                break;
            }
            fitted.push_str(unit)
        }
        fitted.push('…');
        fitted
    }
    #[cfg(all(target_arch = "aarch64", target_os = "linux"))]
    fn system_draw(&mut self, x: i32, y: i32, unit: &str, size: i32, color: Color, advance: i32) {
        let height = (size * 2).clamp(4, 204);
        let width = (advance + 6).clamp(4, 720);
        let offset = R(x - 3, y - height / 2, width, height);
        let clip = self.clip.intersect(offset);
        if clip.2 <= 0 || clip.3 <= 0 {
            return;
        }
        let face = self
            .fonts
            .device
            .get_or_insert_with(violet::Fonts::load)
            .regular(size as f32);
        let mut tile = violet::Canvas::new(width as usize, height as usize);
        let bounds = |j: i32| {
            let to = ((j - offset.1) * width + (clip.0 - offset.0)) as usize;
            let from = (j * W + clip.0) as usize;
            let n = clip.2 as usize;
            (to..to + n, from..from + n)
        };
        for j in clip.1..clip.bottom() {
            let (r, p) = bounds(j);
            tile.px[r].copy_from_slice(&self.px[p])
        }
        face.draw(&mut tile, unit, 3, height / 2 + size * 5 / 12, color);
        for j in clip.1..clip.bottom() {
            let (r, p) = bounds(j);
            self.px[p].copy_from_slice(&tile.px[r])
        }
    }
    pub fn label(&mut self, x: i32, y: i32, text: &str, face: Face, size: i32, c: Color) {
        self.write((x, y), text, face, size, c, false)
    }
    pub fn center(&mut self, x: i32, y: i32, text: &str, face: Face, size: i32, c: Color) {
        let w = self.width(text, face, size);
        self.label(x - w / 2, y, text, face, size, c)
    }
    pub fn right(&mut self, x: i32, y: i32, text: &str, face: Face, size: i32, c: Color) {
        let w = self.width(text, face, size);
        self.label(x - w, y, text, face, size, c)
    }
    pub fn vertical(&mut self, x: i32, y: i32, text: &str, face: Face, size: i32, c: Color) {
        let w = self.width(text, face, size);
        self.write((x, y + w / 2), text, face, size, c, true)
    }
    fn write(
        &mut self,
        pos: (i32, i32),
        text: &str,
        face: Face,
        size: i32,
        c: Color,
        rotated: bool,
    ) {
        let mut cursor: f32 = 0.;
        let mid = (size as f32 * 0.355).round() as i32;
        if !rotated && (pos.1 + size < self.clip.1 || pos.1 - size > self.clip.bottom()) {
            return;
        }
        for unit in text.graphemes(true) {
            if !unit.is_ascii() && self.system_unit(unit, face) {
                let advance = self.advance(unit, face, size);
                #[cfg(all(target_arch = "aarch64", target_os = "linux"))]
                self.system_draw(
                    pos.0 + cursor.round() as i32,
                    pos.1,
                    unit,
                    size,
                    c,
                    advance as i32,
                );
                #[cfg(not(all(target_arch = "aarch64", target_os = "linux")))]
                self.write(
                    (pos.0 + cursor.round() as i32, pos.1),
                    "?",
                    face,
                    size,
                    c,
                    rotated,
                );
                cursor += advance;
                continue;
            }
            for ch in unit.chars() {
                let g = self.fonts.get(face, size, ch);
                let x0 = cursor.round() as i32 + g.m.xmin;
                let y0 = mid - g.m.height as i32 - g.m.ymin;
                cursor += g.m.advance_width;
                for (i, &cov) in g.coverage.iter().enumerate() {
                    if cov == 0 {
                        continue;
                    }
                    let x = x0 + (i % g.m.width) as i32;
                    let y = y0 + (i / g.m.width) as i32;
                    let (x, y) = if rotated {
                        (pos.0 + y, pos.1 - x)
                    } else {
                        (pos.0 + x, pos.1 + y)
                    };
                    for n in 0..=i32::from(matches!(face, Strong | Stamp) && size >= 21) {
                        let (x, y) = if rotated { (x, y - n) } else { (x + n, y) };
                        if self.clip.contains(x, y) {
                            let p = &mut self.px[(y * W + x) as usize];
                            *p = blend(*p, c, (cov as u32 * (c >> 24) + 127) / 255);
                        }
                    }
                }
            }
        }
    }
}
#[inline]
fn edge(r: R, rad: i32, y: i32) -> f32 {
    let rad = rad.min(r.2 / 2).min(r.3 / 2);
    let dy = rad - (y - r.1).min(r.bottom() - 1 - y);
    if dy <= 0 {
        0.
    } else {
        rad as f32 - ((rad as f32).powi(2) - (dy as f32 - 0.5).powi(2)).sqrt()
    }
}
pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

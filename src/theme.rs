//! The only external theme format. A theme contains a label and opaque colors.
//! Secondary colors are derived here, so files stay small enough for App API.
use crate::{
    draw::{lerp, Color, BLACK, WHITE},
    http::{Error, Result},
};
use serde::{Deserialize, Serialize};

pub mod files;
pub const METHOD: &str = "theme.import";
pub const MAX_BYTES: usize = 1024;
pub const MAX_NAME: usize = 24;
const INVALID: Error = Error("Expected a VioletSky v1 theme with six hex colors.");
pub const BAD_NAME: Error = Error("Use a name with 1–24 characters.");
pub const LOW_CONTRAST: Error = Error("Increase contrast before saving.");

#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
enum Version {
    #[serde(rename = "violetsky.theme/1")]
    V1,
}

impl<'de> Deserialize<'de> for Version {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        if String::deserialize(d)? == "violetsky.theme/1" {
            Ok(Self::V1)
        } else {
            Err(serde::de::Error::custom("unsupported theme format"))
        }
    }
}

pub fn parse_hex(s: &str) -> Option<Color> {
    let digits = s.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|x| x.is_ascii_hexdigit()) {
        return None;
    }
    Some(0xff000000 | u32::from_str_radix(digits, 16).ok()?)
}

pub fn hex(c: Color) -> String {
    format!("#{:06X}", c & 0xffffff)
}

mod rgb {
    use serde::{de, Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(value: &u32, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&super::hex(*value))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
        super::parse_hex(&String::deserialize(d)?)
            .ok_or_else(|| de::Error::custom("expected #RRGGBB"))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Theme {
    format: Version,
    pub name: String,
    #[serde(with = "rgb")]
    pub background: Color,
    #[serde(with = "rgb")]
    pub surface: Color,
    #[serde(with = "rgb")]
    pub text: Color,
    #[serde(with = "rgb")]
    pub accent: Color,
    #[serde(with = "rgb")]
    pub like: Color,
    #[serde(with = "rgb")]
    pub repost: Color,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Role {
    #[default]
    Accent,
    Background,
    Surface,
    Text,
    Like,
    Repost,
}
impl Role {
    pub const ALL: [Self; 6] = [
        Self::Accent,
        Self::Background,
        Self::Surface,
        Self::Text,
        Self::Like,
        Self::Repost,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Background => "Background",
            Self::Surface => "Surface",
            Self::Text => "Text",
            Self::Accent => "Accent",
            Self::Like => "Likes",
            Self::Repost => "Reposts",
        }
    }
}

impl Theme {
    pub fn new(p: Palette) -> Self {
        Self {
            format: Version::V1,
            name: String::new(),
            accent: p.accent,
            background: p.bg,
            surface: p.surface,
            text: p.fg,
            like: p.like,
            repost: p.repost,
        }
    }
    pub fn color(&self, role: Role) -> Color {
        match role {
            Role::Background => self.background,
            Role::Surface => self.surface,
            Role::Text => self.text,
            Role::Accent => self.accent,
            Role::Like => self.like,
            Role::Repost => self.repost,
        }
    }
    pub fn set(&mut self, role: Role, c: Color) {
        *match role {
            Role::Background => &mut self.background,
            Role::Surface => &mut self.surface,
            Role::Text => &mut self.text,
            Role::Accent => &mut self.accent,
            Role::Like => &mut self.like,
            Role::Repost => &mut self.repost,
        } = c | 0xff000000;
    }
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > MAX_BYTES {
            return Err(Error("Themes must fit in 1,024 bytes."));
        }
        // Serde can also decode structs from positional arrays. The file
        // format always requires a named object so roles cannot get mixed up.
        if bytes.trim_ascii_start().first() != Some(&b'{') {
            return Err(INVALID);
        }
        let theme: Theme = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
        theme.validate()?;
        Ok(theme)
    }
    pub fn validate(&self) -> Result<()> {
        if self.name.is_empty() || self.name.trim() != self.name
            || self.name.chars().count() > MAX_NAME
            || self.name.chars().any(|c| c.is_control() || matches!(c, '/' | '\\' | '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'))
        {
            return Err(BAD_NAME);
        }
        if Role::ALL.iter().any(|role| self.color(*role) >> 24 != 0xff) {
            return Err(INVALID);
        }
        if !self.readable() {
            return Err(LOW_CONTRAST);
        }
        Ok(())
    }
    fn against_both(&self, c: Color, ratio: f32) -> bool {
        contrast(c, self.background) >= ratio && contrast(c, self.surface) >= ratio
    }
    pub fn readable(&self) -> bool {
        self.against_both(self.text, 4.5)
            && self.against_both(self.accent, 4.5)
            && self.against_both(self.like, 3.)
            && self.against_both(self.repost, 3.)
    }
    /// Keep the background. Move a failing color towards black or white
    /// only when the user explicitly asks for a repair.
    pub fn repair(&mut self) {
        if self.readable() {
            return;
        }
        let ink = contrasting(self.background);
        if !self.against_both(ink, 4.5) {
            self.surface = self.background;
        }
        for (role, ratio) in [
            (Role::Text, 4.5),
            (Role::Accent, 4.5),
            (Role::Like, 3.),
            (Role::Repost, 3.),
        ] {
            let base = self.color(role);
            for step in 0..=100 {
                let candidate = lerp(base, ink, step as f32 / 100.);
                if self.against_both(candidate, ratio) {
                    self.set(role, candidate);
                    break;
                }
            }
        }
    }
    pub fn palette(&self) -> Palette {
        let fg = self.text;
        let bg = self.background;
        let secondary = |weight| {
            let c = lerp(bg, fg, weight);
            if self.against_both(c, 4.5) {
                c
            } else {
                fg
            }
        };
        let alert = if contrasting(bg) == BLACK {
            0xffb31a42
        } else {
            0xffff8c99
        };
        Palette {
            bg,
            fg,
            surface: self.surface,
            accent: self.accent,
            like: self.like,
            repost: self.repost,
            on: contrasting(self.accent),
            dim: secondary(0.74),
            muted: secondary(0.63),
            line: lerp(bg, fg, 0.15),
            tint: lerp(bg, self.accent, 0.13),
            alert: if self.against_both(alert, 4.5) {
                alert
            } else {
                fg
            },
        }
    }
}

fn luminance(c: Color) -> f32 {
    let channel = |shift: u32| {
        let s = ((c >> shift) & 255) as f32 / 255.;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}
pub fn contrast(a: Color, b: Color) -> f32 {
    let a = luminance(a) + 0.05;
    let b = luminance(b) + 0.05;
    a.max(b) / a.min(b)
}
pub fn contrasting(c: Color) -> Color {
    if luminance(c) > 0.17912878 {
        BLACK
    } else {
        WHITE
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    pub fn is_light(&self) -> bool {
        contrasting(self.bg) == BLACK
    }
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

// Normalized hue, saturation and value. Keep hue separate when an
// achromatic color is selected so the slider doesn't snap back to red.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hsv(pub [f32; 3]);
impl Hsv {
    pub fn new(c: Color) -> Self {
        let [r, g, b] = [16, 8, 0].map(|k| ((c >> k) & 255u32) as f32 / 255.);
        let v = r.max(g).max(b);
        let d = v - r.min(g).min(b);
        let h = if d == 0. {
            0.
        } else if v == r {
            ((g - b) / d).rem_euclid(6.)
        } else if v == g {
            (b - r) / d + 2.
        } else {
            (r - g) / d + 4.
        };
        Self([h / 6., if v == 0. { 0. } else { d / v }, v])
    }
    pub fn color(self) -> Color {
        let [h, s, v] = self.0;
        let component = |n: f32| {
            let k = (n + h * 6.) % 6.;
            ((v - v * s * k.min(4. - k).clamp(0., 1.)) * 255.).round() as u32
        };
        0xff000000 | (component(5.) << 16) | (component(3.) << 8) | component(1.)
    }
}

#[cfg(test)]
mod tests;

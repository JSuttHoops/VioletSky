//! Keep one outline per face and rasterize only the letters a screen uses.
//! The keyboard uses the OS fonts separately. These three files also let the
//! desktop preview reproduce the phone typography without installed fonts.
use super::Face;
use fontdue::{Font, FontSettings, Metrics};
use std::collections::HashMap;

const FACES: [&[u8]; 3] = [
    include_bytes!("../../build/sdk/apps/lib/violet/fonts/faceplate/Inter-Regular.ttf"),
    include_bytes!("../../build/sdk/apps/lib/violet/fonts/faceplate/Inter-Medium.ttf"),
    include_bytes!("../../build/sdk/apps/lib/violet/fonts/faceplate/GeistMono-Regular.ttf"),
];
const MASK_BUDGET: usize = 1536 * 1024;
const MAX_GLYPHS: usize = 3072;

pub(super) struct Glyph {
    pub m: Metrics,
    pub coverage: Vec<u8>,
}

#[derive(Default)]
pub(super) struct Fonts {
    faces: [Option<Font>; 3],
    glyphs: HashMap<(usize, i32, char), Glyph>,
    mask_bytes: usize,
    fallback: Fallback,
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    pub device: Option<violet::Fonts>,
}

// Keep the raster cache bounded as the reader changes type size.
fn style(face: Face, size: i32) -> (usize, i32) {
    match face {
        Face::Sans => (0, size.clamp(18, 48)),
        Face::Strong if size <= 43 => (1, size.max(20)),
        Face::Strong => {
            let stops = [43, 54, 57, 60, 63, 68, 70, 74, 96];
            (
                1,
                stops.into_iter().min_by_key(|v| size.abs_diff(*v)).unwrap(),
            )
        }
        Face::Mono | Face::Stamp => (2, size.clamp(7, 30)),
    }
}

impl Fonts {
    pub(super) fn clear_sizes(&mut self) {
        self.glyphs.clear();
        self.mask_bytes = 0;
    }
    fn font(&mut self, family: usize) -> &Font {
        self.faces[family].get_or_insert_with(|| {
            Font::from_bytes(
                FACES[family],
                FontSettings {
                    load_substitutions: false,
                    ..Default::default()
                },
            )
            .expect("invalid bundled font")
        })
    }
    pub fn has(&mut self, face: Face, ch: char) -> bool {
        self.font(style(face, 28).0).has_glyph(ch)
            || (ch as u32 <= 0xffff && !matches!(ch, '\u{200d}' | '\u{fe0f}'))
    }
    pub fn get(&mut self, face: Face, size: i32, ch: char) -> &Glyph {
        let (family, px) = style(face, size);
        let font = self.font(family);
        // Keep unsupported input out of the cache, even in long custom names.
        let ch = if !ch.is_control() && (font.has_glyph(ch) || ch as u32 <= 0xffff) {
            ch
        } else {
            '?'
        };
        if self.glyphs.len() >= MAX_GLYPHS || self.mask_bytes >= MASK_BUDGET {
            self.clear_sizes();
        }
        let font = self.faces[family].as_ref().unwrap();
        self.glyphs.entry((family, px, ch)).or_insert_with(|| {
            if !font.has_glyph(ch) {
                if let Some(g) = self.fallback.rasterize(ch, px) {
                    self.mask_bytes += g.coverage.len();
                    return g;
                }
            }
            let (m, coverage) = font.rasterize(ch, px as f32);
            self.mask_bytes += coverage.len();
            Glyph { m, coverage }
        })
    }
}

/// Unifont bitmap pages. Keep only the two most recently used pages plus
/// the shared raster cache, even on long mixed-language timelines.
#[derive(Default)]
struct Fallback {
    pages: std::collections::VecDeque<(usize, Vec<u8>)>,
}
impl Fallback {
    fn rasterize(&mut self, ch: char, size: i32) -> Option<Glyph> {
        let base = ch as usize >> 8;
        if base >= 256 {
            return None;
        }
        let bytes = include_bytes!("../../assets/bmp.ufz");
        if !self.pages.iter().any(|(page, _)| *page == base) {
            let offset =
                |i: usize| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap()) as usize;
            let data = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(
                &bytes[offset(base)..offset(base + 1)],
                256 * 33,
            )
            .ok()?;
            self.pages.push_front((base, data));
            self.pages.truncate(2)
        }
        let data = &self.pages.iter().find(|(page, _)| *page == base)?.1;
        let at = (ch as usize % 256) * 33;
        let w = *data.get(at)? as usize;
        if w != 8 && w != 16 {
            return None;
        }
        let source = data.get(at + 1..at + 1 + w * 2)?;
        let size = size.clamp(7, 96) as usize;
        let width = size * w / 16;
        let mut coverage = Vec::with_capacity(size * width);
        // Four samples per output pixel preserve thin strokes at odd sizes.
        for y in 0..size {
            for x in 0..width {
                let mut on = 0;
                for dy in [1, 3] {
                    for dx in [1, 3] {
                        let u = (x * 4 + dx) * w / (width * 4);
                        let v = (y * 4 + dy) * 16 / (size * 4);
                        let bit = v * w + u;
                        on += ((source[bit / 8] >> (7 - bit % 8)) & 1) as u16
                    }
                }
                coverage.push((on * 255 / 4) as u8)
            }
        }
        let m = Metrics {
            width,
            height: size,
            advance_width: width as f32 + 1.,
            ymin: -(size as i32 / 6),
            ..Default::default()
        };
        Some(Glyph { m, coverage })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::{Draw, Mono, Sans, Stamp, Strong, BG, WHITE};

    #[test]
    fn japanese_and_korean_do_not_render_as_question_marks() {
        let mut f = Fonts::default();
        let ascii = f.get(Sans, 28, '?').coverage.clone();
        for ch in "日本語안녕하세요山川".chars() {
            assert_ne!(f.get(Sans, 28, ch).coverage, ascii)
        }
        assert!(f.fallback.pages.len() <= 2);
    }
    #[test]
    fn loads_on_first_use_and_reuses_letters_across_labels() {
        let mut f = Fonts::default();
        assert!(f.faces.iter().all(Option::is_none));
        f.get(Mono, 12, 'V');
        f.get(Stamp, 12, 'V');
        assert_eq!(f.faces.iter().flatten().count(), 1);
        assert_eq!(f.glyphs.len(), 1);
        f.get(Strong, 55, 'U');
        f.get(Strong, 54, 'U');
        assert_eq!(f.glyphs.len(), 2);
        let missing = f.get(Sans, 25, '?').coverage.clone();
        assert_eq!(f.get(Sans, 25, '📷').coverage, missing);
        assert_ne!(f.get(Sans, 25, 'é').coverage, missing);
        assert_eq!(f.glyphs.len(), 4);
    }

    #[test]
    fn size_changes_reuse_parsed_outlines_and_drop_masks() {
        let mut f = Fonts::default();
        f.get(Sans, 31, 'a');
        assert!(f.mask_bytes > 0);
        f.clear_sizes();
        assert_eq!(f.mask_bytes, 0);
        assert!(f.glyphs.is_empty());
        assert!(f.faces[0].is_some());
    }

    #[test]
    fn long_sessions_evict_masks_and_trim_releases_the_parsed_faces() {
        let mut d = Draw::new();
        let paint = |d: &mut Draw| d.label(18, 45, "Crème · Été 400", Strong, 35, WHITE);
        paint(&mut d);
        let first = d.px[..720 * 90].to_vec();
        for size in 20..=43 {
            for ch in ' '..='ÿ' {
                d.fonts.get(Strong, size, ch);
                assert!(d.fonts.glyphs.len() <= MAX_GLYPHS);
                assert!(d.fonts.mask_bytes <= MASK_BUDGET + 96 * 96);
            }
        }
        d.trim();
        assert!(d.fonts.faces.iter().all(Option::is_none));
        assert!(d.fonts.glyphs.is_empty());
        assert_eq!(d.fonts.mask_bytes, 0);
        d.px.fill(BG);
        paint(&mut d);
        assert!(first == d.px[..720 * 90], "text changed after a trim");
    }
}

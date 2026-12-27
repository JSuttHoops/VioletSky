use super::*;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;
impl Ui {
    pub(super) fn wrap(&mut self, text: &str, sz: i32, w: i32, limit: usize) -> Vec<Range<usize>> {
        let mut lines = vec![];
        if text.is_empty() || w < 1 || limit == 0 {
            return lines;
        }
        let mut start = 0;
        let mut line = 0;
        for (offset, word) in text.split_word_bound_indices() {
            if word.contains('\n') {
                lines.push(start..offset);
                start = offset + word.len();
                line = 0;
            } else {
                let width = self.d.width(word, Sans, sz);
                if line > 0 && line + width > w {
                    lines.push(start..offset);
                    line = 0;
                    start = offset;
                }
                if line == 0 && word.trim().is_empty() {
                    start = offset + word.len()
                } else if width <= w {
                    line += width
                } else {
                    for (i, g) in word.grapheme_indices(true) {
                        let adv = self.d.width(g, Sans, sz);
                        if line > 0 && line + adv > w {
                            lines.push(start..offset + i);
                            start = offset + i;
                            line = 0;
                            if lines.len() >= limit {
                                return lines;
                            }
                        }
                        line += adv;
                    }
                }
            }
            if lines.len() >= limit {
                return lines;
            }
        }
        if start < text.len() || text.ends_with('\n') {
            lines.push(start..text.len())
        }
        lines
    }
    pub(super) fn tail(&mut self, x: i32, y: i32, body: &str, size: i32, w: i32, color: Color) {
        let mut left = body.len();
        let mut width = 0;
        for (i, g) in body.grapheme_indices(true).rev() {
            width += self.d.width(g, Sans, size);
            if width > w {
                break;
            }
            left = i;
        }
        self.d.label(x, y, &body[left..], Sans, size, color);
    }
    #[expect(
        clippy::too_many_arguments,
        reason = "Match the primitive for text with spans"
    )]
    pub(super) fn lines(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        body: &str,
        size: i32,
        color: Color,
        max: usize,
    ) -> i32 {
        self.rich(x, y, w, body, &[], size, color, max)
    }
    #[expect(
        clippy::too_many_arguments,
        reason = "Drawing API carries the rectangle, type style and hit regions together"
    )]
    pub(super) fn rich(
        &mut self,
        x: i32,
        mut y: i32,
        w: i32,
        body: &str,
        spans: &[Span],
        size: i32,
        color: Color,
        max: usize,
    ) -> i32 {
        let gap = (size * 13 + 5) / 10;
        for (i, range) in self.wrap(body, size, w, max).into_iter().enumerate() {
            if y + gap > self.d.clip.1 && y < self.d.clip.bottom() {
                let mut pos = x;
                let mut at = range.start;
                let baseline = y + gap / 2 - 1;
                if i == max - 1 && range.end < body.len() {
                    let trimmed = format!("{}…", body[range.clone()].trim_end());
                    self.fit(x, baseline, &trimmed, Sans, size, w, color);
                    y += gap;
                    break;
                }
                for span in spans {
                    let start = range.start.max(span.start);
                    let end = range.end.min(span.end);
                    if start >= end || start < at {
                        continue;
                    }
                    let Some(plain) = body.get(at..start) else {
                        continue;
                    };
                    let Some(link) = body.get(start..end) else {
                        continue;
                    };
                    self.d.label(pos, baseline, plain, Sans, size, color);
                    pos += self.d.width(plain, Sans, size);
                    let adv = self.d.width(link, Sans, size);
                    self.d.label(pos, baseline, link, Sans, size, self.p.accent);
                    self.d.hit(R(pos, y, adv, gap), A::Go(span.target.clone()));
                    pos += adv;
                    at = end
                }
                self.d
                    .label(pos, baseline, &body[at..range.end], Sans, size, color)
            }
            y += gap;
        }
        y
    }
}

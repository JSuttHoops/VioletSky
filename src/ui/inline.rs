//! Pick one visible card after laying out the feed. A partial video redraw
//! reuses the post layout and hit targets until a gesture or other UI change.
use super::*;
use crate::video::{Clip, Control, Snapshot};

#[derive(Default)]
pub(super) struct Cards {
    best: Option<(i32, Clip)>,
    current: Option<Card>,
}
#[derive(Clone)]
struct Card {
    rect: R,
    clip: R,
    radius: i32,
    alt: bool,
    sound: bool,
    ready: bool,
}

impl Card {
    // Keep the timeline reachable when a portrait video extends under
    // the tab bar. Leave very small slivers of video free for scrolling.
    fn timeline_bottom(&self) -> i32 {
        if self.clip.3 >= 208 {
            self.clip.bottom()
        } else {
            self.rect.bottom()
        }
    }
}

impl Cards {
    pub fn under_compose_button(&self) -> bool {
        self.current
            .as_ref()
            .is_some_and(|c| c.clip.bottom() > 1282 && c.clip.right() > 566)
    }
    pub fn take(&mut self) -> Option<Clip> {
        self.best.take().map(|(_, c)| c)
    }
    fn consider(&mut self, key: &Clip, r: R, clip: R, active: bool, manual: bool) {
        let viewport = r.intersect(clip);
        let height = viewport.3.max(0);
        let threshold = if manual {
            25
        } else if active {
            38
        } else {
            60
        };
        if viewport.2 <= 0 || height * 100 < r.3.min(clip.3) * threshold {
            return;
        }
        let distance = (clip.cy() - r.cy()).abs();
        // Prefer the center. Small scrolls and a manually selected post
        // should not cause a rapid back-and-forth between adjacent clips.
        let score = distance
            - if manual {
                4096
            } else if active {
                100
            } else {
                0
            };
        if self.best.as_ref().is_none_or(|(prior, _)| score < *prior) {
            self.best = Some((score, key.clone()))
        }
    }
}

impl Ui {
    pub(super) fn video_card(&mut self, a: &App, p: &Post, r: R, radius: i32, owner: &str) {
        let post = if owner == p.id.uri {
            p.id.uri.clone()
        } else {
            format!("{}#{}", owner, p.id.uri)
        };
        let key = Clip {
            post,
            url: p.video.clone(),
        };
        let player = a.player.as_ref().filter(|v| v.clip == key);
        let visible = self.d.clip.intersect(r);
        if visible.2 < 1 || visible.3 < 1 {
            return;
        }
        self.videos.consider(
            &key,
            r,
            self.d.clip,
            player.is_some(),
            player.is_some_and(|v| v.manual),
        );
        let v = player.map(|p| &p.view);
        let desc = p.images.first().map_or("", |im| im.alt.as_str());
        let area = Card {
            rect: r,
            clip: visible,
            radius,
            alt: !desc.is_empty(),
            sound: v.is_some_and(|v| v.has_audio == Some(true)),
            ready: v.is_some_and(|v| v.frame.is_some() && !v.buffering && v.problem.is_none()),
        };
        let old = self.d.clip;
        self.d.clip = visible;
        if v.is_none_or(|v| v.frame.is_none()) {
            self.d.round(r, radius, self.p.surface);
            if let Some(img) = p.images.first().and_then(|i| {
                self.images
                    .get(&i.thumb, if a.settings().data_saver { 300 } else { 600 })
            }) {
                self.cover(&img, r, radius);
            }
        }
        self.paint_card(&area, v, a.scrub);
        self.d.hit(r, A::Play(key.clone()));
        let top = visible.1 + 51;
        if visible.3 > 132 {
            self.d
                .hit(R::mid(r.right() - 50, top, 87, 87), A::Expand(key));
            if area.sound {
                self.d.hit(
                    R::mid(r.right() - 137, top, 86, 87),
                    A::Video(Control::Sound),
                )
            }
            if area.alt {
                self.d.hit(
                    R::mid(r.0 + 58, top, 100, 82),
                    A::Push(Page::Description("Video description".into(), desc.into())),
                );
            }
        }
        if let Some(v) = v {
            if v.duration > 0 && v.problem.is_none() {
                self.d.hit(
                    R(r.0 + 5, area.timeline_bottom() - 52, r.2 - 10, 52),
                    A::Scrub(r.0 + 22, r.2 - 44),
                )
            }
            self.videos.current = Some(area)
        }
        self.d.clip = old;
    }

    fn paint_card(&mut self, card: &Card, view: Option<&Snapshot>, scrub: Option<u16>) {
        let r = card.rect;
        if let Some(frame) = view.and_then(|v| v.frame.as_deref()) {
            let fitted = r.fit(frame);
            if fitted.2 < r.2 - 1 || fitted.3 < r.3 - 1 {
                self.d.round(r, card.radius, 0xff090a10);
                self.d.photo(frame, fitted, card.radius.min(12));
            } else {
                self.d.photo(frame, r, card.radius)
            }
        }
        let ink = 0xb8181822;
        if card.clip.3 > 132 {
            let top = card.clip.1 + 51;
            let right = r.right() - 50;
            self.d.circle(right, top, 32, ink);
            self.icon("expand", right, top, 33, WHITE);
            if let Some(v) = view.filter(|_| card.sound) {
                self.d.circle(right - 87, top, 32, ink);
                self.icon(
                    if v.muted { "volume-x" } else { "volume-2" },
                    right - 87,
                    top,
                    35,
                    WHITE,
                );
            }
            if card.alt {
                let label = R::mid(r.0 + 58, top, 76, 44);
                self.d.round(label, 15, ink);
                self.d
                    .center(label.cx(), label.cy(), "ALT", Strong, 21, WHITE)
            }
        }
        let center = if card.clip.3 > 168 {
            card.clip.cy()
        } else {
            r.cy()
        };
        let icon = match view {
            Some(v) if v.problem.is_some() || v.finished => Some("rotate-ccw"),
            Some(v) if v.buffering => Some(""),
            Some(v) if v.playing => None,
            _ => Some("play"),
        };
        if let Some(name) = icon {
            self.d.circle(r.cx(), center, 46, ink);
            if name.is_empty() {
                self.loading(r.cx(), center)
            } else {
                self.icon(
                    name,
                    r.cx() + if name == "play" { 3 } else { 0 },
                    center,
                    44,
                    WHITE,
                )
            }
        }
        let Some(v) = view else { return };
        let label = if v.problem.is_some() {
            "Retry".into()
        } else if v.audio_problem {
            "Audio unavailable".into()
        } else if let Some(duration) = std::num::NonZeroU64::new(v.duration) {
            let pos = scrub.map_or(v.position, |k| v.duration * k as u64 / 1000);
            let width = r.2 - 44;
            let fill = (width as u64 * pos / duration).min(width as u64) as i32;
            let line = R(
                r.0 + 22,
                card.timeline_bottom() - 18,
                width,
                if scrub.is_some() { 8 } else { 5 },
            );
            self.d.round(line, 3, 0x9c464650);
            if fill > 0 {
                self.d.round(
                    R(line.0, line.1, fill, line.3),
                    3,
                    self.video_accent(0xffcebbff),
                )
            }
            if scrub.is_some() {
                self.d.circle(line.0 + fill, line.cy(), 12, WHITE)
            }
            let secs = if scrub.is_some() {
                pos / 1000
            } else {
                v.duration.saturating_sub(pos).div_ceil(1000)
            };
            format!("{}:{:02}", secs / 60, secs % 60)
        } else {
            return;
        };
        let w = self.d.width(&label, Mono, 23) + 30;
        let plaque = R(r.0 + 19, card.timeline_bottom() - 78, w, 45);
        self.d.round(plaque, 16, ink);
        self.d
            .center(plaque.cx(), plaque.cy(), &label, Mono, 23, WHITE)
    }

    pub fn update_movie(&mut self, a: &App) -> Option<R> {
        if !a.can_play_here()
            || a.toast.is_some()
            || a.view().fresh.is_some()
            || a.view().trimmed
            || a.scrub.is_some()
        {
            return None;
        }
        let p = a.player.as_ref()?;
        let card = self.videos.current.clone()?;
        if !card.ready
            || p.view.problem.is_some()
            || p.view.buffering
            || p.view.frame.is_none()
            || card.sound != (p.view.has_audio == Some(true))
        {
            return None;
        }
        // A floating action button draws over some cards. Repaint the whole
        // interface for that case so the movie never covers a control.
        if self.d.hits.iter().any(|(r, a)| {
            matches!(a, A::NewPost | A::NewChat)
                && r.1 - 18 < card.clip.bottom()
                && r.0 - 18 < card.clip.right()
        }) {
            return None;
        }
        self.now = a.now;
        self.d.clip = card.clip;
        self.paint_card(&card, Some(&p.view), None);
        self.d.clip = SCREEN;
        Some(card.clip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn center_wins_unless_a_manually_selected_video_is_still_in_view() {
        let mut c = Cards::default();
        let top = Clip {
            post: "top".into(),
            url: "fixture".into(),
        };
        let center = Clip {
            post: "center".into(),
            url: "fixture".into(),
        };
        let bounds = R(0, 200, 720, 1200);
        let r = R(100, 145, 560, 300);
        let middle = R(100, 640, 560, 320);
        c.consider(&top, r, bounds, false, false);
        c.consider(&center, middle, bounds, false, false);
        assert_eq!(c.take(), Some(center.clone()));
        c.consider(&center, middle, bounds, false, false);
        c.consider(&top, r, bounds, true, true);
        assert_eq!(c.take(), Some(top.clone()));
        c.consider(&top, R(100, -50, 560, 300), bounds, true, true);
        c.consider(&center, R(100, 1270, 560, 320), bounds, false, false);
        assert!(c.take().is_none())
    }

    #[test]
    fn a_video_taller_than_the_viewport_can_still_be_played() {
        let mut c = Cards::default();
        let key = Clip {
            post: "tall".into(),
            url: "fixture".into(),
        };
        c.consider(
            &key,
            R(0, -400, 720, 2500),
            R(0, 200, 720, 1200),
            false,
            false,
        );
        assert_eq!(c.take(), Some(key));
    }
}

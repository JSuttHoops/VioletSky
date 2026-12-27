//! Tap the target that was under the finger at touch down. Vertical movement
//! scrolls, a horizontal swipe on Home changes feeds and an edge swipe goes back.
use crate::{
    app::{Action, App, Page, Sheet},
    draw::Draw,
};
#[derive(Default)]
pub struct Gesture {
    down: Option<(i32, i32, Action)>,
    last_y: i32,
    sampled: u64,
    velocity: f32,
    drag: bool,
    last: u64,
    pub pull: i32,
}
impl Gesture {
    pub fn touching(&self) -> bool {
        self.down.is_some()
    }
    pub fn moving(&self) -> bool {
        self.velocity.abs() > 0.07 && self.down.is_none()
    }
    pub fn tick(&mut self, a: &mut App) {
        if self.moving() {
            let dt = a.now.saturating_sub(self.last).min(55) as f32;
            a.scroll((self.velocity * dt).round() as i32);
            self.velocity *= (-dt / 224.).exp();
            if a.view().y == 0 || a.view().y == a.view().extent || a.settings().reduced {
                self.velocity = 0.
            }
        }
        self.last = a.now
    }
    pub fn touch(
        &mut self,
        a: &mut App,
        d: &Draw,
        kind: u16,
        x: i32,
        y: i32,
        ts: u64,
    ) -> Option<Action> {
        let t = if ts > 0 { ts / 1000 } else { a.now };
        if kind == 1 {
            let stop = self.moving() && self.velocity.abs() > 0.8;
            self.drag = false;
            self.velocity = 0.;
            self.pull = 0;
            self.down = Some((
                x,
                y,
                if stop {
                    Action::None
                } else {
                    d.at(x, y).unwrap_or(Action::None)
                },
            ));
            self.last_y = y;
            self.sampled = t;
            return None;
        }
        let (x0, y0, act) = self.down.as_ref()?;
        if let Action::Theme(crate::app::ThemeAction::Slider(i)) = *act {
            a.slide_color(i, x);
            if kind == 3 {
                self.down = None;
            }
            return None;
        }
        if matches!(act, Action::Video(crate::video::Control::Seek(_))) {
            let value = crate::video::slider(x);
            a.dirty = true;
            a.scrub = Some(value);
            if kind == 3 {
                self.down = None;
                return Some(Action::Video(crate::video::Control::Seek(value)));
            }
            return None;
        }
        let dx = x - *x0;
        let dy = y - *y0;
        // Keep a vertical swipe over the progress line available to the
        // feed. A horizontal drag or a tap on the line seeks in place.
        if let Action::Scrub(left, w) = *act {
            let horizontal =
                a.scrub.is_some() || !self.drag && dx.abs() > 18 && dx.abs() > dy.abs();
            if horizontal || (!self.drag && kind == 3 && dy.abs() <= 18) {
                let value = (((x - left).clamp(0, w) * 1000 + w / 2) / w.max(1)) as u16;
                a.scrub = Some(value);
                a.dirty = true;
                if kind == 3 {
                    self.down = None;
                    return Some(Action::Video(crate::video::Control::Seek(value)));
                }
                return None;
            }
        }
        if dx.abs() > 18 || dy.abs() > 18 {
            self.drag = true
        }
        if self.drag && dy.abs() > dx.abs() && a.gate.is_none() && a.sheet.is_none() {
            let delta = self.last_y - y;
            if a.view().y == 0
                && dy > 0
                && !matches!(
                    a.view().page,
                    Page::Stream(crate::model::Stream::Messages(_))
                )
            {
                self.pull = dy.min(210);
                a.dirty = true
            }
            if delta != 0 {
                let dt = t.saturating_sub(self.sampled).clamp(6, 120) as f32;
                self.velocity = (self.velocity * 0.45 + 0.55 * delta as f32 / dt).clamp(-5., 5.);
                a.scroll(delta);
                self.last_y = y;
                self.sampled = t
            }
        }
        if kind != 3 {
            return None;
        }
        // A refresh can move a card between touch-down and touch-up.
        if !self.drag
            && matches!(act, Action::Play(_) | Action::Expand(_) | Action::Video(_))
            && d.at(*x0, *y0).as_ref() != Some(act)
        {
            self.down = None;
            return None;
        }
        let mut action = act.clone();
        let edge = *x0 < 65;
        let timeline = matches!(act, Action::Scrub(..));
        self.down = None;
        if self.drag {
            action = Action::None;
            if dy.abs() > dx.abs() && dy > 118 && a.sheet.is_some() {
                action = Action::Close
            } else if dx.abs() > 110 && dx.abs() > dy.abs() * 3 / 2 && !timeline {
                if let Some(Sheet::Photo(photos, i)) = &a.sheet {
                    let k = (*i as i32 + if dx > 0 { -1 } else { 1 })
                        .clamp(0, photos.len().saturating_sub(1) as i32);
                    action = Action::sheet(Sheet::Photo(photos.clone(), k as usize))
                } else if a.sheet == Some(Sheet::Drawer) && dx < 0 {
                    action = Action::Close
                } else if a.sheet.is_none()
                    && edge
                    && dx > 0
                    && (a.gate.is_some() || a.tabs[a.tab].len() > 1)
                {
                    action = Action::Back
                } else if a.gate.is_none()
                    && a.sheet.is_none()
                    && a.tab == 0
                    && a.tabs[0].len() == 1
                {
                    if dx > 0 && a.feed_index == 0 {
                        action = Action::Drawer
                    } else if dx > 0 {
                        action = Action::Feed(a.feed_index - 1)
                    } else if a.feed_index + 1 < a.feeds.len() {
                        action = Action::Feed(a.feed_index + 1)
                    }
                }
            } else if self.pull >= 128
                && matches!(a.view().page, Page::Stream(_))
                && a.gate.is_none()
            {
                action = Action::Refresh
            }
            if t.saturating_sub(self.sampled) > 90 || a.settings().reduced {
                self.velocity = 0.
            }
        }
        self.pull = 0;
        a.dirty = true;
        if action == Action::None {
            return None;
        }
        self.velocity = 0.;
        Some(action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::R;
    use crate::video::Control;

    #[test]
    fn feed_scrub_locks_the_first_drag_axis() {
        let mut d = Draw::new();
        d.hit(R(125, 870, 560, 44), Action::Scrub(140, 520));
        let mut a = App::new();
        a.gate = None;
        a.view_mut().extent = 1800;
        let mut g = Gesture::default();
        let mut touch = |kind, x, y, ms: u64| g.touch(&mut a, &d, kind, x, y, ms * 1000);
        assert_eq!(touch(1, 205, 890, 1), None);
        assert_eq!(touch(2, 214, 790, 100), None);
        assert_eq!(touch(3, 480, 811, 200), None);
        assert_eq!(a.view().y, 100);
        assert_eq!(a.scrub, None);
        assert_eq!(g.touch(&mut a, &d, 1, 200, 900, 301_000), None);
        g.touch(&mut a, &d, 2, 309, 900, 350_000);
        assert!(a.scrub.is_some());
        assert_eq!(
            g.touch(&mut a, &d, 3, 400, 700, 401_000),
            Some(Action::Video(Control::Seek(500)))
        );
        assert_eq!(a.view().y, 100);
    }
}

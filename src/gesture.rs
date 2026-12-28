//! Tap the target that was under the finger at touch down. Vertical movement
//! scrolls, a horizontal swipe on Home changes feeds and an edge swipe goes back.
use crate::physics::scroll::{self, Scroller};
use crate::{
    app::{Action, App, Page, Sheet},
    draw::Draw,
};
use std::time::Instant;

#[derive(Default)]
pub struct Gesture {
    down: Option<(i32, i32, Action)>,
    travel: Option<Travel>,
    drag: bool,
    last_y: i32,
    pub pull: i32,
}
struct Travel {
    list: Scroller,
    // Direct messages keep their offset relative to the bottom.
    direction: i32,
    pos: i32,
    owner: (usize, usize, usize, u64),
}
impl Travel {
    fn owner(a: &App) -> (usize, usize, usize, u64) {
        (a.tab, a.tabs[a.tab].len(), a.feed_index, a.generation)
    }
    fn new(a: &App) -> Self {
        let direction = if matches!(
            a.view().page,
            Page::Stream(crate::model::Stream::Messages(_))
        ) {
            -1
        } else {
            1
        };
        let mut list = Scroller::new(1., 0.);
        list.set(a.view().y as f32 / 2.);
        Self {
            list,
            direction,
            pos: a.view().y,
            owner: Self::owner(a),
        }
    }
    fn resize(&mut self, a: &App) {
        self.list.resize(
            (a.keys_top - 256).clamp(220, 1200) as f32 / 2.,
            a.view().extent as f32 / 2.,
        );
    }
    fn apply(&mut self, a: &mut App) {
        let y = (self.list.shown() * 2.).round() as i32;
        let pos = y.clamp(0, a.view().extent);
        if pos != a.view().y {
            a.scroll((pos - a.view().y) * self.direction);
        }
        self.pos = pos;
        let stretch = if a.appearance().reduced || !matches!(a.view().page, Page::Stream(_)) {
            0
        } else {
            y - pos
        };
        if a.stretch != stretch {
            a.stretch = stretch;
            a.dirty = true;
        }
    }
}
impl Gesture {
    pub fn touching(&self) -> bool {
        self.down.is_some()
    }
    pub fn moving(&self) -> bool {
        self.travel.as_ref().is_some_and(|t| t.list.moving())
    }
    pub fn reset(&mut self, a: &mut App) {
        a.dirty |= a.stretch != 0 || self.pull != 0;
        a.stretch = 0;
        *self = Self::default();
    }
    pub fn tick(&mut self, a: &mut App) {
        let Some(travel) = &mut self.travel else {
            return;
        };
        if a.gate.is_some()
            || a.sheet.is_some()
            || travel.owner != Travel::owner(a)
            || travel.pos != a.view().y
            || (a.appearance().reduced && travel.list.moving())
        {
            self.reset(a);
            return;
        }
        if travel.list.moving() {
            travel.resize(a);
            travel.list.step(Instant::now());
            travel.apply(a);
            if crate::physics::ticked() {
                a.feedback = Some("tick");
            }
        }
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
        let now = Instant::now();
        let t = scroll::stamp(ts, now);
        if kind == 1 {
            self.tick(a);
            let stop = self.moving();
            if !stop {
                self.travel = None;
            }
            if a.gate.is_none()
                && a.sheet.is_none()
                && (a.view().extent > 0 || matches!(a.view().page, Page::Stream(_)))
            {
                let travel = self.travel.get_or_insert_with(|| Travel::new(a));
                travel.resize(a);
                travel.list.down((y * travel.direction) as f32 / 2., t, now);
            } else {
                self.travel = None;
            }
            self.drag = false;
            self.last_y = y;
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
        if let Some(travel) = &mut self.travel {
            if self.drag && dy.abs() > dx.abs() && a.gate.is_none() && a.sheet.is_none() {
                travel.resize(a);
                // A stationary lift must not erase the last moving sample.
                if kind != 3 || y != self.last_y {
                    travel.list.moved((y * travel.direction) as f32 / 2., t);
                    self.last_y = y;
                }
                travel.apply(a);
                if travel.direction > 0 && matches!(a.view().page, Page::Stream(_)) {
                    let pull = (-travel.list.offset() * 2.).clamp(0., 210.) as i32;
                    if self.pull < 128 && pull >= 128 {
                        a.feedback = Some("tick");
                    }
                    self.pull = pull;
                    a.dirty = true;
                }
            }
            if kind == 3 {
                travel.list.up(t, now);
                if a.appearance().reduced {
                    self.travel = None;
                    a.stretch = 0;
                }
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
        }
        self.pull = 0;
        a.dirty = true;
        if action == Action::None {
            return None;
        }
        self.reset(a);
        Some(action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::R;
    use crate::video::Control;

    #[test]
    fn scrolling_stops_on_touch_or_reduced_motion_and_never_changes_tabs() {
        let mut a = App::new();
        a.gate = None;
        a.view_mut().extent = 4500;
        let mut d = Draw::new();
        d.hit(R(0, 0, 720, 1600), Action::Drawer);
        for reduced in [false, true] {
            a.user.settings.reduced = reduced;
            let mut g = Gesture::default();
            let start = a.view().y;
            g.touch(&mut a, &d, 1, 300, 1050, 1_000);
            g.touch(&mut a, &d, 2, 300, 910, 41_000);
            g.touch(&mut a, &d, 3, 300, 750, 81_000);
            assert_eq!(a.view().y, start + 280);
            assert_eq!(g.moving(), !reduced);
            if !reduced {
                g.touch(&mut a, &d, 1, 325, 800, 100_000);
                assert!(!g.moving());
                assert_eq!(g.touch(&mut a, &d, 3, 325, 800, 156_000), None);
            }
            assert_eq!(a.tab, 0);
        }
    }
    #[test]
    fn pull_only_refreshes_the_normal_timeline_and_chat_scrolls_in_reverse() {
        let mut a = App::new();
        a.gate = None;
        let d = Draw::new();
        let mut g = Gesture::default();
        g.touch(&mut a, &d, 1, 300, 410, 1_000);
        g.touch(&mut a, &d, 2, 300, 920, 80_000);
        assert!(g.pull >= 128);
        assert_eq!(a.take_feedback(), Some("tick"));
        assert_eq!(
            g.touch(&mut a, &d, 3, 300, 920, 100_000),
            Some(Action::Refresh)
        );
        assert_eq!((a.stretch, a.view().y), (0, 0));
        a.view_mut().page = Page::Stream(crate::model::Stream::Messages("test".into()));
        a.view_mut().extent = 1600;
        g.touch(&mut a, &d, 1, 300, 410, 110_000);
        assert_eq!(g.touch(&mut a, &d, 3, 300, 920, 200_000), None);
        assert_eq!(a.view().y, 490);
    }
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
        assert_eq!(a.view().y, 80);
        assert_eq!(a.scrub, None);
        assert_eq!(g.touch(&mut a, &d, 1, 200, 900, 301_000), None);
        g.touch(&mut a, &d, 2, 309, 900, 350_000);
        assert!(a.scrub.is_some());
        assert_eq!(
            g.touch(&mut a, &d, 3, 400, 700, 401_000),
            Some(Action::Video(Control::Seek(500)))
        );
        assert_eq!(a.view().y, 80);
    }
}

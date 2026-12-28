//! Short interruptible transitions. Keep a single outgoing page only for the
//! duration of the gesture. Secure, camera and player surfaces never enter it.
use super::*;

#[derive(Default, Copy, Clone, PartialEq, Eq)]
pub(super) enum Layer {
    #[default]
    Private,
    Page,
    Drawer,
    Bottom(i32),
}
#[derive(Clone, Copy)]
enum Kind {
    Left,
    Right,
    Drawer(bool),
    Bottom(i32, bool),
}
struct Slide {
    old: Vec<Color>,
    kind: Kind,
    start: u64,
}
#[derive(Default)]
pub(super) struct Motion {
    layer: Layer,
    slide: Option<Slide>,
    owner: u64,
    pulse: bool,
    compact: Option<(f32, f32, u64)>,
    pub shrink: f32,
}
impl Motion {
    pub fn moving(&self) -> bool {
        self.slide.is_some() || self.compact.is_some() || self.pulse
    }
    pub fn reset(&mut self) {
        *self = Self::default()
    }
    pub fn begin(&mut self, a: &mut App, layer: Layer, d: &Draw) {
        let slide = std::mem::take(&mut a.slide);
        if self.owner != a.generation {
            self.reset();
            self.owner = a.generation
        }
        if a.appearance().reduced {
            self.reset();
            self.shrink = if a.field.is_some() || a.challenge {
                1.
            } else {
                0.
            };
            return;
        }
        self.pulse = matches!(a.pulse,Some((A::Tab(_)|A::Row(_,Op::Like|Op::Repost|Op::Save),t)) if a.now<t+220);
        if a.gate == Some(Gate::Welcome) && !a.occupied {
            let goal = if a.field.is_some() || a.challenge {
                1.
            } else {
                0.
            };
            if self.compact.map_or(self.shrink, |(_, to, _)| to) != goal {
                self.compact = Some((self.shrink, goal, a.now))
            }
            if let Some((from, to, start)) = self.compact {
                let t = (a.now.saturating_sub(start) as f32 / 205.).min(1.);
                self.shrink = from + (to - from) * (1. - (1. - t).powi(3));
                if t >= 1. {
                    self.shrink = to;
                    self.compact = None
                }
            }
        } else {
            self.compact = None;
            self.shrink = 0.
        }
        let before = self.layer;
        self.layer = layer;
        use Layer::*;
        let kind = match (before, layer) {
            (Private, _) | (_, Private) => {
                self.slide = None;
                return;
            }
            (Page, Drawer) => Kind::Drawer(true),
            (Drawer, Page) => Kind::Drawer(false),
            (Page, Bottom(y)) => Kind::Bottom(y, true),
            (Bottom(y), Page) if slide == 0 => Kind::Bottom(y, false),
            (_, Page) if slide == 1 => Kind::Left,
            (_, Page) if slide == -1 => Kind::Right,
            _ => {
                if layer != before {
                    self.slide = None
                }
                return;
            }
        };
        // A quick second gesture can take over the existing allocation.
        let mut old = self.slide.take().map(|v| v.old).unwrap_or_default();
        if old.capacity() < d.px.len() {
            old.clear();
            if old.try_reserve_exact(d.px.len()).is_err() {
                return;
            }
        }
        old.clear();
        old.extend_from_slice(&d.px);
        self.slide = Some(Slide {
            old,
            kind,
            start: a.now,
        });
    }
    pub fn paint(&mut self, d: &mut Draw, now: u64) {
        let Some(s) = self.slide.as_ref() else { return };
        let dt = now.saturating_sub(s.start);
        if dt >= 240 {
            self.slide = None;
            return;
        }
        let t = 1. - (1. - dt as f32 / 240.).powi(3);
        let w = W as usize;
        match s.kind {
            Kind::Left | Kind::Right => {
                let incoming = matches!(s.kind, Kind::Left);
                let seam = (W as f32 * if incoming { 1. - t } else { t }).round() as usize;
                for (row, old) in d.px.chunks_exact_mut(w).zip(s.old.chunks_exact(w)) {
                    if incoming {
                        row.copy_within(..w - seam, seam);
                        let x = (w - seam) / 4;
                        row[..seam].copy_from_slice(&old[x..x + seam]);
                    } else {
                        let x = (w - seam) / 4;
                        row.copy_within(x..x + seam, 0);
                        row[seam..].copy_from_slice(&old[..w - seam]);
                    }
                }
                self::edge(d, seam as i32);
            }
            Kind::Drawer(enter) => {
                let width = 581;
                let shown = (width as f32 * if enter { t } else { 1. - t }).round() as usize;
                let left = width - shown;
                for (row, old) in d.px.chunks_exact_mut(w).zip(s.old.chunks_exact(w)) {
                    if enter {
                        row.copy_within(left..width, 0);
                        row[shown..].copy_from_slice(&old[shown..]);
                    } else {
                        row[..shown].copy_from_slice(&old[left..width]);
                    }
                }
                d.fill(
                    R(shown as i32, 0, W - shown as i32, H),
                    alpha(BLACK, (133 * shown / width) as u32),
                );
            }
            Kind::Bottom(top, enter) => {
                let top = top.clamp(0, H - 1);
                let k = if enter { t } else { 1. - t };
                let y = top + ((H - top) as f32 * (1. - k)).round() as i32;
                let offset = (y * W) as usize;
                let source = (top * W) as usize;
                let n = d.px.len() - offset;
                if enter {
                    d.px.copy_within(source..source + n, offset);
                    d.px[..offset].copy_from_slice(&s.old[..offset]);
                } else {
                    d.px[offset..].copy_from_slice(&s.old[source..source + n])
                }
                d.fill(R(0, 0, W, y), alpha(BLACK, (133. * k) as u32));
            }
        }
    }
}
fn edge(d: &mut Draw, seam: i32) {
    for k in 1..=14 {
        d.fill(R(seam - k, 0, 1, H), alpha(BLACK, ((15 - k) * 4) as u32))
    }
}

impl Ui {
    pub fn moving(&self) -> bool {
        self.anim.moving() || self.d.rails.moving()
    }
    pub fn presented(&mut self, started: u64, finished: u64) {
        self.d.rails.presented(started, finished);
    }
    pub fn discard_frames(&mut self) {
        self.anim.reset()
    }
    pub(super) fn begin_transition(&mut self, a: &mut App) {
        use Layer::*;
        let layer = if a.gate.is_some() || a.hidden || a.view().page == crate::app::Page::Camera {
            Private
        } else {
            match &a.sheet {
                None => Page,
                Some(Sheet::Drawer) => Drawer,
                Some(Sheet::Photo(..) | Sheet::Video | Sheet::PasswordHelp) => Private,
                Some(s) => Bottom(panel_top(s, self.menu_entries(a, s).len()).0),
            }
        };
        self.anim.begin(a, layer, &self.d)
    }
}
pub(super) fn panel_top(s: &Sheet, n: usize) -> (i32, i32) {
    let intro = match s {
        Sheet::Message(_) => 105,
        Sheet::ChatAccess => 202,
        Sheet::Image => 133,
        _ => 0,
    };
    let top = if n == 0 {
        624
    } else {
        1380 - n as i32 * 104 - intro
    };
    (top.max(94), intro)
}

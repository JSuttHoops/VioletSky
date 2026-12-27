//! One moving highlight per horizontal control. The layout and touch targets
//! always describe the destination. Only the painted rectangle travels.
use super::{smooth, R};

pub(crate) const GLIDE_MS: u64 = 245;

#[derive(Default)]
pub(crate) struct Rails {
    rows: Vec<Row>,
    now: u64,
    moving: bool,
}
struct Row {
    from: R,
    target: R,
    painted: R,
    at: u64,
    seen: bool,
}

impl Rails {
    pub fn begin(&mut self, now: u64, continuous: bool) {
        self.now = now;
        self.moving = false;
        self.rows.retain(|r| continuous && r.seen);
        for r in &mut self.rows {
            r.seen = false;
        }
    }
    pub fn presented(&mut self, drawn: u64, shown: u64) {
        for r in &mut self.rows {
            if r.at == drawn {
                r.at = shown;
            }
        }
    }
    pub fn moving(&self) -> bool {
        self.moving
    }
    pub fn follow(&mut self, target: R) -> R {
        let Some(row) = self.rows.iter_mut().find(|r| r.target.cy() == target.cy()) else {
            self.rows.push(Row {
                from: target,
                target,
                painted: target,
                at: self.now,
                seen: true,
            });
            return target;
        };
        debug_assert!(!row.seen, "only one highlight per row");
        row.seen = true;
        if row.target != target {
            // A second tap may interrupt an unfinished glide.
            row.from = row.painted;
            row.target = target;
            row.at = self.now;
        }
        let dt = self.now.saturating_sub(row.at);
        if dt >= GLIDE_MS || row.from == target {
            row.painted = target;
        } else {
            self.moving = true;
            let k = smooth(dt as f32 / GLIDE_MS as f32);
            let mix = |a: i32, b: i32| a + ((b - a) as f32 * k).round() as i32;
            row.painted = R::mid(
                mix(row.from.cx(), target.cx()),
                target.cy(),
                mix(row.from.2, target.2),
                target.3,
            );
        }
        row.painted
    }
}

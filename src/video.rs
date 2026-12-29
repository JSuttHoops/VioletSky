//! A single player shared by feed cards and the expanded view. Only one decoded frame reaches the UI.
use crate::{http::Error, image::Photo};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    Arc, Mutex,
};

#[cfg(any(test, all(target_os = "linux", target_arch = "aarch64")))]
mod codec;
#[cfg(all(
    feature = "offline-fixtures",
    target_os = "linux",
    target_arch = "aarch64"
))]
mod fixture;
#[cfg(any(test, all(target_os = "linux", target_arch = "aarch64")))]
mod playlist;
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
mod worker;

const NO_SEEK: u64 = u64::MAX;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    PlayPause,
    Sound,
    Back,
    Forward,
    Seek(u16),
    Retry,
}
#[derive(Default, Clone)]
pub struct Snapshot {
    pub frame: Option<Arc<Photo>>,
    pub problem: Option<Error>,
    pub audio_problem: bool,
    pub has_audio: Option<bool>,
    pub duration: u64,
    pub position: u64,
    pub playing: bool,
    pub muted: bool,
    pub finished: bool,
    pub buffering: bool,
}
struct Shared {
    requested: AtomicU64,
    paused: AtomicBool,
    muted: AtomicBool,
    stop: AtomicBool,
    changed: AtomicBool,
    fields: Mutex<Snapshot>,
}
impl Shared {
    fn update(&self, f: impl FnOnce(&mut Snapshot)) {
        if let Ok(mut view) = self.fields.lock() {
            f(&mut view);
            self.changed.store(true, Relaxed);
        }
    }
    fn request(&self, pos: u64) {
        self.requested.store(pos, Relaxed);
        self.update(|v| {
            v.finished = false;
            v.buffering = true;
            v.position = pos
        });
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clip {
    pub post: String,
    pub url: String,
}
pub struct Player {
    inner: Arc<Shared>,
    pub view: Snapshot,
    pub clip: Clip,
    pub manual: bool,
    pub saver: bool,
}
impl Player {
    pub fn start(clip: Clip, saver: bool) -> Self {
        let view = Snapshot {
            playing: true,
            muted: true,
            buffering: true,
            ..Default::default()
        };
        let inner = Arc::new(Shared {
            requested: AtomicU64::new(NO_SEEK),
            paused: AtomicBool::new(false),
            muted: AtomicBool::new(true),
            stop: AtomicBool::new(false),
            changed: AtomicBool::new(false),
            fields: Mutex::new(view.clone()),
        });
        #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
        if let Err(e) = worker::start(inner.clone(), clip.url.clone(), saver) {
            inner.update(|v| v.problem = Some(e))
        }
        #[cfg(not(all(target_os = "linux", target_arch = "aarch64")))]
        inner.update(|v| v.problem = Some(Error("Use the VioletOS player on ARM64.")));
        Self {
            inner,
            view,
            clip,
            manual: false,
            saver,
        }
    }
    pub fn poll(&mut self) -> bool {
        if self.inner.changed.swap(false, Relaxed) {
            if let Ok(v) = self.inner.fields.lock() {
                self.view = v.clone();
            }
            return true;
        }
        false
    }
    pub fn control(&mut self, c: Control) {
        self.manual = true;
        if c == Control::Retry {
            let clip = self.clip.clone();
            self.inner.stop.store(true, Relaxed);
            *self = Self::start(clip, self.saver);
            self.manual = true;
            return;
        }
        if self.view.problem.is_some() {
            return;
        }
        match c {
            Control::PlayPause => {
                let paused = !self.view.finished && !self.inner.paused.load(Relaxed);
                if self.view.finished {
                    self.inner.request(0)
                }
                self.inner.paused.store(paused, Relaxed);
                self.inner.update(|v| v.playing = !paused)
            }
            Control::Sound if self.view.has_audio == Some(false) => return,
            Control::Sound => {
                let muted = !self.inner.muted.load(Relaxed);
                self.inner.muted.store(muted, Relaxed);
                self.inner.update(|v| {
                    v.muted = muted;
                    v.audio_problem = false
                })
            }
            _ if self.view.duration > 0 => {
                let t = match c {
                    Control::Back => self.view.position.saturating_sub(10_000),
                    Control::Forward => self.view.position.saturating_add(10_000),
                    Control::Seek(k) => self.view.duration * k.min(1000) as u64 / 1000,
                    _ => return,
                };
                self.inner
                    .request(t.min(self.view.duration.saturating_sub(100)));
            }
            _ => (),
        }
        self.poll();
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.inner.stop.store(true, Relaxed);
    }
}
pub fn slider(x: i32) -> u16 {
    (((x - 52).clamp(0, 616) * 1000 + 308) / 616) as u16
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn controls_seek_pause_replay_mute_and_close() {
        let mut p = Player::start(
            Clip {
                url: "fixture".into(),
                post: "id".into(),
            },
            false,
        );
        p.inner.update(|s| {
            s.problem = None;
            s.duration = 24_000;
            s.position = 4200
        });
        p.poll();
        p.control(Control::Back);
        assert_eq!(p.view.position, 0);
        p.control(Control::Forward);
        assert_eq!(p.view.position, 10000);
        p.control(Control::PlayPause);
        assert!(!p.view.playing);
        p.control(Control::Seek(slider(360)));
        assert_eq!(p.view.position, 12000);
        assert!(!p.view.playing);
        p.control(Control::Seek(slider(9000)));
        assert_eq!(p.view.position, 23900);
        p.control(Control::Sound);
        assert!(!p.view.muted);
        p.inner.update(|s| s.finished = true);
        p.poll();
        p.control(Control::PlayPause);
        assert_eq!(p.view.position, 0);
        assert!(p.view.playing);
        let c = p.inner.clone();
        drop(p);
        assert!(c.stop.load(Relaxed));
    }
}

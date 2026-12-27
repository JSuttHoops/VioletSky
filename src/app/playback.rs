//! A candidate enters playback only after layout confirms it is still visible.
//! Exactly one player can own the feed or the expanded video at a time.
use super::*;
use crate::video::{Clip, Control, Player};
const SETTLE_MS: u64 = 330;

impl App {
    pub fn stop_video(&mut self) {
        self.pending_clip = None;
        self.video_dirty = false;
        self.scrub = None;
        if self.player.take().is_some() {
            self.dirty = true
        }
        if self.sheet == Some(Sheet::Video) {
            self.sheet = None
        }
    }
    pub fn can_play_here(&self) -> bool {
        self.gate.is_none()
            && !self.hidden
            && self.field.is_none()
            && self.sheet.is_none()
            && matches!(self.view().page, Page::Stream(_))
    }
    pub(super) fn video_tick(&mut self) {
        if self.hidden
            || self.gate.is_some()
            || (!self.can_play_here() && self.sheet != Some(Sheet::Video))
        {
            self.stop_video();
            return;
        }
        if self
            .pending_clip
            .as_ref()
            .is_some_and(|(_, t)| self.now >= *t)
        {
            self.dirty = true
        }
        if let Some(p) = self.player.as_mut() {
            self.video_dirty |= p.poll()
        }
    }
    pub fn visible_clip(&mut self, chosen: Option<Clip>) {
        if self.sheet == Some(Sheet::Video) {
            return;
        }
        if !self.can_play_here() {
            self.stop_video();
            return;
        }
        let Some(clip) = chosen else {
            self.stop_video();
            return;
        };
        if self.player.as_ref().is_some_and(|p| p.clip == clip) {
            self.pending_clip = None;
            return;
        }
        if self.player.is_some() {
            self.stop_video()
        }
        if self.settings().disable_autoplay || self.autoplay_suspended {
            self.pending_clip = None;
            return;
        }
        match &self.pending_clip {
            Some((prev, deadline)) if *prev == clip => {
                if self.now >= *deadline {
                    self.start_video(clip, false)
                }
            }
            _ => self.pending_clip = Some((clip, self.now + SETTLE_MS)),
        }
    }
    fn start_video(&mut self, clip: Clip, manual: bool) {
        self.stop_video();
        let mut player = Player::start(clip, self.settings().data_saver);
        player.manual = manual;
        self.player = Some(player);
        self.dirty = true;
    }
    pub(super) fn play_clip(&mut self, clip: Clip, expand: bool) {
        if !self.can_play_here() {
            return;
        }
        self.toast = None;
        self.scrub = None;
        self.pending_clip = None;
        if let Some(p) = self.player.as_mut().filter(|p| p.clip == clip) {
            p.manual = true;
            if !expand {
                p.control(if p.view.problem.is_some() {
                    Control::Retry
                } else {
                    Control::PlayPause
                })
            }
        } else {
            self.start_video(clip, true)
        }
        if expand {
            self.sheet = Some(Sheet::Video)
        }
    }
}

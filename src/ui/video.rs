use super::*;
use crate::video::{Control as C, Snapshot};

fn clock(t: u64) -> String {
    format!("{}:{:02}", t / 60_000, t / 1_000 % 60)
}
impl Ui {
    /// Video controls sit on black even with a light theme.
    pub(super) fn video_accent(&self, builtin: Color) -> Color {
        if !self.custom {
            return builtin;
        }
        if crate::theme::contrast(self.p.accent, BLACK) >= 6. {
            self.p.accent
        } else {
            lerp(self.p.accent, WHITE, 0.60)
        }
    }
    pub(super) fn video(&mut self, v: &Snapshot, scrub: Option<u16>) {
        self.d.px.fill(BLACK);
        let bright = self.video_accent(0xffd5c4ff);
        self.d.hit(SCREEN, A::Video(C::PlayPause));
        self.tool("x", 64, 130, 45, WHITE, A::Close);
        if let Some(error) = v.problem {
            self.icon("triangle-alert", 360, 625, 73, bright);
            self.center_fit(360, 741, error.0, Strong, 31, 646, WHITE);
            self.button(R(215, 830, 290, 90), "Try again", true, A::Video(C::Retry));
            return;
        }
        if v.has_audio == Some(false) {
            self.d.center(360, 130, "No audio", Sans, 27, 0xffbcbcc9)
        } else {
            self.tool(
                if v.muted { "volume-x" } else { "volume-2" },
                653,
                131,
                46,
                WHITE,
                A::Video(C::Sound),
            );
            if v.audio_problem {
                self.center_fit(352, 130, "Audio unavailable", Strong, 26, 445, WHITE)
            } else if v.muted {
                self.d.center(360, 130, "Muted", Sans, 27, 0xffbcbcc9)
            }
        }
        if let Some(im) = &v.frame {
            self.d.photo(im, R(0, 202, 720, 1045).fit(im), 0)
        }
        if v.buffering {
            self.d.circle(360, 733, 54, 0xbd16141f);
            self.loading(360, 733)
        }
        let pos = if let Some(k) = scrub {
            v.duration * k as u64 / 1000
        } else {
            v.position
        };
        let bar = 1307;
        let length = (pos * 616 / v.duration.max(1)).min(616) as i32;
        self.d.round(R(52, bar, 616, 8), 4, 0xff44434f);
        if length > 0 {
            self.d.round(R(52, bar, length, 8), 4, bright)
        }
        self.d.circle(
            52 + length,
            bar + 4,
            if scrub.is_some() { 20 } else { 12 },
            bright,
        );
        self.d.hit(R(20, bar - 48, 680, 98), A::Video(C::Seek(0)));
        self.d.label(48, 1376, &clock(pos), Mono, 24, 0xffdfdfed);
        let end = clock(v.duration);
        let w = self.d.width(&end, Mono, 24);
        self.d.label(672 - w, 1376, &end, Mono, 24, 0xffdfdfed);
        let y = 1454;
        self.d.circle(360, y, 59, self.video_accent(0xffb499ff));
        self.tool(
            if v.finished {
                "rotate-ccw"
            } else if v.playing {
                "pause"
            } else {
                "play"
            },
            360,
            y,
            48,
            if self.custom { BLACK } else { 0xff1c1133 },
            A::Video(C::PlayPause),
        );
        for (x, forward) in [(170, false), (550, true)] {
            self.icon(
                if forward { "arrow-right" } else { "arrow-left" },
                x,
                y - 16,
                37,
                WHITE,
            );
            self.d.center(x, y + 25, "10 s", Strong, 23, WHITE);
            self.d.hit(
                R::mid(x, y, 136, 116),
                A::Video(if forward { C::Forward } else { C::Back }),
            )
        }
    }
}

use super::*;
impl Ui {
    /// A pair of rounded dotted wings. The same mark contracts into the feed header.
    pub(super) fn wings(&mut self, cx: i32, cy: i32, size: i32, phase: f32) {
        let tone = if self.custom {
            (self.p.accent, lerp(self.p.accent, self.p.fg, 0.38))
        } else if self.p.is_light() {
            (0xff6c45ce, 0xff947bf3)
        } else {
            (0xff8c68ff, 0xffecdfff)
        };
        self.wing_mark(cx, cy, size, phase, tone);
    }
    pub(super) fn wing_mark(
        &mut self,
        cx: i32,
        cy: i32,
        size: i32,
        phase: f32,
        tone: (Color, Color),
    ) {
        let rows = [
            "11       ",
            "2221     ",
            "233321   ",
            "2333332  ",
            "23333332 ",
            "133333332",
            " 23333333",
            " 12333333",
            "     2333",
            "  1233333",
            " 23333332",
            " 2333332 ",
            "  23332  ",
            "   121   ",
        ];
        let unit = size as f32 / 18.;
        for (j, row) in rows.iter().enumerate() {
            for (i, b) in row.bytes().enumerate() {
                if b == b' ' {
                    continue;
                }
                let rad = match b {
                    b'1' => 0.23,
                    b'2' => 0.37,
                    _ => 0.45,
                };
                let shine = ((i as f32 * 0.4 + j as f32 * 0.27) - phase).sin();
                let k = if size < 90 { 1.0 } else { 0.95 + shine * 0.05 };
                for side in [-1., 1.] {
                    let shift = if self.reduce {
                        0.
                    } else {
                        (phase * 0.72).sin() * 0.035
                    };
                    let x = side * (8.62 - i as f32) * unit * (1. + shift);
                    let y = (j as f32 - 6.42) * unit - (x.abs() * shift);
                    let (a, b) = tone;
                    let color = lerp(
                        a,
                        b,
                        (13. - j as f32) * 0.046 + side * 0.08 + shine * 0.09 + 0.14,
                    );
                    self.d.circle(
                        cx + x.round() as i32,
                        cy + y.round() as i32,
                        (unit * rad * k).round().max(1.) as i32,
                        color,
                    )
                }
            }
        }
    }
    fn night(&mut self, a: &App) {
        let t = if self.reduce {
            0.
        } else {
            self.now as f32 / 1050.
        };
        let glow = if self.custom {
            self.p.tint
        } else if self.p.is_light() {
            0xffe3d9ff
        } else {
            0xff312457
        };
        let k = self.anim.shrink;
        let lerp_px = |large: i32, small: i32| large + ((small - large) as f32 * k).round() as i32;
        let bottom = lerp_px(688, 356);
        let center = lerp_px(314, 166);
        self.d.grad(
            R(0, 0, 720, bottom),
            0,
            lerp(self.p.bg, glow, 0.46),
            self.p.bg,
        );
        if k < 1. {
            self.d.shade(R(0, 72, 720, 528), 0, |x, y| {
                let u = ((x - 360).pow(2) + (y - center).pow(2)) as f32 / 95000.;
                alpha(glow, (180. * (1. - k) * (1. - u).max(0.).powi(2)) as u32)
            });
            for i in 1u32..81 {
                let z = i.wrapping_mul(0x9e3779b9);
                let x = (z % 700) as i32 + 10;
                let y = 94 + (z.rotate_left(13) % 439) as i32;
                if (x - 360).abs() < 166 && y > 180 {
                    continue;
                }
                let flicker = 0.5 + 0.5 * (i as f32 + t * 1.8).sin();
                let c = lerp(self.p.bg, self.p.accent, (0.14 + 0.46 * flicker) * (1. - k));
                self.d.circle(x, y, 1 + (z % 3) as i32, c)
            }
            for (x, y, r) in [
                (139, 234, 11i32),
                (544, 442, 8),
                (456, 148, 6),
                (594, 298, 5),
                (108, 391, 6),
            ] {
                let c = lerp(self.p.bg, self.p.fg, 0.72 * (1. - k));
                for h in -r..=r {
                    let w = (((1. - h.abs() as f32 / r as f32).powi(4) * r as f32) as i32).max(1);
                    self.d.fill(R(x - w, y + h, 2 * w, 1), c)
                }
            }
        }
        let rise = if self.reduce {
            0
        } else {
            (14. * (1. - smooth((a.now.saturating_sub(a.changed)) as f32 / 360.))) as i32
        };
        self.wings(360, center + rise, lerp_px(260, 112), t);
        self.d.center(
            360,
            lerp_px(522, 274),
            "VioletSky",
            Strong,
            lerp_px(69, 46),
            self.p.fg,
        );
        if k < 1. {
            self.d.center(
                360,
                lerp_px(607, 323),
                "Sign in to Bluesky",
                Sans,
                31,
                lerp(self.p.dim, self.p.bg, k),
            )
        }
    }
    fn sign_in(&mut self, a: &App) {
        let p = self.p;
        self.night(a);
        #[cfg(feature = "offline-fixtures")]
        self.d.center(
            360,
            1480,
            "Offline test • sky.example • use a fake password",
            Sans,
            24,
            p.dim,
        );
        self.d.hit(SCREEN, A::HideKeys);
        if !a.others.is_empty() && !a.occupied {
            self.tool("x", 64, 130, 44, p.fg, A::Back)
        }
        if a.occupied {
            self.loading(360, 899);
            return;
        }
        if a.challenge {
            self.tool("arrow-left", 63, 125, 42, p.fg, A::CancelFactor);
            self.d
                .center(360, 428, "Check your email", Strong, 48, p.fg);
            self.d
                .center(360, 511, "Enter the code Bluesky sent for", Sans, 29, p.dim);
            self.center_fit(360, 555, &a.handle, Strong, 29, 624, p.fg);
            self.input(a, Field::Factor, 644, "Verification code");
            if let Some(e) = a.error {
                self.center_fit(360, 801, e.0, Strong, 25, 650, p.alert)
            }
            self.button(R(42, 866, 636, 104), "Verify and sign in", true, A::Submit);
            return;
        }
        let top = 702 - (self.anim.shrink * 358.).round() as i32;
        self.input(a, Field::Handle, top, "Handle or email");
        self.input(a, Field::Password, top + 114, "Bluesky password");
        let y = top + 254;
        self.d
            .label(54, y + 18, "Direct messages", Strong, 31, p.fg);
        self.toggle(614, y + 18, a.chat);
        self.d.hit(R(42, y - 24, 636, 83), A::ToggleChat);
        self.d.label(
            54,
            y + 86,
            if a.chat {
                "Read and send messages in VioletSky."
            } else {
                "Your messages stay on Bluesky."
            },
            Sans,
            26,
            p.dim,
        );
        self.d.label(
            54,
            y + 124,
            if a.chat {
                "You can turn this off in Accounts."
            } else {
                "Turn this on to use your inbox here."
            },
            Sans,
            26,
            p.dim,
        );
        let y = y + 172;
        if let Some(e) = a.error {
            self.center_fit(360, y + 21, e.0, Strong, 25, 650, p.alert)
        }
        self.button(R(42, y + 67, 636, 104), "Sign in", true, A::Submit);
        self.d
            .center(360, y + 242, "Other ways to sign in", Strong, 29, p.accent);
        self.d
            .hit(R(72, y + 194, 576, 98), A::sheet(Sheet::PasswordHelp));
        #[cfg(feature = "emulator-tests")]
        if a.field.is_none() && a.others.is_empty() {
            self.d
                .center(360, 1526, "Test public feeds", Sans, 22, p.muted);
            self.d.hit(R(140, 1490, 440, 80), A::Preview)
        }
    }
    pub(super) fn login(&mut self, a: &App, gate: Gate) {
        let p = self.p;
        if gate == Gate::Loading {
            self.wings(360, 697, 178, 0.);
            self.loading(360, 880);
            return;
        }
        match gate {
            Gate::Welcome => {
                self.sign_in(a);
                return;
            }
            Gate::Remember | Gate::Unlock => {
                let remember = gate == Gate::Remember;
                if gate != Gate::Unlock && !a.occupied {
                    self.tool("arrow-left", 62, 125, 44, p.fg, A::Back)
                }
                self.wings(360, 145, 82, 0.);
                let (title, first, second) = match gate {
                    Gate::Remember => (
                        "Stay signed in",
                        "This install can’t use the device vault.",
                        "Set a local passphrase to save your session.",
                    ),
                    _ => (
                        "Welcome back",
                        "Your Bluesky session is saved on this phone.",
                        "Enter your local passphrase to unlock it.",
                    ),
                };
                self.d.label(44, 280, title, Strong, 54, p.fg);
                self.fit(44, 360, first, Sans, 28, 636, p.dim);
                self.fit(44, 402, second, Sans, 28, 636, p.dim);
                self.input(
                    a,
                    Field::Local,
                    472,
                    if remember {
                        "At least 10 characters"
                    } else {
                        "Local passphrase"
                    },
                );
                if gate != Gate::Unlock {
                    self.input(a, Field::Confirm, 590, "Confirm passphrase");
                }
                if a.occupied {
                    self.loading(360, 819)
                } else {
                    self.button(
                        R(42, 774, 636, 98),
                        if remember { "Save sign-in" } else { "Unlock" },
                        true,
                        A::Submit,
                    );
                    if remember {
                        self.d
                            .center(360, 935, "Only until I close the app", Strong, 27, p.accent);
                        self.d.hit(R(72, 890, 576, 83), A::Later)
                    } else {
                        self.d.center(
                            360,
                            940,
                            "Forgot your local passphrase?",
                            Strong,
                            27,
                            p.accent,
                        );
                        self.d.hit(R(60, 890, 600, 96), A::Recover)
                    }
                }
            }
            Gate::Waiting => {
                self.tool("x", 62, 125, 44, p.fg, A::Back);
                if let Some(b) = &a.browser {
                    self.d.circle(360, 380, 105, p.tint);
                    self.icon(
                        if b.computer { "laptop" } else { "globe" },
                        360,
                        380,
                        103,
                        p.accent,
                    );
                    self.d
                        .center(360, 603, "Open your browser", Strong, 54, p.fg);
                    if b.computer {
                        self.d.center(
                            360,
                            696,
                            "On the computer running this emulator,",
                            Sans,
                            29,
                            p.dim,
                        );
                        self.d
                            .center(360, 742, "run the browser helper.", Sans, 29, p.dim);
                        self.d.round(R(55, 824, 610, 98), 22, p.surface);
                        self.d
                            .center(360, 873, "python tools/sign_in.py", Mono, 29, p.fg);
                    } else {
                        self.d.center(
                            360,
                            698,
                            "Open this address on the same phone.",
                            Sans,
                            29,
                            p.dim,
                        );
                        self.d.round(R(55, 775, 610, 102), 22, p.surface);
                        self.d.center(
                            360,
                            826,
                            &format!("http://127.0.0.1:{}", b.port),
                            Mono,
                            30,
                            p.fg,
                        );
                    }
                    self.d.center(
                        360,
                        1010,
                        "Sign in at bsky.social, then return here.",
                        Sans,
                        29,
                        p.fg,
                    );
                    self.d.center(
                        360,
                        1070,
                        "Bluesky may call this a development client.",
                        Sans,
                        26,
                        p.dim,
                    );
                    let s = b.expires.saturating_sub(self.now) / 1000;
                    self.d.center(
                        360,
                        1220,
                        &format!("{}:{:02} remaining", s / 60, s % 60),
                        Strong,
                        28,
                        p.accent,
                    );
                } else {
                    self.wings(360, 600, 208, self.now as f32 / 1050.);
                    self.d
                        .center(360, 816, "Connecting to Bluesky", Strong, 40, p.fg);
                    self.loading(360, 925);
                }
                self.button(R(75, 1386, 570, 98), "Cancel", false, A::Back);
            }
            Gate::Failed => {
                self.icon("lock-keyhole", 360, 464, 90, p.accent);
                self.d
                    .center(360, 623, "Couldn’t open VioletSky", Strong, 43, p.fg);
                self.d.center(
                    360,
                    696,
                    "Check the device lock or app update.",
                    Sans,
                    29,
                    p.dim,
                );
                self.button(R(60, 1120, 600, 96), "Try again", true, A::Submit);
                self.button(
                    R(60, 1250, 600, 96),
                    "Reset local sign-ins…",
                    false,
                    A::Recover,
                )
            }
            Gate::Recover => {
                self.tool("arrow-left", 62, 125, 44, p.fg, A::Back);
                self.icon("lock-keyhole", 360, 378, 88, p.accent);
                self.d
                    .center(360, 546, "Reset local sign-ins?", Strong, 46, p.fg);
                self.lines(61,633,598,"This removes every saved sign-in, timeline and draft from VioletSky on this phone. You can’t undo it.",31,p.fg,6);
                self.lines(61,906,598,"Your Bluesky account and posts stay online. Review active sessions in Bluesky.",28,p.dim,5);
                self.button(R(60, 1140, 600, 96), "Keep my data", true, A::Back);
                self.d
                    .center(360, 1305, "Erase local data", Strong, 29, p.alert);
                self.d.hit(R(60, 1255, 600, 100), A::Forget)
            }
            Gate::Loading => {}
        }
        if let Some(e) = a.error {
            let y = if matches!(gate, Gate::Remember | Gate::Unlock) {
                731
            } else {
                982
            };
            self.center_fit(360, y, e.0, Strong, 25, 670, p.alert)
        }
    }
}

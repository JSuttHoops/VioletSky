//! Keep the same Faceplate scroll physics and rebound hook as v0.1.1.
//! The vendored scroller comes from VioletOS 99c37e251984cb8493636fa93b1cf7a61e081bf2
//! (MIT, A-LIST). Its rebound hook respects VioletSky's mute switch.
#![allow(dead_code)]
#[rustfmt::skip]
#[allow(clippy::all)]
pub mod scroll;

#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
use violet::faceplate::{tokens, window, SCALE};
#[cfg(not(all(target_os = "linux", target_arch = "aarch64")))]
mod tokens {
    // Mirror only the gesture constants needed in host tests.
    pub mod gesture {
        pub const RUBBER_BAND: f32 = 0.55;
        pub const DECELERATION: f32 = 0.998;
        pub const SLOP: f32 = 10.;
        pub const SCROLL_TOUCH_DELAY: u32 = 150;
    }
    pub mod duration {
        pub const FLASH: u32 = 80;
    }
}
#[cfg(not(all(target_os = "linux", target_arch = "aarch64")))]
const SCALE: f32 = 2.;
#[cfg(not(all(target_os = "linux", target_arch = "aarch64")))]
mod window {
    pub fn amount(scroll: f32) -> f32 {
        (scroll / 24.).clamp(0., 1.)
    }
}

// The SDK calls this only on a rebound. Let the app dispatch the tick alongside
// other touch feedback, after checking the foreground account's preferences.
mod feel {
    use std::cell::Cell;
    thread_local! {static TICKS: Cell<usize> = const { Cell::new(0) };}
    pub fn haptic(_: &str) {
        TICKS.with(|n| n.set(n.get() + 1));
    }
    pub fn ticked() -> bool {
        TICKS.with(|n| n.replace(0) > 0)
    }
    #[cfg(test)]
    pub fn record(_: bool) {
        ticked();
    }
    #[cfg(test)]
    pub fn take() -> Vec<&'static str> {
        vec!["tick"; TICKS.with(|n| n.replace(0))]
    }
}
pub use feel::ticked;

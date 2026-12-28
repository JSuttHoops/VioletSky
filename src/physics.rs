//! Compile the pinned Faceplate scroller on both the phone and the host.
//! Import its source so the rebound hook also respects VioletSky's mute switch.
//! This keeps the phone's exact equations and the SDK's own motion tests.
#![allow(dead_code)]
#[rustfmt::skip]
#[allow(clippy::all)]
#[path="../build/sdk/apps/lib/violet/src/faceplate/scroll.rs"]
pub mod scroll;

#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
use violet::faceplate::{tokens, window, SCALE};
#[cfg(not(all(target_os="linux",target_arch="aarch64")))]
#[rustfmt::skip]
#[allow(clippy::all)]
#[path="../build/sdk/apps/lib/violet/src/faceplate/tokens.rs"]
mod tokens;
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

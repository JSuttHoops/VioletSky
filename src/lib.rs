//! Portable Bluesky client and native VioletOS interface.
// Store v1 rejects a manifest [features] table. The local test manifest
// declares both preview features and checks their spelling in debug builds.
#![cfg_attr(not(debug_assertions), allow(unexpected_cfgs))]
pub mod api;
pub mod app;
pub mod auth;
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
mod camera;
pub mod compose;
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
pub mod device;
pub mod draw;
pub mod engine;
#[cfg(any(test, feature = "offline-fixtures"))]
pub mod fixtures;
pub mod gesture;
pub mod http;
pub mod image;
pub mod links;
pub mod model;
pub mod moderation;
mod physics;
pub mod store;
pub mod theme;
pub mod ui;
pub mod video;

pub fn epoch() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

pub fn timestamp() -> String {
    chrono::DateTime::from(std::time::SystemTime::now())
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

//! Shared logic and UI for the TrguiNG egui port.
//!
//! `trguing_native` embeds this crate in an eframe window; `trguing_web`
//! compiles it to WASM for serving via `TRANSMISSION_WEB_HOME`.

pub mod app;
pub mod config;
pub mod tabs;
pub mod fields;
pub mod filters;
pub mod format;
pub mod rpc;
pub mod session;
pub mod torrent;
pub mod transport;
pub mod ui;

pub use app::AppData;
pub use rpc::{Connection, PollEvent, PollRequest};
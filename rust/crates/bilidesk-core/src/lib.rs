//! Platform-independent core of BiliDesk (Rust refactor of ABING1111/BiliDesk).
//!
//! Modules mirror the pure-logic slices of the C# codebase so they can be shared by
//! every desktop shell (Windows WPF, macOS AppKit/SwiftUI, Linux GTK/Qt) through the
//! `bilidesk-ffi` C ABI or directly as a Rust library.

pub mod api;
pub mod danmaku;
pub mod download;
pub mod error;
pub mod filename;
pub mod quality;
pub mod range;
pub mod sponsorblock;
pub mod subtitle;
pub mod url;
pub mod wbi;

pub use error::{Error, Result};

/// Version of the upstream BiliDesk release this core is behaviour-compatible with.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

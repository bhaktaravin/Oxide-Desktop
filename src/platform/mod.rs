//! Everything that differs between the desktop app and the browser demo.
//!
//! On the desktop this is the real file system and real system stats. Browsers
//! allow neither, so the demo gets files kept in memory and simulated stats.

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use native::*;

// Also built for tests, so the demo's file system is covered by `cargo test`.
#[cfg(any(target_arch = "wasm32", test))]
pub mod web;
#[cfg(target_arch = "wasm32")]
pub use web::*;

/// True in the browser demo.
pub const DEMO: bool = cfg!(target_arch = "wasm32");

//! Rules and storage for the Perch launcher. No UI and no direct operating-system calls.

pub mod bookmarks;
pub mod catalog;
pub mod clipboard;
pub mod db;
pub mod engine;
pub mod error;
pub mod files;
pub mod history;
pub mod input;
pub mod knowledge;
pub mod model;
pub mod settings;
pub mod snippets;
pub mod template;
pub mod text;
pub mod workflow;

pub use engine::Engine;
pub use error::{Error, Result};

/// Seconds since the Unix epoch.
#[must_use]
pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

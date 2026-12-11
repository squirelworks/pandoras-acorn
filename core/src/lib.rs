//! Acorn core: everything the app knows about a course comes from the disc.
//!
//! The crate has no list of languages and no per-language code. A disc is a
//! directory-form `.acornbundle` (see the public pandoras-acorn schemas,
//! vendored under `schemas/`). Hosts (web build, desktop shell, Android
//! wrapper) hand the core the disc's files; the core verifies hashes and
//! schemas, then answers questions about names, notices, lessons and
//! progress. All values crossing to a host are JSON.

pub mod api;
pub mod bundle;
pub mod check;
pub mod course;
pub mod credits;
pub mod db;
pub mod engine;
pub mod exercise;
pub mod extras;
pub mod flow;
pub mod fsrs;
pub mod locale;
pub mod progress;
pub mod ruby;
pub mod schema;
pub mod settings;
pub mod speech;
pub mod srs;
pub mod stats;
pub mod translit;
pub mod update;

#[cfg(feature = "wasm")]
pub mod wasm;

pub use bundle::{verify, Disc, FileSet, Notice, Report};

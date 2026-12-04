//! Shared helpers for command implementations.
//!
//! This is not a command family: it collects the pieces several subcommands
//! need — clap argument builders, path helpers, the path-to-stream
//! translation, and the `mat from-vector` parallel pipeline — so that command
//! modules can share them without reaching into each other.

pub mod args;
pub mod err;
pub mod io;
pub mod matrix;
pub mod par;
mod paths;

pub use paths::absolute_path;

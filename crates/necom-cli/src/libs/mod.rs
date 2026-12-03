//! Shared helpers for command implementations.
//!
//! This is not a command family: it collects the pieces several subcommands
//! need — clap argument builders, the `pl condense` working-directory context,
//! path helpers, the path-to-stream translation, and the `mat from-vector`
//! parallel pipeline — so that command modules can share them without reaching
//! into each other.

pub mod args;
mod ctx;
pub mod err;
pub mod io;
pub mod par;
mod paths;

pub use ctx::PipelineCtx;
pub use paths::{absolute_path, path_to_str};

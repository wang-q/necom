//! Conversion from the CLI's `anyhow` errors to the library's typed error.
//!
//! Commands build their errors with `anyhow` (context chains, `bail!`), but a
//! few library entry points take a callback whose `Result` must be the
//! library's own — the callback cannot borrow the CLI's error type. This module
//! is the one place that crosses that boundary.

use necom::Error;

/// Converts a CLI error into [`necom::Error`].
///
/// Every call site validates command-line options, so the message is reported
/// as [`Error::InvalidParameter`]. `{:#}` keeps any context chain the caller
/// attached.
pub fn to_necom(err: anyhow::Error) -> Error {
    Error::InvalidParameter(format!("{err:#}"))
}

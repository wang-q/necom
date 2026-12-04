//! The crate's error type and [`Result`] alias.

use std::fmt;
use std::fs::File;
use std::path::{Path, PathBuf};

use crate::phylo::{NodeId, TreeError};

/// Errors returned by the fallible entry points of this crate.
///
/// The enum is `#[non_exhaustive]`: new variants may be added without a
/// breaking release, so downstream matches need a `_` arm.
///
/// `Display` of every variant is the complete report — a wrapped
/// [`TreeError`], an [`std::io::Error`], or an inner [`Error`] is already part
/// of the text. That is also why `std::error::Error::source` is left at its
/// default (`None`): a chain printer such as `anyhow`'s `Debug` would print the
/// same message twice. Reach the cause by matching the variant
/// ([`Error::Parse`] holds the [`TreeError`], [`Error::Io`] and
/// [`Error::Context`] hold their own fields).
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// A [`NodeId`] does not name a live node in the tree it was used with.
    NodeNotFound {
        /// The offending id.
        id: NodeId,
    },
    /// The tree has no root.
    NoRoot,
    /// An operation would break the tree's structural invariants.
    ///
    /// Covers cycles, reparenting a node that already has a parent, ids from a
    /// different tree, and the internal bookkeeping of an algorithm disagreeing
    /// with the data it was given (a distance table missing a live pair, a
    /// subtree whose statistics were never computed).
    TreeInvariant(String),
    /// A name occurs more than once where uniqueness is required.
    DuplicateName {
        /// What must be unique, e.g. `sample` or `leaf name`.
        kind: &'static str,
        /// The repeated name.
        name: String,
    },
    /// Two containers of different sizes were combined.
    DimensionMismatch {
        /// Size the operation needed.
        expected: usize,
        /// Size it was given.
        actual: usize,
    },
    /// A parameter is outside its accepted range or combination.
    InvalidParameter(String),
    /// A string did not name a known variant of an enum.
    UnknownVariant {
        /// What was being parsed, e.g. `matrix format`.
        ///
        /// Name it after the thing the user typed — a CLI argument
        /// (`linkage method`, `matrix format`) or the format being read
        /// (`clustering output format`) — so `unknown <kind>: <value>` reads
        /// like the flag that was wrong. New `FromStr` impls follow the same
        /// wording instead of inventing their own.
        kind: &'static str,
        /// The rejected string.
        value: String,
    },
    /// A record read from a file or reader did not have the expected shape.
    ///
    /// Distinct from [`Error::InvalidParameter`]: this reports bad *data*,
    /// while that reports a bad argument supplied by the caller.
    Malformed {
        /// What was being read, e.g. `pairwise relation line`.
        kind: &'static str,
        /// Why the record was rejected.
        message: String,
    },
    /// A Newick document could not be parsed.
    Parse(TreeError),
    /// Two inputs that must agree do not.
    ///
    /// Covers partitions labelling different sample sets, or partitions with no
    /// shared sample. `Display` prints the payload as written: these reports are
    /// already full sentences naming the offending samples.
    InputMismatch(String),
    /// A higher-level operation failed.
    ///
    /// `message` names what was being attempted, so a report reads
    /// `group g1: sample sets differ`. Built with [`Error::context`].
    Context {
        /// What was being done.
        message: String,
        /// The failure underneath.
        source: Box<Error>,
    },
    /// An I/O operation failed.
    Io {
        /// The file involved, when the caller knows it.
        path: Option<PathBuf>,
        /// The underlying failure.
        source: std::io::Error,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NodeNotFound { id } => write!(f, "node {id} not found"),
            Error::NoRoot => write!(f, "tree has no root"),
            Error::TreeInvariant(msg) => write!(f, "{msg}"),
            Error::DuplicateName { kind, name } => {
                write!(f, "duplicate {kind}: {name}")
            }
            Error::DimensionMismatch { expected, actual } => {
                write!(f, "length mismatch: expected {expected}, got {actual}")
            }
            Error::InvalidParameter(msg) => write!(f, "invalid parameter: {msg}"),
            Error::UnknownVariant { kind, value } => {
                write!(f, "unknown {kind}: {value}")
            }
            Error::Malformed { kind, message } => {
                write!(f, "malformed {kind}: {message}")
            }
            Error::Parse(err) => write!(f, "{err}"),
            Error::InputMismatch(msg) => write!(f, "{msg}"),
            Error::Context { message, source } => write!(f, "{message}: {source}"),
            Error::Io {
                path: Some(path),
                source,
            } => write!(f, "{}: {source}", path.display()),
            Error::Io { path: None, source } => write!(f, "{source}"),
        }
    }
}

impl std::error::Error for Error {}

impl Error {
    /// Wraps this error with a description of the operation that failed.
    pub fn context(self, message: impl Into<String>) -> Self {
        Error::Context {
            message: message.into(),
            source: Box::new(self),
        }
    }
}

impl From<TreeError> for Error {
    fn from(err: TreeError) -> Self {
        Error::Parse(err)
    }
}

impl From<std::io::Error> for Error {
    fn from(source: std::io::Error) -> Self {
        Error::Io { path: None, source }
    }
}

/// Opens `path` for reading, attaching it to a failed open.
///
/// `?` on a bare `File::open` goes through `From<std::io::Error>`, which cannot
/// know the path and reports only the OS message; every `from_file`-style
/// entry point should call this instead so the report names the file.
///
/// # Errors
///
/// Returns [`Error::Io`] with `path` set to `path`.
pub(crate) fn open(path: &Path) -> Result<File> {
    File::open(path).map_err(|source| Error::Io {
        path: Some(path.to_path_buf()),
        source,
    })
}

/// Result alias used by every fallible entry point of this crate.
pub type Result<T> = std::result::Result<T, Error>;

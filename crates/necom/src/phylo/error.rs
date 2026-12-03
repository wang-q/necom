use std::fmt;

/// Tree-level error type.
///
/// Returned by the Newick entry points ([`Tree::from_newick`],
/// [`Tree::from_newick_multi`], and [`crate::phylo::parser::parse_newick`]) and
/// reachable from [`Tree::from_file`]'s `anyhow::Error` through
/// `downcast_ref::<TreeError>()`.
///
/// The enum is `#[non_exhaustive]`: new variants may be added without a
/// breaking release, so downstream matches need a `_` arm.
///
/// [`Tree::from_newick`]: crate::phylo::tree::Tree::from_newick
/// [`Tree::from_newick_multi`]: crate::phylo::tree::Tree::from_newick_multi
/// [`Tree::from_file`]: crate::phylo::tree::from_file
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum TreeError {
    /// Error during parsing (e.g., syntax error)
    ParseError {
        /// A human-readable message explaining the error
        message: String,
        /// The line number (1-based)
        line: usize,
        /// The column number (1-based)
        column: usize,
        /// The snippet of input where the error occurred
        snippet: String,
    },
    /// Logical error (e.g., cycle detected, invalid operation)
    LogicError(String),
}

impl fmt::Display for TreeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TreeError::ParseError {
                message,
                line,
                column,
                snippet,
            } => {
                // A location of 0 means the error is not tied to a position in
                // the input (e.g. an empty file), so there is no line/column
                // header to print.
                if *line == 0 {
                    write!(f, "{}", message)?;
                    if !snippet.is_empty() {
                        write!(f, "\nSnippet: \"{}\"", snippet)?;
                    }
                    return Ok(());
                }
                write!(
                    f,
                    "Parse error at line {}, column {}:\n{}\nSnippet: \"{}\"",
                    line, column, message, snippet
                )
            }
            TreeError::LogicError(msg) => write!(f, "Tree logic error: {}", msg),
        }
    }
}

impl std::error::Error for TreeError {}

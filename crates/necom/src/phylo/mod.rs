//! Phylogenetic tree library: Newick parsing, manipulation, comparison, and I/O.
//!
//! [`Tree`] is reachable both as `phylo::Tree` and as `phylo::tree::Tree`; the
//! re-exported `phylo::Tree` is the canonical path, and the `tree` submodule is
//! kept public for the operations that hang off it.

/// Tree comparison algorithms.
pub mod cmp;
/// Error types for tree operations.
pub mod error;
/// Node representation and ID type.
pub mod node;
/// Newick parser and label utilities.
pub mod parser;
/// Taxonomy table parsing helpers.
pub mod taxonomy;
/// Tree structure, traversal, and algorithms.
pub mod tree;

mod split;

/// Float formatter used by visualization output.
pub use cmp::format_float;
/// Tree comparison trait (RF, WRF, KF distances and splits).
pub use cmp::TreeComparison;
/// Tree-level error type.
pub use error::TreeError;
/// Node type and its lightweight ID.
pub use node::{Node, NodeId};
/// Newick label sanitizer.
pub use parser::newick_safe;
/// One side of a bipartition, keyed by leaf index.
pub use split::Split;
/// Taxonomy table parser and type.
pub use taxonomy::{read_taxonomy, read_taxonomy_from_path, TaxonomyTable};
/// Arena-based phylogenetic tree.
pub use tree::Tree;

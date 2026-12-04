//! Phylogenetic tree library: Newick parsing, manipulation, comparison, and I/O.
//!
//! [`Tree`] is reachable both as `phylo::Tree` and as `phylo::tree::Tree`; the
//! re-exported `phylo::Tree` is the canonical path, and the `tree` submodule is
//! kept public for the operations that hang off it.
//!
//! # Example
//!
//! ```
//! use necom::phylo::Tree;
//!
//! let tree = Tree::from_newick("((A:1,B:1)AB:2,C:3)root;")?;
//!
//! assert_eq!(tree.len(), 5); // 3 leaves + 2 internal nodes
//! assert_eq!(tree.leaf_names(), vec![Some("A"), Some("B"), Some("C")]);
//!
//! // Node handles are indices into the arena, so look names up first.
//! let ids = tree.name_id();
//! let mrca = tree.lca(&[ids["A"], ids["B"]])?;
//! assert_eq!(tree.node(mrca).unwrap().name(), Some("AB"));
//! # Ok::<(), necom::Error>(())
//! ```

/// Tree comparison algorithms.
pub mod cmp;
/// Taxonomy-driven tree condensation.
pub mod condense;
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
/// Taxonomy-driven condensation of monophyletic groups.
pub use condense::{condense_by_taxonomy, format_map_rows, CondensedGroup};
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
/// Read a `name<TAB>replacement...` table for [`tree::ops::replace_annotations`].
pub use tree::read_replacement_table;
/// Arena-based phylogenetic tree.
pub use tree::Tree;

//! Core algorithms for clustering, distance matrices, and phylogenetic trees.
//!
//! This is the library half of the `necom` toolkit. It does not depend on
//! `clap`, so it can be embedded in other programs without pulling in a CLI
//! framework. Everything is reachable through [`libs`]; the crate root only
//! re-exports the I/O helpers used by most callers.
//!
//! # Module map
//!
//! | Path | Contents |
//! | --- | --- |
//! | [`libs::clust`] | `cc`, `dbscan`, `scan-dbscan`, `hier`, `k-medoids`, `mcl`, `nj`, `upgma` |
//! | [`libs::cut`] | Tree-to-partition strategies (`k`, `height`, `root-dist`, clade metrics) |
//! | [`libs::eval`] | External, distance-based, and coordinate-based cluster metrics |
//! | [`libs::pairmat`] | [`CondensedMatrix`](libs::pairmat::CondensedMatrix), [`NamedMatrix`](libs::pairmat::NamedMatrix), [`MatrixView`](libs::pairmat::MatrixView) |
//! | [`libs::phylo`] | Newick parsing, tree manipulation, comparison, and rendering |
//! | [`libs::feature`] | [`FeatureVector`](libs::feature::FeatureVector) for coordinate-based work |
//! | [`libs::linalg`] | Distance and similarity primitives |
//!
//! # Example
//!
//! Cluster a distance matrix and get a Newick tree back:
//!
//! ```
//! use necom::libs::clust::hier::{linkage_inplace, to_tree, Method};
//! use necom::libs::pairmat::CondensedMatrix;
//!
//! // Condensed upper triangle: d(A,B) = 1, d(A,C) = 4, d(B,C) = 4.
//! let matrix = CondensedMatrix::from_vec(3, vec![1.0, 4.0, 4.0])?;
//! let steps = linkage_inplace(matrix, Method::Average);
//!
//! let names: Vec<String> = ["A", "B", "C"].iter().map(|s| s.to_string()).collect();
//! let tree = to_tree(&steps, &names)?;
//! assert_eq!(tree.to_newick(), "(C:2,(A:0.5,B:0.5):1.5);");
//! # Ok::<(), anyhow::Error>(())
//! ```
//!
//! The same pipeline is available as `necom clust hier`. See `docs/library.md`
//! in the repository for a longer guide, including the `NodeId` invalidation
//! rules that apply after [`Tree::compact`](libs::phylo::tree::Tree::compact).

pub mod libs;
pub use libs::io::{read_lines, reader, writer};

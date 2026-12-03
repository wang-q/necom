#![warn(missing_docs)]
#![forbid(unsafe_code)]

//! Core algorithms for clustering, distance matrices, and phylogenetic trees.
//!
//! This is the library half of the `necom` toolkit. It does not depend on
//! `clap`, so it can be embedded in other programs without pulling in a CLI
//! framework. Every module is a direct child of the crate root.
//!
//! # Module map
//!
//! | Module | Contents |
//! | --- | --- |
//! | [`clust`] | `cc`, `dbscan`, `scan-dbscan`, `hier`, `k-medoids`, `mcl`, `nj`, `upgma` |
//! | [`cut`] | Tree-to-partition strategies (`k`, `height`, `root-dist`, clade metrics) |
//! | [`error`] | [`Error`] and the [`Result`] alias used by every fallible entry point |
//! | [`eval`] | External, distance-based, and coordinate-based cluster metrics |
//! | [`pairmat`] | [`CondensedMatrix`](pairmat::CondensedMatrix), [`NamedMatrix`](pairmat::NamedMatrix), [`MatrixView`](pairmat::MatrixView) |
//! | [`phylo`] | Newick parsing, tree manipulation, comparison, and rendering |
//! | [`scan`] | Validated `start,end,step` sweep ranges ([`ScanRange`](scan::ScanRange), [`CountRange`](scan::CountRange)) |
//! | [`feature`] | [`FeatureVector`](feature::FeatureVector) for coordinate-based work |
//! | [`linalg`] | Distance and similarity primitives |
//!
//! # Example
//!
//! Cluster a distance matrix and get a Newick tree back:
//!
//! ```
//! use necom::clust::{linkage, to_tree, Linkage};
//! use necom::pairmat::CondensedMatrix;
//!
//! // Condensed upper triangle: d(A,B) = 1, d(A,C) = 4, d(B,C) = 4.
//! let matrix = CondensedMatrix::from_vec(3, vec![1.0, 4.0, 4.0])?;
//! let steps = linkage(&matrix, Linkage::Average)?;
//!
//! let names: Vec<String> = ["A", "B", "C"].iter().map(|s| s.to_string()).collect();
//! let tree = to_tree(&steps, &names)?;
//! assert_eq!(tree.to_newick(), "(C:2,(A:0.5,B:0.5):1.5);");
//! # Ok::<(), necom::Error>(())
//! ```
//!
//! The same pipeline is available as `necom clust hier`. See `docs/library.md`
//! in the repository for a longer guide, including the `NodeId` invalidation
//! rules that apply after [`Tree::compact`](phylo::tree::Tree::compact).
//!
//! # Errors
//!
//! Fallible functions return [`Result`], whose error type is the crate's
//! [`Error`] enum, so callers can use `?` and match on the failure kind. Newick
//! parsing has its own [`TreeError`](phylo::TreeError) type for syntax detail;
//! [`Error::Parse`] carries it so a caller can tell a syntax error from an I/O
//! error.
//!
//! ```
//! use necom::Error;
//! use necom::phylo::Tree;
//!
//! let dir = tempfile::tempdir()?;
//! let path = dir.path().join("bad.nwk");
//! std::fs::write(&path, "(A,B")?;
//!
//! let err = Tree::from_file(&path).unwrap_err();
//! assert!(matches!(err, Error::Parse(_)));
//! # Ok::<(), necom::Error>(())
//! ```

pub mod clust;
pub mod cut;
pub mod error;
pub mod eval;
pub mod feature;
pub mod linalg;
pub mod pairmat;
pub mod phylo;
pub mod scan;

pub use error::{Error, Result};

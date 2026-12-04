//! Clustering algorithms and helpers.
//!
//! Provides flat clustering (`cc`, `dbscan`, `k_medoids`, `mcl`) and
//! tree-building (`hier`, `nj`, `upgma`).
//!
//! Every public symbol is re-exported here and the submodules are private, so
//! `necom::clust::foo` is the only public path.
//!
//! # Example
//!
//! Flat clustering from a pairwise relation table — every connected component
//! becomes one cluster:
//!
//! ```
//! use necom::clust::connected_components;
//!
//! let tsv = "A\tB\nB\tC\nD\tE\n";
//! let (names, components) = connected_components(tsv.as_bytes())?;
//!
//! assert_eq!(names.len(), 5);
//! assert_eq!(components.len(), 2); // {A, B, C} and {D, E}
//! # Ok::<(), necom::Error>(())
//! ```
//!
//! For tree building, start at [`linkage`] and finish with [`to_tree`].

mod dbscan;
mod format;
mod hier;
mod k_medoids;
mod mcl;
mod medoid;
mod nj;
mod scan_dbscan;
mod upgma;

pub use dbscan::Dbscan;
pub use format::{
    format_flat_clusters, format_flat_clusters_with_rep, ClusterFormat, FlatRepMode,
};
pub use hier::{
    linkage, linkage_inplace, linkage_with_algo, to_tree, Algorithm, Linkage, Step,
};
pub use k_medoids::KMedoids;
pub use mcl::{Mcl, MclOutcome};
pub use medoid::find_medoid;
pub use nj::nj;
pub use scan_dbscan::{
    best_eps, cluster_at, eps_values, format_scan_table, scan, EpsCriterion, ScanRow,
    SCAN_TABLE_HEADER,
};
pub use upgma::upgma;

use crate::error::{Error, Result};
use crate::phylo::NodeId;
use indexmap::IndexSet;
use std::collections::HashMap;
use std::io::BufRead;

/// Distance between two live nodes in the pair tables kept by [`nj`] and
/// [`upgma`].
///
/// Both algorithms fill a table for every pair of active nodes, so a miss
/// means the bookkeeping no longer matches the input; it is reported rather
/// than panicked on.
pub(crate) fn pair_distance(
    dists: &HashMap<(NodeId, NodeId), f64>,
    a: NodeId,
    b: NodeId,
) -> Result<f64> {
    dists.get(&(a.min(b), a.max(b))).copied().ok_or_else(|| {
        Error::TreeInvariant(format!("distance table is missing the pair ({a}, {b})"))
    })
}

/// Load pairwise relations from a TSV reader and compute connected components.
///
/// Returns `(names, components)` where `names[i]` is the i-th node's name and
/// `components` is a Vec of Vecs of node indices (one Vec per component).
///
/// # Errors
///
/// Returns an error if the reader fails, or if a line has fewer than two
/// tab-separated columns. Blank lines and lines starting with `#` are skipped.
pub fn connected_components<R: BufRead>(
    reader: R,
) -> Result<(Vec<String>, Vec<Vec<usize>>)> {
    let mut names = IndexSet::new();
    let mut graph = petgraph::graphmap::UnGraphMap::<_, ()>::new();

    for line in reader.lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = trimmed.split('\t').map(str::trim).collect();
        if fields.len() < 2 {
            return Err(Error::Malformed {
                kind: "pairwise relation line",
                message: format!("expected at least 2 tab-separated columns: {line}"),
            });
        }
        let n1 = fields[0].to_string();
        let n2 = fields[1].to_string();
        if n1.is_empty() || n2.is_empty() {
            log::warn!(
                "skipping pairwise relation line with empty node name: {}",
                line
            );
            continue;
        }
        let a = names.insert_full(n1).0;
        let b = names.insert_full(n2).0;
        graph.add_edge(a, b, ());
    }

    // For an undirected graph, strongly connected components coincide with
    // connected components. `tarjan_scc` returns Vec<Vec<NodeId>> directly,
    // which is more convenient here than `petgraph::algo::connected_components`
    // (the latter returns only a count, requiring manual BFS aggregation).
    let scc = petgraph::algo::tarjan_scc(&graph);
    let names_vec: Vec<String> = names.iter().cloned().collect();
    Ok((names_vec, scc))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufReader;

    fn sort_components(components: &mut [Vec<usize>]) {
        for c in components.iter_mut() {
            c.sort();
        }
        components.sort();
    }

    #[test]
    fn test_connected_components_empty() -> crate::Result<()> {
        let data = "";
        let reader = BufReader::new(data.as_bytes());
        let (names, components) = connected_components(reader)?;
        assert!(names.is_empty());
        assert!(components.is_empty());
        Ok(())
    }

    #[test]
    fn test_connected_components_single_pair() -> crate::Result<()> {
        let data = "A\tB\n";
        let reader = BufReader::new(data.as_bytes());
        let (names, mut components) = connected_components(reader)?;
        assert_eq!(names, vec!["A", "B"]);
        sort_components(&mut components);
        assert_eq!(components, vec![vec![0, 1]]);
        Ok(())
    }

    #[test]
    fn test_connected_components_multiple() -> crate::Result<()> {
        // Two disconnected components: {A,B} and {C,D,E}
        let data = "A\tB\nC\tD\nD\tE\n";
        let reader = BufReader::new(data.as_bytes());
        let (names, mut components) = connected_components(reader)?;
        assert_eq!(names, vec!["A", "B", "C", "D", "E"]);
        sort_components(&mut components);
        assert_eq!(components, vec![vec![0, 1], vec![2, 3, 4]]);
        Ok(())
    }

    #[test]
    fn test_connected_components_malformed() {
        let data = "A\n";
        let reader = BufReader::new(data.as_bytes());
        let result = connected_components(reader);
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(
            err.contains("pairwise relation"),
            "unexpected error: {}",
            err
        );
    }

    #[test]
    fn test_connected_components_trims_whitespace() -> crate::Result<()> {
        // Leading/trailing whitespace on the line and within fields must be ignored,
        // matching the behavior of NamedMatrix::from_pair_scores used by other commands.
        let data = "  A \t B \nC\tD\t0.5\n";
        let reader = BufReader::new(data.as_bytes());
        let (names, mut components) = connected_components(reader)?;
        assert_eq!(names, vec!["A", "B", "C", "D"]);
        sort_components(&mut components);
        assert_eq!(components, vec![vec![0, 1], vec![2, 3]]);
        Ok(())
    }

    #[test]
    fn test_connected_components_skips_empty_names() -> crate::Result<()> {
        // Lines with an empty node name after trimming should be skipped rather than
        // creating an empty-named node or self-loop. A completely empty middle field
        // ("A\t\tB") is used because leading/trailing whitespace is removed by trim.
        let data = "A\t\tB\nA\tB\n";
        let reader = BufReader::new(data.as_bytes());
        let (names, mut components) = connected_components(reader)?;
        assert_eq!(names, vec!["A", "B"]);
        sort_components(&mut components);
        assert_eq!(components, vec![vec![0, 1]]);
        Ok(())
    }
}

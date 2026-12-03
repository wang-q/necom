//! Implementation of the [MCL](https://micans.org/mcl/) (Markov Clustering) algorithm.
//!
//! MCL is a fast and scalable unsupervised cluster algorithm for graphs based on
//! simulation of (stochastic) flow in graphs.
//!
//! Key concepts:
//! * **Expansion**: Squaring the matrix to simulate flow spreading (random walks).
//! * **Inflation**: Raising elements to a power to boost strong connections and weaken weak ones.
//!
//! # Example
//!
//! ```rust
//! use necom::clust::Mcl;
//! use necom::pairmat::ScoringMatrix;
//!
//! // Create a matrix for 4 nodes (A, B, C, D)
//! // Defaults: self-loop=1.0, missing=0.0
//! let mut sm = ScoringMatrix::<f32>::with_size_and_defaults(4, 1.0, 0.0);
//!
//! // Connect A-B
//! sm.set(0, 1, 1.0);
//! sm.set(1, 0, 1.0);
//!
//! // Connect C-D
//! sm.set(2, 3, 1.0);
//! sm.set(3, 2, 1.0);
//!
//! let mcl = Mcl::new(2.0).unwrap();
//! let clusters = mcl.perform_clustering(&sm);
//!
//! // Should find 2 clusters: {0,1} and {2,3}
//! assert_eq!(clusters.len(), 2);
//! ```

use std::collections::HashMap;

/// Minimum similarity retained when constructing the initial sparse MCL
/// matrix. Values below this (including negatives and float noise) are dropped
/// to keep the matrix sparse without affecting clustering quality.
const MCL_SPARSE_THRESHOLD: f64 = 1e-5;

/// Minimum column sum required for normalization. Columns with smaller sums
/// (e.g., all-zero columns) are skipped to avoid division by zero. Distinct
/// from `MCL_SPARSE_THRESHOLD`, which controls sparsification.
const NORMALIZE_SUM_EPS: f64 = 1e-9;

/// Markov Clustering Algorithm configuration and execution.
#[derive(Debug)]
pub struct Mcl {
    /// Inflation parameter controlling cluster granularity.
    inflation: f64,
    /// Matrix entries smaller than or equal to this value are set to zero during pruning.
    prune_limit: f64,
    /// Maximum number of expansion/inflation iterations.
    max_iter: usize,
}

impl Mcl {
    /// Create a new MCL instance with specified inflation parameter.
    ///
    /// # Arguments
    ///
    /// * `inflation` - Controls the granularity of clusters.
    ///   * Low values (e.g. 1.4) lead to coarser clusters.
    ///   * High values (e.g. 4.0) lead to tighter/more clusters.
    ///   * A common default is 2.0.
    ///
    /// # Errors
    ///
    /// Returns an error if `inflation` is not greater than 1.0, since values
    /// <= 1.0 prevent the algorithm from converging to a sparse partition.
    pub fn new(inflation: f64) -> crate::Result<Self> {
        if !inflation.is_finite() || inflation <= 1.0 {
            return Err(crate::Error::InvalidParameter(format!(
                "inflation must be a finite number greater than 1.0, got {inflation}"
            )));
        }
        Ok(Self {
            inflation,
            prune_limit: 1e-5,
            max_iter: 100,
        })
    }

    /// Set the threshold for pruning small values in the matrix.
    ///
    /// Matrix entries smaller than or equal to this value will be set to zero to maintain sparsity
    /// and improve performance. Default is 1e-5.
    ///
    /// # Errors
    ///
    /// Returns an error if `limit` is negative or non-finite.
    pub fn set_prune_limit(&mut self, limit: f64) -> crate::Result<()> {
        if !limit.is_finite() || limit < 0.0 {
            return Err(crate::Error::InvalidParameter(format!(
                "prune limit must be a non-negative finite number, got {limit}"
            )));
        }
        self.prune_limit = limit;
        Ok(())
    }

    /// Set the maximum number of iterations for the algorithm.
    ///
    /// If convergence is not reached within this limit, the algorithm stops.
    /// Default is 100.
    ///
    /// # Errors
    ///
    /// Returns an error if `max_iter` is zero.
    pub fn set_max_iter(&mut self, max_iter: usize) -> crate::Result<()> {
        if max_iter == 0 {
            return Err(crate::Error::InvalidParameter(
                "max_iter must be greater than 0".to_string(),
            ));
        }
        self.max_iter = max_iter;
        Ok(())
    }

    /// Perform MCL clustering on the given matrix view.
    ///
    /// # Returns
    ///
    /// A vector of clusters, where each cluster is a vector of node indices
    /// corresponding to the input matrix.
    pub fn perform_clustering<M>(&self, matrix: &M) -> Vec<Vec<usize>>
    where
        M: crate::pairmat::MatrixView<f32>,
    {
        let mut matrix = SparseMat::from_matrix_view(matrix);
        matrix.normalize();

        let mut changed = true;
        let mut iter = 0;

        while changed && iter < self.max_iter {
            let prev_matrix = matrix.clone();

            // Expansion (Power 2)
            matrix = matrix.expand();

            // Inflation (Element-wise power + Normalize)
            matrix.inflate(self.inflation);

            // Pruning
            matrix.prune(self.prune_limit);

            if matrix.is_converged(&prev_matrix, self.prune_limit) {
                changed = false;
            }
            iter += 1;
        }

        // Interpret Clusters
        let mut graph = petgraph::graphmap::UnGraphMap::<usize, ()>::new();
        // Add edges for all non-zero entries in the result matrix
        // The attractors (nodes with self-loops) will gather their attracted nodes
        for (j, col) in matrix.cols.iter().enumerate() {
            for &(i, _) in col {
                graph.add_edge(i, j, ());
            }
        }

        // For an undirected graph, strongly connected components coincide with
        // connected components. `tarjan_scc` returns Vec<Vec<NodeId>> directly,
        // which is more convenient here than `petgraph::algo::connected_components`
        // (the latter returns only a count, requiring manual BFS aggregation).
        let mut clusters = petgraph::algo::tarjan_scc(&graph);

        // Samples whose similarities were all below the sparse threshold never
        // enter the graph; report each as its own cluster instead of dropping it.
        let mut clustered = vec![false; matrix.size];
        for cluster in &clusters {
            for &id in cluster {
                clustered[id] = true;
            }
        }
        for (id, seen) in clustered.iter().enumerate() {
            if !seen {
                clusters.push(vec![id]);
            }
        }

        clusters
    }
}

// Simple sparse matrix (Column-Major)
#[derive(Clone)]
struct SparseMat {
    size: usize,
    cols: Vec<Vec<(usize, f64)>>,
}

impl SparseMat {
    fn from_matrix_view<M>(matrix: &M) -> Self
    where
        M: crate::pairmat::MatrixView<f32>,
    {
        let size = matrix.size();
        let mut cols: Vec<Vec<(usize, f64)>> = vec![Vec::new(); size];

        // Iterating N^2 is required to materialize the dense matrix view.
        // Assuming reasonably sparse or small N.
        #[allow(clippy::needless_range_loop)]
        for i in 0..size {
            for j in 0..size {
                let val = matrix.get_or(i, j) as f64;
                // MCL assumes non-negative similarities; drop negatives and
                // float noise below the sparse threshold to keep the matrix
                // sparse without affecting clustering quality.
                if val > MCL_SPARSE_THRESHOLD {
                    cols[j].push((i, val));
                }
            }
        }
        // Ensure sorted rows
        for col in &mut cols {
            col.sort_by_key(|(r, _)| *r);
        }
        Self { size, cols }
    }

    fn normalize(&mut self) {
        for col in &mut self.cols {
            let sum: f64 = col.iter().map(|(_, v)| *v).sum();
            if sum > NORMALIZE_SUM_EPS {
                for (_, v) in col.iter_mut() {
                    *v /= sum;
                }
            }
        }
    }

    fn expand(&self) -> Self {
        let mut new_cols = vec![Vec::new(); self.size];

        // M_new = M * M
        // Col j of M_new = M * col_j(M)
        for (j, new_col) in new_cols.iter_mut().enumerate().take(self.size) {
            let mut accumulator: HashMap<usize, f64> = HashMap::new();

            // For each non-zero entry (k, val_k) in col j of M
            for &(k, val_k) in &self.cols[j] {
                // k is a valid row index by construction (see from_scoring_matrix).
                let col_k = &self.cols[k];
                // Add val_k * col_k(M) to accumulator
                for &(row_i, val_i) in col_k {
                    *accumulator.entry(row_i).or_insert(0.0) += val_i * val_k;
                }
            }

            // Convert accumulator to vec
            let mut col: Vec<(usize, f64)> = accumulator.into_iter().collect();
            // Sort by row index
            col.sort_by_key(|(r, _)| *r);
            *new_col = col;
        }
        Self {
            size: self.size,
            cols: new_cols,
        }
    }

    fn inflate(&mut self, power: f64) {
        for col in &mut self.cols {
            for (_, v) in col.iter_mut() {
                *v = v.powf(power);
            }
        }
        self.normalize();
    }

    fn prune(&mut self, threshold: f64) {
        for col in &mut self.cols {
            col.retain(|(_, v)| *v > threshold);
        }
    }

    fn is_converged(&self, other: &Self, threshold: f64) -> bool {
        if self.size != other.size {
            return false;
        }

        // Compare structure and values using the same threshold as pruning.
        for j in 0..self.size {
            let col1 = &self.cols[j];
            let col2 = &other.cols[j];

            if col1.len() != col2.len() {
                return false;
            }

            for ((r1, v1), (r2, v2)) in col1.iter().zip(col2.iter()) {
                if r1 != r2 || (*v1 - *v2).abs() > threshold {
                    return false;
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pairmat::ScoringMatrix;

    #[test]
    fn test_mcl_simple_clusters() {
        // Create 2 disconnected cliques: A-B-C and D-E
        let mut sm = ScoringMatrix::<f32>::with_size_and_defaults(5, 1.0, 0.0);

        // Clique 1: 0, 1, 2
        sm.set(0, 1, 1.0).unwrap();
        sm.set(1, 0, 1.0).unwrap();
        sm.set(0, 2, 1.0).unwrap();
        sm.set(2, 0, 1.0).unwrap();
        sm.set(1, 2, 1.0).unwrap();
        sm.set(2, 1, 1.0).unwrap();

        // Clique 2: 3, 4
        sm.set(3, 4, 1.0).unwrap();
        sm.set(4, 3, 1.0).unwrap();

        let mcl = Mcl::new(2.0).unwrap();
        let clusters = mcl.perform_clustering(&sm);

        assert_eq!(clusters.len(), 2);

        // Verify cluster contents
        let mut c1 = clusters.iter().find(|c| c.contains(&0)).unwrap().clone();
        c1.sort();
        assert_eq!(c1, vec![0, 1, 2]);

        let mut c2 = clusters.iter().find(|c| c.contains(&3)).unwrap().clone();
        c2.sort();
        assert_eq!(c2, vec![3, 4]);
    }

    #[test]
    fn test_mcl_parameter_config() {
        let mut mcl = Mcl::new(2.0).unwrap();
        assert!(mcl.set_prune_limit(1e-4).is_ok());
        mcl.set_max_iter(50).unwrap();

        assert_eq!(mcl.prune_limit, 1e-4);
        assert_eq!(mcl.max_iter, 50);
    }

    #[test]
    fn test_mcl_set_prune_limit_invalid() {
        let mut mcl = Mcl::new(2.0).unwrap();

        let err = mcl.set_prune_limit(-1e-5).unwrap_err();
        assert!(
            err.to_string().contains("prune limit"),
            "error message should mention prune limit, got: {}",
            err
        );

        let err = mcl.set_prune_limit(f64::NAN).unwrap_err();
        assert!(
            err.to_string().contains("prune limit"),
            "error message should mention prune limit, got: {}",
            err
        );

        let err = mcl.set_prune_limit(f64::INFINITY).unwrap_err();
        assert!(
            err.to_string().contains("prune limit"),
            "error message should mention prune limit, got: {}",
            err
        );
    }

    #[test]
    fn test_mcl_negative_ignored() {
        // 4 nodes: positive edge 0-1, negative edge 2-3.
        // Negative similarities must be ignored, so 2 and 3 should not cluster together.
        let mut sm = ScoringMatrix::<f32>::with_size_and_defaults(4, 1.0, 0.0);
        sm.set(0, 1, 1.0).unwrap();
        sm.set(1, 0, 1.0).unwrap();
        sm.set(2, 3, -5.0).unwrap();
        sm.set(3, 2, -5.0).unwrap();

        let mcl = Mcl::new(2.0).unwrap();
        let clusters = mcl.perform_clustering(&sm);

        // Nodes 0 and 1 should remain connected.
        let c01 = clusters.iter().find(|c| c.contains(&0)).unwrap();
        assert!(c01.contains(&1));

        // Nodes 2 and 3 must not be grouped together because their similarity is negative.
        assert!(!clusters.iter().any(|c| c.contains(&2) && c.contains(&3)));
    }

    #[test]
    fn test_mcl_set_max_iter_zero_fails() {
        let mut mcl = Mcl::new(2.0).unwrap();
        let err = mcl.set_max_iter(0).unwrap_err();
        assert!(
            err.to_string().contains("max_iter"),
            "error message should mention max_iter, got: {}",
            err
        );
    }

    #[test]
    fn test_mcl_new_invalid_inflation() {
        // inflation == 1.0 must fail (no convergence to sparse partition).
        let err = Mcl::new(1.0).unwrap_err();
        assert!(
            err.to_string().contains("inflation"),
            "error message should mention inflation, got: {}",
            err
        );

        // inflation < 1.0 must fail for the same reason.
        let err = Mcl::new(0.5).unwrap_err();
        assert!(
            err.to_string().contains("inflation"),
            "error message should mention inflation, got: {}",
            err
        );

        // Non-finite inflation values must fail to avoid undefined arithmetic.
        let err = Mcl::new(f64::NAN).unwrap_err();
        assert!(
            err.to_string().contains("inflation"),
            "error message should mention inflation, got: {}",
            err
        );
        let err = Mcl::new(f64::INFINITY).unwrap_err();
        assert!(
            err.to_string().contains("inflation"),
            "error message should mention inflation, got: {}",
            err
        );
        let err = Mcl::new(f64::NEG_INFINITY).unwrap_err();
        assert!(
            err.to_string().contains("inflation"),
            "error message should mention inflation, got: {}",
            err
        );
    }
}

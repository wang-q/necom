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
//! let outcome = mcl.perform_clustering(&sm);
//!
//! // Should find 2 clusters: {0,1} and {2,3}
//! assert_eq!(outcome.clusters.len(), 2);
//! assert!(outcome.converged);
//! ```

use std::collections::HashMap;

/// Default minimum similarity retained when constructing the initial sparse
/// MCL matrix. Values below this (including negatives and float noise) are
/// dropped to keep the matrix sparse without affecting clustering quality.
///
/// This is a *build-time* floor, independent of
/// [`Mcl::set_prune_limit`] (which applies during iterations). It can be
/// changed with [`Mcl::set_sparse_threshold`].
const DEFAULT_SPARSE_THRESHOLD: f64 = 1e-5;

/// Default absolute tolerance used by the convergence check.
///
/// Independent of [`Mcl::set_prune_limit`]: shrinking `--prune` to `0.0` must
/// not degrade the convergence test to bitwise equality, which would force
/// every run to exhaust `max_iter` and be reported as truncated.
const DEFAULT_TOLERANCE: f64 = 1e-5;

/// Minimum column sum required for normalization. Columns with smaller sums
/// (e.g., all-zero columns) are skipped to avoid division by zero. Distinct
/// from `MCL_SPARSE_THRESHOLD`, which controls sparsification.
const NORMALIZE_SUM_EPS: f64 = 1e-9;

/// Result of a single [`Mcl::perform_clustering`] run.
///
/// `clusters` alone cannot tell a converged run from one that was cut off by
/// [`Mcl::set_max_iter`]; the other two fields can.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct MclOutcome {
    /// Clusters as vectors of node indices into the input matrix. Singleton
    /// clusters are included (nodes whose similarities were all filtered out
    /// during initialization end up here).
    pub clusters: Vec<Vec<usize>>,
    /// Number of iterations actually executed (at most `max_iter`).
    pub iterations: usize,
    /// `true` if the matrix stopped changing within the tolerance before
    /// `max_iter` was reached, `false` if the loop was cut off. A `false`
    /// here means `clusters` is the last iterate, not a fixed point.
    pub converged: bool,
}

/// Markov Clustering Algorithm configuration and execution.
#[derive(Debug)]
pub struct Mcl {
    /// Inflation parameter controlling cluster granularity.
    inflation: f64,
    /// Matrix entries smaller than or equal to this value are set to zero during pruning.
    prune_limit: f64,
    /// Absolute tolerance of the convergence check (|new - old| per entry).
    tolerance: f64,
    /// Similarities at or below this value are dropped when the sparse matrix
    /// is built, before the first iteration.
    sparse_threshold: f64,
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
            tolerance: DEFAULT_TOLERANCE,
            sparse_threshold: DEFAULT_SPARSE_THRESHOLD,
            max_iter: 100,
        })
    }

    /// Set the threshold for pruning small values in the matrix.
    ///
    /// Matrix entries smaller than or equal to this value will be set to zero to maintain sparsity
    /// and improve performance. Default is 1e-5.
    ///
    /// This only affects entries produced *during* the iterations. Similarities
    /// filtered out when the sparse matrix is built are controlled separately by
    /// [`Mcl::set_sparse_threshold`], and the convergence test has its own
    /// tolerance ([`Mcl::set_tolerance`]).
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

    /// Set the absolute tolerance used to decide that the matrix has stopped
    /// changing. Default is `1e-5`.
    ///
    /// Two columns count as unchanged when their row indices match and every
    /// entry differs by at most this tolerance. `0.0` means "bitwise equal",
    /// which in practice never happens before `max_iter`, so
    /// [`MclOutcome::converged`] would be `false` for every run.
    ///
    /// # Errors
    ///
    /// Returns an error if `tolerance` is negative or non-finite.
    pub fn set_tolerance(&mut self, tolerance: f64) -> crate::Result<()> {
        if !tolerance.is_finite() || tolerance < 0.0 {
            return Err(crate::Error::InvalidParameter(format!(
                "tolerance must be a non-negative finite number, got {tolerance}"
            )));
        }
        self.tolerance = tolerance;
        Ok(())
    }

    /// Set the similarity floor applied when the sparse matrix is built.
    /// Default is `1e-5`.
    ///
    /// Input similarities at or below this value are treated as absent, so
    /// they never influence the result. `0.0` still drops non-positive
    /// similarities (MCL is only defined on non-negative weights).
    ///
    /// # Errors
    ///
    /// Returns an error if `threshold` is negative or non-finite.
    pub fn set_sparse_threshold(&mut self, threshold: f64) -> crate::Result<()> {
        if !threshold.is_finite() || threshold < 0.0 {
            return Err(crate::Error::InvalidParameter(format!(
                "sparse threshold must be a non-negative finite number, got {threshold}"
            )));
        }
        self.sparse_threshold = threshold;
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
                "max_iter must be at least 1".to_string(),
            ));
        }
        self.max_iter = max_iter;
        Ok(())
    }

    /// Perform MCL clustering on the given matrix view.
    ///
    /// # Returns
    ///
    /// An [`MclOutcome`] carrying the clusters plus the iteration count and
    /// whether the run converged. Clusters are vectors of node indices
    /// corresponding to the input matrix.
    pub fn perform_clustering<M>(&self, matrix: &M) -> MclOutcome
    where
        M: crate::pairmat::MatrixView<f32>,
    {
        let mut matrix = SparseMat::from_matrix_view(matrix, self.sparse_threshold);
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

            if matrix.is_converged(&prev_matrix, self.tolerance) {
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

        MclOutcome {
            clusters,
            iterations: iter,
            converged: !changed,
        }
    }
}

// Simple sparse matrix (Column-Major)
#[derive(Clone)]
struct SparseMat {
    size: usize,
    cols: Vec<Vec<(usize, f64)>>,
}

impl SparseMat {
    fn from_matrix_view<M>(matrix: &M, sparse_threshold: f64) -> Self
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
                // sparse without affecting clustering quality. The `> 0.0`
                // part stays even for a zero threshold: a zero weight is an
                // absent edge, not a very small one.
                if val > 0.0 && val > sparse_threshold {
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

    fn is_converged(&self, other: &Self, tolerance: f64) -> bool {
        if self.size != other.size {
            return false;
        }

        // Compare structure and values against the convergence tolerance, which
        // is deliberately *not* the pruning threshold (see `Mcl::set_tolerance`).
        for j in 0..self.size {
            let col1 = &self.cols[j];
            let col2 = &other.cols[j];

            if col1.len() != col2.len() {
                return false;
            }

            for ((r1, v1), (r2, v2)) in col1.iter().zip(col2.iter()) {
                if r1 != r2 || (*v1 - *v2).abs() > tolerance {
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
        let outcome = mcl.perform_clustering(&sm);
        let clusters = &outcome.clusters;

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
    fn test_mcl_reports_convergence_and_iterations() {
        // Two clean cliques converge well before the default 100 iterations.
        let mut sm = ScoringMatrix::<f32>::with_size_and_defaults(4, 1.0, 0.0);
        sm.set(0, 1, 1.0).unwrap();
        sm.set(1, 0, 1.0).unwrap();
        sm.set(2, 3, 1.0).unwrap();
        sm.set(3, 2, 1.0).unwrap();

        let outcome = Mcl::new(2.0).unwrap().perform_clustering(&sm);
        assert!(outcome.converged, "two cliques must converge");
        assert_eq!(outcome.clusters.len(), 2);
        assert!(
            (1..100).contains(&outcome.iterations),
            "expected a handful of iterations, got {}",
            outcome.iterations
        );
    }

    #[test]
    fn test_mcl_reports_truncation_when_max_iter_is_one() {
        // A path graph is not a fixed point after one expansion/inflation
        // round, so a single iteration must be reported as truncated instead
        // of passing for a finished run.
        let mut sm = ScoringMatrix::<f32>::with_size_and_defaults(5, 1.0, 0.0);
        for i in 0..4 {
            sm.set(i, i + 1, 1.0).unwrap();
            sm.set(i + 1, i, 1.0).unwrap();
        }

        let mut mcl = Mcl::new(2.0).unwrap();
        mcl.set_max_iter(1).unwrap();
        let outcome = mcl.perform_clustering(&sm);

        assert!(!outcome.converged);
        assert_eq!(outcome.iterations, 1);
        assert_eq!(outcome.clusters.iter().map(Vec::len).sum::<usize>(), 5);
    }

    #[test]
    fn test_mcl_parameter_config() {
        let mut mcl = Mcl::new(2.0).unwrap();
        assert!(mcl.set_prune_limit(1e-4).is_ok());
        mcl.set_max_iter(50).unwrap();

        assert_eq!(mcl.prune_limit, 1e-4);
        assert_eq!(mcl.max_iter, 50);

        // The three thresholds are independent knobs with their own defaults.
        assert_eq!(mcl.tolerance, DEFAULT_TOLERANCE);
        assert_eq!(mcl.sparse_threshold, DEFAULT_SPARSE_THRESHOLD);

        mcl.set_tolerance(1e-8).unwrap();
        mcl.set_sparse_threshold(0.0).unwrap();
        assert_eq!(mcl.tolerance, 1e-8);
        assert_eq!(mcl.sparse_threshold, 0.0);
        // Changing the tolerance or the sparse floor leaves pruning alone.
        assert_eq!(mcl.prune_limit, 1e-4);
    }

    #[test]
    fn test_mcl_set_tolerance_invalid() {
        let mut mcl = Mcl::new(2.0).unwrap();
        for bad in [-1e-5, f64::NAN, f64::INFINITY] {
            let err = mcl.set_tolerance(bad).unwrap_err();
            assert!(
                err.to_string().contains("tolerance"),
                "error message should mention tolerance, got: {}",
                err
            );
        }
    }

    #[test]
    fn test_mcl_set_sparse_threshold_invalid() {
        let mut mcl = Mcl::new(2.0).unwrap();
        for bad in [-1.0, f64::NAN, f64::INFINITY] {
            let err = mcl.set_sparse_threshold(bad).unwrap_err();
            assert!(
                err.to_string().contains("sparse threshold"),
                "error message should mention sparse threshold, got: {}",
                err
            );
        }
    }

    #[test]
    fn test_mcl_prune_zero_still_converges() {
        // Regression for the coupling that made `--prune 0` unusable: the same
        // value used to be the convergence tolerance, so a zero prune limit
        // degraded the check to bitwise equality and every run exhausted
        // `max_iter` without saying so.
        let mut sm = ScoringMatrix::<f32>::with_size_and_defaults(4, 1.0, 0.0);
        sm.set(0, 1, 1.0).unwrap();
        sm.set(1, 0, 1.0).unwrap();
        sm.set(2, 3, 1.0).unwrap();
        sm.set(3, 2, 1.0).unwrap();

        let mut mcl = Mcl::new(2.0).unwrap();
        mcl.set_prune_limit(0.0).unwrap();
        let outcome = mcl.perform_clustering(&sm);

        assert!(
            outcome.converged,
            "--prune 0 must not force bitwise-equality convergence"
        );
        assert!(outcome.iterations < 100);
        assert_eq!(outcome.clusters.len(), 2);
    }

    #[test]
    fn test_mcl_sparse_threshold_controls_build_time_floor() {
        // A 0.3 weight survives the default 1e-5 floor but is dropped once the
        // floor is raised to 0.5 — proof that the build-time floor is its own
        // knob and not the pruning threshold. (`set_prune_limit` stays at its
        // default here, so it cannot be what removes the edge: 0.3 > 1e-5.)
        let mut sm = ScoringMatrix::<f32>::with_size_and_defaults(3, 1.0, 0.0);
        sm.set(0, 1, 0.3).unwrap();
        sm.set(1, 0, 0.3).unwrap();
        // A negative similarity is never an edge, whatever the threshold.
        sm.set(0, 2, -0.9).unwrap();

        let kept = Mcl::new(2.0).unwrap().perform_clustering(&sm);
        let c01 = kept.clusters.iter().find(|c| c.contains(&0)).unwrap();
        assert!(c01.contains(&1), "0.3 is above the default floor");

        let mut mcl = Mcl::new(2.0).unwrap();
        mcl.set_sparse_threshold(0.5).unwrap();
        let dropped = mcl.perform_clustering(&sm);
        assert_eq!(dropped.clusters.len(), 3);
        assert_eq!(dropped.clusters.iter().map(Vec::len).sum::<usize>(), 3);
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
        let outcome = mcl.perform_clustering(&sm);
        let clusters = &outcome.clusters;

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

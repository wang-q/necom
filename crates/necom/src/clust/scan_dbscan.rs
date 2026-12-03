//! DBSCAN epsilon scanning with internal clustering metrics.

use crate::clust::Dbscan;
use crate::cut::scan::MAX_SCAN_STEPS;
use crate::error::{Error, Result};
use crate::eval::{davies_bouldin_distance_score, silhouette_score, LabelMap};
use crate::pairmat::NamedMatrix;

/// Internal metrics for one epsilon value.
#[derive(Debug, Clone, PartialEq)]
pub struct ScanRow {
    /// Epsilon value.
    pub eps: f32,
    /// Number of clusters, excluding noise.
    pub clusters: usize,
    /// Number of noise points.
    pub noise: usize,
    /// Silhouette score, or `None` when it cannot be computed.
    pub silhouette: Option<f64>,
    /// Davies-Bouldin index computed on the distance matrix, or `None` when it
    /// cannot be computed.
    pub db_index: Option<f64>,
}

/// Criterion for selecting the best epsilon.
#[derive(Debug)]
#[non_exhaustive]
pub enum EpsCriterion {
    /// Highest silhouette score.
    Silhouette,
    /// Most clusters.
    MaxClusters,
    /// Least noise.
    MinNoise,
}

impl EpsCriterion {
    /// Ranking key for [`best_eps`]. A row whose metric is missing ranks lowest
    /// without being described by a fabricated score.
    fn score(&self, row: &ScanRow) -> f64 {
        match self {
            Self::Silhouette => row.silhouette.unwrap_or(f64::NEG_INFINITY),
            Self::MaxClusters => row.clusters as f64,
            Self::MinNoise => -(row.noise as f64),
        }
    }
}

/// Expand a scan range into epsilon values, including the explicit endpoint.
///
/// # Errors
///
/// Returns an error if the step count is not a finite non-negative number below
/// the scan limit, which covers a non-positive `step`, `NaN` bounds, and ranges
/// wider than the configured maximum.
pub fn eps_values(start: f64, end: f64, step: f64) -> Result<Vec<f32>> {
    let n_steps_f = ((end - start) / step).floor();
    if !n_steps_f.is_finite() || n_steps_f < 0.0 || n_steps_f >= MAX_SCAN_STEPS as f64 {
        return Err(Error::InvalidParameter(format!(
            "scan range too large: start={start}, end={end}, step={step} (maximum {MAX_SCAN_STEPS} steps)"
        )));
    }
    let n_steps = n_steps_f as usize;

    let mut values: Vec<f32> = Vec::with_capacity(n_steps + 2);
    for i in 0..=n_steps {
        values.push((start + (i as f64) * step) as f32);
    }
    // Include the endpoint when the step does not divide the interval evenly.
    if let Some(&last) = values.last() {
        if end > (last as f64) + 1e-9 {
            values.push(end as f32);
        }
    }
    Ok(values)
}

/// Run DBSCAN over `eps_values` and compute internal metrics for each value.
///
/// # Errors
///
/// Returns an error if any epsilon is non-positive or `NaN`, or if
/// `min_points` is zero (see [`Dbscan::new`]).
pub fn scan(
    matrix: &NamedMatrix,
    eps_values: &[f32],
    min_points: usize,
) -> Result<Vec<ScanRow>> {
    let names = matrix.names();
    let mut rows = Vec::with_capacity(eps_values.len());

    for &eps in eps_values {
        let mut dbscan = Dbscan::new(eps, min_points)?;
        dbscan.perform_clustering(matrix);
        let (clusters, noise) = dbscan.counts();

        let partition = clusters_to_partition(&dbscan.results_cluster(), &names);
        let silhouette = silhouette_score(&partition, matrix);
        let db_index = davies_bouldin_distance_score(&partition, matrix);

        rows.push(ScanRow {
            eps,
            clusters,
            noise,
            silhouette,
            db_index,
        });
    }

    Ok(rows)
}

/// Run DBSCAN at `eps` and return the flat clusters (noise as singletons).
///
/// # Errors
///
/// Returns an error if `eps` is non-positive or `NaN`, or if `min_points` is
/// zero (see [`Dbscan::new`]).
pub fn cluster_at(
    matrix: &NamedMatrix,
    eps: f32,
    min_points: usize,
) -> Result<Vec<Vec<usize>>> {
    let mut dbscan = Dbscan::new(eps, min_points)?;
    dbscan.perform_clustering(matrix);
    Ok(dbscan.results_cluster())
}

/// Select the best epsilon under `criterion`; ties prefer the smaller value.
pub fn best_eps(rows: &[ScanRow], criterion: EpsCriterion) -> Option<f32> {
    let mut best: Option<(f32, f64)> = None;

    for row in rows {
        let score = criterion.score(row);
        let better = match best {
            None => true,
            Some((best_eps, best_score)) => {
                score > best_score || (score == best_score && row.eps < best_eps)
            }
        };
        if better {
            best = Some((row.eps, score));
        }
    }

    best.map(|(eps, _)| eps)
}

/// Convert flat clustering results (noise points emitted as singletons) into a
/// partition map suitable for `eval` metrics.
fn clusters_to_partition(clusters: &[Vec<usize>], names: &[&str]) -> LabelMap {
    let mut partition = LabelMap::new();
    for (label, members) in clusters.iter().enumerate() {
        for &idx in members {
            partition.insert(names[idx].to_string(), label as u32);
        }
    }
    partition
}

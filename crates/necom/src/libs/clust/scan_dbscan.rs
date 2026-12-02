//! DBSCAN epsilon scanning with internal clustering metrics.

use crate::libs::clust::dbscan::Dbscan;
use crate::libs::cut::scan::MAX_SCAN_STEPS;
use crate::libs::eval::{davies_bouldin_distance_score, silhouette_score, LabelMap};
use crate::libs::pairmat::NamedMatrix;
use anyhow::Result;

/// Internal metrics for one epsilon value.
pub struct ScanRow {
    /// Epsilon value.
    pub eps: f32,
    /// Number of clusters, excluding noise.
    pub clusters: usize,
    /// Number of noise points.
    pub noise: usize,
    /// Silhouette score.
    pub silhouette: f64,
    /// Davies-Bouldin index computed on the distance matrix.
    pub db_index: f64,
}

/// Criterion for selecting the best epsilon.
pub enum EpsCriterion {
    /// Highest silhouette score.
    Silhouette,
    /// Most clusters.
    MaxClusters,
    /// Least noise.
    MinNoise,
}

impl EpsCriterion {
    /// Parse a criterion name used by the CLI value parser.
    pub fn parse(name: &str) -> Result<Self> {
        match name {
            "silhouette" => Ok(Self::Silhouette),
            "max-clusters" => Ok(Self::MaxClusters),
            "min-noise" => Ok(Self::MinNoise),
            _ => anyhow::bail!("unknown eps criterion: {}", name),
        }
    }

    fn score(&self, row: &ScanRow) -> f64 {
        match self {
            Self::Silhouette => {
                if row.silhouette.is_nan() {
                    f64::NEG_INFINITY
                } else {
                    row.silhouette
                }
            }
            Self::MaxClusters => row.clusters as f64,
            Self::MinNoise => -(row.noise as f64),
        }
    }
}

/// Expand a scan range into epsilon values, including the explicit endpoint.
pub fn eps_values(start: f64, end: f64, step: f64) -> Result<Vec<f32>> {
    let n_steps_f = ((end - start) / step).floor();
    if !n_steps_f.is_finite() || n_steps_f < 0.0 || n_steps_f >= MAX_SCAN_STEPS as f64 {
        anyhow::bail!(
            "scan range too large: start={}, end={}, step={} (maximum {} steps)",
            start,
            end,
            step,
            MAX_SCAN_STEPS
        );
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
pub fn scan(
    matrix: &NamedMatrix,
    eps_values: &[f32],
    min_points: usize,
) -> Result<Vec<ScanRow>> {
    let names = matrix.get_names();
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
/// partition map suitable for `libs::eval` metrics.
fn clusters_to_partition(clusters: &[Vec<usize>], names: &[&String]) -> LabelMap {
    let mut partition = LabelMap::new();
    for (label, members) in clusters.iter().enumerate() {
        for &idx in members {
            partition.insert(names[idx].clone(), label as u32);
        }
    }
    partition
}

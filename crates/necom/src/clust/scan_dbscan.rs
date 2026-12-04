//! DBSCAN epsilon scanning with internal clustering metrics.

use crate::clust::Dbscan;
use crate::error::Result;
use crate::eval::{davies_bouldin_distance_score, silhouette_score, LabelMap};
use crate::pairmat::NamedMatrix;
use crate::scan::ScanRange;

/// Internal metrics for one epsilon value.
///
/// `#[non_exhaustive]`: the metric set follows `eval`'s and may grow.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    /// Every criterion, in the order the command line lists them.
    pub const ALL: [EpsCriterion; 3] = [
        EpsCriterion::Silhouette,
        EpsCriterion::MaxClusters,
        EpsCriterion::MinNoise,
    ];

    /// Canonical name, as accepted on the command line (`max-clusters`, not
    /// `maxclusters`).
    pub fn name(self) -> &'static str {
        match self {
            EpsCriterion::Silhouette => "silhouette",
            EpsCriterion::MaxClusters => "max-clusters",
            EpsCriterion::MinNoise => "min-noise",
        }
    }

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

impl std::str::FromStr for EpsCriterion {
    type Err = crate::Error;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "silhouette" => Ok(EpsCriterion::Silhouette),
            "max-clusters" | "max_clusters" | "maxclusters" => {
                Ok(EpsCriterion::MaxClusters)
            }
            "min-noise" | "min_noise" | "minnoise" => Ok(EpsCriterion::MinNoise),
            _ => Err(crate::Error::UnknownVariant {
                kind: "eps criterion",
                value: s.to_string(),
            }),
        }
    }
}

impl std::fmt::Display for EpsCriterion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// Expand a scan range into epsilon values, including the explicit endpoint.
///
/// This is a thin `f64` -> `f32` wrapper over [`ScanRange`]: the range rules
/// live in [`crate::scan`], and the only thing specific to DBSCAN is the
/// precision at which the thresholds are used.
///
/// # Errors
///
/// Returns an error if [`ScanRange::new`] rejects the range (non-finite
/// bounds, `start > end`, non-positive step, or too many steps).
pub fn eps_values(start: f64, end: f64, step: f64) -> Result<Vec<f32>> {
    Ok(ScanRange::new(start, end, step)?
        .values()
        .into_iter()
        .map(|value| value as f32)
        .collect())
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

/// Header of the `clust scan-dbscan` summary table.
pub const SCAN_TABLE_HEADER: &str = "Epsilon\tClusters\tNoise\tSilhouette\tDBIndex\n";

/// Render the `clust scan-dbscan` summary table: header plus one row per
/// epsilon.
///
/// The column layout is documented in `help/clust/scan-dbscan.md`, so the
/// header and the per-cell formatting live here rather than in the command.
pub fn format_scan_table(rows: &[ScanRow]) -> String {
    let mut out = String::with_capacity(SCAN_TABLE_HEADER.len() + rows.len() * 40);
    out.push_str(SCAN_TABLE_HEADER);
    for row in rows {
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\n",
            format_eps(row.eps),
            row.clusters,
            row.noise,
            format_metric(row.silhouette),
            format_metric(row.db_index)
        ));
    }
    out
}

/// Format a metric value, emitting `NA` when it has no value.
fn format_metric(value: Option<f64>) -> String {
    match value {
        Some(v) if v.is_finite() => format!("{}", v),
        _ => "NA".to_string(),
    }
}

/// Format an eps value for output using the shortest round-trip form, so that
/// f32 drift does not leak into the table and tiny positive values never print
/// as `0`.
fn format_eps(value: f32) -> String {
    format!("{}", value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eps_criterion_names_round_trip() {
        for criterion in EpsCriterion::ALL {
            assert_eq!(criterion.to_string(), criterion.name());
            assert_eq!(criterion.name().parse::<EpsCriterion>().unwrap(), criterion);
        }
    }

    #[test]
    fn eps_criterion_accepts_underscored_spellings() {
        // The CLI used to list only the dashed forms, but the flag values are
        // typed by hand and both spellings are unambiguous.
        assert_eq!(
            "max_clusters".parse::<EpsCriterion>().unwrap(),
            EpsCriterion::MaxClusters
        );
        assert_eq!(
            "Min-Noise".parse::<EpsCriterion>().unwrap(),
            EpsCriterion::MinNoise
        );
    }

    #[test]
    fn eps_criterion_rejects_unknown_names() {
        let err = "bogus".parse::<EpsCriterion>().unwrap_err();
        assert!(
            err.to_string().contains("eps criterion"),
            "unexpected message: {err}"
        );
    }

    #[test]
    fn format_scan_table_matches_cli_bytes() {
        let rows = vec![
            ScanRow {
                eps: 0.5,
                clusters: 3,
                noise: 1,
                silhouette: Some(0.25),
                db_index: None,
            },
            ScanRow {
                eps: 1.0,
                clusters: 2,
                noise: 0,
                silhouette: None,
                db_index: Some(f64::INFINITY),
            },
        ];
        assert_eq!(
            format_scan_table(&rows),
            "Epsilon\tClusters\tNoise\tSilhouette\tDBIndex\n\
             0.5\t3\t1\t0.25\tNA\n\
             1\t2\t0\tNA\tNA\n"
        );
    }
}

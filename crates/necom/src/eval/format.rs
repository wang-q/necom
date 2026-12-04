//! Output formatting helpers for clustering evaluation metrics.
//!
//! The text produced here is a stable output contract: changing metric names,
//! column order, or separators is a breaking change.

use super::coordinates::Coordinates;
use super::distance::davies_bouldin_distance_score;
use super::distance::DistanceMatrix;
use super::pairwise::Metrics;
use super::LabelMap;
use super::{
    ball_hall_score, c_index_score, calinski_harabasz_score, davies_bouldin_score,
    dunn_score, gamma_score, pbm_score, silhouette_score, tau_score,
    wemmert_gancarski_score, xie_beni_score,
};
use std::fmt::Write as _;

/// External (pairwise) evaluation metric names, in output column order.
pub const EXTERNAL_METRIC_NAMES: &[&str] = &[
    "ari",
    "ami",
    "homogeneity",
    "completeness",
    "v_measure",
    "fmi",
    "nmi",
    "mi",
    "ri",
    "jaccard",
    "precision",
    "recall",
];

/// Distance-based evaluation metric names, in output column order.
pub const DISTANCE_METRIC_NAMES: &[&str] = &[
    "silhouette",
    "dunn",
    "c_index",
    "gamma",
    "tau",
    "davies_bouldin",
];

/// Coordinate-based evaluation metric names, in output column order.
pub const COORD_METRIC_NAMES: &[&str] = &[
    "davies_bouldin",
    "calinski_harabasz",
    "pbm",
    "ball_hall",
    "xie_beni",
    "wemmert_gancarski",
];

/// External metric values from a Metrics struct, in EXTERNAL_METRIC_NAMES order.
///
/// A metric that was not computed is `None`; see [`format_metrics_row`].
pub fn external_metric_values(m: &Metrics) -> Vec<Option<f64>> {
    vec![
        m.ari,
        m.ami,
        m.homogeneity,
        m.completeness,
        m.v_measure,
        m.fmi,
        m.nmi,
        m.mi,
        m.ri,
        m.jaccard,
        m.precision,
        m.recall,
    ]
}

/// Distance-based metric values, in DISTANCE_METRIC_NAMES order.
///
/// A metric that cannot be computed is `None`; see [`format_metrics_row`].
pub fn distance_metric_values(
    partition: &LabelMap,
    dist_mat: &dyn DistanceMatrix,
) -> Vec<Option<f64>> {
    vec![
        silhouette_score(partition, dist_mat),
        dunn_score(partition, dist_mat),
        c_index_score(partition, dist_mat),
        gamma_score(partition, dist_mat),
        tau_score(partition, dist_mat),
        davies_bouldin_distance_score(partition, dist_mat),
    ]
}

/// Coordinate-based metric values, in COORD_METRIC_NAMES order.
///
/// A metric that cannot be computed is `None`; see [`format_metrics_row`].
pub fn coord_metric_values(
    partition: &LabelMap,
    coords: &Coordinates,
) -> Vec<Option<f64>> {
    vec![
        davies_bouldin_score(partition, coords),
        calinski_harabasz_score(partition, coords),
        pbm_score(partition, coords),
        ball_hall_score(partition, coords),
        xie_beni_score(partition, coords),
        wemmert_gancarski_score(partition, coords),
    ]
}

/// Format a slice of optional values as tab-separated `{:.6}` strings.
///
/// `None` is emitted as `NA`, as is a non-finite value (`NaN`, `+Infinity`,
/// `-Infinity`). The metrics in this module report "no value" as `None`, so the
/// main path only ever sees `None`; the `is_finite` guard stays because the
/// matrix-comparison path (`necom mat compare`) can still produce `Inf` for a
/// degenerate ratio. Either way downstream TSV consumers (pandas, awk, R) never
/// see bare `NaN`/`inf` literals.
pub fn format_metrics_row(values: &[Option<f64>]) -> String {
    let mut out = String::with_capacity(values.len() * 16);
    for (i, v) in values.iter().enumerate() {
        if i > 0 {
            out.push('\t');
        }
        match v {
            // Writing to a String never fails; ignore the Result.
            Some(v) if v.is_finite() => {
                let _ = write!(out, "{:.6}", v);
            }
            _ => out.push_str("NA"),
        }
    }
    out
}

/// Header of the `eval compare` tree-pair table.
pub const TREE_PAIR_HEADER: &str = "Tree1\tTree2\tRF_Dist\tWRF_Dist\tKF_Dist\n";

/// Render one row of the `eval compare` table.
///
/// `i` and `j` are 0-based tree indices as the command iterates them; the table
/// prints them 1-based, which is what the CLI always did. The three metric
/// strings come from `phylo::cmp::compute_tree_metrics` already formatted, so
/// this only assembles the row.
pub fn format_tree_pair_row(
    i: usize,
    j: usize,
    metrics: &(String, String, String),
) -> String {
    format!(
        "{}\t{}\t{}\t{}\t{}\n",
        i + 1,
        j + 1,
        metrics.0,
        metrics.1,
        metrics.2
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_metrics_row_basic() {
        let values = vec![Some(1.0), Some(2.5), Some(4.5678)];
        assert_eq!(format_metrics_row(&values), "1.000000\t2.500000\t4.567800");
    }

    #[test]
    fn test_format_metrics_row_empty() {
        let values: Vec<Option<f64>> = vec![];
        assert_eq!(format_metrics_row(&values), "");
    }

    #[test]
    fn test_format_metrics_row_negative_and_large() {
        let values = vec![Some(-0.1234567), Some(1e9 + 0.5)];
        assert_eq!(format_metrics_row(&values), "-0.123457\t1000000000.500000");
    }

    #[test]
    fn test_format_metrics_row_none_and_non_finite() {
        let values = vec![
            None,
            Some(f64::NAN),
            Some(1.5),
            Some(f64::INFINITY),
            Some(f64::NEG_INFINITY),
        ];
        assert_eq!(format_metrics_row(&values), "NA\tNA\t1.500000\tNA\tNA");
    }

    #[test]
    fn test_format_metrics_row_negative_zero() {
        // Rust's `{:.6}` preserves the sign of -0.0, emitting "-0.000000".
        // This is harmless for downstream TSV consumers (awk/pandas treat
        // -0.0 == 0.0 numerically) and consistent with C printf behavior.
        let values = vec![Some(-0.0), Some(0.0)];
        assert_eq!(format_metrics_row(&values), "-0.000000\t0.000000");
    }

    #[test]
    fn test_format_tree_pair_row_is_one_based() {
        // Indices stay 0-based across the library; only the printed table is
        // 1-based, which is what the CLI has always emitted.
        let metrics = ("1".to_string(), "2".to_string(), "3".to_string());
        assert_eq!(format_tree_pair_row(0, 1, &metrics), "1\t2\t1\t2\t3\n");
        assert_eq!(
            TREE_PAIR_HEADER,
            "Tree1\tTree2\tRF_Dist\tWRF_Dist\tKF_Dist\n"
        );
    }
}

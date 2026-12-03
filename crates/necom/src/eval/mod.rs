//! Clustering evaluation metrics.
//!
//! Distance- and coordinate-based metrics report "no value" as `None`, never as
//! a plausible-looking number: a missing sample, a single-cluster partition,
//! zero within-cluster scatter, or a divergent ratio all produce `None`, and
//! the text formatters render it as `NA`. Output therefore never fabricates a
//! `0.0` (or a stand-in `NaN`/`Infinity`) for a computation that failed.
//!
//! The external metrics ([`evaluate`] and [`evaluate_overlap`]) always return a
//! value for a valid pair of partitions. Their degenerate cases follow the
//! scikit-learn conventions rather than returning `None`: two identical
//! single-cluster partitions score `1.0`. Genuine input mistakes stay `Err`:
//! partitions that label different sample sets ([`evaluate`]) and partitions
//! with no shared sample ([`evaluate_overlap`]).
//! A partition sample missing from the supplied distance matrix or coordinates
//! is `None` instead; the CLI rejects that case up front by checking coverage
//! before it calls a metric. That keeps "the number is unavailable" separable
//! from "the question was malformed".
//!
//! # Core metrics vs. orchestration
//!
//! The metric functions are the interface this module exists for:
//! [`evaluate`], [`silhouette_score`], [`davies_bouldin_score`], and the rest
//! take plain data and return a number (or `None`).
//!
//! [`EvalTarget`], [`run_single`], and [`run_batch`] sit one level above them.
//! They exist so the CLI can format a metric table without re-deriving which
//! metric belongs to which input kind, and so headers and `NA` rendering stay
//! in one place. They are convenience wrappers: what they write is exactly what
//! the metric functions return, and a program that wants a different table
//! layout should call the metrics directly rather than post-process the text.
//!
//! # Example
//!
//! Compare two partitions that group the same samples but name their clusters
//! differently — the metrics are label-invariant:
//!
//! ```
//! use necom::eval::{evaluate, load_partition_from_reader, PartitionFormat};
//!
//! let truth = "1\tA\n1\tB\n2\tC\n2\tD\n";
//! let pred = "x\tA\nx\tB\ny\tC\ny\tD\n";
//!
//! let p1 = load_partition_from_reader(pred.as_bytes(), PartitionFormat::Pair)?;
//! let p2 = load_partition_from_reader(truth.as_bytes(), PartitionFormat::Pair)?;
//!
//! let metrics = evaluate(&p1, &p2)?;
//! assert_eq!(metrics.ari, Some(1.0));
//! # Ok::<(), necom::Error>(())
//! ```

mod coordinates;
mod distance;
mod format;
mod pairwise;
mod partition;

pub use coordinates::{
    ball_hall_score, calinski_harabasz_score, davies_bouldin_score, pbm_score,
    wemmert_gancarski_score, xie_beni_score, Coordinates,
};
pub use distance::{
    c_index_score, davies_bouldin_distance_score, dunn_score, gamma_score,
    silhouette_score, tau_score, DistanceMatrix, TreeDistance,
};
pub use format::{
    coord_metric_values, distance_metric_values, external_metric_values,
    format_metrics_row, COORD_METRIC_NAMES, DISTANCE_METRIC_NAMES,
    EXTERNAL_METRIC_NAMES,
};
pub use pairwise::{evaluate, evaluate_overlap, Metrics};
pub use partition::{
    load_batch_partitions, load_batch_partitions_from_reader, load_partition,
    load_partition_from_reader, remove_singletons, PartitionFormat,
};

use crate::error::{Error, Result};
use std::collections::HashMap;
use std::fmt;
use std::io::Write;

/// Item name -> cluster label.
pub type LabelMap = HashMap<String, u32>;

/// Evaluation target (clap-free). The caller loads resources and constructs
/// this enum; `run_single`/`run_batch` consume it.
///
/// This is a dispatch helper, not a data model: each variant borrows the input
/// that the corresponding metric family needs. Call the metric functions
/// directly when the output format is not `run_single`'s.
#[non_exhaustive]
pub enum EvalTarget<'a> {
    /// External partition for ARI/AMI/V-Measure.
    External(&'a LabelMap),
    /// Distance matrix for silhouette/dunn/etc.
    Matrix(&'a dyn DistanceMatrix),
    /// Coordinates for davies-bouldin/etc.
    Coords(&'a Coordinates),
}

impl fmt::Debug for EvalTarget<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::External(labels) => f.debug_tuple("External").field(labels).finish(),
            // `dyn DistanceMatrix` has no `Debug` bound; the trait object is
            // named rather than skipped so the output stays self-explanatory.
            Self::Matrix(_) => f.write_str("Matrix(<dyn DistanceMatrix>)"),
            Self::Coords(coords) => f.debug_tuple("Coords").field(coords).finish(),
        }
    }
}

/// Run single evaluation of `p1` against `target`. Writes header + one row.
///
/// The row is the tab-separated text form of the metric values, with `NA` for
/// `None`; nothing is computed here that the metric functions do not already
/// return.
///
/// # Errors
///
/// Returns an error if an external evaluation rejects the pair of partitions
/// (different sample sets, or no shared sample), or if `writer` fails.
pub fn run_single<W: Write>(
    p1: &LabelMap,
    target: EvalTarget<'_>,
    writer: &mut W,
) -> Result<()> {
    match target {
        EvalTarget::External(p2) => {
            let metrics = evaluate(p1, p2)?;
            writeln!(writer, "{}", EXTERNAL_METRIC_NAMES.join("\t"))?;
            writeln!(
                writer,
                "{}",
                format_metrics_row(&external_metric_values(&metrics))
            )?;
        }
        EvalTarget::Matrix(d) => {
            let values = distance_metric_values(p1, d);
            writeln!(writer, "{}", DISTANCE_METRIC_NAMES.join("\t"))?;
            writeln!(writer, "{}", format_metrics_row(&values))?;
        }
        EvalTarget::Coords(c) => {
            let values = coord_metric_values(p1, c);
            writeln!(writer, "{}", COORD_METRIC_NAMES.join("\t"))?;
            writeln!(writer, "{}", format_metrics_row(&values))?;
        }
    }
    Ok(())
}

/// Run batch evaluation. Writes a dynamic header (Group + each target's metric
/// names) followed by one row per batch group.
///
/// One group's external target failing is an error for the whole run: the
/// message names the group, so a partially written table never looks complete.
///
/// # Errors
///
/// Returns an error if `targets` is empty, if an external evaluation rejects a
/// group's partitions, or if `writer` fails.
pub fn run_batch<W: Write>(
    batches: Vec<(String, LabelMap)>,
    targets: &[EvalTarget<'_>],
    writer: &mut W,
) -> Result<()> {
    if targets.is_empty() {
        return Err(Error::InvalidParameter(
            "at least one evaluation target required".to_string(),
        ));
    }

    let mut header: Vec<&str> = vec!["Group"];
    for t in targets {
        match t {
            EvalTarget::External(_) => header.extend_from_slice(EXTERNAL_METRIC_NAMES),
            EvalTarget::Matrix(_) => header.extend_from_slice(DISTANCE_METRIC_NAMES),
            EvalTarget::Coords(_) => header.extend_from_slice(COORD_METRIC_NAMES),
        }
    }
    writeln!(writer, "{}", header.join("\t"))?;

    for (group, p1) in batches {
        let mut cells: Vec<String> = Vec::with_capacity(targets.len());
        for t in targets {
            match t {
                EvalTarget::External(p2) => {
                    // Name the group: a bare `evaluate` error would not say
                    // which batch entry failed.
                    let metrics = evaluate(&p1, p2)
                        .map_err(|e| e.context(format!("group {group}")))?;
                    cells.push(format_metrics_row(&external_metric_values(&metrics)));
                }
                EvalTarget::Matrix(d) => {
                    let values = distance_metric_values(&p1, *d);
                    cells.push(format_metrics_row(&values));
                }
                EvalTarget::Coords(c) => {
                    let values = coord_metric_values(&p1, c);
                    cells.push(format_metrics_row(&values));
                }
            }
        }
        let mut row = Vec::with_capacity(cells.len() + 1);
        row.push(group);
        row.extend(cells);
        writeln!(writer, "{}", row.join("\t"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;

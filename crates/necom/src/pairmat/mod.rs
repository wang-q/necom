//! A *symmetric* scoring matrix to be used for clustering.
//!
//! Three containers, one layout: [`CondensedMatrix`] (unnamed `f32` distances),
//! [`NamedMatrix`] (same, plus row/column names), and [`ScoringMatrix`] (any
//! `Copy` value, diagonal included). All store only one triangle, and all are
//! read through [`MatrixView`].
//!
//! # Example
//!
//! ```
//! use necom::pairmat::{CondensedMatrix, NamedMatrix};
//!
//! // Unnamed: condensed upper triangle for three items.
//! let mut matrix = CondensedMatrix::from_vec(3, vec![1.0, 4.0, 4.0])?;
//! assert_eq!(matrix.get(0, 1), Some(1.0));
//! assert_eq!(matrix.get(1, 0), Some(1.0)); // symmetric
//!
//! // Named: build a pair table from a 3-column TSV.
//! let tsv = "A\tB\t1\nA\tC\t4\nB\tC\t4\n";
//! let named = NamedMatrix::from_pair_scores_reader(tsv.as_bytes(), 0.0, 0.0)?;
//! assert_eq!(named.names(), vec!["A", "B", "C"]);
//! assert_eq!(named.get_by_name("C", "A"), Some(4.0));
//! # Ok::<(), necom::Error>(())
//! ```
//!
//! The `same` / `missing` fill values must be finite: they are copied into every
//! unset cell, so a `NaN` or `inf` default would silently poison the whole
//! matrix instead of failing at the loader.

mod condensed;
mod named;
mod output;
mod scoring;
mod transform;

pub use condensed::CondensedMatrix;
pub(crate) use condensed::{condensed_index, condensed_len};
pub use named::NamedMatrix;
pub use output::{
    check_strict_names, extract_common_lower_triangle, format_score_table,
    write_pair_row, write_pair_scores, write_phylip_matrix, write_subset, MatrixFormat,
    NonFiniteToken, SCORE_TABLE_HEADER,
};
pub use scoring::ScoringMatrix;
pub use transform::{transform_matrix, TransformMethod, TransformSpec};

/// One parsed pairwise entry: `(row index, col index, score)`.
pub(crate) type PairScoreEntry = (usize, usize, f32);

/// Reject non-finite `same` / `missing` fill values.
///
/// Both are written into every cell without an explicit pair, so a `NaN` or
/// `inf` gets copied across the whole matrix and every downstream comparison
/// against it becomes `false` — a wrong answer that looks like data. The
/// pairwise loaders are the only place that knows these two numbers are fill
/// values, so the check lives here rather than in each caller.
pub(crate) fn ensure_finite_fill(same: f32, missing: f32) -> crate::error::Result<()> {
    if !same.is_finite() {
        return Err(crate::error::Error::InvalidParameter(format!(
            "same default must be a finite number, got {same}"
        )));
    }
    if !missing.is_finite() {
        return Err(crate::error::Error::InvalidParameter(format!(
            "missing default must be a finite number, got {missing}"
        )));
    }
    Ok(())
}

/// Whether two scores for the same pair should be reported as conflicting.
///
/// `f32`'s `PartialEq` says `NaN != NaN`, so a plain `a != b` would warn on
/// every duplicate `NaN` pair. `total_cmp` orders `NaN` against `NaN` as equal
/// while still separating `NaN` from any number, which is what the
/// last-value-wins readers document.
pub(crate) fn scores_conflict(a: f32, b: f32) -> bool {
    a.total_cmp(&b) != std::cmp::Ordering::Equal
}

/// Parse a 3-column pairwise TSV into `(names, entries)`.
///
/// Shared by `NamedMatrix::from_pair_scores_reader` and
/// `ScoringMatrix::from_pair_scores_reader` so the two loaders agree on what
/// counts as a malformed line, on the `log::warn` wording, and on the
/// first-seen name order. `entries[i] = (row, col, score)` indexes into
/// `names`; duplicate detection stays with the caller because the two matrices
/// report it differently.
pub(crate) fn parse_pair_scores<R: std::io::BufRead>(
    reader: R,
) -> crate::error::Result<(Vec<String>, Vec<PairScoreEntry>)> {
    use indexmap::IndexSet;

    let mut names = IndexSet::new();
    let mut entries: Vec<PairScoreEntry> = Vec::new();

    for line in reader.lines() {
        let line = line?;
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').map(str::trim).collect();
        if fields.len() < 3 {
            log::warn!(
                "skipping malformed pairwise line (expected 3 tab-separated fields): {}",
                line
            );
            continue;
        }
        if fields.len() > 3 {
            log::warn!(
                "pairwise line contains {} extra column(s); ignoring: {}",
                fields.len() - 3,
                line
            );
        }

        let n1 = fields[0].to_string();
        let n2 = fields[1].to_string();
        if n1.is_empty() || n2.is_empty() {
            log::warn!("skipping pairwise line with empty sequence name: {}", line);
            continue;
        }
        let score: f32 = match fields[2].parse() {
            Ok(v) => v,
            Err(e) => {
                log::warn!(
                    "skipping pairwise line with invalid score ({}): {}",
                    e,
                    line
                );
                continue;
            }
        };

        let (i1, _) = names.insert_full(n1);
        let (i2, _) = names.insert_full(n2);
        entries.push((i1, i2, score));
    }

    Ok((names.into_iter().collect(), entries))
}

/// A read-only view of a square symmetric matrix.
///
/// Provides the minimal interface required by clustering algorithms: matrix size
/// and symmetric element access.
///
/// # Implementor contract
///
/// The trait is deliberately open: `necom` does not seal it, so a downstream
/// crate can adapt its own storage. An implementation must keep these
/// invariants, because generic algorithms rely on them instead of re-checking
/// each cell:
///
/// - `size()` is the side length of a square matrix; every index passed to
///   `get` / `get_or` is `< size()`. Implementations must not panic on such an
///   index.
/// - `get(row, col)` reports only whether a cell has a value: `Some` for a
///   cell the matrix defines, `None` for "no value" and for any out-of-bounds
///   index. A cell can be defined without being stored: `CondensedMatrix`
///   reports its zero diagonal as `Some(0.0)`.
/// - `get_or(row, col)` never panics; when the cell has no value it returns the
///   default the implementation declares (see below).
/// - `get` and `get_or` must agree: a cell where `get` returns `None` may only
///   yield the declared default from `get_or`, never fabricated data.
/// - Symmetry is a property of the data, not a requirement of the trait. An
///   algorithm that needs a symmetric matrix checks it itself.
///
/// Three implementations ship with the crate: [`NamedMatrix`] (default `0.0`),
/// [`CondensedMatrix`] (default `0.0`; the diagonal reads back as `0.0` rather
/// than as "no value") and [`ScoringMatrix`] (explicit `same` / `missing`
/// values).
pub trait MatrixView<T = f32>
where
    T: Copy,
{
    /// Number of rows/columns in the matrix.
    fn size(&self) -> usize;

    /// Get the value at `(row, col)`, or `None` when the cell has no value:
    /// out of bounds, or a cell the implementation leaves undefined.
    ///
    /// The matrix is symmetric, so `get(row, col)` equals `get(col, row)`.
    fn get(&self, row: usize, col: usize) -> Option<T>;

    /// The value algorithms use when a cell has no value.
    ///
    /// Each implementation declares its own default (`ScoringMatrix`'s `same` /
    /// `missing`, or `0.0` for `NamedMatrix`). Generic algorithms must read this
    /// rather than inventing a fallback of their own.
    fn get_or(&self, row: usize, col: usize) -> T;
}

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader};

use super::MatrixView;
use crate::error::{Error, Result};

/// Linear index into the lower triangle of an N×N matrix **including** the diagonal.
///
/// Assumes `i <= j`. The index is independent of `N`, so entries inserted before
/// the matrix size is known remain valid after the inferred size grows.
fn condensed_index_with_diag(i: usize, j: usize) -> usize {
    debug_assert!(i <= j, "condensed_index_with_diag requires i <= j");
    j * (j + 1) / 2 + i
}

/// Inverse of [`condensed_index_with_diag`]: `key -> (i, j)` with `i <= j`.
///
/// `j` is the largest integer whose row starts at or before `key`, i.e.
/// `floor((sqrt(8k + 1) - 1) / 2)`. The square root is taken in `u128` with the
/// integer `isqrt` so `8k + 1` cannot overflow at the top of `usize`, and so no
/// float rounding can pick the wrong row.
fn index_to_pair(key: usize) -> (usize, usize) {
    // Both products overflow `usize` near the top of the range, so the
    // arithmetic stays in `u128`; `isqrt` is exact, unlike a float square root
    // that could land one row off.
    let k = key as u128;
    let root = (k * 8 + 1).isqrt();
    let j = ((root - 1) / 2) as usize;
    let i = (k - (j as u128) * (j as u128 + 1) / 2) as usize;
    (i, j)
}

/// Reject a stored value that is not finite, naming the pair.
///
/// `data` is keyed by [`condensed_index_with_diag`]; only explicitly written
/// cells can appear, because `ensure_finite_fill` has already rejected
/// non-finite `same` / `missing` defaults. Keys are sorted before the check so
/// the reported cell is deterministic when several are bad.
fn ensure_scoring_cells_finite(
    names: &[String],
    data: &HashMap<usize, f32>,
) -> Result<()> {
    let mut keys: Vec<usize> = data.keys().copied().collect();
    keys.sort_unstable();
    for key in keys {
        let value = data[&key];
        if value.is_finite() {
            continue;
        }
        let (i, j) = index_to_pair(key);
        let name_at =
            |idx: usize| names.get(idx).map(String::as_str).unwrap_or("<unnamed>");
        return Err(Error::InvalidParameter(format!(
            "matrix cell ('{}', '{}') is not finite: {value}",
            name_at(i),
            name_at(j)
        )));
    }
    Ok(())
}

/// A symmetric scoring matrix parameterized over the value type `T`.
///
/// Internally stores only the lower triangle (including the diagonal) using a
/// single compressed `usize` key, reducing per-entry overhead compared to a
/// `(usize, usize)` tuple key.
#[derive(Debug, Clone)]
pub struct ScoringMatrix<T> {
    size: Option<usize>,
    same: Option<T>,
    missing: Option<T>,
    data: HashMap<usize, T>,
    max_index: usize,
}

impl<T> Default for ScoringMatrix<T>
where
    T: Default + Copy,
{
    fn default() -> Self {
        Self::new()
    }
}

impl<T> ScoringMatrix<T>
where
    T: Default + Copy,
{
    /// Creates a new empty matrix with default values.
    ///
    /// ```
    /// # use necom::pairmat::ScoringMatrix;
    /// let matrix: ScoringMatrix<i32> = ScoringMatrix::new();
    /// assert_eq!(matrix.get(0, 0), None);   // nothing stored yet
    /// assert_eq!(matrix.get_or(0, 0), 0);   // falls back to T::default()
    /// ```
    pub fn new() -> Self {
        ScoringMatrix {
            size: None,
            same: None,
            missing: None,
            data: HashMap::new(),
            max_index: 0,
        }
    }

    /// Creates a new matrix with specified default values.
    ///
    /// ```
    /// # use necom::pairmat::ScoringMatrix;
    /// let matrix = ScoringMatrix::with_defaults(0.0, -1.0);
    /// assert_eq!(matrix.get(0, 0), None);
    /// assert_eq!(matrix.get_or(0, 0), 0.0);    // same value
    /// assert_eq!(matrix.get_or(0, 1), -1.0);   // missing value
    /// ```
    pub fn with_defaults(same: T, missing: T) -> Self {
        ScoringMatrix {
            size: None,
            same: Some(same),
            missing: Some(missing),
            data: HashMap::new(),
            max_index: 0,
        }
    }

    /// Creates a new matrix with specified size and default values.
    ///
    /// ```
    /// # use necom::pairmat::ScoringMatrix;
    /// let matrix = ScoringMatrix::with_size_and_defaults(3, 1.0, 0.0);
    /// assert_eq!(matrix.size(), 3);
    /// assert_eq!(matrix.get_or(0, 0), 1.0);    // same value
    /// assert_eq!(matrix.get_or(0, 1), 0.0);    // missing value
    /// ```
    pub fn with_size_and_defaults(size: usize, same: T, missing: T) -> Self {
        ScoringMatrix {
            size: Some(size),
            same: Some(same),
            missing: Some(missing),
            data: HashMap::new(),
            max_index: 0,
        }
    }

    /// Effective matrix size: the declared size if set, otherwise inferred from
    /// the largest index seen by `set`.
    pub fn size(&self) -> usize {
        self.size.unwrap_or(self.max_index + 1)
    }

    /// Sets a fixed size for the matrix.
    ///
    /// # Errors
    ///
    /// Bails if entries have already been stored with indices larger than or
    /// equal to `size`, because those entries would become invisible to `get`.
    pub fn set_size(&mut self, size: usize) -> Result<()> {
        if self.max_index >= size && !self.data.is_empty() {
            return Err(Error::InvalidParameter(format!(
                "set_size({size}) called but entries with index {} already exist",
                self.max_index
            )));
        }
        self.size = Some(size);
        Ok(())
    }

    /// Stores `value` at `(row, col)`.
    ///
    /// The matrix is symmetric, so `set(row, col, v)` is equivalent to
    /// `set(col, row, v)`. If the matrix size has not been set, it is inferred
    /// from the largest column index seen so far (`max_index + 1`).
    ///
    /// # Errors
    ///
    /// When the size has been fixed via [`set_size`](Self::set_size) and either
    /// index is out of bounds, the write is rejected.
    pub fn set(&mut self, row: usize, col: usize, value: T) -> Result<()> {
        let (i, j) = if row <= col { (row, col) } else { (col, row) };

        match self.size {
            Some(n) if i >= n || j >= n => {
                return Err(Error::InvalidParameter(format!(
                    "index ({row}, {col}) out of bounds for a {n}x{n} matrix"
                )))
            }
            Some(_) => {}
            // Dynamic size: infer from the largest index seen so far.
            None => self.max_index = self.max_index.max(j),
        }

        let key = condensed_index_with_diag(i, j);
        self.data.insert(key, value);
        Ok(())
    }

    /// Gets the explicitly stored value at `(row, col)`.
    ///
    /// Returns `None` when either index is out of bounds or nothing was stored
    /// at that position. Use [`MatrixView::get_or`] to obtain the configured
    /// `same` / `missing` default instead.
    pub fn get(&self, row: usize, col: usize) -> Option<T> {
        let n = self.size();
        if row >= n || col >= n {
            return None;
        }
        let (i, j) = if row <= col { (row, col) } else { (col, row) };
        self.data.get(&condensed_index_with_diag(i, j)).copied()
    }

    /// Gets the value used by algorithms at `(row, col)`.
    ///
    /// Falls back to the configured `same` value on the diagonal and `missing`
    /// off it, then to `T::default()`. This is the default algorithms read; the
    /// defaults are declared here rather than baked into them.
    pub fn get_or(&self, row: usize, col: usize) -> T {
        if let Some(value) = self.get(row, col) {
            return value;
        }
        if row == col {
            self.same.unwrap_or_default()
        } else {
            self.missing.unwrap_or_default()
        }
    }
}

impl<T> MatrixView<T> for ScoringMatrix<T>
where
    T: Default + Copy,
{
    fn size(&self) -> usize {
        self.size()
    }

    fn get(&self, row: usize, col: usize) -> Option<T> {
        self.get(row, col)
    }

    fn get_or(&self, row: usize, col: usize) -> T {
        self.get_or(row, col)
    }
}

impl ScoringMatrix<f32> {
    /// Load a `ScoringMatrix<f32>` and ordered name list from a 3-column
    /// pairwise TSV read from `reader`.
    ///
    /// Self-pairs default to `same`; missing pairs default to `missing`.
    /// Parsed entries are stored as numeric indices rather than strings to keep
    /// peak memory low for large inputs.
    ///
    /// # Errors
    ///
    /// Returns an error if the reader fails, if `same` / `missing` is not a
    /// finite number (both are fill values for unset cells), or if a parsed
    /// score is not finite. Malformed rows, duplicate pairs, and conflicting
    /// scores are skipped or resolved last-value-wins with a warning rather
    /// than rejected; a non-finite score is **not** treated as malformed — it
    /// names the cell and fails, because skipping it would let `missing` stand
    /// in for the broken value.
    pub fn from_pair_scores_reader<R: BufRead>(
        reader: R,
        same: f32,
        missing: f32,
    ) -> Result<(Self, Vec<String>)> {
        super::ensure_finite_fill(same, missing)?;
        let (names, entries) = super::parse_pair_scores(reader)?;

        let size = names.len();
        let mut matrix = Self::with_size_and_defaults(size, same, missing);

        for (i1, i2, score) in entries {
            let (i, j) = if i1 <= i2 { (i1, i2) } else { (i2, i1) };
            let key = condensed_index_with_diag(i, j);
            if let Some(&existing) = matrix.data.get(&key) {
                // `scores_conflict` uses `total_cmp`, so NaN == NaN does not
                // warn while NaN vs finite does; see its unit test.
                if super::scores_conflict(existing, score) {
                    let name1 = &names[i];
                    let name2 = &names[j];
                    log::warn!(
                        "conflicting pairwise entry for ({}, {}): existing {} vs new {}; using last value",
                        name1,
                        name2,
                        existing,
                        score
                    );
                }
            }
            matrix.set(i1, i2, score)?;
        }

        ensure_scoring_cells_finite(&names, &matrix.data)?;
        Ok((matrix, names))
    }

    /// Load a `ScoringMatrix<f32>` and ordered name list from a 3-column
    /// pairwise TSV file.
    ///
    /// Self-pairs default to `same`; missing pairs default to `missing`.
    ///
    /// # Errors
    ///
    /// Returns an error if the file cannot be opened or read, or for any reason
    /// listed on [`ScoringMatrix::from_pair_scores_reader`] (including a
    /// non-finite score).
    pub fn from_pair_scores<P: AsRef<std::path::Path>>(
        infile: P,
        same: f32,
        missing: f32,
    ) -> Result<(Self, Vec<String>)> {
        let reader = BufReader::new(File::open(infile)?);
        Self::from_pair_scores_reader(reader, same, missing)
    }
}

#[cfg(test)]
mod tests {
    use super::{condensed_index_with_diag, index_to_pair};

    /// Alternative computation of the lower-triangular-with-diagonal index.
    ///
    /// Sums the number of stored elements in rows `0..j` (`j` elements before row `j`,
    /// each row `k` stores `k+1` elements) and adds `i`.
    fn expected_index(i: usize, j: usize) -> usize {
        assert!(i <= j, "expected_index requires i <= j");
        (0..j).map(|k| k + 1).sum::<usize>() + i
    }

    #[test]
    fn test_lower_triangular_index_correctness_n100() {
        const N: usize = 100;
        for j in 0..N {
            for i in 0..=j {
                let actual = condensed_index_with_diag(i, j);
                let expected = expected_index(i, j);
                assert_eq!(
                    actual, expected,
                    "index mismatch for ({}, {}): got {}, expected {}",
                    i, j, actual, expected
                );
            }
        }
    }

    #[test]
    fn test_lower_triangular_index_uniqueness_n100() {
        const N: usize = 100;
        let total = N * (N + 1) / 2;
        let mut seen = std::collections::HashSet::with_capacity(total);

        for j in 0..N {
            for i in 0..=j {
                let key = condensed_index_with_diag(i, j);
                assert!(
                    key < total,
                    "key {} for ({}, {}) is out of expected range [0, {})",
                    key,
                    i,
                    j,
                    total
                );
                assert!(seen.insert(key), "duplicate key {} for ({}, {})", key, i, j);
            }
        }

        assert_eq!(seen.len(), total, "expected {} unique keys", total);
    }

    #[test]
    fn test_lower_triangular_index_boundary_cases() {
        const N: usize = 100;

        // First diagonal element.
        assert_eq!(condensed_index_with_diag(0, 0), 0);

        // Last diagonal element.
        assert_eq!(condensed_index_with_diag(N - 1, N - 1), N * (N + 1) / 2 - 1);

        // First row, last column.
        assert_eq!(condensed_index_with_diag(0, N - 1), (N - 1) * N / 2);

        // Second-to-last row, last column.
        assert_eq!(
            condensed_index_with_diag(N - 2, N - 1),
            (N - 1) * N / 2 + (N - 2)
        );
    }

    #[test]
    fn test_lower_triangular_index_symmetry() {
        // Callers normalize (row, col) to (i, j) where i <= j before calling
        // condensed_index_with_diag. Verify both orderings produce the same key.
        let (row, col) = (3, 7);
        let (i, j) = if row <= col { (row, col) } else { (col, row) };
        let (i2, j2) = if col <= row { (col, row) } else { (row, col) };
        assert_eq!(
            condensed_index_with_diag(i, j),
            condensed_index_with_diag(i2, j2)
        );
    }

    #[test]
    fn test_lower_triangular_index_monotonicity() {
        // Within the same row j, key increases with i.
        for j in 1..100 {
            for i in 1..=j {
                assert!(
                    condensed_index_with_diag(i, j)
                        > condensed_index_with_diag(i - 1, j),
                    "index should increase with i at row {}",
                    j
                );
            }
        }

        // For the same diagonal position, key increases with j.
        for j in 1..100 {
            assert!(
                condensed_index_with_diag(j, j)
                    > condensed_index_with_diag(j - 1, j - 1),
                "diagonal index should increase with j at {}",
                j
            );
        }
    }
    #[test]
    fn test_index_to_pair_round_trip() {
        // Every key must invert to the pair it was built from, including the
        // first cell, each row boundary, and the last cell.
        const N: usize = 64;
        for j in 0..N {
            for i in 0..=j {
                let key = condensed_index_with_diag(i, j);
                assert_eq!(index_to_pair(key), (i, j), "key {} should invert", key);
            }
        }
        assert_eq!(index_to_pair(0), (0, 0));
        let last = condensed_index_with_diag(N - 1, N - 1);
        assert_eq!(index_to_pair(last), (N - 1, N - 1));
    }

    #[test]
    fn test_index_to_pair_survives_large_keys() {
        // `8k + 1` overflows `usize` near the top of the range, and
        // `j * (j + 1)` does too, so both sides of the identity are computed in
        // `u128`: the row must be the one whose span contains `key`.
        let key = usize::MAX;
        let (i, j) = index_to_pair(key);
        let k = key as u128;
        let start = (j as u128) * (j as u128 + 1) / 2;
        let next = (j as u128 + 1) * (j as u128 + 2) / 2;

        assert!(i <= j);
        assert!(start <= k && k < next, "row {j} does not contain {key}");
        assert_eq!(start + i as u128, k);
    }
}

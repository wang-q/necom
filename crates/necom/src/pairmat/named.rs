use std::collections::HashSet;
use std::io::{BufRead, BufReader};
use std::path::Path;

use indexmap::IndexMap;

use super::condensed::{condensed_index, CondensedMatrix};
use super::MatrixView;
use crate::error::{Error, Result};

/// Build a name-to-index map from a list of unique sequence names.
fn build_name_map(names: Vec<String>) -> Result<IndexMap<String, usize>> {
    let size = names.len();
    let mut map = IndexMap::with_capacity(size);
    for (i, name) in names.into_iter().enumerate() {
        if map.insert(name.clone(), i).is_some() {
            return Err(Error::DuplicateName {
                kind: "sequence name",
                name,
            });
        }
    }
    Ok(map)
}

/// Reject a matrix cell that is not finite, naming the pair.
///
/// Readers reject non-finite values as a whole-input error instead of skipping
/// the cell: a skipped pair silently falls back to `missing`, which turns a
/// broken value into a plausible-looking score. Construction APIs (`set`,
/// `set_diags`, `new_from_values`) stay permissive — the check belongs to the
/// file-reading boundary.
///
/// The diagonal lives in a separate `diags` vector, so it has to be checked
/// after `set_diags`; before that call `get(i, i)` reports `0.0`.
fn ensure_named_cells_finite(
    names: &IndexMap<String, usize>,
    matrix: &CondensedMatrix,
    diags: Option<&[f32]>,
) -> Result<()> {
    let name_at = |i: usize| {
        names
            .get_index(i)
            .map(|(name, _)| name.as_str())
            .unwrap_or("<unnamed>")
    };
    let size = matrix.size();
    for i in 0..size {
        for j in (i + 1)..size {
            let value = matrix.get(i, j).unwrap_or_default();
            if !value.is_finite() {
                return Err(Error::InvalidParameter(format!(
                    "matrix cell ('{}', '{}') is not finite: {value}",
                    name_at(i),
                    name_at(j)
                )));
            }
        }
    }
    if let Some(diags) = diags {
        for (i, &value) in diags.iter().enumerate() {
            if !value.is_finite() {
                return Err(Error::InvalidParameter(format!(
                    "matrix cell ('{}', '{}') is not finite: {value}",
                    name_at(i),
                    name_at(i)
                )));
            }
        }
    }
    Ok(())
}

/// A named matrix for storing pairwise distances/scores with sequence names.
///
/// Wraps a `CondensedMatrix` internally to save memory (N(N-1)/2).
/// Assumes symmetric matrix with 0 diagonal (distance matrix).
#[derive(Debug, Clone)]
pub struct NamedMatrix {
    names: indexmap::IndexMap<String, usize>,
    matrix: CondensedMatrix,
    diags: Option<Vec<f32>>,
}

impl NamedMatrix {
    /// Create a new named matrix from a list of unique sequence names.
    ///
    /// # Errors
    ///
    /// Returns an error if a name appears twice.
    pub fn new(names: Vec<String>) -> Result<Self> {
        let names_map = build_name_map(names)?;
        let matrix = CondensedMatrix::new(names_map.len());

        Ok(NamedMatrix {
            names: names_map,
            matrix,
            diags: None,
        })
    }

    /// Create from existing names and values (condensed upper triangle).
    ///
    /// # Errors
    ///
    /// Returns an error if a name appears twice, or if `values` does not hold
    /// exactly `n * (n - 1) / 2` entries for `n` names.
    pub fn new_from_values(names: Vec<String>, values: Vec<f32>) -> Result<Self> {
        let names_map = build_name_map(names)?;
        let matrix = CondensedMatrix::from_vec(names_map.len(), values)?;

        Ok(NamedMatrix {
            names: names_map,
            matrix,
            diags: None,
        })
    }

    /// Number of rows/columns in the matrix.
    pub fn size(&self) -> usize {
        self.matrix.size()
    }

    /// Consume the NamedMatrix and return its parts (names, matrix, diagonal).
    pub fn into_parts(self) -> (Vec<String>, CondensedMatrix, Option<Vec<f32>>) {
        let names = self.names.into_keys().collect();
        (names, self.matrix, self.diags)
    }

    /// Build a matrix from its parts as returned by [`NamedMatrix::into_parts`].
    ///
    /// # Errors
    ///
    /// Returns an error if `names.len()` or `diags.len()` disagrees with
    /// `matrix.size()`, or if a name appears twice.
    pub fn from_parts(
        names: Vec<String>,
        matrix: CondensedMatrix,
        diags: Option<Vec<f32>>,
    ) -> Result<Self> {
        if names.len() != matrix.size() {
            return Err(Error::DimensionMismatch {
                expected: matrix.size(),
                actual: names.len(),
            });
        }
        if let Some(ref diagonal) = diags {
            if diagonal.len() != matrix.size() {
                return Err(Error::DimensionMismatch {
                    expected: matrix.size(),
                    actual: diagonal.len(),
                });
            }
        }
        let mut names_map = IndexMap::with_capacity(names.len());
        for (index, name) in names.into_iter().enumerate() {
            if names_map.insert(name.clone(), index).is_some() {
                return Err(Error::DuplicateName {
                    kind: "sequence name",
                    name,
                });
            }
        }

        Ok(NamedMatrix {
            names: names_map,
            matrix,
            diags,
        })
    }

    /// Access the underlying CondensedMatrix
    pub fn matrix(&self) -> &CondensedMatrix {
        &self.matrix
    }

    /// Get the value at `(row, col)`, returning `None` when either index is out
    /// of bounds.
    ///
    /// `row == col` reads the stored diagonal when `set_diags` has been called,
    /// and `Some(0.0)` otherwise.
    pub fn get(&self, row: usize, col: usize) -> Option<f32> {
        if row >= self.size() || col >= self.size() {
            return None;
        }
        if row == col {
            if let Some(ref diags) = self.diags {
                return Some(diags[row]);
            }
        }
        self.matrix.get(row, col)
    }

    /// Set the value at `(row, col)`.
    ///
    /// # Errors
    ///
    /// Bails when either index is out of bounds, and when `row == col` without a
    /// diagonal vector (`set_diags` must be called first).
    pub fn set(&mut self, row: usize, col: usize, value: f32) -> Result<()> {
        if row >= self.size() || col >= self.size() {
            return Err(Error::InvalidParameter(format!(
                "index ({row}, {col}) out of bounds for a {}x{} matrix",
                self.size(),
                self.size()
            )));
        }
        if row == col {
            match self.diags {
                Some(ref mut diags) => {
                    diags[row] = value;
                    Ok(())
                }
                None => Err(Error::InvalidParameter(
                    "NamedMatrix has no diagonal; call `set_diags` first".to_string(),
                )),
            }
        } else {
            self.matrix.set(row, col, value)
        }
    }

    /// Linear condensed index for `(row, col)`.
    ///
    /// `None` when either index is out of bounds or `row == col` (the diagonal
    /// is not stored in the condensed array).
    pub fn index(&self, row: usize, col: usize) -> Option<usize> {
        if row >= self.size() || col >= self.size() || row == col {
            return None;
        }
        Some(condensed_index(self.size(), row.min(col), row.max(col)))
    }

    /// Return all names in insertion order.
    pub fn names(&self) -> Vec<&str> {
        self.names.keys().map(String::as_str).collect()
    }

    /// Return the row/column index for `name`, if present.
    pub fn index_of(&self, name: &str) -> Option<usize> {
        self.names.get(name).copied()
    }

    /// Replace the diagonal vector.
    ///
    /// # Errors
    ///
    /// Bails when the length does not match `size()`.
    ///
    /// Non-finite values are accepted: `mat transform` legitimately produces
    /// them (`sqrt` of a negative diagonal, `log` of zero), and a value the
    /// caller stored must read back as itself — `get(i, i)` returns
    /// `Some(NaN)`, never `None`.
    pub fn set_diags(&mut self, diags: Vec<f32>) -> Result<()> {
        if diags.len() != self.size() {
            return Err(Error::DimensionMismatch {
                expected: self.size(),
                actual: diags.len(),
            });
        }
        self.diags = Some(diags);
        Ok(())
    }

    /// Borrow the diagonal vector, if set.
    pub fn diags(&self) -> Option<&[f32]> {
        self.diags.as_deref()
    }

    /// Get the underlying condensed data vector.
    pub fn values(&self) -> &[f32] {
        self.matrix.data()
    }

    /// Get matrix value by sequence names
    ///
    /// ```
    /// # use necom::pairmat::NamedMatrix;
    /// let names = vec!["seq1".to_string(), "seq2".to_string()];
    /// let mut matrix = NamedMatrix::new(names).unwrap();
    /// matrix.set(0, 1, 0.5).unwrap();
    ///
    /// assert_eq!(matrix.get_by_name("seq1", "seq2"), Some(0.5));
    /// assert_eq!(matrix.get_by_name("seq1", "seq3"), None);  // Non-existent name
    /// ```
    pub fn get_by_name(&self, name1: &str, name2: &str) -> Option<f32> {
        let i = self.names.get(name1)?;
        let j = self.names.get(name2)?;
        self.get(*i, *j)
    }

    /// Set matrix value by sequence names
    ///
    /// ```
    /// # use necom::pairmat::NamedMatrix;
    /// let names = vec!["seq1".to_string(), "seq2".to_string()];
    /// let mut matrix = NamedMatrix::new(names).unwrap();
    ///
    /// assert!(matrix.set_by_name("seq1", "seq2", 0.5).is_ok());
    /// assert_eq!(matrix.get_by_name("seq1", "seq2"), Some(0.5));
    /// assert!(matrix.set_by_name("seq1", "seq3", 0.5).is_err());  // Non-existent name
    /// ```
    ///
    /// # Errors
    ///
    /// Returns an error if either name is absent from the matrix.
    pub fn set_by_name(&mut self, name1: &str, name2: &str, value: f32) -> Result<()> {
        match (self.names.get(name1), self.names.get(name2)) {
            (Some(&i), Some(&j)) => self.set(i, j, value),
            (None, _) => Err(Error::InvalidParameter(format!(
                "unknown sequence name: {name1}"
            ))),
            (_, None) => Err(Error::InvalidParameter(format!(
                "unknown sequence name: {name2}"
            ))),
        }
    }

    /// Build a `NamedMatrix` from a 3-column pairwise TSV read from `reader`.
    ///
    /// Self-pairs default to `same`; missing pairs default to `missing`.
    ///
    /// Malformed rows (wrong column count, invalid score, empty name) are
    /// skipped with a warning instead of failing; the matrix is built from the
    /// remaining rows. This is deliberately more lenient than
    /// [`NamedMatrix::from_relaxed_phylip`], where malformed lines are errors.
    ///
    /// Constructs the underlying `CondensedMatrix` directly instead of going through
    /// an intermediate `ScoringMatrix`, reducing peak memory for large inputs.
    /// Parsed entries are stored as numeric indices rather than strings, and off-diagonal
    /// duplicate detection uses a dense `Vec<bool>` instead of a hash set, so dense inputs
    /// only pay for the matrix itself plus one byte per pair during construction.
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
    ) -> Result<Self> {
        super::ensure_finite_fill(same, missing)?;
        let (names, entries) = super::parse_pair_scores(reader)?;

        let size = names.len();
        let mut matrix = CondensedMatrix::new(size);
        matrix.data_mut().fill(missing);
        let len = matrix.data().len();
        let mut diags = vec![same; size];
        let mut seen_pairs: Vec<bool> = vec![false; len];
        let mut seen_self_pairs: HashSet<usize> = HashSet::new();

        for (i1, i2, score) in entries {
            if i1 == i2 {
                if !seen_self_pairs.insert(i1) {
                    let existing = diags[i1];
                    // `scores_conflict` uses `total_cmp`, so NaN == NaN does not
                    // warn while NaN vs finite does; see its unit test.
                    if super::scores_conflict(existing, score) {
                        let name = &names[i1];
                        log::warn!(
                            "conflicting pairwise entry for ({}, {}): existing {} vs new {}; using last value",
                            name,
                            name,
                            existing,
                            score
                        );
                    }
                }
                diags[i1] = score;
                continue;
            }
            let (row, col) = if i1 < i2 { (i1, i2) } else { (i2, i1) };
            let idx = condensed_index(size, row, col);
            if seen_pairs[idx] {
                let existing = matrix.get(row, col).unwrap_or_default();
                if super::scores_conflict(existing, score) {
                    let name1 = &names[row];
                    let name2 = &names[col];
                    log::warn!(
                        "conflicting pairwise entry for ({}, {}): existing {} vs new {}; using last value",
                        name1,
                        name2,
                        existing,
                        score
                    );
                }
            }
            seen_pairs[idx] = true;
            matrix.set(row, col, score)?;
        }

        let names_map = build_name_map(names)?;
        let matrix = NamedMatrix {
            names: names_map,
            matrix,
            diags: Some(diags),
        };
        ensure_named_cells_finite(
            &matrix.names,
            &matrix.matrix,
            matrix.diags.as_deref(),
        )?;
        Ok(matrix)
    }

    /// Build a NamedMatrix from a 3-column pairwise TSV
    /// (`name1<tab>name2<tab>score`).
    ///
    /// Self-pairs default to `same`; missing pairs default to `missing`.
    /// This delegates to [`NamedMatrix::from_pair_scores_reader`], which skips
    /// malformed rows with a warning instead of failing.
    ///
    /// # Errors
    ///
    /// Returns an error if the file cannot be opened or read, or for any reason
    /// listed on [`NamedMatrix::from_pair_scores_reader`] (including a
    /// non-finite score).
    pub fn from_pair_scores<P: AsRef<Path>>(
        infile: P,
        same: f32,
        missing: f32,
    ) -> Result<Self> {
        let reader = BufReader::new(crate::error::open(infile.as_ref())?);
        Self::from_pair_scores_reader(reader, same, missing)
    }

    /// Creates a new matrix from relaxed PHYLIP data read from `reader`.
    ///
    /// ```rust
    /// use necom::pairmat::NamedMatrix;
    /// use std::io::Cursor;
    ///
    /// let data = "3\nA\nB\t1.0\nC\t2.0\t3.0\n";
    /// let matrix = NamedMatrix::from_relaxed_phylip_reader(Cursor::new(data))?;
    /// assert_eq!(matrix.size(), 3);
    /// # Ok::<(), necom::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Returns an error if the reader fails, if a name repeats, if the declared
    /// sequence count disagrees with the number of data rows, if a row carries
    /// too few values, if a value is not a number, if a full matrix is not
    /// symmetric within `1e-6`, or if any cell (diagonal included) is not
    /// finite.
    pub fn from_relaxed_phylip_reader<R: BufRead>(reader: R) -> Result<Self> {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        enum Layout {
            Full,
            LowerWithDiagonal,
            LowerWithoutDiagonal,
        }

        let mut rows: Vec<(String, Vec<f32>)> = Vec::new();
        let mut declared_size: Option<usize> = None;
        let mut seen = HashSet::new();

        let mut lines = reader.lines();

        // Find the first non-empty line and treat it as the optional sequence
        // count. A UTF-8 BOM (common when the file was edited on Windows) is
        // stripped before the check; otherwise it would turn the count into a
        // phantom sequence.
        let mut first_line = None;
        for line_res in lines.by_ref() {
            let line = line_res?;
            let line = line.trim_start_matches('\u{feff}').to_string();
            if !line.trim().is_empty() {
                first_line = Some(line);
                break;
            }
        }

        if let Some(line) = first_line {
            if let Ok(size) = line.trim().parse::<usize>() {
                declared_size = Some(size);
            } else if let Some((name, values)) = Self::process_phylip_line(&line)? {
                if !seen.insert(name.clone()) {
                    return Err(Error::DuplicateName {
                        kind: "sequence name",
                        name,
                    });
                }
                rows.push((name, values));
            }
        }

        // Process remaining lines
        for line in lines {
            let line = line?;
            if let Some((name, values)) = Self::process_phylip_line(&line)? {
                if !seen.insert(name.clone()) {
                    return Err(Error::DuplicateName {
                        kind: "sequence name",
                        name,
                    });
                }
                rows.push((name, values));
            }
        }

        let size = declared_size.unwrap_or(rows.len());
        if rows.len() != size {
            match declared_size {
                Some(d) => {
                    return Err(Error::InvalidParameter(format!(
                        "PHYLIP matrix declares {d} sequences but has {} data rows; if the first line is a sequence name rather than the count, add an explicit count header",
                        rows.len()
                    )))
                }
                None => {
                    return Err(Error::DimensionMismatch {
                        expected: size,
                        actual: rows.len(),
                    })
                }
            }
        }

        // Warn when a single-integer header happens to match the number of data
        // rows and the first sequence name is also numeric. In that case the
        // first line could have been a numeric sequence name (with no values),
        // so the caller may have intended an unheaded lower-triangular matrix.
        if declared_size == Some(rows.len())
            && !rows.is_empty()
            && rows[0].0.parse::<usize>().is_ok()
        {
            log::warn!(
                "Ambiguous PHYLIP input: the first line ({}) is interpreted as the \
                 sequence-count header because it is a single integer. If it was meant \
                 to be a sequence name, add an explicit count header before the first data row",
                declared_size.unwrap()
            );
        }

        if size == 0 {
            return Self::new(Vec::new());
        }

        // Infer the matrix layout from the first data row.
        let first_count = rows[0].1.len();
        let layout = if first_count >= size {
            Layout::Full
        } else if first_count >= 1 {
            Layout::LowerWithDiagonal
        } else {
            Layout::LowerWithoutDiagonal
        };

        // Validate row lengths and warn about extra values.
        for (i, (name, values)) in rows.iter().enumerate() {
            let expected = match layout {
                Layout::Full => size,
                Layout::LowerWithDiagonal => i + 1,
                Layout::LowerWithoutDiagonal => i,
            };
            if values.len() < expected {
                return Err(Error::InvalidParameter(format!(
                    "malformed PHYLIP line for '{name}': expected {expected} value(s), found {}",
                    values.len()
                )));
            }
            if values.len() > expected {
                log::warn!(
                    "line for '{}' contains {} extra value(s); ignoring values beyond the expected {} value(s) for {:?} layout",
                    name,
                    values.len() - expected,
                    expected,
                    layout
                );
            }
        }

        let names: Vec<String> = rows.iter().map(|(n, _)| n.clone()).collect();
        let mut matrix = Self::new(names)?;
        let mut diags = vec![0.0f32; size];

        // Fill the matrix from the lower-triangle portion of each row.
        for (i, (_name, values)) in rows.iter().enumerate() {
            match layout {
                Layout::Full | Layout::LowerWithDiagonal => {
                    for (j, &value) in values.iter().enumerate().take(i + 1) {
                        if j == i {
                            diags[i] = value;
                        } else {
                            matrix.set(i, j, value)?;
                        }
                    }
                }
                Layout::LowerWithoutDiagonal => {
                    for (j, &value) in values.iter().enumerate().take(i) {
                        matrix.set(i, j, value)?;
                    }
                }
            }
        }

        // Validate symmetry for full matrices.
        // NaN requires special handling: `(NaN - x).abs() > 1e-6` evaluates to
        // `false` (NaN comparisons are always false), so a one-sided NaN would
        // silently pass the check. An explicit NaN-mismatch test catches this.
        if layout == Layout::Full {
            for (i, (name, values)) in rows.iter().enumerate() {
                for (j, &value) in
                    values.iter().enumerate().skip(i + 1).take(size - i - 1)
                {
                    // Every off-diagonal cell in `0..size` was written above, so
                    // the lookup cannot miss.
                    let expected = matrix.get(i, j).unwrap_or_default();
                    if value.is_nan() != expected.is_nan()
                        || (value - expected).abs() > 1e-6
                    {
                        return Err(Error::InvalidParameter(format!(
                            "asymmetric PHYLIP matrix at ('{name}', '{}'): {value} vs {expected}",
                            rows[j].0
                        )));
                    }
                }
            }
        }

        matrix.set_diags(diags)?;
        // Non-finite cells are rejected here, after the diagonal is readable and
        // after the symmetry check: an asymmetric file keeps its `asymmetric`
        // message, and `get(i, i)` no longer reports the placeholder zero.
        ensure_named_cells_finite(
            &matrix.names,
            &matrix.matrix,
            matrix.diags.as_deref(),
        )?;
        Ok(matrix)
    }

    /// Creates a new matrix from a relaxed PHYLIP format file.
    ///
    /// Accepts full, lower-triangular-with-diagonal, or lower-triangular-without-diagonal
    /// layouts. The optional first line may declare the sequence count; if absent, it is
    /// inferred from the data rows.
    ///
    /// # Errors
    ///
    /// Returns an error if the file cannot be opened or read, or for any reason
    /// listed on [`NamedMatrix::from_relaxed_phylip_reader`].
    pub fn from_relaxed_phylip<P: AsRef<Path>>(infile: P) -> Result<Self> {
        let reader = BufReader::new(crate::error::open(infile.as_ref())?);
        Self::from_relaxed_phylip_reader(reader)
    }

    /// Parse a single non-empty PHYLIP data line into `(name, raw_values)`.
    /// Returns `Ok(None)` for empty or whitespace-only lines.
    fn process_phylip_line(line: &str) -> Result<Option<(String, Vec<f32>)>> {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.is_empty() {
            return Ok(None);
        }

        let name = parts[0].to_string();
        let values: Vec<f32> = parts[1..]
            .iter()
            .map(|&s| {
                s.parse::<f32>().map_err(|e| Error::Malformed {
                    kind: "PHYLIP value",
                    message: format!("'{s}' is not a number ({e})"),
                })
            })
            .collect::<Result<Vec<f32>>>()?;

        Ok(Some((name, values)))
    }
}

impl MatrixView<f32> for NamedMatrix {
    fn size(&self) -> usize {
        self.size()
    }

    fn get(&self, row: usize, col: usize) -> Option<f32> {
        self.get(row, col)
    }

    fn get_or(&self, row: usize, col: usize) -> f32 {
        self.get(row, col).unwrap_or(0.0)
    }
}

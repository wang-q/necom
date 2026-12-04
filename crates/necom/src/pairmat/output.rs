use std::collections::{HashMap, HashSet};
use std::io::Write;

use super::{MatrixView, NamedMatrix};
use crate::error::{Error, Result};

/// PHYLIP matrix output format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MatrixFormat {
    /// Full square matrix with the diagonal and the sequence count header.
    Full,
    /// Lower triangle with the diagonal and the sequence count header.
    Lower,
    /// Strict PHYLIP: full square matrix, 10-byte names, no header.
    Strict,
}

impl MatrixFormat {
    /// Returns the canonical name of the matrix format.
    pub fn name(&self) -> &'static str {
        match self {
            MatrixFormat::Full => "full",
            MatrixFormat::Lower => "lower",
            MatrixFormat::Strict => "strict",
        }
    }
}

impl std::str::FromStr for MatrixFormat {
    type Err = Error;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "full" => Ok(MatrixFormat::Full),
            "lower" => Ok(MatrixFormat::Lower),
            "strict" => Ok(MatrixFormat::Strict),
            _ => Err(Error::UnknownVariant {
                kind: "matrix format",
                value: s.to_string(),
            }),
        }
    }
}

impl std::fmt::Display for MatrixFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// Truncate a name to the strict PHYLIP limit of 10 bytes, on a char boundary.
fn truncate_strict_name(name: &str) -> &str {
    if name.len() <= 10 {
        return name;
    }
    let mut end = 10;
    while end > 0 && !name.is_char_boundary(end) {
        end -= 1;
    }
    &name[..end]
}

/// Check that truncating names to the `Strict` 10-byte limit cannot make two
/// names identical.
///
/// `write_phylip_matrix` calls this before writing. Command layers that can
/// emit `Strict` should call it before opening the output writer so a name
/// collision cannot truncate an existing file.
///
/// # Errors
///
/// Returns an error if two names share their first 10 bytes.
pub fn check_strict_names(m: &NamedMatrix) -> Result<()> {
    let mut seen: HashMap<&str, &str> = HashMap::new();
    for name in m.names().iter().take(m.size()) {
        let truncated = truncate_strict_name(name);
        if let Some(previous) = seen.insert(truncated, name) {
            return Err(Error::InvalidParameter(format!(
                "strict PHYLIP truncates names to 10 bytes: '{previous}' and '{name}' both become '{truncated}'; use `MatrixFormat::Full` or `MatrixFormat::Lower` instead"
            )));
        }
    }
    Ok(())
}

/// Write a NamedMatrix in the specified PHYLIP format.
///
/// `precision` controls the number of decimal places for `Full` and `Lower`
/// formats. `None` prints raw values; `Some(n)` prints `n` decimal places.
/// `Strict` format always uses 6 decimal places as required by the PHYLIP standard.
///
/// `Strict` truncates names to 10 bytes; if two names become identical after
/// truncation, an error is returned instead of writing ambiguous rows.
///
/// # Errors
///
/// Returns an error if `fmt` is [`MatrixFormat::Strict`] and two names collide
/// after truncation, or if `writer` fails.
pub fn write_phylip_matrix<W: Write>(
    m: &NamedMatrix,
    fmt: MatrixFormat,
    precision: Option<usize>,
    writer: &mut W,
) -> Result<()> {
    if fmt == MatrixFormat::Strict {
        check_strict_names(m)?;
    }

    let names = m.names();
    let size = m.size();

    // Strict PHYLIP has no header: the first line is already the first row,
    // and a leading `size` would be parsed as a data row by a strict reader.
    if fmt != MatrixFormat::Strict {
        writeln!(writer, "{}", size)?;
    }

    for (i, name) in names.iter().enumerate().take(size) {
        match fmt {
            MatrixFormat::Full => {
                write!(writer, "{}", name)?;
                for j in 0..size {
                    writer.write_all(b"\t")?;
                    match precision {
                        Some(p) => write!(writer, "{:.1$}", m.get_or(i, j), p)?,
                        None => write!(writer, "{}", m.get_or(i, j))?,
                    }
                }
            }
            MatrixFormat::Lower => {
                write!(writer, "{}", name)?;
                for j in 0..i {
                    writer.write_all(b"\t")?;
                    match precision {
                        Some(p) => write!(writer, "{:.1$}", m.get_or(i, j), p)?,
                        None => write!(writer, "{}", m.get_or(i, j))?,
                    }
                }
            }
            MatrixFormat::Strict => {
                // Strict PHYLIP reserves exactly 10 bytes for the name.
                let truncated = truncate_strict_name(name);
                writer.write_all(truncated.as_bytes())?;
                for _ in truncated.len()..10 {
                    writer.write_all(b" ")?;
                }
                for j in 0..size {
                    write!(writer, " {:.6}", m.get_or(i, j))?;
                }
            }
        }
        writeln!(writer)?;
    }

    Ok(())
}

/// Write a submatrix restricted to `names`. Returns the list of names not found in `m`.
///
/// `precision` controls decimal places; `None` prints raw values.
///
/// # Errors
///
/// Returns an error if `writer` fails. Names absent from `m` are returned as
/// the second element and duplicated names are skipped with a warning, so
/// neither is an error.
pub fn write_subset<W: Write>(
    m: &NamedMatrix,
    names: &[String],
    precision: Option<usize>,
    writer: &mut W,
) -> Result<Vec<String>> {
    let all_names = m.names();
    let mut indices = Vec::new();
    let mut missing = Vec::new();
    let mut seen = HashSet::new();

    for name in names {
        if !seen.insert(name.as_str()) {
            log::warn!("duplicate name in subset list: {}", name);
            continue;
        }
        match m.index_of(name) {
            Some(idx) => indices.push(idx),
            None => missing.push(name.clone()),
        }
    }

    writeln!(writer, "{}", indices.len())?;

    let write_value = |writer: &mut W, value: f32| -> Result<()> {
        match precision {
            Some(p) => write!(writer, "{:.1$}", value, p)?,
            None => write!(writer, "{}", value)?,
        }
        Ok(())
    };

    for &i in &indices {
        write!(writer, "{}", all_names[i])?;
        for &j in &indices {
            writer.write_all(b"\t")?;
            write_value(writer, m.get_or(i, j))?;
        }
        writeln!(writer)?;
    }

    Ok(missing)
}

/// Extract paired values from the lower triangle (excluding diagonal) of two matrices,
/// restricted to sequence names common to both. Returns `(common_names, values1, values2)`.
///
/// Builds an index map once (O(N)) so the nested pairwise loop uses direct `get(i, j)`
/// indexing instead of repeated `get_by_name` hash lookups (O(N^2) lookups avoided).
///
/// # Errors
///
/// Returns an error if fewer than two names are common to both matrices, or if
/// a common name cannot be resolved to an index (only reachable if a matrix's
/// name index disagrees with its own name list).
pub fn extract_common_lower_triangle(
    m1: &NamedMatrix,
    m2: &NamedMatrix,
) -> Result<(Vec<String>, Vec<f32>, Vec<f32>)> {
    let names1 = m1.names();
    let names2 = m2.names();
    let names2_set: HashSet<&str> = names2.iter().copied().collect();
    let common_names: Vec<String> = names1
        .iter()
        .filter(|name| names2_set.contains(*name))
        .map(|s| s.to_string())
        .collect();

    if common_names.len() < 2 {
        return Err(Error::InvalidParameter(format!(
            "at least 2 common sequence names required for comparison, found {}",
            common_names.len()
        )));
    }

    // Pre-compute (idx_in_m1, idx_in_m2) for each common name so the O(N^2)
    // pairwise loop uses direct indexing instead of hash lookups.
    let mut indices: Vec<(usize, usize)> = Vec::with_capacity(common_names.len());
    for name in &common_names {
        let i1 = m1.index_of(name).ok_or_else(|| {
            Error::InvalidParameter(format!("shared name missing in m1: {name}"))
        })?;
        let i2 = m2.index_of(name).ok_or_else(|| {
            Error::InvalidParameter(format!("shared name missing in m2: {name}"))
        })?;
        indices.push((i1, i2));
    }

    let n = common_names.len();
    // Capacity only, so `unwrap_or(0)` is right: an overflowing pair count
    // cannot be allocated anyway, and the vectors grow as pairs are pushed.
    let capacity = super::condensed_len(n).unwrap_or(0);
    let mut values1 = Vec::with_capacity(capacity);
    let mut values2 = Vec::with_capacity(capacity);

    for (i, &(i1, i2)) in indices.iter().enumerate() {
        for &(j1, j2) in indices.iter().take(i) {
            values1.push(m1.get_or(i1, j1));
            values2.push(m2.get_or(i2, j2));
        }
    }

    Ok((common_names, values1, values2))
}

/// How a non-finite score (`NaN`, `±inf`) or an absent cell is rendered by
/// [`write_pair_scores`].
///
/// The pair *reader* ([`NamedMatrix::from_pair_scores_reader`]) only accepts
/// numbers, so `NA` output cannot be read back: those cells come back as the
/// `missing` default. Use [`NonFiniteToken::Error`] when the file has to
/// round-trip, or when a silently-filling default would be worse than failing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum NonFiniteToken {
    /// Write `NA`, the token `mat compare` also uses. Readable by spreadsheets
    /// and statistics tools, **not** by the pair reader.
    Na,
    /// Refuse to write anything and return an error naming the first offending
    /// pair, so a half-written file cannot be mistaken for a complete one.
    Error,
}

/// Write a [`NamedMatrix`] as a 3-column pair TSV (lower triangle including the
/// diagonal).
///
/// The output is the input format of [`NamedMatrix::from_pair_scores_reader`]
/// and of `ScoringMatrix::from_pair_scores_reader`: one `name1\tname2\tscore`
/// line per cell, in `(column, row)` order so the diagonal opens each block.
///
/// # Errors
///
/// Returns an error if `writer` fails, or — when `non_finite` is
/// [`NonFiniteToken::Error`] — if any cell is not a finite number. In the latter
/// case nothing is written at all: the check runs before the first line.
pub fn write_pair_scores<W: Write>(
    m: &NamedMatrix,
    non_finite: NonFiniteToken,
    writer: &mut W,
) -> Result<()> {
    let names = m.names();
    let size = m.size();

    if non_finite == NonFiniteToken::Error {
        for i in 0..size {
            for j in 0..=i {
                if !m.get_or(i, j).is_finite() {
                    return Err(Error::InvalidParameter(format!(
                        "pair score for ({}, {}) is not a finite number: {}; \
                         write it as NA instead if the file does not need to round-trip",
                        names[j],
                        names[i],
                        m.get_or(i, j)
                    )));
                }
            }
        }
    }

    for i in 0..size {
        for j in 0..=i {
            write!(writer, "{}\t{}\t", names[j], names[i])?;
            let value = m.get(i, j);
            match value {
                Some(v) if v.is_finite() => writeln!(writer, "{v}")?,
                _ => writeln!(writer, "NA")?,
            }
        }
    }
    Ok(())
}

/// Header of the `mat compare` score table.
pub const SCORE_TABLE_HEADER: &str = "Method\tScore\n";

/// Render the `mat compare` score table: header plus one `method\tscore` row.
///
/// Non-finite scores are written as `NA`, and finite ones with six decimals.
/// That is the same scalar convention as the `eval` module's
/// [`format_metrics_row`](crate::eval::format_metrics_row); the two cannot
/// share code because that one takes `f64` values and lives above `pairmat`,
/// while this takes the `f32` scores the comparison functions return.
pub fn format_score_table(rows: &[(&str, f32)]) -> String {
    let mut out = String::with_capacity(SCORE_TABLE_HEADER.len() + rows.len() * 16);
    out.push_str(SCORE_TABLE_HEADER);
    for &(method, score) in rows {
        if score.is_finite() {
            out.push_str(&format!("{method}\t{score:.6}\n"));
        } else {
            out.push_str(&format!("{method}\tNA\n"));
        }
    }
    out
}

/// Append one `name1\tname2\tscore` row of a pair table.
///
/// The row carries no header: `mat from-vector` output is a bare edge list.
/// Appending into a caller-owned buffer keeps the parallel writer's per-row
/// allocation down, which is why this does not return a `String` like the
/// table formatters do.
pub fn write_pair_row(out: &mut String, name1: &str, name2: &str, score: f32) {
    use std::fmt::Write as _;
    let _ = writeln!(out, "{name1}\t{name2}\t{score:.6}");
}

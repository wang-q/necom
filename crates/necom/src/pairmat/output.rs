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

    writeln!(writer, "{}", size)?;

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
    let mut values1 = Vec::with_capacity(n * (n - 1) / 2);
    let mut values2 = Vec::with_capacity(n * (n - 1) / 2);

    for (i, &(i1, i2)) in indices.iter().enumerate() {
        for &(j1, j2) in indices.iter().take(i) {
            values1.push(m1.get_or(i1, j1));
            values2.push(m2.get_or(i2, j2));
        }
    }

    Ok((common_names, values1, values2))
}

//! Named feature vector for clustering and distance computation.
//!
//! A `FeatureVector` pairs a name with a list of float coordinates. It is
//! shared across modules: `mat from-vector` uses it to compute pairwise
//! distance matrices, and `eval` uses it for internal cluster
//! evaluation metrics (Davies-Bouldin, Calinski-Harabasz, etc.).
//!
//! # Example
//!
//! ```
//! use necom::feature::load_feature_vectors_from_reader;
//!
//! let tsv = "A\t1\t2\t3\nB\t4\t5\t6\n";
//! let vectors = load_feature_vectors_from_reader(tsv.as_bytes(), false)?;
//!
//! assert_eq!(vectors.len(), 2);
//! assert_eq!(vectors[1].name(), "B");
//! assert_eq!(vectors[1].list(), &[4.0, 5.0, 6.0]);
//! # Ok::<(), necom::Error>(())
//! ```
//!
//! Pass `true` for the second argument to binarize every value to `0.0`/`1.0`.

use crate::error::{Error, Result};
use std::fs::File;
use std::io::{BufRead, BufReader};

//----------------------------
// FeatureVector
//----------------------------
/// A named feature vector for clustering input.
#[derive(Debug, Default, Clone)]
pub struct FeatureVector {
    name: String,
    list: Vec<f32>,
}

impl FeatureVector {
    // Immutable accessors
    /// Name of the feature vector.
    pub fn name(&self) -> &str {
        &self.name
    }
    /// Feature values in input order.
    pub fn list(&self) -> &[f32] {
        &self.list
    }

    /// Constructed from a name and a float vector.
    ///
    /// ```rust
    /// # use necom::feature::FeatureVector;
    /// let name = "Es_coli_005008_GCF_013426115_1".to_string();
    /// let list : Vec<f32> = vec![1.0,5.0,2.0,7.0,6.0,6.0];
    /// let entry = FeatureVector::from(&name, &list);
    /// # assert_eq!(entry.name(), "Es_coli_005008_GCF_013426115_1");
    /// # assert_eq!(*entry.list().get(1).unwrap(), 5f32);
    /// ```
    pub fn from(name: &str, vector: &[f32]) -> Self {
        Self {
            name: name.to_owned(),
            list: Vec::from(vector),
        }
    }

    /// Parse a feature vector from a tab-separated line.
    ///
    /// Format: `name\tval1\tval2\t...` (pure TSV: one tab between each pair of
    /// adjacent fields). Empty lines and lines starting with `#` are accepted
    /// and return an empty vector (callers such as `load_feature_vectors` skip
    /// them).
    ///
    /// ```rust
    /// # use necom::feature::FeatureVector;
    /// let line = "Es_coli_005008_GCF_013426115_1\t1\t5\t2\t7\t6\t6".to_string();
    /// let entry = FeatureVector::parse(&line).unwrap();
    /// # assert_eq!(entry.name(), "Es_coli_005008_GCF_013426115_1");
    /// # assert_eq!(*entry.list().get(1).unwrap(), 5f32);
    /// ```
    ///
    /// # Errors
    ///
    /// Returns an error if a non-comment line has fewer than two columns or a
    /// value that does not parse as `f32`. Blank and `#` lines yield an empty
    /// vector rather than an error.
    pub fn parse(line: &str) -> Result<FeatureVector> {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            return Ok(Self::default());
        }
        let fields: Vec<&str> = trimmed.split('\t').collect();
        if fields.len() < 2 {
            return Err(Error::InvalidParameter(format!(
                "expected at least two tab-separated columns (name + values), got {}",
                fields.len()
            )));
        }
        let name = fields[0].to_string();
        let list: Vec<f32> = fields[1..]
            .iter()
            .map(|e| {
                let v: f32 = e.parse().map_err(|e| {
                    Error::InvalidParameter(format!("invalid float value: {e}"))
                })?;
                if !v.is_finite() {
                    return Err(Error::InvalidParameter(format!(
                        "non-finite float value: {e} (NaN/Inf not allowed)"
                    )));
                }
                Ok(v)
            })
            .collect::<Result<_>>()?;
        Ok(Self::from(&name, &list))
    }
}

impl std::fmt::Display for FeatureVector {
    /// To string
    ///
    /// ```rust
    /// # use necom::feature::FeatureVector;
    /// let name = "Es_coli_005008_GCF_013426115_1".to_string();
    /// let list : Vec<f32> = vec![1.0,5.0,2.0,7.0,6.0,6.0];
    /// let entry = FeatureVector::from(&name, &list);
    /// assert_eq!(entry.to_string(), "Es_coli_005008_GCF_013426115_1\t1\t5\t2\t7\t6\t6\n");
    /// ```
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.name())?;
        for e in self.list.iter() {
            write!(f, "\t{}", e)?;
        }
        writeln!(f)
    }
}

/// Load feature vectors from a reader.
///
/// `is_bin` is `true` to binarize every value to `0.0`/`1.0` (non-zero becomes
/// `1.0`) and `false` to keep the parsed values. Kept as a `bool` because it is
/// a single switch, not a mode.
///
/// Blank and `#` lines produce an empty vector and are skipped.
///
/// # Errors
///
/// Returns an error if the reader fails or if a data line does not parse (see
/// [`FeatureVector::parse`]).
pub fn load_feature_vectors_from_reader<R: BufRead>(
    reader: R,
    is_bin: bool,
) -> Result<Vec<FeatureVector>> {
    let mut entries = vec![];
    for line in reader.lines() {
        let line = line?;
        let mut entry = FeatureVector::parse(&line)?;
        if entry.name().is_empty() {
            continue;
        }
        if is_bin {
            let bin_list = entry
                .list()
                .iter()
                .map(|e| if *e > 0.0 { 1.0 } else { 0.0 })
                .collect::<Vec<f32>>();
            entry = FeatureVector::from(entry.name(), &bin_list);
        }
        entries.push(entry);
    }
    Ok(entries)
}

/// Load feature vectors from a file.
///
/// `is_bin` is `true` to binarize every value to `0.0`/`1.0`, `false` to keep
/// the parsed values.
///
/// # Errors
///
/// Returns an error if the file cannot be opened or read, or for any reason
/// listed on [`load_feature_vectors_from_reader`].
pub fn load_feature_vectors<P: AsRef<std::path::Path>>(
    infile: P,
    is_bin: bool,
) -> Result<Vec<FeatureVector>> {
    let reader = BufReader::new(File::open(infile)?);
    load_feature_vectors_from_reader(reader, is_bin)
}

/// Validate that all feature vectors across both sets share the same length.
///
/// Returns an error on the first vector whose length differs from the first
/// vector in `entries1`. An empty input is treated as length 0 and passes.
///
/// # Errors
///
/// Returns an error if any vector disagrees in length with the first one seen.
pub fn validate_uniform_length(
    entries1: &[FeatureVector],
    entries2: &[FeatureVector],
) -> Result<()> {
    let expected = entries1
        .first()
        .or_else(|| entries2.first())
        .map(|e| e.list().len())
        .unwrap_or(0);
    for e in entries1.iter().chain(entries2.iter()) {
        if e.list().len() != expected {
            return Err(Error::InvalidParameter(format!(
                "vector length mismatch: {} has {} value(s), expected {}",
                e.name(),
                e.list().len(),
                expected
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn test_parse_valid() {
        let line = "A\t1.0\t2.0\t3.0";
        let fv = FeatureVector::parse(line).unwrap();
        assert_eq!(fv.name(), "A");
        assert_eq!(fv.list(), &[1.0, 2.0, 3.0]);
    }

    #[test]
    fn test_parse_empty_and_comment_lines() {
        let empty = FeatureVector::parse("").unwrap();
        assert!(empty.name().is_empty());
        assert!(empty.list().is_empty());

        let spaces = FeatureVector::parse("   ").unwrap();
        assert!(spaces.name().is_empty());

        let comment = FeatureVector::parse("# comment").unwrap();
        assert!(comment.name().is_empty());
    }

    #[test]
    fn test_parse_wrong_column_count() {
        // Only name column, no values -> error
        assert!(FeatureVector::parse("A").is_err());
        // name + single value is valid in pure TSV
        assert!(FeatureVector::parse("A\t1.0").is_ok());
    }

    #[test]
    fn test_parse_invalid_float() {
        assert!(FeatureVector::parse("A\t1.0\tfoo\t3.0").is_err());
    }

    #[test]
    fn test_parse_rejects_nan_inf() {
        // f32::parse accepts "nan"/"inf"/"-inf"; reject them to prevent
        // propagation into distance matrices and clustering metrics.
        assert!(FeatureVector::parse("A\t1.0\tnan\t3.0").is_err());
        assert!(FeatureVector::parse("A\t1.0\tinf\t3.0").is_err());
        assert!(FeatureVector::parse("A\t1.0\t-inf\t3.0").is_err());
    }

    #[test]
    fn test_display() {
        let fv = FeatureVector::from("A", &[1.0, 2.0, 3.0]);
        assert_eq!(fv.to_string(), "A\t1\t2\t3\n");
    }

    #[test]
    fn test_load_feature_vectors() -> Result<()> {
        let temp = tempfile::TempDir::new()?;
        let path = temp.path().join("features.tsv");
        let mut file = std::fs::File::create(&path)?;
        writeln!(file, "A\t1.0\t2.0")?;
        writeln!(file, "# comment")?;
        writeln!(file)?;
        writeln!(file, "B\t3.0\t4.0")?;

        let entries = load_feature_vectors(path.to_str().unwrap(), false)?;
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name(), "A");
        assert_eq!(entries[1].name(), "B");
        Ok(())
    }

    #[test]
    fn test_load_feature_vectors_malformed() -> Result<()> {
        let temp = tempfile::TempDir::new()?;
        let path = temp.path().join("features.tsv");
        let mut file = std::fs::File::create(&path)?;
        writeln!(file, "A\t1.0\t2.0")?;
        writeln!(file, "B\tbad")?;

        let result = load_feature_vectors(path.to_str().unwrap(), false);
        assert!(result.is_err());
        Ok(())
    }

    #[test]
    fn test_load_feature_vectors_binarize() -> Result<()> {
        let temp = tempfile::TempDir::new()?;
        let path = temp.path().join("features.tsv");
        let mut file = std::fs::File::create(&path)?;
        writeln!(file, "A\t5.0\t0.0\t-3.0\t2.5")?;
        writeln!(file, "B\t0.0\t-0.1\t0.1\t100.0")?;

        let entries = load_feature_vectors(path.to_str().unwrap(), true)?;
        assert_eq!(entries.len(), 2);

        // All values must be 0.0 or 1.0 after binarization.
        for entry in &entries {
            for v in entry.list() {
                assert!(
                    *v == 0.0 || *v == 1.0,
                    "binarized value should be 0.0 or 1.0, got {}",
                    v
                );
            }
        }

        // Verify specific binarization outcomes: >0.0 -> 1.0, else 0.0.
        assert_eq!(entries[0].name(), "A");
        assert_eq!(entries[0].list(), &[1.0, 0.0, 0.0, 1.0]);

        assert_eq!(entries[1].name(), "B");
        assert_eq!(entries[1].list(), &[0.0, 0.0, 1.0, 1.0]);

        Ok(())
    }

    #[test]
    fn test_validate_uniform_length_ok() {
        let e1 = FeatureVector::from("A", &[1.0, 2.0, 3.0]);
        let e2 = FeatureVector::from("B", &[4.0, 5.0, 6.0]);
        assert!(validate_uniform_length(&[e1, e2], &[]).is_ok());
    }

    #[test]
    fn test_validate_uniform_length_cross_ok() {
        let e1 = FeatureVector::from("A", &[1.0, 2.0]);
        let e2 = FeatureVector::from("B", &[3.0, 4.0]);
        let e3 = FeatureVector::from("C", &[5.0, 6.0]);
        assert!(validate_uniform_length(&[e1, e2], &[e3]).is_ok());
    }

    #[test]
    fn test_validate_uniform_length_mismatch_within_set1() {
        let e1 = FeatureVector::from("A", &[1.0, 2.0, 3.0]);
        let e2 = FeatureVector::from("B", &[4.0, 5.0]);
        let result = validate_uniform_length(&[e1, e2], &[]);
        assert!(result.is_err());
        let msg = format!("{}", result.unwrap_err());
        assert!(msg.contains("vector length mismatch"), "got: {}", msg);
        assert!(msg.contains("B"), "expected name in msg: {}", msg);
    }

    #[test]
    fn test_validate_uniform_length_mismatch_between_sets() {
        let e1 = FeatureVector::from("A", &[1.0, 2.0]);
        let e2 = FeatureVector::from("B", &[3.0, 4.0]);
        let e3 = FeatureVector::from("C", &[5.0, 6.0, 7.0]);
        let result = validate_uniform_length(&[e1, e2], &[e3]);
        assert!(result.is_err());
        let msg = format!("{}", result.unwrap_err());
        assert!(msg.contains("vector length mismatch"), "got: {}", msg);
        assert!(msg.contains("C"), "expected name in msg: {}", msg);
    }

    #[test]
    fn test_validate_uniform_length_empty_ok() {
        assert!(validate_uniform_length(&[], &[]).is_ok());
    }
}

//! Distance, similarity, and correlation primitives.
//!
//! Plain `&[f32]` slices in, `f32` out — no allocation, no matrix type. These
//! are the building blocks behind [`pairmat`](crate::pairmat)'s transforms and
//! the `mat` subcommands; call them directly when you need one number.
//!
//! # Example
//!
//! ```
//! use necom::linalg::{cosine_similarity, euclidean_distance};
//!
//! let a = [1.0, 2.0, 3.0];
//! let b = [2.0, 4.0, 6.0];
//!
//! // `b` is `a` scaled by 2: same direction, distance |b - a|.
//! assert!((cosine_similarity(&a, &b) - 1.0).abs() < 1e-6);
//! assert!((euclidean_distance(&a, &b) - 14f32.sqrt()).abs() < 1e-6);
//! ```

use wide::f32x8;

/// Number of lanes in the SIMD vector.
/// Each SIMD vector can process 8 `f32` elements at once.
/// 32 * 8 = 256, AVX2
const LANES: usize = 8;

// https://www.maartengrootendorst.com/blog/distances/
// https://crates.io/crates/semanticsimilarity_rs

/// Computes the Euclidean distance between two vectors `a` and `b`.
///
/// # Arguments
/// * `a` - The first vector.
/// * `b` - The second vector.
///
/// # Returns
/// The Euclidean distance between `a` and `b`.
///
/// # Contract
/// Caller must ensure `a.len() == b.len()`. Debug builds assert on a length
/// mismatch; release builds do not check, and the result is **meaningless**
/// rather than truncated: the remainder/chunk split (`as_rchunks`) is computed
/// per slice, so unequal lengths pair elements at different offsets (len 9 vs
/// 8 compares `a[1..9]` with `b[0..8]`). Use [`vector_score`] for a
/// length-checked entry point.
///
/// # Examples
/// ```
/// let a = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0];
/// let b = [10.0, 9.0, 8.0, 7.0, 6.0, 5.0, 4.0, 3.0, 2.0, 1.0];
/// let distance = necom::linalg::euclidean_distance(&a, &b);
/// assert_eq!(format!("{:.4}", distance), "18.1659".to_string());
/// ```
pub fn euclidean_distance(a: &[f32], b: &[f32]) -> f32 {
    debug_assert_eq!(a.len(), b.len(), "vector length mismatch");
    let (a_extra, a_chunks): (&[f32], &[[f32; LANES]]) = a.as_rchunks();
    let (b_extra, b_chunks): (&[f32], &[[f32; LANES]]) = b.as_rchunks();

    let mut sums = [0.0; LANES];
    for ((x, y), d) in std::iter::zip(a_extra, b_extra).zip(&mut sums) {
        let diff = x - y;
        *d = diff * diff;
    }

    let mut sums = f32x8::from(sums);
    std::iter::zip(a_chunks, b_chunks).for_each(|(x, y)| {
        let diff = f32x8::from(*x) - f32x8::from(*y);
        sums += diff * diff;
    });

    sums.reduce_add().sqrt()
}

/// Computes the dot product of two vectors `a` and `b`.
///
/// # Contract
/// Caller must ensure `a.len() == b.len()`. Debug builds assert on a length
/// mismatch; release builds do not check, and unequal lengths are paired at
/// different offsets (see [`euclidean_distance`]) rather than truncated. Use
/// [`vector_score`] for a length-checked entry point.
///
/// # Arguments
/// * `a` - The first vector.
/// * `b` - The second vector.
///
/// # Returns
/// The dot product of `a` and `b`.
///
/// # Examples
/// ```
/// let a = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0];
/// let b = [10.0, 9.0, 8.0, 7.0, 6.0, 5.0, 4.0, 3.0, 2.0, 1.0];
/// let dot = necom::linalg::dot_product(&a, &b);
/// assert_eq!(dot, 220.0);
/// ```
pub fn dot_product(a: &[f32], b: &[f32]) -> f32 {
    debug_assert_eq!(a.len(), b.len(), "vector length mismatch");
    let (a_extra, a_chunks): (&[f32], &[[f32; LANES]]) = a.as_rchunks();
    let (b_extra, b_chunks): (&[f32], &[[f32; LANES]]) = b.as_rchunks();

    let mut sums = [0.0; LANES];
    for ((x, y), d) in std::iter::zip(a_extra, b_extra).zip(&mut sums) {
        *d = x * y;
    }

    let mut sums = f32x8::from(sums);
    std::iter::zip(a_chunks, b_chunks).for_each(|(x, y)| {
        sums += f32x8::from(*x) * f32x8::from(*y);
    });

    sums.reduce_add()
}

/// Computes the L2 norm (Euclidean norm) of a vector `a`.
///
/// # Arguments
/// * `a` - The vector.
///
/// # Returns
/// The L2 norm of `a`.
///
/// # Examples
/// ```
/// let a = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0];
/// let norm = necom::linalg::norm_l2(&a);
/// assert_eq!(format!("{:.4}", norm), "19.6214".to_string());
/// ```
#[inline]
pub fn norm_l2(a: &[f32]) -> f32 {
    norm_l2_sq(a).sqrt()
}

/// Computes the squared L2 norm of a vector `a`.
///
/// # Arguments
/// * `a` - The vector.
///
/// # Returns
/// The squared L2 norm of `a`.
///
/// # Examples
/// ```
/// let a = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0];
/// let norm_sq = necom::linalg::norm_l2_sq(&a);
/// assert_eq!(norm_sq, 385.0);
/// ```
pub fn norm_l2_sq(a: &[f32]) -> f32 {
    let (a_extra, a_chunks): (&[f32], &[[f32; LANES]]) = a.as_rchunks();

    let mut sums = [0.0; LANES];
    for (x, d) in std::iter::zip(a_extra, &mut sums) {
        *d = x * x;
    }

    let mut sums = f32x8::from(sums);
    a_chunks.iter().for_each(|x| {
        sums += f32x8::from(*x) * f32x8::from(*x);
    });

    sums.reduce_add()
}

/// Computes the sum of all elements in a vector `a`.
///
/// # Arguments
/// * `a` - The vector.
///
/// # Returns
/// The sum of all elements in `a`.
///
/// # Examples
/// ```
/// let a = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0];
/// let sum_value = necom::linalg::sum(&a);
/// assert_eq!(sum_value, 55.0);
/// ```
pub fn sum(a: &[f32]) -> f32 {
    let (a_extra, a_chunks): (&[f32], &[[f32; LANES]]) = a.as_rchunks();

    let mut sums = [0.0; LANES];
    for (x, d) in std::iter::zip(a_extra, &mut sums) {
        *d = *x;
    }

    let mut sums = f32x8::from(sums);
    a_chunks.iter().for_each(|x| {
        sums += f32x8::from(*x);
    });

    sums.reduce_add()
}

/// Computes the mean (average) of a vector `a`.
///
/// # Arguments
/// * `a` - The vector.
///
/// # Returns
/// The mean of the vector `a`.
///
/// # Examples
/// ```
/// let a = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0];
/// let mean_value = necom::linalg::mean(&a);
/// assert_eq!(mean_value, 5.5);
/// ```
pub fn mean(a: &[f32]) -> f32 {
    if a.is_empty() {
        return 0.0;
    }
    sum(a) / a.len() as f32
}

/// Computes the Jaccard intersection of two vectors `a` and `b`.
/// The Jaccard intersection is the sum of the minimum values of corresponding elements.
///
/// # Contract
/// Caller must ensure `a.len() == b.len()`. Debug builds assert on a length
/// mismatch; release builds do not check, and unequal lengths are paired at
/// different offsets (see [`euclidean_distance`]) rather than truncated. Use
/// [`vector_score`] for a length-checked entry point.
///
/// # Arguments
/// * `a` - The first vector.
/// * `b` - The second vector.
///
/// # Returns
/// The Jaccard intersection of `a` and `b`.
///
/// # Examples
/// ```
/// let a = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0];
/// let b = [10.0, 9.0, 8.0, 7.0, 6.0, 5.0, 4.0, 3.0, 2.0, 1.0];
/// let intersection = necom::linalg::jaccard_intersection(&a, &b);
/// assert_eq!(intersection, 30.0);
/// ```
pub fn jaccard_intersection(a: &[f32], b: &[f32]) -> f32 {
    debug_assert_eq!(a.len(), b.len(), "vector length mismatch");
    let (a_extra, a_chunks): (&[f32], &[[f32; LANES]]) = a.as_rchunks();
    let (b_extra, b_chunks): (&[f32], &[[f32; LANES]]) = b.as_rchunks();

    let mut sums = [0.0; LANES];
    for ((x, y), d) in std::iter::zip(a_extra, b_extra).zip(&mut sums) {
        *d = f32::min(*x, *y);
    }

    let mut sums = f32x8::from(sums);
    std::iter::zip(a_chunks, b_chunks).for_each(|(x, y)| {
        sums += f32x8::from(*x).min(f32x8::from(*y));
    });

    sums.reduce_add()
}

/// Computes the Jaccard union of two vectors `a` and `b`.
/// The Jaccard union is the sum of the maximum values of corresponding elements.
///
/// # Contract
/// Caller must ensure `a.len() == b.len()`. Debug builds assert on a length
/// mismatch; release builds do not check, and unequal lengths are paired at
/// different offsets (see [`euclidean_distance`]) rather than truncated. Use
/// [`vector_score`] for a length-checked entry point.
///
/// # Arguments
/// * `a` - The first vector.
/// * `b` - The second vector.
///
/// # Returns
/// The Jaccard union of `a` and `b`.
///
/// # Examples
/// ```
/// let a = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0];
/// let b = [10.0, 9.0, 8.0, 7.0, 6.0, 5.0, 4.0, 3.0, 2.0, 1.0];
/// let union = necom::linalg::jaccard_union(&a, &b);
/// assert_eq!(union, 80.0);
/// ```
pub fn jaccard_union(a: &[f32], b: &[f32]) -> f32 {
    debug_assert_eq!(a.len(), b.len(), "vector length mismatch");
    let (a_extra, a_chunks): (&[f32], &[[f32; LANES]]) = a.as_rchunks();
    let (b_extra, b_chunks): (&[f32], &[[f32; LANES]]) = b.as_rchunks();

    let mut sums = [0.0; LANES];
    for ((x, y), d) in std::iter::zip(a_extra, b_extra).zip(&mut sums) {
        *d = f32::max(*x, *y);
    }

    let mut sums = f32x8::from(sums);
    std::iter::zip(a_chunks, b_chunks).for_each(|(x, y)| {
        sums += f32x8::from(*x).max(f32x8::from(*y));
    });

    sums.reduce_add()
}

/// Computes the Pearson correlation coefficient between two vectors `a` and `b`.
///
/// Two equivalent formulas:
///
/// 1. Using deviations from mean (implemented here for better numerical stability):
///    `$r = \frac{\sum(x - \bar{x})(y - \bar{y})}{\sqrt{\sum(x - \bar{x})^2\sum(y - \bar{y})^2}}$`
///
/// 2. Direct computation:
///    `$r = \frac{n\sum xy - \sum x\sum y}{\sqrt{(n\sum x^2 - (\sum x)^2)(n\sum y^2 - (\sum y)^2)}}$`
///
/// where `$\bar{x}$` and `$\bar{y}$` are the means of vectors `$x$` and `$y$` respectively,
/// and `$n$` is the length of the vectors.
///
/// Note: Formula 1 is used in this implementation because it:
/// * Reduces the risk of numerical overflow by centering the data
/// * Provides better numerical stability for large values
///
/// # Arguments
/// * `a` - The first vector.
/// * `b` - The second vector.
///
/// # Returns
/// The Pearson correlation coefficient between `a` and `b`.
/// If either vector is empty or their lengths do not match, returns `NaN`.
///
/// # Examples
/// ```
/// let a = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0];
/// let b = [10.0, 9.0, 8.0, 7.0, 6.0, 5.0, 4.0, 3.0, 2.0, 1.0];
/// let correlation = necom::linalg::pearson_correlation(&a, &b);
/// assert_eq!(format!("{:.4}", correlation), "-1.0000".to_string()); // Perfect negative correlation
///
/// let empty: [f32; 0] = [];
/// assert!(necom::linalg::pearson_correlation(&empty, &empty).is_nan()); // Check handling of empty vectors
/// ```
pub fn pearson_correlation(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return f32::NAN; // Return NaN if lengths do not match or vectors are empty
    }

    // Compute means of a and b
    let mean_a = mean(a);
    let mean_b = mean(b);

    let numerator = a
        .iter()
        .zip(b.iter())
        .map(|(a, b)| (a - mean_a) * (b - mean_b))
        .sum::<f32>();

    let denom1 = a.iter().map(|a| (a - mean_a).powi(2)).sum::<f32>().sqrt();

    let denom2 = b.iter().map(|b| (b - mean_b).powi(2)).sum::<f32>().sqrt();

    numerator / (denom1 * denom2)
}

/// Computes the cosine similarity between two vectors.
///
/// # Contract
/// Caller must ensure `a.len() == b.len()`. Debug builds assert on a length
/// mismatch; release builds do not check, and unequal lengths are paired at
/// different offsets (see [`euclidean_distance`]) rather than truncated. Use
/// [`vector_score`] for a length-checked entry point.
pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    debug_assert_eq!(a.len(), b.len(), "vector length mismatch");
    let dot_product = dot_product(a, b);
    let denominator = norm_l2(a) * norm_l2(b);

    if denominator == 0.0 {
        0.0
    } else {
        dot_product / denominator
    }
}

/// Computes the weighted Jaccard similarity between two vectors.
///
/// # Contract
/// Caller must ensure `a.len() == b.len()`. Debug builds assert on a length
/// mismatch; release builds do not check, and unequal lengths are paired at
/// different offsets (see [`euclidean_distance`]) rather than truncated. Use
/// [`vector_score`] for a length-checked entry point.
pub fn weighted_jaccard_similarity(a: &[f32], b: &[f32]) -> f32 {
    debug_assert_eq!(a.len(), b.len(), "vector length mismatch");
    let numerator = jaccard_intersection(a, b);
    let denominator = jaccard_union(a, b);

    if denominator == 0.0 {
        0.0
    } else {
        numerator / denominator
    }
}

/// Assign average ranks to `values`, handling ties.
///
/// Tied values receive the average of the ranks they would have occupied.
/// Uses 0-based ranks; the result is invariant under uniform shifting when
/// passed to Pearson correlation.
fn assign_ranks(values: &[f32]) -> Vec<f32> {
    let mut indexed: Vec<_> = values.iter().enumerate().collect();
    indexed.sort_by(|a, b| a.1.total_cmp(b.1));

    let mut ranks = vec![0.0; values.len()];
    let mut i = 0;
    while i < indexed.len() {
        let mut j = i + 1;
        while j < indexed.len() && indexed[j].1 == indexed[i].1 {
            j += 1;
        }
        let avg_rank = (i + j - 1) as f32 / 2.0;
        for &(idx, _) in &indexed[i..j] {
            ranks[idx] = avg_rank;
        }
        i = j;
    }
    ranks
}

/// Computes the Spearman rank correlation coefficient between two vectors.
///
/// Ranks each vector using average ranks for ties, then computes the Pearson
/// correlation of the ranks. Returns `NaN` if the vectors are empty or have
/// different lengths.
pub fn spearman_correlation(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return f32::NAN;
    }

    let x_ranks = assign_ranks(a);
    let y_ranks = assign_ranks(b);

    pearson_correlation(&x_ranks, &y_ranks)
}

/// Computes the mean absolute error between two vectors.
///
/// Returns `NaN` if `a` is empty, matching the convention of
/// [`pearson_correlation`] and [`spearman_correlation`].
///
/// # Contract
/// Caller must ensure `a.len() == b.len()`. Debug builds assert on a length
/// mismatch; release builds truncate to the shorter slice (`zip` stops at
/// the shorter input while the divisor uses `a.len()`).
pub fn mean_absolute_error(a: &[f32], b: &[f32]) -> f32 {
    debug_assert_eq!(a.len(), b.len(), "vector length mismatch");
    if a.is_empty() {
        return f32::NAN;
    }
    a.iter()
        .zip(b.iter())
        .map(|(a, b)| (a - b).abs())
        .sum::<f32>()
        / a.len() as f32
}

/// Convert a distance to a similarity score via the Schölkopf kernel trick.
///
/// Reference: Schölkopf, B. (2000). The kernel trick for distances.
/// In Neural Information Processing Systems, pages 301-307.
pub fn distance_to_similarity(dist: f32) -> f32 {
    1.0 / dist.abs().exp()
}

/// Convert a similarity to a dissimilarity (1 - similarity).
pub fn to_dissimilarity(sim: f32) -> f32 {
    1.0 - sim
}

/// Raw scoring mode for [`vector_score`].
///
/// The string form is the value accepted by `necom mat from-vector --method`,
/// so `FromStr` and `Display` round-trip exactly. Parsing ignores case, like
/// every other `FromStr` in the library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ScoreMode {
    /// Euclidean distance.
    Euclid,
    /// Cosine similarity.
    Cosine,
    /// Weighted Jaccard similarity.
    Jaccard,
}

impl std::str::FromStr for ScoreMode {
    type Err = crate::error::Error;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        Ok(match s.to_lowercase().as_str() {
            "euclid" => Self::Euclid,
            "cosine" => Self::Cosine,
            "jaccard" => Self::Jaccard,
            _ => {
                return Err(crate::error::Error::UnknownVariant {
                    kind: "mode",
                    value: s.to_string(),
                })
            }
        })
    }
}

impl std::fmt::Display for ScoreMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Euclid => "euclid",
            Self::Cosine => "cosine",
            Self::Jaccard => "jaccard",
        })
    }
}

/// Post-processing applied to the raw score of a [`ScoreMode`].
///
/// `--sim` and `--dis` used to be two independent booleans whose four
/// combinations were legal (both true applies similarity then dissimilarity);
/// spelling out the four states removes the "both true" question from the
/// call site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum ScoreConversion {
    /// Return the raw score unchanged.
    #[default]
    None,
    /// Distance to similarity (`1 / exp(|d|)`).
    DistanceToSimilarity,
    /// Similarity to dissimilarity (`1 - s`).
    SimilarityToDissimilarity,
    /// Distance to similarity, then to dissimilarity.
    DistanceToDissimilarity,
}

impl ScoreConversion {
    /// Applies this conversion to a raw `score`.
    fn apply(self, score: f32) -> f32 {
        match self {
            Self::None => score,
            Self::DistanceToSimilarity => distance_to_similarity(score),
            Self::SimilarityToDissimilarity => to_dissimilarity(score),
            Self::DistanceToDissimilarity => {
                to_dissimilarity(distance_to_similarity(score))
            }
        }
    }
}

/// Parameters for [`vector_score`].
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct VectorScoreSpec {
    /// Raw scoring mode.
    pub mode: ScoreMode,
    /// Post-processing applied to the raw score.
    pub conversion: ScoreConversion,
}

impl VectorScoreSpec {
    /// Creates a spec for `mode` with no post-processing.
    pub fn new(mode: ScoreMode) -> Self {
        Self {
            mode,
            conversion: ScoreConversion::None,
        }
    }
}

/// Compute a vector similarity/distance score for the given spec.
///
/// Returns a friendly error if `l1` and `l2` have different lengths, so a
/// malformed vector file (rows with differing column counts) cannot produce
/// silently wrong results.
///
/// # Errors
///
/// Returns an error if `l1` and `l2` differ in length.
pub fn vector_score(
    l1: &[f32],
    l2: &[f32],
    spec: VectorScoreSpec,
) -> crate::error::Result<f32> {
    if l1.len() != l2.len() {
        return Err(crate::error::Error::DimensionMismatch {
            expected: l1.len(),
            actual: l2.len(),
        });
    }
    let score = match spec.mode {
        ScoreMode::Euclid => euclidean_distance(l1, l2),
        ScoreMode::Cosine => cosine_similarity(l1, l2),
        ScoreMode::Jaccard => weighted_jaccard_similarity(l1, l2),
    };

    Ok(spec.conversion.apply(score))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_spearman_no_ties() {
        let a = [1.0, 2.0, 3.0, 4.0, 5.0];
        let b = [5.0, 4.0, 3.0, 2.0, 1.0];
        let rho = spearman_correlation(&a, &b);
        assert!(
            (rho + 1.0).abs() < 1e-6,
            "expected perfect negative correlation"
        );
    }

    #[test]
    fn test_spearman_with_ties() {
        // Values with ties; average ranks should be used.
        let a = [1.0, 2.0, 2.0, 4.0];
        let b = [1.0, 3.0, 3.0, 4.0];
        let rho = spearman_correlation(&a, &b);
        assert!(!rho.is_nan());
        assert!(rho > 0.0);
    }

    #[test]
    fn test_spearman_empty() {
        let a: [f32; 0] = [];
        let b: [f32; 0] = [];
        assert!(spearman_correlation(&a, &b).is_nan());
    }

    #[test]
    fn test_spearman_with_nan_input() {
        // NaN must be handled via total_cmp (consistent ordering) rather than
        // partial_cmp().unwrap_or(Equal). The result is finite because ranks
        // are derived from sorted positions, not from the NaN values themselves.
        let a = [1.0, f32::NAN, 3.0, 4.0, 5.0];
        let b = [5.0, 4.0, 3.0, 2.0, 1.0];
        let rho = spearman_correlation(&a, &b);
        assert!(rho.is_finite(), "expected finite result, got {}", rho);
    }

    #[test]
    fn test_vector_score_length_mismatch_errors() {
        let a = [1.0, 2.0, 3.0];
        let b = [1.0, 2.0];
        let result = vector_score(&a, &b, VectorScoreSpec::new(ScoreMode::Euclid));
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(err.contains("length mismatch"), "unexpected error: {}", err);
        assert!(err.contains("3"), "should report l1 length: {}", err);
        assert!(err.contains("2"), "should report l2 length: {}", err);
    }

    #[test]
    fn test_score_mode_unknown_name_errors() {
        let result = "manhattan".parse::<ScoreMode>();
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(err.contains("unknown mode"), "unexpected error: {}", err);
    }

    #[test]
    fn test_score_mode_ignores_case() {
        assert_eq!("EUCLID".parse::<ScoreMode>().unwrap(), ScoreMode::Euclid);
        assert_eq!("Cosine".parse::<ScoreMode>().unwrap(), ScoreMode::Cosine);
    }

    #[test]
    fn test_score_mode_round_trips_through_display() {
        for name in ["euclid", "cosine", "jaccard"] {
            let mode: ScoreMode = name.parse().unwrap();
            assert_eq!(mode.to_string(), name);
        }
    }

    #[test]
    fn test_vector_score_equal_length_ok() {
        let a = [1.0, 2.0, 3.0];
        let b = [1.0, 2.0, 3.0];
        // euclidean distance of identical vectors is 0
        let result =
            vector_score(&a, &b, VectorScoreSpec::new(ScoreMode::Euclid)).unwrap();
        assert_eq!(result, 0.0);
    }

    #[test]
    fn test_vector_score_conversions_apply_in_order() {
        let a = [1.0, 2.0, 3.0];
        let b = [1.0, 2.0, 3.0];
        let mut spec = VectorScoreSpec::new(ScoreMode::Euclid);
        // Distance 0 -> similarity 1 -> dissimilarity 0.
        spec.conversion = ScoreConversion::DistanceToDissimilarity;
        assert_eq!(vector_score(&a, &b, spec).unwrap(), 0.0);

        spec.conversion = ScoreConversion::DistanceToSimilarity;
        assert_eq!(vector_score(&a, &b, spec).unwrap(), 1.0);

        // Cosine of identical vectors is 1 up to float error, so the
        // dissimilarity is 0 up to the same error.
        spec.mode = ScoreMode::Cosine;
        spec.conversion = ScoreConversion::SimilarityToDissimilarity;
        let d = vector_score(&a, &b, spec).unwrap();
        assert!(d.abs() < 1e-6, "expected ~0, got {d}");
    }

    #[test]
    fn test_mean_absolute_error_basic() {
        let a = [1.0, 2.0, 3.0];
        let b = [1.0, 4.0, 3.0];
        // |1-1| + |2-4| + |3-3| = 0 + 2 + 0 = 2; 2/3
        let mae = mean_absolute_error(&a, &b);
        assert!((mae - 2.0 / 3.0).abs() < 1e-6, "got: {}", mae);
    }

    #[test]
    fn test_mean_absolute_error_empty_returns_nan() {
        let a: [f32; 0] = [];
        let b: [f32; 0] = [];
        assert!(mean_absolute_error(&a, &b).is_nan());
    }
}

use super::condensed::{condensed_index, CondensedMatrix};
use super::named::NamedMatrix;
use super::scoring::ScoringMatrix;
use super::transform::{TransformMethod, TransformSpec};
use super::MatrixView;

#[test]
fn test_condensed_matrix_indexing() {
    // N=4
    // (0,1) -> 0
    // (0,2) -> 1
    // (0,3) -> 2
    // (1,2) -> 3
    // (1,3) -> 4
    // (2,3) -> 5
    let m = CondensedMatrix::new(4);
    assert_eq!(condensed_index(m.size(), 0, 1), 0);
    assert_eq!(condensed_index(m.size(), 0, 2), 1);
    assert_eq!(condensed_index(m.size(), 0, 3), 2);
    assert_eq!(condensed_index(m.size(), 1, 2), 3);
    assert_eq!(condensed_index(m.size(), 1, 3), 4);
    assert_eq!(condensed_index(m.size(), 2, 3), 5);
}

#[test]
fn test_condensed_matrix_rw() {
    let mut m = CondensedMatrix::new(3);
    m.set(0, 1, 1.0).unwrap();
    m.set(2, 0, 2.0).unwrap(); // set (0,2) via swap
    m.set(1, 2, 3.0).unwrap();

    assert_eq!(m.get(0, 1), Some(1.0));
    assert_eq!(m.get(1, 0), Some(1.0));
    assert_eq!(m.get(0, 2), Some(2.0));
    assert_eq!(m.get(2, 0), Some(2.0));
    assert_eq!(m.get(1, 2), Some(3.0));
    assert_eq!(m.get(0, 0), Some(0.0));

    // Test underlying data access
    let data = m.data();
    assert_eq!(data.len(), 3); // 3*2/2 = 3
                               // Order: (0,1), (0,2), (1,2) -> 1.0, 2.0, 3.0
    assert_eq!(data[0], 1.0);
    assert_eq!(data[1], 2.0);
    assert_eq!(data[2], 3.0);
}

#[test]
fn test_condensed_matrix_from_vec() {
    let data = vec![1.0, 2.0, 3.0];
    let m = CondensedMatrix::from_vec(3, data).unwrap();
    assert_eq!(m.get(0, 1), Some(1.0));
    assert_eq!(m.get(0, 2), Some(2.0));
    assert_eq!(m.get(1, 2), Some(3.0));
}

#[test]
fn test_condensed_matrix_from_vec_invalid_len() {
    let err = CondensedMatrix::from_vec(3, vec![1.0, 2.0]).unwrap_err();
    assert!(
        matches!(
            err,
            crate::Error::DimensionMismatch {
                expected: 3,
                actual: 2
            }
        ),
        "{err:?}"
    );
}

#[test]
fn test_scoring_matrix_basic() {
    let mut m = ScoringMatrix::with_defaults(0.0, -1.0);
    m.set(0, 1, 5.0).unwrap();
    m.set(2, 1, 10.0).unwrap();

    // Check set values (symmetric)
    assert_eq!(m.get(0, 1), Some(5.0));
    assert_eq!(m.get(1, 0), Some(5.0));
    assert_eq!(m.get(1, 2), Some(10.0));

    // Nothing was stored on the diagonal or at (0, 2): `get` says so, and
    // `get_or` supplies the configured defaults.
    assert_eq!(m.get(0, 0), None);
    assert_eq!(m.get(3, 3), None);
    assert_eq!(m.get(0, 2), None);
    assert_eq!(m.get(3, 4), None);

    // Check diagonal default
    assert_eq!(m.get_or(0, 0), 0.0);
    assert_eq!(m.get_or(3, 3), 0.0);

    // Check missing default
    assert_eq!(m.get_or(0, 2), -1.0);
    assert_eq!(m.get_or(3, 4), -1.0);
}

#[test]
fn test_named_matrix_basic() {
    let names = vec!["A".to_string(), "B".to_string()];
    let mut m = NamedMatrix::new(names).unwrap();

    m.set(0, 1, 0.5).unwrap();
    assert_eq!(m.get(0, 1), Some(0.5));
    assert_eq!(m.get(1, 0), Some(0.5));
    assert_eq!(m.get(0, 0), Some(0.0));

    assert_eq!(m.get_by_name("A", "B"), Some(0.5));
}

#[test]
fn test_named_matrix_get_reports_missing_cells() {
    let names = vec!["A".to_string(), "B".to_string()];
    let mut m = NamedMatrix::new(names).unwrap();
    m.set(0, 1, 0.5).unwrap();

    assert_eq!(m.get(0, 1), Some(0.5));
    assert_eq!(m.get(1, 0), Some(0.5));
    assert_eq!(m.get(0, 0), Some(0.0)); // implicit diagonal
    assert_eq!(m.get(2, 0), None);
    assert_eq!(m.get(0, 2), None);
}

#[test]
fn test_named_matrix_indexing() {
    let names = vec!["A".to_string(), "B".to_string(), "C".to_string()];
    let m = NamedMatrix::new(names).unwrap();

    // Size 3 -> len 3
    assert_eq!(m.values().len(), 3);

    // Index check
    // (0,1) -> 0
    // (0,2) -> 1
    // (1,2) -> 2
    assert_eq!(m.index(0, 1), Some(0));
    assert_eq!(m.index(0, 2), Some(1));
    assert_eq!(m.index(1, 2), Some(2));
}

#[test]
fn test_set_diags_wrong_length() {
    let names = vec!["A".to_string(), "B".to_string()];
    let mut m = NamedMatrix::new(names).unwrap();
    assert!(m.set_diags(vec![1.0]).is_err());
    assert!(m.set_diags(vec![1.0, 2.0]).is_ok());
}

#[test]
fn test_named_matrix_from_parts_roundtrip() {
    let names = vec!["A".to_string(), "B".to_string(), "C".to_string()];
    let mut m = NamedMatrix::new(names).unwrap();
    m.set(0, 1, 0.25).unwrap();
    m.set(0, 2, 0.5).unwrap();
    m.set(1, 2, 0.75).unwrap();
    m.set_diags(vec![1.0, 2.0, 3.0]).unwrap();

    let (names, matrix, diags) = m.into_parts();
    assert_eq!(names, vec!["A", "B", "C"]);
    // The diagonal must survive the split; dropping it here was the bug.
    assert_eq!(diags, Some(vec![1.0, 2.0, 3.0]));

    let rebuilt = NamedMatrix::from_parts(names, matrix, diags).unwrap();
    let rebuilt_names: Vec<&str> = rebuilt.names();
    assert_eq!(rebuilt_names, vec!["A", "B", "C"]);
    assert_eq!(rebuilt.get(0, 1), Some(0.25));
    assert_eq!(rebuilt.get(0, 2), Some(0.5));
    assert_eq!(rebuilt.get(1, 2), Some(0.75));
    assert_eq!(rebuilt.get(0, 0), Some(1.0));
    assert_eq!(rebuilt.get(1, 1), Some(2.0));
    assert_eq!(rebuilt.get(2, 2), Some(3.0));

    // A second round trip is stable.
    let (names2, matrix2, diags2) = rebuilt.into_parts();
    let twice = NamedMatrix::from_parts(names2, matrix2, diags2).unwrap();
    assert_eq!(twice.index_of("B"), Some(1));
    assert_eq!(twice.get(1, 1), Some(2.0));
}

#[test]
fn test_named_matrix_from_parts_rejects_bad_parts() {
    let err =
        NamedMatrix::from_parts(vec!["A".to_string()], CondensedMatrix::new(2), None)
            .unwrap_err();
    assert!(
        matches!(
            err,
            crate::Error::DimensionMismatch {
                expected: 2,
                actual: 1
            }
        ),
        "{err:?}"
    );

    let err = NamedMatrix::from_parts(
        vec!["A".to_string(), "B".to_string()],
        CondensedMatrix::new(2),
        Some(vec![1.0]),
    )
    .unwrap_err();
    assert!(
        matches!(
            err,
            crate::Error::DimensionMismatch {
                expected: 2,
                actual: 1
            }
        ),
        "{err:?}"
    );

    let err = NamedMatrix::from_parts(
        vec!["A".to_string(), "A".to_string()],
        CondensedMatrix::new(2),
        None,
    )
    .unwrap_err();
    assert!(
        matches!(&err, crate::Error::DuplicateName { name, .. } if name == "A"),
        "{err:?}"
    );
}

#[test]
fn test_from_relaxed_phylip_malformed() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    writeln!(tmp, "2").unwrap();
    writeln!(tmp, "A 0.0").unwrap();
    writeln!(tmp, "B").unwrap(); // missing required value

    let result = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap());
    assert!(
        result.is_err(),
        "malformed PHYLIP input should return an error"
    );
}

#[test]
fn test_from_relaxed_phylip_utf8_bom_header() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    write!(tmp, "\u{feff}2\nA 0.0 0.1\nB 0.1 0.0\n").unwrap();

    let matrix = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap()).unwrap();
    assert_eq!(matrix.size(), 2);
    assert!((matrix.get(0, 1).unwrap() - 0.1).abs() < 1e-6);
    assert_eq!(matrix.names(), vec!["A", "B"]);
}

#[test]
fn test_from_relaxed_phylip_leading_blank_lines() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    write!(tmp, "\n\n2\nA 0.0 0.1\nB 0.1 0.0\n").unwrap();

    let matrix = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap()).unwrap();
    assert_eq!(matrix.size(), 2);
    assert_eq!(matrix.names(), vec!["A", "B"]);
}

#[test]
fn test_transform_log_non_positive() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // Lower-triangle PHYLIP: A diag=0.0; B off-diag=-1.0, diag=0.0
    writeln!(tmp, "2").unwrap();
    writeln!(tmp, "A 0.0").unwrap();
    writeln!(tmp, "B -1.0 0.0").unwrap();

    let matrix = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap()).unwrap();
    let transformed =
        super::transform_matrix(&matrix, TransformSpec::new(TransformMethod::Log))
            .unwrap();

    assert_eq!(transformed.get(0, 1), Some(f32::INFINITY));
    assert_eq!(transformed.get(0, 0), Some(0.0));
    assert_eq!(transformed.get(1, 1), Some(0.0));
}

#[test]
fn test_transform_log_nan_propagated() {
    // Built in memory: readers reject non-finite input (D4), but the transform
    // contract still has to propagate NaN for matrices built through the API.
    let names = vec!["A".to_string(), "B".to_string()];
    let mut matrix = NamedMatrix::new_from_values(names, vec![f32::NAN]).unwrap();
    matrix.set_diags(vec![f32::NAN, f32::NAN]).unwrap();

    let transformed =
        super::transform_matrix(&matrix, TransformSpec::new(TransformMethod::Log))
            .unwrap();

    // NaN input must be propagated, not converted to Inf or 0.
    assert!(transformed.get(0, 0).unwrap().is_nan());
    assert!(transformed.get(0, 1).unwrap().is_nan());
    assert!(transformed.get(1, 1).unwrap().is_nan());
}

#[test]
fn test_transform_normalize_warns_non_finite_diags() {
    // In-memory construction: a non-finite diagonal is still accepted by
    // `set_diags` and must be treated as zero by `--normalize`.
    let names = vec!["A".to_string(), "B".to_string(), "C".to_string()];
    let mut matrix = NamedMatrix::new_from_values(names, vec![0.5, 0.5, 0.5]).unwrap();
    matrix
        .set_diags(vec![f32::INFINITY, f32::NAN, 1.0])
        .unwrap();

    let transformed = super::transform_matrix(
        &matrix,
        TransformSpec::new(TransformMethod::Linear).with_normalize(true),
    )
    .unwrap();

    // Non-finite diagonals are treated as zero: off-diagonals involving A or B
    // are zeroed, while C-C remains normalized to 1.0.
    assert_eq!(transformed.get(0, 1), Some(0.0));
    assert_eq!(transformed.get(0, 2), Some(0.0));
    assert_eq!(transformed.get(1, 2), Some(0.0));
    assert_eq!(transformed.get(2, 2), Some(1.0));
    // Diagonals of A (Inf) and B (NaN) must also be treated as zero before the
    // linear op, producing offset (0.0 * scale + offset = 0.0 with scale=1.0,
    // offset=0.0). Previously the Inf diagonal was normalized to 1.0, yielding
    // 1.0 — contradicting the "treating them as zero" warning.
    assert_eq!(transformed.get(0, 0), Some(0.0));
    assert_eq!(transformed.get(1, 1), Some(0.0));
}

#[test]
fn test_transform_sqrt_negative() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    writeln!(tmp, "2").unwrap();
    writeln!(tmp, "A -4.0").unwrap();
    writeln!(tmp, "B -1.0 -9.0").unwrap();

    let matrix = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap()).unwrap();
    let transformed =
        super::transform_matrix(&matrix, TransformSpec::new(TransformMethod::Sqrt))
            .unwrap();

    assert!(transformed.get(0, 1).unwrap().is_nan());
    assert!(transformed.get(0, 0).unwrap().is_nan());
    assert!(transformed.get(1, 1).unwrap().is_nan());
}

#[test]
fn test_from_relaxed_phylip_truncated() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // 3 sequences but only 3 lower-triangle values (expected 6)
    writeln!(tmp, "3").unwrap();
    writeln!(tmp, "A 0.0").unwrap();
    writeln!(tmp, "B 0.1 0.0").unwrap();

    let result = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap());
    assert!(
        result.is_err(),
        "truncated PHYLIP matrix should return an error"
    );
}

#[test]
fn test_from_relaxed_phylip_duplicate_name() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    writeln!(tmp, "2").unwrap();
    writeln!(tmp, "A 0.0").unwrap();
    writeln!(tmp, "A 0.1 0.0").unwrap();

    let result = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap());
    assert!(
        result.is_err(),
        "duplicate sequence name should return an error"
    );
}

#[test]
fn test_transform_inv_linear_diagonal() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // Full matrix with non-zero diagonal
    writeln!(tmp, "2").unwrap();
    writeln!(tmp, "A 1.0 0.5").unwrap();
    writeln!(tmp, "B 0.5 1.0").unwrap();

    let matrix = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap()).unwrap();
    let transformed =
        super::transform_matrix(&matrix, TransformSpec::new(TransformMethod::InvLinear))
            .unwrap();

    // Off-diagonal: 1.0 - 0.5 = 0.5
    assert_eq!(transformed.get(0, 1), Some(0.5));
    // Diagonal should stay 0 for a valid distance matrix
    assert_eq!(transformed.get(0, 0), Some(0.0));
    assert_eq!(transformed.get(1, 1), Some(0.0));
}

#[test]
fn test_named_matrix_duplicate_name() {
    let names = vec!["A".to_string(), "A".to_string()];
    let result = NamedMatrix::new(names);
    assert!(
        result.is_err(),
        "duplicate sequence name should return an error"
    );
}

#[test]
fn test_from_pair_scores_duplicate_pair_uses_last_value() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // Duplicate pair (A,B) with different values; last value should win.
    writeln!(tmp, "A\tB\t0.1").unwrap();
    writeln!(tmp, "A\tB\t0.9").unwrap();

    let matrix =
        NamedMatrix::from_pair_scores(tmp.path().to_str().unwrap(), 0.0, 1.0).unwrap();
    assert_eq!(matrix.get_by_name("A", "B"), Some(0.9));
}

#[test]
fn test_from_pair_scores_duplicate_self_pair_warns() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // Duplicate self-pair (A,A) with different values; last value should win.
    writeln!(tmp, "A\tA\t0.1").unwrap();
    writeln!(tmp, "A\tA\t0.9").unwrap();

    let matrix =
        NamedMatrix::from_pair_scores(tmp.path().to_str().unwrap(), 0.0, 1.0).unwrap();
    assert_eq!(matrix.get_by_name("A", "A"), Some(0.9));
}

#[test]
fn test_from_relaxed_phylip_extra_values() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // Full 3x3 matrix: upper-triangle values beyond the lower triangle are ignored.
    writeln!(tmp, "3").unwrap();
    writeln!(tmp, "A 0.0 0.1 0.2").unwrap();
    writeln!(tmp, "B 0.1 0.0 0.3").unwrap();
    writeln!(tmp, "C 0.2 0.3 0.0").unwrap();

    let matrix = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap()).unwrap();
    assert_eq!(matrix.get_by_name("A", "B"), Some(0.1));
    assert_eq!(matrix.get_by_name("A", "C"), Some(0.2));
    assert_eq!(matrix.get_by_name("B", "C"), Some(0.3));
}

#[test]
fn test_from_pair_scores_extra_columns() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // Pairwise line with extra columns beyond name1, name2, distance.
    writeln!(tmp, "A\tB\t0.5\textra\tdata").unwrap();

    let matrix =
        NamedMatrix::from_pair_scores(tmp.path().to_str().unwrap(), 0.0, 1.0).unwrap();
    assert_eq!(matrix.get_by_name("A", "B"), Some(0.5));
}

#[test]
fn test_from_relaxed_phylip_asymmetric() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // Asymmetric full 3x3 matrix: upper triangle differs from lower triangle.
    writeln!(tmp, "3").unwrap();
    writeln!(tmp, "A 0.0 0.1 0.2").unwrap();
    writeln!(tmp, "B 0.1 0.0 0.999").unwrap();
    writeln!(tmp, "C 0.2 0.3 0.0").unwrap();

    let result = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap());
    assert!(
        result.is_err(),
        "asymmetric PHYLIP matrix should return an error"
    );
    let msg = format!("{}", result.unwrap_err());
    assert!(msg.contains("asymmetric"));
}

#[test]
fn test_from_relaxed_phylip_asymmetric_nan() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // Full 2x2: lower triangle has 0.5, upper triangle has NaN.
    // Before the fix, `(NaN - 0.5).abs() > 1e-6` evaluated to `false`
    // (NaN comparisons are always false), so the asymmetry was silently missed.
    writeln!(tmp, "2").unwrap();
    writeln!(tmp, "A 0.0 nan").unwrap();
    writeln!(tmp, "B 0.5 0.0").unwrap();

    let result = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap());
    assert!(
        result.is_err(),
        "asymmetric PHYLIP matrix (NaN vs finite) should return an error"
    );
    let msg = format!("{}", result.unwrap_err());
    assert!(msg.contains("asymmetric"));
}

#[test]
fn test_from_relaxed_phylip_symmetric_nan_rejected() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // Full 2x2: both sides are NaN. Symmetric, but still not a usable distance:
    // the reader rejects non-finite cells as a whole-input error (D4).
    writeln!(tmp, "2").unwrap();
    writeln!(tmp, "A 0.0 nan").unwrap();
    writeln!(tmp, "B nan 0.0").unwrap();

    let err = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap())
        .expect_err("non-finite cell must be rejected");
    assert!(
        err.to_string().contains("not finite"),
        "expected a non-finite error, got: {err}"
    );
}

#[test]
fn test_from_pair_scores_duplicate_nan_rejected() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // Duplicate pair (A,B) both NaN: no conflict warning (`total_cmp` treats
    // NaN == NaN as equal; see `scores_conflict`), but the shared value is
    // still non-finite, so the load fails.
    writeln!(tmp, "A\tB\tnan").unwrap();
    writeln!(tmp, "A\tB\tnan").unwrap();

    let err = NamedMatrix::from_pair_scores(tmp.path().to_str().unwrap(), 0.0, 1.0)
        .expect_err("non-finite score must be rejected");
    assert!(
        err.to_string().contains("not finite"),
        "expected a non-finite error, got: {err}"
    );
}

#[test]
fn test_from_pair_scores_duplicate_nan_vs_finite_warns() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // Duplicate pair (A,B): first NaN, then 0.5 — these are genuinely
    // different, so the last value (0.5) is used.
    writeln!(tmp, "A\tB\tnan").unwrap();
    writeln!(tmp, "A\tB\t0.5").unwrap();

    let matrix =
        NamedMatrix::from_pair_scores(tmp.path().to_str().unwrap(), 0.0, 1.0).unwrap();
    // The NaN is overwritten by 0.5 before validation runs, so the matrix is
    // finite and accepted. That is a consequence of last-value-wins, not a
    // second non-finite path: a NaN that survives to the end is rejected.
    assert_eq!(matrix.get_by_name("A", "B"), Some(0.5));
}

#[test]
fn test_from_relaxed_phylip_lower_no_diag() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // Lower-triangular matrix without diagonal values.
    writeln!(tmp, "4").unwrap();
    writeln!(tmp, "A").unwrap();
    writeln!(tmp, "B 0.1").unwrap();
    writeln!(tmp, "C 0.2 0.3").unwrap();
    writeln!(tmp, "D 0.4 0.5 0.6").unwrap();

    let matrix = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap()).unwrap();
    assert_eq!(matrix.get_by_name("A", "B"), Some(0.1));
    assert_eq!(matrix.get_by_name("A", "C"), Some(0.2));
    assert_eq!(matrix.get_by_name("A", "D"), Some(0.4));
    assert_eq!(matrix.get_by_name("B", "C"), Some(0.3));
    assert_eq!(matrix.get_by_name("B", "D"), Some(0.5));
    assert_eq!(matrix.get_by_name("C", "D"), Some(0.6));
    assert_eq!(matrix.get_by_name("A", "A"), Some(0.0));
    assert_eq!(matrix.get_by_name("C", "C"), Some(0.0));
}

#[test]
fn test_from_relaxed_phylip_lower_no_diag_no_header() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // Lower-triangular matrix without header and without diagonal values.
    writeln!(tmp, "A").unwrap();
    writeln!(tmp, "B 0.1").unwrap();
    writeln!(tmp, "C 0.2 0.3").unwrap();

    let matrix = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap()).unwrap();
    assert_eq!(matrix.size(), 3);
    assert_eq!(matrix.get_by_name("A", "B"), Some(0.1));
    assert_eq!(matrix.get_by_name("A", "C"), Some(0.2));
    assert_eq!(matrix.get_by_name("B", "C"), Some(0.3));
}

#[test]
fn test_matrix_format_from_str() {
    assert_eq!(
        "Full".parse::<super::output::MatrixFormat>().unwrap(),
        super::output::MatrixFormat::Full
    );
    assert_eq!(
        "STRICT".parse::<super::output::MatrixFormat>().unwrap(),
        super::output::MatrixFormat::Strict
    );
    let msg = "unknown"
        .parse::<super::output::MatrixFormat>()
        .unwrap_err()
        .to_string();
    assert!(
        msg.contains("unknown matrix format"),
        "unexpected error: {}",
        msg
    );
}

#[test]
fn test_from_relaxed_phylip_basic_full_matrix() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    writeln!(tmp, "3").unwrap();
    writeln!(tmp, "A 0.0 1.0 2.0").unwrap();
    writeln!(tmp, "B 1.0 0.0 3.0").unwrap();
    writeln!(tmp, "C 2.0 3.0 0.0").unwrap();
    tmp.flush().unwrap();

    let matrix = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap()).unwrap();
    assert_eq!(matrix.names(), vec!["A", "B", "C"]);
    assert_eq!(matrix.get_by_name("A", "B"), Some(1.0));
    assert_eq!(matrix.get_by_name("A", "C"), Some(2.0));
    assert_eq!(matrix.get_by_name("B", "C"), Some(3.0));
}

#[test]
fn test_transform_linear() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // Full 2x2: off-diag = 0.5, diags = 1.0
    writeln!(tmp, "2").unwrap();
    writeln!(tmp, "A 1.0 0.5").unwrap();
    writeln!(tmp, "B 0.5 1.0").unwrap();

    let matrix = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap()).unwrap();
    // val = val * scale + offset; scale=2.0, offset=1.0
    let transformed = super::transform_matrix(
        &matrix,
        TransformSpec::new(TransformMethod::Linear)
            .with_scale(2.0)
            .with_offset(1.0),
    )
    .unwrap();

    // Off-diagonal: 0.5 * 2.0 + 1.0 = 2.0
    assert_eq!(transformed.get(0, 1), Some(2.0));
    // Diagonal: 1.0 * 2.0 + 1.0 = 3.0
    assert_eq!(transformed.get(0, 0), Some(3.0));
    assert_eq!(transformed.get(1, 1), Some(3.0));
}

#[test]
fn test_transform_exp() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // Full 2x2: off-diag = 0.5, diags = 0.0
    writeln!(tmp, "2").unwrap();
    writeln!(tmp, "A 0.0 0.5").unwrap();
    writeln!(tmp, "B 0.5 0.0").unwrap();

    let matrix = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap()).unwrap();
    let transformed =
        super::transform_matrix(&matrix, TransformSpec::new(TransformMethod::Exp))
            .unwrap();

    // Off-diagonal: exp(-0.5)
    assert!((transformed.get(0, 1).unwrap() - (-0.5f32).exp()).abs() < 1e-6);
    // Diagonal: exp(-0.0) = 1.0
    assert_eq!(transformed.get(0, 0), Some(1.0));
    assert_eq!(transformed.get(1, 1), Some(1.0));
}

#[test]
fn test_transform_square() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // Full 2x2: off-diag = 0.5, diags = 2.0
    writeln!(tmp, "2").unwrap();
    writeln!(tmp, "A 2.0 0.5").unwrap();
    writeln!(tmp, "B 0.5 2.0").unwrap();

    let matrix = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap()).unwrap();
    let transformed =
        super::transform_matrix(&matrix, TransformSpec::new(TransformMethod::Square))
            .unwrap();

    // Off-diagonal: 0.5 * 0.5 = 0.25
    assert_eq!(transformed.get(0, 1), Some(0.25));
    // Diagonal: 2.0 * 2.0 = 4.0
    assert_eq!(transformed.get(0, 0), Some(4.0));
    assert_eq!(transformed.get(1, 1), Some(4.0));
}

#[test]
fn test_transform_normalize_with_linear() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // Full 3x3 with distinct diagonals; one diagonal is zero to exercise the <=1e-9 branch.
    // d_A = 4.0, d_B = 9.0, d_C = 0.0
    // off-diag: A-B = 6.0, A-C = 0.0, B-C = 5.0
    writeln!(tmp, "3").unwrap();
    writeln!(tmp, "A 4.0 6.0 0.0").unwrap();
    writeln!(tmp, "B 6.0 9.0 5.0").unwrap();
    writeln!(tmp, "C 0.0 5.0 0.0").unwrap();

    let matrix = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap()).unwrap();
    // normalize then linear with scale=2.0, offset=1.0
    let transformed = super::transform_matrix(
        &matrix,
        TransformSpec::new(TransformMethod::Linear)
            .with_scale(2.0)
            .with_offset(1.0)
            .with_normalize(true),
    )
    .unwrap();

    // A-B: 6.0 / sqrt(4*9) = 6.0/6.0 = 1.0 -> 1.0*2.0+1.0 = 3.0
    assert_eq!(transformed.get(0, 1), Some(3.0));
    // A-C: d_C = 0.0 -> branch sets val = 0.0 -> 0.0*2.0+1.0 = 1.0
    assert_eq!(transformed.get(0, 2), Some(1.0));
    // B-C: 5.0 / sqrt(9*0.0) -> d_C = 0.0 branch -> val = 0.0 -> 1.0
    assert_eq!(transformed.get(1, 2), Some(1.0));
    // Diagonal: A: d=4.0>1e-9 -> 1.0 -> 3.0
    assert_eq!(transformed.get(0, 0), Some(3.0));
    // Diagonal: B: d=9.0>1e-9 -> 1.0 -> 3.0
    assert_eq!(transformed.get(1, 1), Some(3.0));
    // Diagonal: C: d=0.0 -> 0.0 -> 0.0*2.0+1.0 = 1.0
    assert_eq!(transformed.get(2, 2), Some(1.0));
}

#[test]
fn test_transform_normalize_negative_diags() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // Full 2x2 with all-negative diagonals. Prior to the fix, `max_diag` was
    // computed with `fold(0.0f32, ...)` which masked negative values and
    // reported `max_diag == 0.0`. The fix uses `NEG_INFINITY` so the true max
    // is reported in the warning. Behaviorally, negative diagonals must be
    // treated like zero diagonals (the `<= 1e-9` branch zeros off-diagonals).
    writeln!(tmp, "2").unwrap();
    writeln!(tmp, "A -4.0 6.0").unwrap();
    writeln!(tmp, "B 6.0 -9.0").unwrap();

    let matrix = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap()).unwrap();
    // normalize then linear with scale=2.0, offset=1.0
    let transformed = super::transform_matrix(
        &matrix,
        TransformSpec::new(TransformMethod::Linear)
            .with_scale(2.0)
            .with_offset(1.0)
            .with_normalize(true),
    )
    .unwrap();

    // Both diagonals are negative, so d_i <= 1e-9 triggers the zero branch:
    // off-diag val = 0.0 -> 0.0*2.0+1.0 = 1.0
    assert_eq!(transformed.get(0, 1), Some(1.0));
    // Diagonals: d <= 1e-9 -> 0.0 -> 0.0*2.0+1.0 = 1.0
    assert_eq!(transformed.get(0, 0), Some(1.0));
    assert_eq!(transformed.get(1, 1), Some(1.0));
}

#[test]
fn test_empty_matrix_boundary() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    writeln!(tmp, "0").unwrap();
    tmp.flush().unwrap();

    let matrix = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap()).unwrap();
    assert_eq!(matrix.size(), 0);
    assert!(matrix.names().is_empty());

    // write_phylip_matrix should emit just the count line "0\n".
    let mut buf = Vec::new();
    super::output::write_phylip_matrix(
        &matrix,
        super::output::MatrixFormat::Full,
        Some(6),
        &mut buf,
    )
    .unwrap();
    assert_eq!(b"0\n", buf.as_slice());
}

#[test]
fn test_write_subset_precision() {
    let names = vec!["A".to_string(), "B".to_string()];
    let mut m = NamedMatrix::new(names).unwrap();
    m.set(0, 1, 0.5).unwrap();

    let mut buf = Vec::new();
    super::output::write_subset(
        &m,
        &["A".to_string(), "B".to_string()],
        Some(6),
        &mut buf,
    )
    .unwrap();
    let output = String::from_utf8(buf).unwrap();
    assert_eq!(output, "2\nA\t0.000000\t0.500000\nB\t0.500000\t0.000000\n");
}

#[test]
fn test_write_subset_deduplicates_names() {
    let names = vec!["A".to_string(), "B".to_string(), "C".to_string()];
    let mut m = NamedMatrix::new(names).unwrap();
    m.set(0, 1, 0.5).unwrap();
    m.set(0, 2, 0.6).unwrap();
    m.set(1, 2, 0.7).unwrap();

    // Duplicate names should be kept once (first occurrence) and not produce
    // duplicate rows/columns in the output.
    let mut buf = Vec::new();
    super::output::write_subset(
        &m,
        &[
            "A".to_string(),
            "B".to_string(),
            "A".to_string(),
            "B".to_string(),
        ],
        Some(6),
        &mut buf,
    )
    .unwrap();
    let output = String::from_utf8(buf).unwrap();
    assert_eq!(output, "2\nA\t0.000000\t0.500000\nB\t0.500000\t0.000000\n");
}

#[test]
fn test_write_phylip_strict_name_truncation_bytes() {
    let names = vec!["αβγδεζηθικλ".to_string(), "B".to_string()];
    let mut m = NamedMatrix::new(names).unwrap();
    m.set(0, 1, 0.5).unwrap();

    let mut buf = Vec::new();
    super::output::write_phylip_matrix(
        &m,
        super::output::MatrixFormat::Strict,
        Some(6),
        &mut buf,
    )
    .unwrap();
    let output = String::from_utf8(buf).unwrap();
    let lines: Vec<&str> = output.lines().collect();

    // No count header: the first line already starts with a 10-byte name field.
    let first_line = lines[0];
    let name_field = &first_line[..10];
    assert_eq!(name_field.len(), 10, "strict name field must be 10 bytes");
    assert!(name_field.starts_with("α"));
    // Full matrix row: "<name> 0.000000 0.500000" (diagonal then off-diagonal).
    assert_eq!(&first_line[10..], " 0.000000 0.500000");
}

#[test]
fn test_write_phylip_strict_rejects_truncation_collision() {
    let names = vec!["AAAAAAAAAA_1".to_string(), "AAAAAAAAAA_2".to_string()];
    let mut m = NamedMatrix::new(names).unwrap();
    m.set(0, 1, 0.5).unwrap();

    let mut buf = Vec::new();
    let err = super::output::write_phylip_matrix(
        &m,
        super::output::MatrixFormat::Strict,
        Some(6),
        &mut buf,
    )
    .unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("10 bytes"), "unexpected error: {}", msg);
}

#[test]
fn test_write_phylip_strict_allows_unique_prefixes() {
    let names = vec!["AAAAAAAAAA".to_string(), "BBBBBBBBBB".to_string()];
    let mut m = NamedMatrix::new(names).unwrap();
    m.set(0, 1, 0.5).unwrap();

    let mut buf = Vec::new();
    super::output::write_phylip_matrix(
        &m,
        super::output::MatrixFormat::Strict,
        Some(6),
        &mut buf,
    )
    .unwrap();
    let output = String::from_utf8(buf).unwrap();
    // Strict PHYLIP has no count header.
    assert_eq!(
        output,
        "AAAAAAAAAA 0.000000 0.500000\nBBBBBBBBBB 0.500000 0.000000\n"
    );
}

#[test]
fn test_single_element_matrix_boundary() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    writeln!(tmp, "1").unwrap();
    writeln!(tmp, "A 0.0").unwrap();
    tmp.flush().unwrap();

    let matrix = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap()).unwrap();
    assert_eq!(matrix.size(), 1);
    assert_eq!(matrix.names(), vec!["A"]);

    // No off-diagonal elements; get(0,0) returns the stored diagonal.
    assert_eq!(matrix.get(0, 0), Some(0.0));

    // write_phylip_matrix Full: "1\nA\t0.000000\n"
    let mut buf = Vec::new();
    super::output::write_phylip_matrix(
        &matrix,
        super::output::MatrixFormat::Full,
        Some(6),
        &mut buf,
    )
    .unwrap();
    let expected = "1\nA\t0.000000\n";
    assert_eq!(expected.as_bytes(), buf.as_slice());
}

#[test]
fn test_phylip_no_header_size_mismatch() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // No declared-size header; row B has too few values for the inferred layout.
    writeln!(tmp, "A 0.0").unwrap();
    writeln!(tmp, "B 0.1").unwrap();

    let result = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap());
    assert!(
        result.is_err(),
        "inconsistent no-header PHYLIP should error"
    );
    let msg = format!("{}", result.unwrap_err());
    assert!(
        !msg.contains("declares 0 sequences"),
        "unexpected 'declares 0 sequences' in error: {}",
        msg
    );
    assert!(
        msg.contains("malformed PHYLIP line"),
        "expected malformed line error, got: {}",
        msg
    );
}

#[test]
fn test_scoring_matrix_set_infers_size() {
    let mut m = ScoringMatrix::with_defaults(0.0, -1.0);
    m.set(2, 5, 7.0).unwrap();

    // Size should be inferred from max_index + 1.
    assert_eq!(m.size(), 6);
    assert_eq!(m.get(2, 5), Some(7.0));
    assert_eq!(m.get(5, 2), Some(7.0));
}

#[test]
fn test_scoring_matrix_set_out_of_bounds_is_rejected() {
    // Out-of-bounds writes on a fixed-size matrix are an error rather than a
    // silent no-op, so a caller cannot believe a write landed.
    let mut m = ScoringMatrix::with_size_and_defaults(3, 0.0, -1.0);
    assert!(m.set(5, 0, 1.0).is_err());
    assert!(m.set(0, 5, 2.0).is_err());
    assert!(m.set(5, 5, 3.0).is_err());

    // Size and existing entries are unchanged.
    assert_eq!(m.size(), 3);
    assert_eq!(m.get(0, 0), None);
    assert_eq!(m.get_or(0, 0), 0.0); // same default
    assert_eq!(m.get_or(0, 1), -1.0); // missing default
}

#[test]
fn test_condensed_matrix_out_of_bounds() {
    let mut m = CondensedMatrix::new(3);
    m.set(0, 1, 0.5).unwrap();

    // Out-of-bounds reads report "no value" instead of returning 0.0.
    assert_eq!(m.get(0, 5), None);
    assert_eq!(m.get(5, 0), None);
    assert_eq!(m.get(5, 5), None);

    // Out-of-bounds writes are rejected, so a caller cannot silently lose one.
    assert!(m.set(0, 5, 9.0).is_err());
    assert!(m.set(5, 0, 9.0).is_err());
    assert!(m.set(5, 5, 9.0).is_err());
    assert_eq!(m.get(0, 1), Some(0.5));
}

#[test]
fn test_named_matrix_out_of_bounds() {
    let names = vec!["A".to_string(), "B".to_string()];
    let mut m = NamedMatrix::new(names).unwrap();
    m.set(0, 1, 0.5).unwrap();

    // Out-of-bounds reads report "no value" instead of returning 0.0.
    assert_eq!(m.get(0, 5), None);
    assert_eq!(m.get(5, 0), None);
    assert_eq!(m.get(5, 5), None);

    // Out-of-bounds writes are rejected.
    assert!(m.set(0, 5, 9.0).is_err());
    assert!(m.set(5, 0, 9.0).is_err());
    assert!(m.set(5, 5, 9.0).is_err());
    assert_eq!(m.get(0, 1), Some(0.5));
}

#[test]
fn test_from_pair_scores_crlf() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // CRLF line endings with leading/trailing whitespace.
    tmp.write_all(b"A\tB\t0.1\r\n  B\tC\t0.2 \r\nC\tA\t0.3\r\n")
        .unwrap();

    let matrix =
        NamedMatrix::from_pair_scores(tmp.path().to_str().unwrap(), 0.0, 1.0).unwrap();
    assert_eq!(matrix.get_by_name("A", "B"), Some(0.1));
    assert_eq!(matrix.get_by_name("B", "C"), Some(0.2));
    assert_eq!(matrix.get_by_name("C", "A"), Some(0.3));
}

#[test]
fn test_from_pair_scores_empty_name() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // Empty first name and whitespace-only second name should be skipped.
    writeln!(tmp, "\tB\t0.1").unwrap();
    writeln!(tmp, "A\t \t0.2").unwrap();
    writeln!(tmp, "A\tC\t0.3").unwrap();

    let matrix =
        NamedMatrix::from_pair_scores(tmp.path().to_str().unwrap(), 0.0, 1.0).unwrap();
    assert_eq!(matrix.size(), 2);
    assert_eq!(matrix.get_by_name("A", "C"), Some(0.3));
}

#[test]
fn test_scoring_matrix_from_pair_scores_crlf() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    tmp.write_all(b"A\tB\t0.1\r\nB\tC\t0.2\r\n").unwrap();

    let (matrix, names) =
        ScoringMatrix::from_pair_scores(tmp.path().to_str().unwrap(), 0.0, -1.0)
            .unwrap();
    assert_eq!(
        names,
        vec!["A".to_string(), "B".to_string(), "C".to_string()]
    );
    // A=0, B=1, C=2 based on insertion order.
    assert_eq!(matrix.get(0, 1), Some(0.1));
    assert_eq!(matrix.get(1, 2), Some(0.2));
    // Not present in the input: nothing stored, so `get` is None and the
    // configured `missing` default comes from `get_or`.
    assert_eq!(matrix.get(0, 2), None);
    assert_eq!(matrix.get_or(0, 2), -1.0);
}

#[test]
fn test_scoring_matrix_from_pair_scores_empty_name() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    writeln!(tmp, "\tB\t0.1").unwrap();
    writeln!(tmp, "A\tC\t0.3").unwrap();

    let (matrix, names) =
        ScoringMatrix::from_pair_scores(tmp.path().to_str().unwrap(), 0.0, -1.0)
            .unwrap();
    assert_eq!(names, vec!["A".to_string(), "C".to_string()]);
    assert_eq!(matrix.get(0, 1), Some(0.3));
}

#[test]
fn test_scoring_matrix_from_pair_scores_duplicate_nan_rejected() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // Duplicate pair (A,B) both NaN: no conflict warning (`total_cmp` in
    // `scores_conflict`), but a surviving non-finite value is still an error.
    writeln!(tmp, "A\tB\tnan").unwrap();
    writeln!(tmp, "A\tB\tnan").unwrap();

    let err = ScoringMatrix::from_pair_scores(tmp.path().to_str().unwrap(), 0.0, -1.0)
        .expect_err("non-finite score must be rejected");
    assert!(
        err.to_string().contains("not finite"),
        "expected a non-finite error, got: {err}"
    );
}

#[test]
fn test_from_relaxed_phylip_numeric_name_with_values() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // No header; the first sequence name is purely numeric but includes values,
    // so it must be parsed as a data row rather than a count header.
    writeln!(tmp, "123 0.0 0.5").unwrap();
    writeln!(tmp, "456 0.5 0.0").unwrap();

    let matrix = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap()).unwrap();
    assert_eq!(matrix.size(), 2);
    assert_eq!(matrix.names(), vec!["123", "456"]);
    assert_eq!(matrix.get_by_name("123", "456"), Some(0.5));
}

#[test]
fn test_from_relaxed_phylip_numeric_name_after_header() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // Explicit count header lets the first data row use a numeric name.
    writeln!(tmp, "2").unwrap();
    writeln!(tmp, "123 0.0 0.5").unwrap();
    writeln!(tmp, "456 0.5 0.0").unwrap();

    let matrix = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap()).unwrap();
    assert_eq!(matrix.size(), 2);
    assert_eq!(matrix.names(), vec!["123", "456"]);
    assert_eq!(matrix.get_by_name("123", "456"), Some(0.5));
}

#[test]
fn test_from_relaxed_phylip_numeric_header_mismatch_error() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // Single integer first line is interpreted as a count header, but the file
    // does not contain that many data rows.
    writeln!(tmp, "123").unwrap();
    writeln!(tmp, "456 0.1").unwrap();
    writeln!(tmp, "789 0.2 0.3").unwrap();

    let result = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap());
    assert!(
        result.is_err(),
        "numeric-only first line with mismatched row count should error"
    );
    let msg = format!("{}", result.unwrap_err());
    assert!(
        msg.contains("add an explicit count header"),
        "error should suggest adding a count header, got: {}",
        msg
    );
}

#[test]
fn test_from_relaxed_phylip_numeric_header_ambiguity_warning() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // The first line is a single integer that matches the row count, and the
    // first sequence name is also numeric. Parsing succeeds, but the caller
    // should be warned that the first line may have been a numeric name.
    writeln!(tmp, "2").unwrap();
    writeln!(tmp, "3 0.1").unwrap();
    writeln!(tmp, "4 0.2 0.0").unwrap();

    let matrix = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap()).unwrap();
    assert_eq!(matrix.size(), 2);
    assert_eq!(matrix.names(), vec!["3", "4"]);
    assert_eq!(matrix.get_by_name("3", "4"), Some(0.2));
}

// ========================================================================
// SciPy parity tests for `CondensedMatrix` indexing.
//
// Mirrors `scipy.spatial.tests.test_distance::TestSquareForm` (line 1555-1619)
// and `TestNumObsY` (line 1622-1673). SciPy's `squareform` converts between
// condensed (upper-triangle vector) and full matrix representations; our
// `CondensedMatrix` uses the same condensed indexing. These tests verify the
// round-trip and the implicit `num_obs_y` behavior (inferring N from the
// condensed vector length via N*(N-1)/2 == len).
// ========================================================================

#[test]
fn test_scipy_squareform_roundtrip() {
    // SciPy `ytdist` condensed vector (15 values for N=6).
    let data = vec![
        662.0, 877.0, 255.0, 412.0, 996.0, 295.0, 468.0, 268.0, 400.0, 754.0, 564.0,
        138.0, 219.0, 869.0, 669.0,
    ];
    let n = 6;
    let m = CondensedMatrix::from_vec(n, data.clone()).unwrap();

    // Dimension invariants.
    assert_eq!(m.size(), n);
    assert_eq!(m.data().len(), n * (n - 1) / 2);

    // Round-trip: every (i, j) pair maps back to data[condensed_index(n, i, j)].
    for i in 0..n {
        // Diagonal is zero by contract.
        assert_eq!(m.get(i, i), Some(0.0));
        for j in (i + 1)..n {
            let idx = condensed_index(n, i, j);
            assert_eq!(m.get(i, j), Some(data[idx]));
            // Symmetric access: get(j, i) must equal get(i, j).
            assert_eq!(m.get(j, i), m.get(i, j));
        }
    }
}

#[test]
fn test_scipy_num_obs_y() {
    // SciPy `num_obs_y` infers N from condensed length via N*(N-1)/2 == len.
    // `CondensedMatrix::from_vec(N, data)` accepts exactly N*(N-1)/2 values;
    // any other length is rejected. Verify for N = 2..10 and a few mismatches.
    for n in 2..=10 {
        let expected_len = n * (n - 1) / 2;
        let data = vec![1.0; expected_len];
        assert!(
            CondensedMatrix::from_vec(n, data).is_ok(),
            "n={} with len={} should succeed",
            n,
            expected_len
        );
    }

    // Mismatched lengths must error (scipy num_obs_y would raise on these).
    assert!(CondensedMatrix::from_vec(3, vec![1.0]).is_err());
    assert!(CondensedMatrix::from_vec(3, vec![1.0, 2.0]).is_err());
    assert!(CondensedMatrix::from_vec(3, vec![1.0, 2.0, 3.0, 4.0]).is_err());
    assert!(CondensedMatrix::from_vec(6, vec![1.0; 14]).is_err());
    assert!(CondensedMatrix::from_vec(6, vec![1.0; 16]).is_err());
}

#[test]
fn test_condensed_matrix_view_matches_inherent_accessors() {
    use super::MatrixView;

    let mut m = CondensedMatrix::new(3);
    m.set(0, 1, 0.5).unwrap();
    m.set(0, 2, 0.8).unwrap();
    m.set(1, 2, 0.3).unwrap();

    assert_eq!(MatrixView::size(&m), 3);

    // The trait reads must agree with the inherent accessors cell by cell.
    for i in 0..3 {
        for j in 0..3 {
            assert_eq!(MatrixView::get(&m, i, j), m.get(i, j));
        }
    }

    assert_eq!(MatrixView::get_or(&m, 0, 1), 0.5);
    // Diagonal: stored implicitly as 0, reported as a value not as "missing".
    assert_eq!(MatrixView::get(&m, 1, 1), Some(0.0));
    assert_eq!(MatrixView::get_or(&m, 1, 1), 0.0);

    // Out of bounds: `get` reports None, `get_or` falls back to the default.
    assert_eq!(MatrixView::get(&m, 3, 0), None);
    assert_eq!(MatrixView::get_or(&m, 3, 0), 0.0);
}

#[test]
fn test_condensed_cell_count_is_checked() {
    // `usize::MAX * (usize::MAX - 1)` overflows on every target. Before the
    // checked multiply the product wrapped to some small value, so `from_vec`
    // compared the data against a bogus expected length and could accept a
    // vector far too short for the size the matrix then reported.
    let err = CondensedMatrix::from_vec(usize::MAX, Vec::new()).unwrap_err();
    assert!(
        matches!(err, crate::error::Error::InvalidParameter(_)),
        "expected InvalidParameter, got {err:?}"
    );
}

#[test]
#[should_panic(expected = "more cells than a usize can index")]
fn test_condensed_matrix_new_panics_instead_of_wrapping() {
    let _ = CondensedMatrix::new(usize::MAX);
}

#[test]
fn test_pair_score_loaders_reject_non_finite_fill_values() {
    // `same` / `missing` are copied into every unset cell, so a non-finite
    // default poisons the matrix silently. Both loaders must reject it, and the
    // message has to name the parameter (not a CLI flag).
    const TSV: &str = "A\tB\t1\n";

    let err =
        NamedMatrix::from_pair_scores_reader(TSV.as_bytes(), f32::NAN, 0.0).unwrap_err();
    assert!(
        err.to_string()
            .contains("same default must be a finite number"),
        "got {err}"
    );

    let err = NamedMatrix::from_pair_scores_reader(TSV.as_bytes(), 0.0, f32::INFINITY)
        .unwrap_err();
    assert!(
        err.to_string()
            .contains("missing default must be a finite number"),
        "got {err}"
    );

    let err = ScoringMatrix::from_pair_scores_reader(TSV.as_bytes(), f32::NAN, 0.0)
        .unwrap_err();
    assert!(
        err.to_string()
            .contains("same default must be a finite number"),
        "got {err}"
    );

    let err =
        ScoringMatrix::from_pair_scores_reader(TSV.as_bytes(), 0.0, f32::NEG_INFINITY)
            .unwrap_err();
    assert!(
        err.to_string()
            .contains("missing default must be a finite number"),
        "got {err}"
    );

    // Finite defaults still load.
    assert!(NamedMatrix::from_pair_scores_reader(TSV.as_bytes(), 1.0, 0.0).is_ok());
    assert!(ScoringMatrix::from_pair_scores_reader(TSV.as_bytes(), 1.0, 0.0).is_ok());
}

#[test]
fn test_write_pair_scores_round_trips_through_the_reader() {
    use super::output::{write_pair_scores, NonFiniteToken};

    let mut matrix = NamedMatrix::new_from_values(
        vec!["A".to_string(), "B".to_string(), "C".to_string()],
        vec![0.5, 1.5, 2.5],
    )
    .unwrap();
    matrix.set_diags(vec![0.0, 0.0, 0.0]).unwrap();

    let mut buf: Vec<u8> = Vec::new();
    write_pair_scores(&matrix, NonFiniteToken::Error, &mut buf).unwrap();

    let (loaded, names) =
        ScoringMatrix::from_pair_scores_reader(buf.as_slice(), 0.0, 0.0).unwrap();
    assert_eq!(names, vec!["A", "B", "C"]);
    for i in 0..3 {
        for j in 0..3 {
            assert_eq!(
                loaded.get_or(i, j),
                matrix.get_or(i, j),
                "cell ({i}, {j}) changed across the round trip"
            );
        }
    }
}

#[test]
fn test_write_pair_scores_na_token_is_documented_as_lossy() {
    use super::output::{write_pair_scores, NonFiniteToken};

    let mut matrix =
        NamedMatrix::new_from_values(vec!["A".to_string(), "B".to_string()], vec![0.5])
            .unwrap();
    matrix.set(0, 1, f32::NAN).unwrap();

    // `Na` writes the cell as NA, which the reader cannot parse back: the cell
    // silently becomes the `missing` default. This is the trade-off the enum
    // documents, and why `Error` exists.
    let mut buf: Vec<u8> = Vec::new();
    write_pair_scores(&matrix, NonFiniteToken::Na, &mut buf).unwrap();
    let text = String::from_utf8(buf.clone()).unwrap();
    assert!(text.contains("A\tB\tNA"), "got {text}");
    let (loaded, _) =
        ScoringMatrix::from_pair_scores_reader(buf.as_slice(), 0.0, 0.25).unwrap();
    assert_eq!(loaded.get_or(0, 1), 0.25);
}

#[test]
fn test_write_pair_scores_error_token_writes_nothing() {
    use super::output::{write_pair_scores, NonFiniteToken};

    let mut matrix =
        NamedMatrix::new_from_values(vec!["A".to_string(), "B".to_string()], vec![0.5])
            .unwrap();
    matrix.set(1, 0, f32::INFINITY).unwrap();

    let mut buf: Vec<u8> = Vec::new();
    let err = write_pair_scores(&matrix, NonFiniteToken::Error, &mut buf).unwrap_err();
    assert!(
        err.to_string()
            .contains("pair score for (A, B) is not a finite number"),
        "got {err}"
    );
    assert!(buf.is_empty(), "a failed write must not emit half a file");
}

#[test]
fn test_scores_conflict_treats_nan_as_equal() {
    // Readers resolve duplicate pairs last-value-wins and only warn when the
    // two values disagree. `total_cmp` makes NaN == NaN, so a repeated NaN is
    // silent while NaN vs a number warns. Without this test the rule has no
    // coverage: duplicate-NaN inputs are now rejected before any output.
    assert!(!super::scores_conflict(f32::NAN, f32::NAN));
    assert!(super::scores_conflict(f32::NAN, 0.5));
    assert!(super::scores_conflict(0.5, f32::NAN));
    assert!(!super::scores_conflict(0.5, 0.5));
    assert!(super::scores_conflict(0.5, 0.6));
    assert!(!super::scores_conflict(f32::INFINITY, f32::INFINITY));
}

#[test]
fn test_from_relaxed_phylip_symmetric_inf_rejected() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    writeln!(tmp, "2").unwrap();
    writeln!(tmp, "A 0.0 inf").unwrap();
    writeln!(tmp, "B inf 0.0").unwrap();

    let err = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap())
        .expect_err("infinite cell must be rejected");
    assert!(
        err.to_string()
            .contains("matrix cell ('A', 'B') is not finite"),
        "expected the offending pair to be named, got: {err}"
    );
}

#[test]
fn test_from_relaxed_phylip_nan_diagonal_rejected() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    // Lower-triangular with diagonal: the NaN sits on the diagonal, which lives
    // in a separate field and is only readable after `set_diags`.
    writeln!(tmp, "2").unwrap();
    writeln!(tmp, "A nan").unwrap();
    writeln!(tmp, "B 0.5 0.0").unwrap();

    let err = NamedMatrix::from_relaxed_phylip(tmp.path().to_str().unwrap())
        .expect_err("non-finite diagonal must be rejected");
    assert!(
        err.to_string()
            .contains("matrix cell ('A', 'A') is not finite"),
        "expected the diagonal cell to be named, got: {err}"
    );
}

#[test]
fn test_from_pair_scores_nan_names_the_cell() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    writeln!(tmp, "A\tB\t0.1").unwrap();
    writeln!(tmp, "B\tC\tinf").unwrap();

    let err = NamedMatrix::from_pair_scores(tmp.path().to_str().unwrap(), 0.0, 1.0)
        .expect_err("non-finite score must be rejected");
    assert!(
        err.to_string()
            .contains("matrix cell ('B', 'C') is not finite"),
        "expected the offending pair to be named, got: {err}"
    );
}

#[test]
fn test_scoring_matrix_from_pair_scores_nan_names_the_cell() {
    use std::io::Write;

    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    writeln!(tmp, "A\tB\t0.1").unwrap();
    writeln!(tmp, "C\tA\tnan").unwrap();

    let err = ScoringMatrix::from_pair_scores(tmp.path().to_str().unwrap(), 0.0, 1.0)
        .expect_err("non-finite score must be rejected");
    assert!(
        err.to_string()
            .contains("matrix cell ('A', 'C') is not finite"),
        "expected the offending pair to be named, got: {err}"
    );
}

#[test]
fn test_set_still_accepts_non_finite_values() {
    // D4 draws the line at the file readers: construction APIs keep the
    // documented contract of storing whatever they are given.
    let mut matrix = NamedMatrix::new(vec!["A".to_string(), "B".to_string()]).unwrap();
    matrix.set(0, 1, f32::NAN).unwrap();
    matrix.set_diags(vec![f32::INFINITY, 0.0]).unwrap();
    assert!(matrix.get(0, 1).unwrap().is_nan());
    assert!(matrix.get(0, 0).unwrap().is_infinite());
}

#[test]
fn test_format_score_table_matches_cli_bytes() {
    // Snapshot of the `mat compare` table: header, six decimals, `NA` for a
    // non-finite score.
    let rows = [
        ("pearson", 0.987_654_3_f32),
        ("mae", 0.25),
        ("euclid", f32::NAN),
    ];
    assert_eq!(
        super::format_score_table(&rows),
        "Method\tScore\npearson\t0.987654\nmae\t0.250000\neuclid\tNA\n"
    );
}

#[test]
fn test_write_pair_row_matches_from_vector_bytes() {
    let mut buf = String::new();
    super::write_pair_row(&mut buf, "A", "B", 0.5);
    super::write_pair_row(&mut buf, "B", "C", f32::NAN);
    assert_eq!(buf, "A\tB\t0.500000\nB\tC\tNaN\n");
}

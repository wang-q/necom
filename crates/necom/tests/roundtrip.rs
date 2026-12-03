//! Randomized round-trip tests for the Newick reader/writer and the matrix
//! loaders.
//!
//! There is no property-testing dependency here on purpose: `necom` keeps its
//! dependency list short, and the properties that matter here need no
//! shrinking — every case is generated from `StdRng::seed_from_u64(seed)`, so a
//! failure can be replayed by rerunning with that seed, and "shrink" means
//! lowering the size parameter by hand.
//!
//! What is asserted, for a tree or a matrix that the generator built:
//!
//! 1. the writer emits syntax its own parser accepts (a quoting or number
//!    formatting bug surfaces here rather than in a user's file);
//! 2. parsing that output and writing it again yields the same string — the
//!    writer is a fixpoint of parse-then-write, so the second save of a file is
//!    byte-identical to the first;
//! 3. leaf names, leaf order, and positive branch lengths survive the trip;
//! 4. the pretty-printer's whitespace parses back to the same tree;
//! 5. a PHYLIP round trip preserves names and values, and the pair-score loader
//!    fills exactly the matrix its lines describe.

use necom::pairmat::{write_phylip_matrix, MatrixFormat, NamedMatrix};
use necom::phylo::Tree;
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use std::fmt::Write as _;

/// Number of generated trees. Enough to hit every branch of the generator
/// (arity 2–4, labelled and unlabelled internals, optional lengths) at every
/// depth it produces, in well under a second.
const TREES: u64 = 200;

/// A generator that emits Newick text directly rather than a tree.
///
/// Building the string is deliberate: the property under test is the round trip
/// through the *parser*, so the input must not come from the crate's own
/// serializer (that would make the test an identity check).
struct NewickGen {
    rng: StdRng,
    counter: usize,
}

impl NewickGen {
    fn new(seed: u64) -> Self {
        Self {
            rng: StdRng::seed_from_u64(seed),
            counter: 0,
        }
    }

    /// Labels carry a counter, so no leaf can collide with another leaf or with
    /// an internal node — a duplicate name would fail for a reason that has
    /// nothing to do with round-tripping.
    fn label(&mut self) -> String {
        self.counter += 1;
        let prefix = ["A", "leaf", "x", "node"][self.rng.random_range(0..4)];
        format!("{prefix}{}", self.counter)
    }

    /// Only positive finite lengths: the writer drops `len <= 0.0` by design,
    /// so a zero-length branch would fail the "lengths survive" check for a
    /// documented reason rather than a defect.
    fn length(&mut self) -> f64 {
        (self.rng.random_range(0..10_000) as f64) / 1000.0 + 0.001
    }

    fn subtree(&mut self, depth: usize, leaves: &mut Vec<String>) -> String {
        let mut out = String::new();

        if depth == 0 || self.rng.random_bool(0.45) {
            let name = self.label();
            leaves.push(name.clone());
            out.push_str(&name);
            if self.rng.random_bool(0.85) {
                let _ = write!(out, ":{}", self.length());
            }
            return out;
        }

        let children = self.rng.random_range(2..=4);
        out.push('(');
        for i in 0..children {
            if i > 0 {
                out.push(',');
            }
            let child = self.subtree(depth - 1, leaves);
            out.push_str(&child);
        }
        out.push(')');
        if self.rng.random_bool(0.4) {
            let name = self.label();
            out.push_str(&name);
        }
        if self.rng.random_bool(0.6) {
            let _ = write!(out, ":{}", self.length());
        }
        out
    }

    /// One complete Newick expression, plus the leaf names it implies.
    fn tree(&mut self, max_depth: usize) -> (String, Vec<String>) {
        let mut leaves = Vec::new();
        let body = self.subtree(max_depth, &mut leaves);
        (format!("{body};"), leaves)
    }
}

/// Walk one input through parse → write → parse → write and compare.
fn check_newick(seed: u64, input: &str, expected_leaves: &[String]) {
    let first = Tree::from_newick(input).unwrap_or_else(|err| {
        panic!("seed {seed}: generated input does not parse\n{input}\n{err}")
    });

    let canonical = first.to_newick();
    let second = Tree::from_newick(&canonical).unwrap_or_else(|err| {
        panic!("seed {seed}: the writer emitted unparseable Newick\n{canonical}\n{err}")
    });

    assert_eq!(
        canonical,
        second.to_newick(),
        "seed {seed}: write → parse → write is not a fixpoint for\n{input}"
    );

    let expected: Vec<Option<&str>> =
        expected_leaves.iter().map(|s| Some(s.as_str())).collect();
    assert_eq!(
        first.leaf_names(),
        expected,
        "seed {seed}: leaf names or order changed for\n{input}"
    );
    assert_eq!(
        second.leaf_names(),
        expected,
        "seed {seed}: leaf names or order changed after a second parse of\n{canonical}"
    );

    let leaves_a = first.leaves();
    let leaves_b = second.leaves();
    assert_eq!(leaves_a.len(), leaves_b.len(), "seed {seed}: leaf count");
    for (a, b) in leaves_a.iter().zip(&leaves_b) {
        let len_a = first.node(*a).and_then(|n| n.length());
        let len_b = second.node(*b).and_then(|n| n.length());
        assert_eq!(
            len_a, len_b,
            "seed {seed}: branch length changed for\n{input}"
        );
    }

    let pretty = first.to_newick_with_format("  ");
    let reparsed = Tree::from_newick(&pretty).unwrap_or_else(|err| {
        panic!("seed {seed}: indented output does not parse\n{pretty}\n{err}")
    });
    assert_eq!(
        reparsed.to_newick(),
        canonical,
        "seed {seed}: indented output parses to a different tree"
    );
}

#[test]
fn newick_roundtrip_is_stable() {
    for seed in 0..TREES {
        let mut gen = NewickGen::new(seed);
        // Depths 1–3 keep a case at a few hundred leaves at most, which is
        // enough shape variety without turning the suite into a benchmark.
        let depth = 1 + (seed as usize % 3);
        let (input, leaves) = gen.tree(depth);
        check_newick(seed, &input, &leaves);
    }
}

/// Labels that need quoting, plus NHX annotations, written by hand.
///
/// The generator only emits plain alphanumeric labels, because reproducing the
/// quoting rules inside the test would test the test. These literals are the
/// specification instead: whatever the parser hands back must quote the same
/// way on the way out.
#[test]
fn reserved_characters_in_labels_roundtrip() {
    let cases: &[(&str, &[&str])] = &[
        ("(A B:1,'O''Brien':2);", &["A B", "O'Brien"]),
        ("('x,y':1,'a:b':2,'c;d':3);", &["x,y", "a:b", "c;d"]),
        ("('(paren)':1,'[square]':2);", &["(paren)", "[square]"]),
        ("((A:1,B:2)'inner label':3,C:4);", &["A", "B", "C"]),
        ("(A:0.5[&&NHX:S=human:E=1.5],B:2);", &["A", "B"]),
        ("(A[&&NHX:note=a\\:b],B);", &["A", "B"]),
        ("(A:1e-3,B:2.5E+2);", &["A", "B"]),
    ];

    for (input, leaves) in cases {
        let expected: Vec<String> = leaves.iter().map(|s| s.to_string()).collect();
        check_newick(0, input, &expected);
    }
}

/// A matrix whose values are binary fractions, so `Display` and `FromStr` agree
/// exactly and `assert_eq!` on `f32` is meaningful.
fn matrix(seed: u64, size: usize) -> NamedMatrix {
    let mut rng = StdRng::seed_from_u64(seed);
    let names: Vec<String> = (0..size).map(|i| format!("seq{i:02}")).collect();
    let values: Vec<f32> = (0..size * (size - 1) / 2)
        .map(|_| rng.random_range(-8000..8000) as f32 / 8.0)
        .collect();
    NamedMatrix::new_from_values(names, values).expect("generated names are unique")
}

#[test]
fn phylip_full_roundtrip_preserves_values() {
    for seed in 0..64 {
        let size = 2 + (seed as usize % 9);
        let original = matrix(seed, size);

        let mut out: Vec<u8> = Vec::new();
        write_phylip_matrix(&original, MatrixFormat::Full, None, &mut out)
            .expect("writing to a Vec cannot fail");

        let reloaded = NamedMatrix::from_relaxed_phylip_reader(out.as_slice())
            .unwrap_or_else(|err| {
                panic!(
                    "seed {seed}: own output does not load\n{}\n{err}",
                    String::from_utf8_lossy(&out)
                )
            });

        assert_eq!(reloaded.names(), original.names(), "seed {seed}: names");
        for i in 0..size {
            for j in 0..i {
                assert_eq!(
                    reloaded.get(i, j),
                    original.get(i, j),
                    "seed {seed}: value at ({i}, {j}) changed"
                );
            }
        }
    }
}

#[test]
fn phylip_lower_roundtrip_preserves_values() {
    for seed in 0..64 {
        let size = 2 + (seed as usize % 9);
        let original = matrix(seed, size);

        let mut out: Vec<u8> = Vec::new();
        write_phylip_matrix(&original, MatrixFormat::Lower, None, &mut out)
            .expect("writing to a Vec cannot fail");

        let reloaded = NamedMatrix::from_relaxed_phylip_reader(out.as_slice())
            .unwrap_or_else(|err| {
                panic!(
                    "seed {seed}: own output does not load\n{}\n{err}",
                    String::from_utf8_lossy(&out)
                )
            });

        assert_eq!(reloaded.names(), original.names(), "seed {seed}: names");
        // The lower format omits the diagonal, so only the triangle can be
        // compared; the diagonal comes back as the loader's default.
        for i in 0..size {
            for j in 0..i {
                assert_eq!(
                    reloaded.get(i, j),
                    original.get(i, j),
                    "seed {seed}: value at ({i}, {j}) changed"
                );
            }
        }
    }
}

#[test]
fn phylip_strict_roundtrip_keeps_shape() {
    for seed in 0..32 {
        let size = 2 + (seed as usize % 9);
        let original = matrix(seed, size);

        let mut out: Vec<u8> = Vec::new();
        write_phylip_matrix(&original, MatrixFormat::Strict, None, &mut out)
            .expect("names are short and unique");

        let reloaded = NamedMatrix::from_relaxed_phylip_reader(out.as_slice())
            .unwrap_or_else(|err| {
                panic!(
                    "seed {seed}: own output does not load\n{}\n{err}",
                    String::from_utf8_lossy(&out)
                )
            });

        assert_eq!(reloaded.size(), size, "seed {seed}: size");
        // `Strict` prints six decimals, so this is a tolerance test, not an
        // equality test.
        for i in 0..size {
            for j in 0..i {
                let (a, b) = (
                    reloaded.get(i, j).unwrap_or_default(),
                    original.get(i, j).unwrap_or_default(),
                );
                assert!(
                    (a - b).abs() < 1e-5,
                    "seed {seed}: value at ({i}, {j}) moved from {b} to {a}"
                );
            }
        }
    }
}

#[test]
fn pair_score_loader_fills_the_matrix_its_lines_describe() {
    for seed in 0..64 {
        let mut rng = StdRng::seed_from_u64(seed);
        let size = 2 + (seed as usize % 7);
        let names: Vec<String> = (0..size).map(|i| format!("s{i}")).collect();

        // Emit every pair once, in row-major order, so the first-seen name
        // order is the sequence order and each cell has exactly one source.
        let mut text = String::new();
        let mut expected: Vec<Vec<f32>> = vec![vec![f32::NAN; size]; size];
        for i in 0..size {
            for j in 0..i {
                let value = rng.random_range(-8000..8000) as f32 / 8.0;
                let _ = writeln!(text, "{}\t{}\t{}", names[j], names[i], value);
                expected[i][j] = value;
                expected[j][i] = value;
            }
        }

        // The fill defaults must be finite (the loader rejects NaN/inf), so a
        // negative sentinel stands in for "unset" here; every off-diagonal cell
        // is asserted against its own line anyway.
        let loaded = NamedMatrix::from_pair_scores_reader(text.as_bytes(), 0.0, -1.0)
            .unwrap_or_else(|err| {
                panic!("seed {seed}: generated table does not load\n{err}")
            });

        assert_eq!(loaded.size(), size, "seed {seed}: size");
        assert_eq!(
            loaded.names(),
            names.iter().map(|s| s.as_str()).collect::<Vec<_>>()
        );
        for (i, row) in expected.iter().enumerate() {
            for (j, &value) in row.iter().enumerate() {
                if i == j {
                    continue;
                }
                assert_eq!(
                    loaded.get(i, j),
                    Some(value),
                    "seed {seed}: value at ({i}, {j})"
                );
            }
        }
    }
}

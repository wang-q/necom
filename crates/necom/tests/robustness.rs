//! The parsers must reject bad input, never panic on it.
//!
//! These are not coverage-guided fuzzers. `cargo-fuzz` needs a nightly
//! toolchain, a `no_main` harness, and a target directory that wants to live in
//! the workspace, which would make the nightly-only job the first thing to rot.
//! What runs here instead is determinism-heavy random input: a few thousand
//! strings per entry point, drawn from an alphabet biased towards the
//! structural characters, where a hand-written recursive-descent parser is most
//! likely to slice a `str` on a non-boundary or index past its end.
//!
//! A test passes when the call *returns*. `Err` is a pass: the contract is that
//! malformed input produces [`necom::Error`], not a panic and not a hang.
//! Everything is seeded per case, so a failure names the seed that reproduces
//! it.

use necom::pairmat::NamedMatrix;
use necom::phylo::Tree;
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

/// Newick's punctuation plus the characters that appear inside labels and NHX
/// annotations. Non-ASCII is included because label quoting is char-based and a
/// byte-based quote check would split a multi-byte character.
const NEWICK_ALPHABET: &[char] = &[
    '(', ')', '[', ']', ',', ':', ';', '\'', '"', '&', 'N', 'H', 'X', '=', ' ', '\n',
    '\t', 'A', '1', '.', '-', '+', 'e', '\\', 'é', '😀',
];

/// PHYLIP and pair-score input: whitespace-separated fields and numbers.
const TABLE_ALPHABET: &[char] = &[
    'A', 'B', 'C', '0', '1', '2', '9', '.', '-', '+', 'e', ' ', '\t', '\n', '\u{feff}',
    'X', '_',
];

fn random_string(rng: &mut StdRng, alphabet: &[char], max_len: usize) -> String {
    let len = rng.random_range(0..=max_len);
    (0..len)
        .map(|_| alphabet[rng.random_range(0..alphabet.len())])
        .collect()
}

#[test]
fn newick_parser_returns_on_arbitrary_text() {
    let mut rng = StdRng::seed_from_u64(0x6e65_7769_636b);
    for case in 0..5_000 {
        let input = random_string(&mut rng, NEWICK_ALPHABET, 120);

        // Both entry points, because they take different paths through the
        // grammar: `_multi` loops over top-level expressions, `from_newick`
        // requires exactly one and then rejects trailing input.
        let single = Tree::from_newick(&input);
        let _ = Tree::from_newick_multi(&input);

        // A writer that cannot re-read its own output is a writer bug, and this
        // is the only place that sees inputs nobody would type by hand.
        if let Ok(tree) = single {
            let written = tree.to_newick();
            if Tree::from_newick(&written).is_err() {
                panic!("case {case}: writer output does not re-parse\ninput: {input:?}\nwritten: {written:?}");
            }
        }
    }
}

#[test]
fn newick_depth_limit_is_enforced_without_overflowing_the_stack() {
    // Comfortably valid: a left-leaning spine 100 levels deep, well under the
    // documented nesting limit. Names are unique per level because the tree
    // rejects duplicates.
    let mut shallow = String::from("A0");
    for i in 1..=100 {
        shallow = format!("({shallow},A{i})");
    }
    shallow.push(';');
    assert!(
        Tree::from_newick(&shallow).is_ok(),
        "100 levels of nesting should parse"
    );

    // Above the limit the parser must bail out with an error rather than
    // recurse into a stack overflow; 20_000 is far past any real input.
    let deep = format!("{}A{};", "(".repeat(20_000), ")".repeat(20_000));
    assert!(
        Tree::from_newick(&deep).is_err(),
        "nesting past the limit should be rejected"
    );
}

#[test]
fn phylip_loader_returns_on_arbitrary_text() {
    let mut rng = StdRng::seed_from_u64(0x7068_796c_6970);
    for _ in 0..3_000 {
        let input = random_string(&mut rng, TABLE_ALPHABET, 200);
        let _ = NamedMatrix::from_relaxed_phylip_reader(input.as_bytes());
    }
}

#[test]
fn pair_score_loader_returns_on_arbitrary_text() {
    let mut rng = StdRng::seed_from_u64(0x7061_6972_7331);
    for _ in 0..3_000 {
        let input = random_string(&mut rng, TABLE_ALPHABET, 200);
        let _ = NamedMatrix::from_pair_scores_reader(input.as_bytes(), 0.0, f32::NAN);
    }
}

/// Sizes at the edge of the loaders' arithmetic: zero, one, and a triangle whose
/// length must match exactly.
#[test]
fn phylip_loader_handles_degenerate_sizes() {
    assert!(
        NamedMatrix::from_relaxed_phylip_reader("0\n".as_bytes()).is_ok(),
        "an empty matrix is valid"
    );
    assert!(
        NamedMatrix::from_relaxed_phylip_reader("1\nonly\t0\n".as_bytes()).is_ok(),
        "a single row is valid"
    );
    assert!(
        NamedMatrix::from_relaxed_phylip_reader(
            "3\nA\t0\nB\t1\t0\nC\t2\t3\t0\n".as_bytes()
        )
        .is_ok(),
        "a lower triangle with a diagonal is valid"
    );
    // One value short of the declared size: rejected, not silently padded.
    assert!(
        NamedMatrix::from_relaxed_phylip_reader(
            "3\nA\t0\nB\t1\t0\nC\t2\t3\n".as_bytes()
        )
        .is_err(),
        "a short row must be rejected"
    );
}

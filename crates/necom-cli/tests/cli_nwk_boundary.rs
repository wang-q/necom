#[macro_use]
#[path = "common/mod.rs"]
mod common;

use common::NecomCmd;

// ================================================================================================
// Boundary and regression tests for necom nwk
// ================================================================================================

#[test]
fn command_empty_stdin() {
    // Empty stdin should produce a friendly parse error, not a panic.
    let (_, stderr) = NecomCmd::new()
        .args(&["nwk", "stat", "stdin"])
        .stdin("")
        .run_fail();

    assert!(
        stderr.contains("error") || stderr.contains("Error") || stderr.contains("parse")
    );
}

#[test]
fn command_missing_semicolon() {
    // Missing semicolon should produce a parse error, not a panic.
    let (_, stderr) = NecomCmd::new()
        .args(&["nwk", "stat", "stdin"])
        .stdin("(A,B)C")
        .run_fail();

    assert!(
        stderr.contains("error")
            || stderr.contains("Error")
            || stderr.contains("parse")
            || stderr.contains(";")
    );
}

#[test]
fn command_single_node_round_trip() {
    // A single-node tree should round-trip cleanly.
    let (stdout, _) = NecomCmd::new()
        .args(&["nwk", "indent", "stdin", "--compact"])
        .stdin("A;")
        .run();

    assert_eq!(stdout.trim(), "A;");
}

#[test]
fn command_non_finite_branch_lengths_omitted() {
    // NaN, infinity, negative, and zero branch lengths should all be omitted on output.
    let input = "(A:NaN,B:inf,C:-inf,D:-1.0,E:0.0)Root;";
    let (stdout, _) = NecomCmd::new()
        .args(&["nwk", "indent", "stdin", "--compact"])
        .stdin(input)
        .run();

    assert_eq!(stdout.trim(), "(A,B,C,D,E)Root;");
}

#[test]
fn command_stat_empty_tree_file() {
    // A file with only whitespace should report an error, not panic.
    let (_, stderr) = NecomCmd::new()
        .args(&["nwk", "stat", "stdin"])
        .stdin("   \n\n   ")
        .run_fail();

    assert!(
        stderr.contains("error") || stderr.contains("Error") || stderr.contains("parse")
    );
}

#[test]
fn command_unbalanced_parens() {
    // Unbalanced parentheses should produce a parse error, not panic.
    let (_, stderr) = NecomCmd::new()
        .args(&["nwk", "stat", "stdin"])
        .stdin("(A,B;")
        .run_fail();

    assert!(
        stderr.contains("error")
            || stderr.contains("Error")
            || stderr.contains("parse")
            || stderr.contains("(")
    );
}

#[test]
fn command_distance_uses_first_tree_only() {
    // distance processes the first tree and ignores the rest without error.
    let (stdout, _) = NecomCmd::new()
        .args(&["nwk", "distance", "stdin"])
        .stdin("(A:1,B:2)Root;(C,D)Other;")
        .run();

    assert!(stdout.contains("A"));
    assert!(stdout.contains("B"));
    assert!(!stdout.contains("Other"));
}

#[test]
fn command_nested_top_level_comments() {
    // Nested or escaped top-level comments should be skipped by the parser.
    let input = "[header [nested] end] (A,B)R; [tail \\] ok] (C,D)S;";
    let (stdout, _) = NecomCmd::new()
        .args(&["nwk", "indent", "stdin", "--compact"])
        .stdin(input)
        .run();

    assert!(stdout.contains("R"));
    assert!(stdout.contains("S"));
    assert!(!stdout.contains("header"));
    assert!(!stdout.contains("tail"));
}

#[test]
fn command_to_svg_invalid_width() {
    let (_, stderr) = NecomCmd::new()
        .args(&["nwk", "to-svg", "stdin", "-w", "0"])
        .stdin("(A,B)R;")
        .run_fail();

    assert!(stderr.contains("positive finite number"));
}

#[test]
fn command_to_svg_invalid_vskip() {
    let (_, stderr) = NecomCmd::new()
        .args(&["nwk", "to-svg", "stdin", "-v=-1"])
        .stdin("(A,B)R;")
        .run_fail();

    assert!(stderr.contains("positive finite number"));
}

#[test]
fn command_deroot_symmetric() {
    // Deroot should collapse both sides of a bifurcating root.
    let (stdout, _) = NecomCmd::new()
        .args(&["nwk", "reroot", "stdin", "-d"])
        .stdin("((A,B),(C,D));")
        .run();

    assert_eq!(stdout.trim(), "(A,B,C,D);");
}

#[test]
fn command_label_duplicate_name_warning() {
    // Duplicate node names should trigger a warning when selected by name.
    let (stdout, stderr) = NecomCmd::new()
        .args(&["nwk", "label", "stdin", "-n", "A"])
        .stdin("((A,A),(B,C));")
        .run();

    assert!(stdout.contains("A"));
    assert!(stderr.contains("duplicate node name"));
}

#[test]
fn command_prune_duplicate_name_warning() {
    // Duplicate node names should trigger a warning when pruned.
    let (stdout, stderr) = NecomCmd::new()
        .args(&["nwk", "prune", "stdin", "-n", "A"])
        .stdin("((A,A),(B,C));")
        .run();

    assert!(stderr.contains("duplicate node name"));
    // Only one A is removed, leaving the other.
    assert!(stdout.contains("A"));
}

// Windows uses a 1 MB default stack for the main thread of a new process,
// while Rust test threads get 2 MB. The 200-level recursion in parsing plus
// serialization produces large stack frames in debug builds and can overflow
// the smaller Windows stack. Release builds pass because smaller stack frames
// fit within the same limit, so this is only skipped on Windows in debug mode.
#[test]
#[cfg_attr(
    target_os = "windows",
    ignore = "deep recursion may overflow the small default Windows stack"
)]
fn command_deep_tree_indent_no_panic() {
    // A deeply nested cladogram should be parsed and serialized without panic.
    let deep_tree = "(".repeat(200) + "A" + &")".repeat(200) + ";";
    let (stdout, _) = NecomCmd::new()
        .args(&["nwk", "indent", "stdin", "--compact"])
        .stdin(&deep_tree)
        .run();
    assert!(stdout.contains("A"));
    assert!(stdout.ends_with(";\n") || stdout.ends_with(';'));
}

// See the comment on `command_deep_tree_indent_no_panic` for why this is
// ignored on Windows. The SVG layout itself is iterative; the recursion here
// comes from parsing the deeply nested input.
#[test]
#[cfg_attr(
    target_os = "windows",
    ignore = "deep recursion may overflow the small default Windows stack"
)]
fn command_deep_tree_to_svg_no_panic() {
    // A deeply nested cladogram should be rendered without panic.
    let deep_tree = "(".repeat(200) + "A" + &")".repeat(200) + ";";
    let (stdout, _) = NecomCmd::new()
        .args(&["nwk", "to-svg", "stdin"])
        .stdin(&deep_tree)
        .run();
    assert!(stdout.contains("<svg xmlns=\"http://www.w3.org/2000/svg\""));
    assert!(stdout.contains("</svg>"));
}

#[test]
fn command_distance_phylip_unnamed_nodes_get_synthetic_labels() {
    // Unnamed nodes are given `#<id>` labels; the matrix is still valid Phylip.
    let (stdout, _) = NecomCmd::new()
        .args(&["nwk", "distance", "stdin", "--phylip"])
        .stdin("(,);")
        .run();

    assert!(
        stdout.contains('#'),
        "expected synthetic labels, got stdout: {}",
        stdout
    );
}

#[test]
fn command_exclusion_flags_are_named_no_something() {
    // `--no-internal` and `-I` are the same switch, and the long name is the
    // one that tells the truth: the flag removes a node class, it does not
    // select it.
    let (long_out, _) = NecomCmd::new()
        .args(&[
            "nwk",
            "label",
            "tests/newick/catarrhini.nwk",
            "--no-internal",
        ])
        .run();
    let (short_out, _) = NecomCmd::new()
        .args(&["nwk", "label", "tests/newick/catarrhini.nwk", "-I"])
        .run();

    assert_eq!(long_out, short_out);
    assert!(
        !long_out.contains("Hominini"),
        "--no-internal must drop internal labels, got: {}",
        long_out
    );
}

#[test]
fn command_old_exclusion_flag_names_are_rejected() {
    // The rename is a clean break: `--internal` / `--leaf` read as the
    // opposite of what they did, so a stale script must stop here instead of
    // filtering the wrong node class in silence.
    for flag in ["--internal", "--leaf"] {
        let (_, stderr) = NecomCmd::new()
            .args(&["nwk", "label", "tests/newick/catarrhini.nwk", flag])
            .run_fail();

        assert!(
            stderr.contains("unexpected argument"),
            "{} must be rejected, got: {}",
            flag,
            stderr
        );
    }
}

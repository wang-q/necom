#[macro_use]
#[path = "common/mod.rs"]
mod common;

use common::NecomCmd;
use std::io::Write;
use tempfile::Builder;

#[test]
fn command_nwk_comment_dot_default_color() {
    let mut file = Builder::new().suffix(".nwk").tempfile().unwrap();
    writeln!(file, "(A,B);").unwrap();

    let (stdout, _) = NecomCmd::new()
        .args(&[
            "nwk",
            "comment",
            file.path().to_str().unwrap(),
            "--node",
            "A",
            "--dot",
        ])
        .run();

    assert!(stdout.contains(":dot=black"));
}

#[test]
fn command_nwk_comment_dot_custom_color() {
    let mut file = Builder::new().suffix(".nwk").tempfile().unwrap();
    writeln!(file, "(A,B);").unwrap();

    let (stdout, _) = NecomCmd::new()
        .args(&[
            "nwk",
            "comment",
            file.path().to_str().unwrap(),
            "--node",
            "A",
            "--dot",
            "red",
        ])
        .run();

    assert!(stdout.contains(":dot=red"));
    assert!(!stdout.contains(":dot=black"));
}

#[test]
fn command_nwk_comment_string_with_reserved_chars_round_trip() {
    let mut file = Builder::new().suffix(".nwk").tempfile().unwrap();
    writeln!(file, "(A,B);").unwrap();

    let (stdout, _) = NecomCmd::new()
        .args(&[
            "nwk",
            "comment",
            file.path().to_str().unwrap(),
            "--node",
            "A",
            "--string",
            "x]y\\z",
        ])
        .run();

    // The reserved characters must be escaped in the Newick output.
    assert!(stdout.contains(":string=x\\]y\\\\z"));

    // The generated Newick must remain parseable.
    let mut out_file = Builder::new().suffix(".nwk").tempfile().unwrap();
    writeln!(out_file, "{}", stdout.trim()).unwrap();
    NecomCmd::new()
        .args(&["nwk", "info", out_file.path().to_str().unwrap()])
        .run();
}

#[test]
fn command_nwk_comment_no_dot_leaves_node_unchanged() {
    let mut file = Builder::new().suffix(".nwk").tempfile().unwrap();
    writeln!(file, "(A,B);").unwrap();

    let (stdout, _) = NecomCmd::new()
        .args(&[
            "nwk",
            "comment",
            file.path().to_str().unwrap(),
            "--node",
            "A",
        ])
        .run();

    assert!(!stdout.contains(":dot"));
}

#[test]
fn command_nwk_comment_lca_three_names_targets_common_ancestor() {
    let mut file = Builder::new().suffix(".nwk").tempfile().unwrap();
    writeln!(file, "((A,B),(C,D));").unwrap();

    let (stdout, _) = NecomCmd::new()
        .args(&[
            "nwk",
            "comment",
            file.path().to_str().unwrap(),
            "--lca",
            "A,B,C",
            "--dot",
            "red",
        ])
        .run();

    // The LCA of A, B, and C is the root, so the root comment carries the dot.
    assert!(stdout.contains("[&&NHX:dot=red]"));
}

#[test]
fn command_nwk_comment_short_flags_and_aliases() {
    let mut file = Builder::new().suffix(".nwk").tempfile().unwrap();
    writeln!(file, "(A,B);").unwrap();
    let path = file.path().to_str().unwrap();

    let (stdout_long, _) = NecomCmd::new()
        .args(&["nwk", "comment", path, "--node", "A", "--string", "x"])
        .run();
    assert!(stdout_long.contains(":string=x"));

    let (stdout_short, _) = NecomCmd::new()
        .args(&["nwk", "comment", path, "--node", "A", "-s", "x"])
        .run();
    assert_eq!(stdout_long, stdout_short);
    assert!(stdout_short.contains(":string=x"));

    let (stdout_long, _) = NecomCmd::new()
        .args(&["nwk", "comment", path, "--node", "A", "--comment-text", "y"])
        .run();
    assert!(stdout_long.contains(":comment=y"));

    // `--comment` used to be a visible alias here while `nwk topo --comment`
    // means "keep comments", so the same word added text in one command and
    // kept it in the other. The alias is gone; only `--comment-text` remains.
    let (_, stderr) = NecomCmd::new()
        .args(&["nwk", "comment", path, "--node", "A", "--comment", "y"])
        .run_fail();
    assert!(
        stderr.contains("unexpected argument '--comment'"),
        "expected `--comment` to be rejected, got: {stderr}"
    );

    // Write a property and then remove it with the regex short flag.
    let (stdout, _) = NecomCmd::new()
        .args(&["nwk", "comment", path, "--node", "A", "--string", "temp"])
        .run();
    assert!(stdout.contains(":string=temp"));

    let mut temp_in = Builder::new().suffix(".nwk").tempfile().unwrap();
    writeln!(temp_in, "{}", stdout.trim()).unwrap();
    let temp_path = temp_in.path().to_str().unwrap();
    let (stdout_remove, _) = NecomCmd::new()
        .args(&["nwk", "comment", temp_path, "-R", "^string="])
        .run();
    assert!(!stdout_remove.contains(":string="));
}

#[test]
fn command_nwk_comment_without_selector_warns() {
    // The tree comes back unchanged; that is a no-op, not a success.
    let (stdout, stderr) = NecomCmd::new()
        .args(&["nwk", "comment", "tests/newick/abc.nwk", "--string", "x"])
        .run();

    assert_eq!(stdout.trim(), "((A,B),C);");
    assert!(
        stderr.contains("no --node/--lca provided"),
        "expected a no-selection warning, got stderr: {}",
        stderr
    );
}

#[test]
fn command_nwk_comment_remove_ignores_selection_warns() {
    // `--remove` rewrites the whole tree, so a selection next to it is dead.
    let (_, stderr) = NecomCmd::new()
        .args(&[
            "nwk",
            "comment",
            "tests/newick/abc.nwk",
            "-n",
            "A",
            "--remove",
            "string",
        ])
        .run();

    assert!(
        stderr.contains("--remove applies to all nodes; the node selection is ignored"),
        "expected a --remove override warning, got stderr: {}",
        stderr
    );
}

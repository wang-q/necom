//! Which commands tolerate an empty or multi-tree Newick input.
//!
//! `libs::io` exposes four named entry points (`read_trees`,
//! `read_trees_allow_empty`, `read_first_tree`, `read_single_tree`) so the
//! policy is visible at the call site. These tests pin the policy per command:
//! a silent change of reader would otherwise be invisible until a user hits an
//! empty file.

#[macro_use]
#[path = "common/mod.rs"]
mod common;

use common::NecomCmd;
use std::fs;
use tempfile::TempDir;

fn write(dir: &TempDir, name: &str, content: &str) -> String {
    let path = dir.path().join(name);
    fs::write(&path, content).unwrap();
    path.to_str().unwrap().to_string()
}

#[test]
fn nwk_accepts_multi_tree_and_warns() {
    // `nwk distance` is a first-tree command: extra trees are ignored with a
    // warning, which is the documented `nwk` convention.
    let dir = TempDir::new().unwrap();
    let input = write(&dir, "two.nwk", "(A:1,B:2);\n(C:1,D:2);\n");

    let (stdout, stderr) = NecomCmd::new().args(&["nwk", "distance", &input]).run();

    assert!(!stdout.is_empty(), "distance should print a matrix");
    assert!(
        stderr.contains("only the first will be processed"),
        "expected a multi-tree warning, got: {stderr}"
    );
}

#[test]
fn nwk_rejects_empty_input() {
    let dir = TempDir::new().unwrap();
    let input = write(&dir, "empty.nwk", "   \n");

    let (_, stderr) = NecomCmd::new().args(&["nwk", "stat", &input]).run_fail();

    assert!(
        stderr.to_lowercase().contains("no trees found"),
        "expected an empty-input error, got: {stderr}"
    );
}

#[test]
fn cut_rejects_multi_tree_input() {
    let dir = TempDir::new().unwrap();
    let input = write(&dir, "two.nwk", "(A,B);\n(C,D);\n");

    let (_, stderr) = NecomCmd::new()
        .args(&["cut", "simple", &input, "--k", "2"])
        .run_fail();

    assert!(
        stderr.contains("expected exactly one tree, found 2"),
        "cut must reject a multi-tree input, got: {stderr}"
    );
}

#[test]
fn cut_rejects_empty_input() {
    let dir = TempDir::new().unwrap();
    let input = write(&dir, "empty.nwk", "\n");

    let (_, stderr) = NecomCmd::new()
        .args(&["cut", "simple", &input, "--k", "2"])
        .run_fail();

    assert!(
        stderr.to_lowercase().contains("no trees found"),
        "cut must reject an empty input, got: {stderr}"
    );
}

#[test]
fn eval_compare_keeps_its_own_empty_message() {
    // `eval compare` reads with `read_trees_allow_empty` so its own message
    // ("no trees found in first input file") survives; the library's generic
    // parse error would name neither the side nor the role.
    let dir = TempDir::new().unwrap();
    let input = write(&dir, "empty.nwk", "\n");

    let (_, stderr) = NecomCmd::new()
        .args(&["eval", "compare", &input])
        .run_fail();

    assert!(
        stderr.contains("no trees found in first input file"),
        "expected the compare-specific message, got: {stderr}"
    );
}

#[test]
fn pl_condense_rejects_empty_input() {
    let dir = TempDir::new().unwrap();
    let input = write(&dir, "empty.nwk", "\n");
    let taxon = write(&dir, "taxon.tsv", "A\tG1\nB\tG1\n");

    let (_, stderr) = NecomCmd::new()
        .args(&["pl", "condense", &input, "--taxon", &taxon])
        .run_fail();

    assert!(
        stderr.to_lowercase().contains("no trees found"),
        "condense must keep rejecting an empty input, got: {stderr}"
    );
}

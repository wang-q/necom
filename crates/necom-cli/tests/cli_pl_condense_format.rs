//! Output-format and multi-tree contracts for `pl condense`.
//!
//! These tests exist because the pre-refactor implementation had two output
//! shapes: compact single-line Newick when at least one group was condensed,
//! and the indented multi-line form produced by `nwk indent` when nothing was
//! condensed. The library rewrite must always emit compact single-line Newick,
//! and must never drop a tree from a multi-tree input.

use assert_cmd::Command;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::tempdir;

/// `((A:1,B:1):0.5,C:2);` — `{A,B}` is a clade, `C` is a lone leaf.
const TREE_ONE_CLADE: &str = "((A:1,B:1):0.5,C:2);\n";
/// A/B share a term, so `{A,B}` is condensed and C survives.
const TAXON_AB_SAME: &str = "A\ts1\nB\ts1\nC\ts2\n";
/// Every leaf has its own term, so nothing is condensed.
const TAXON_ALL_DISTINCT: &str = "A\ts1\nB\ts2\nC\ts3\n";

fn fixture(dir: &Path, name: &str, content: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, content).expect("write fixture");
    path
}

fn condense(
    tree: &Path,
    taxon: &Path,
    cwd: &Path,
    extra: &[&str],
) -> std::process::Output {
    let mut cmd = Command::cargo_bin("necom").unwrap();
    cmd.arg("pl")
        .arg("condense")
        .arg("--taxon")
        .arg(taxon)
        .arg("--rank")
        .arg("2");
    for arg in extra {
        cmd.arg(arg);
    }
    cmd.arg(tree).current_dir(cwd);
    cmd.output().expect("run pl condense")
}

#[test]
fn condensed_group_writes_one_compact_line() {
    let dir = tempdir().unwrap();
    let tree = fixture(dir.path(), "t.nwk", TREE_ONE_CLADE);
    let taxon = fixture(dir.path(), "t.tsv", TAXON_AB_SAME);

    let out = condense(&tree, &taxon, dir.path(), &[]);
    assert!(
        out.status.success(),
        "pl condense failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        stdout.lines().count(),
        1,
        "condensed output must be a single line, got: {stdout:?}"
    );
    // The condensed clade keeps the position its members occupied, so `C`
    // stays last. A condensed group must not be reordered to the parent's tail.
    assert_eq!(
        stdout, "(s1||2:0.5[&&NHX:member=2:tri=white],C:2);\n",
        "condensed output must be compact Newick, in place"
    );
}

#[test]
fn uncontended_input_still_writes_one_compact_line() {
    let dir = tempdir().unwrap();
    let tree = fixture(dir.path(), "t.nwk", TREE_ONE_CLADE);
    let taxon = fixture(dir.path(), "t.tsv", TAXON_ALL_DISTINCT);

    let out = condense(&tree, &taxon, dir.path(), &[]);
    assert!(
        out.status.success(),
        "pl condense failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        stdout.lines().count(),
        1,
        "uncondensed output must still be a single line, got: {stdout:?}"
    );
    assert_eq!(
        stdout, TREE_ONE_CLADE,
        "uncondensed output must be compact Newick, not the indented form"
    );
}

#[test]
fn multi_tree_input_keeps_every_tree() {
    // First tree has {A,B} as a clade; second tree groups B with C, so {A,B}
    // is not a clade there. The old pipeline let `nwk subtree` skip that tree
    // silently, emitting a single tree with exit code 0.
    let dir = tempdir().unwrap();
    let tree = fixture(
        dir.path(),
        "t.nwk",
        "((A:1,B:1)X:1,C:2)R;\n(A:1,(B:1,C:1)Y:1,D:2)R;\n",
    );
    let taxon = fixture(dir.path(), "t.tsv", "A\tG1\nB\tG1\nC\tG2\nD\tG3\n");

    let out = condense(&tree, &taxon, dir.path(), &[]);
    assert!(
        out.status.success(),
        "pl condense failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        stdout.lines().count(),
        2,
        "multi-tree input must emit one line per tree, got: {stdout:?}"
    );
    assert!(
        stdout.lines().next().unwrap().contains("G1||2"),
        "first tree should be condensed: {stdout:?}"
    );
    assert!(
        !stdout.lines().nth(1).unwrap().contains("||"),
        "second tree is not a clade and must stay uncondensed: {stdout:?}"
    );
}

#[test]
fn map_records_one_pair_per_leaf_and_rank() {
    // Nested ranks: species {A,B} and family {A,B,C,D}. A is absorbed by the
    // species group first, so the family group only sees C and D on the tree,
    // yet its label still counts the whole group (F||4) and `member` counts
    // only the nodes still matched (2).
    let dir = tempdir().unwrap();
    let tree = fixture(
        dir.path(),
        "t.nwk",
        "(((A:1,B:1):0.5,(C:1,D:1):0.5):0.5,E:1);\n",
    );
    let taxon = fixture(
        dir.path(),
        "t.tsv",
        "A\ts1\tF\nB\ts1\tF\nC\ts2\tF\nD\ts3\tF\n",
    );

    let out = condense(&tree, &taxon, dir.path(), &["--rank", "3", "--map"]);
    assert!(
        out.status.success(),
        "pl condense failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(stdout.lines().count(), 1, "output: {stdout:?}");
    assert!(stdout.contains("F||4"), "family group missing: {stdout:?}");
    assert!(stdout.contains("member=2"), "member count: {stdout:?}");

    let map = fs::read_to_string(dir.path().join("condensed.tsv")).unwrap();
    let rows: Vec<(&str, &str)> = map
        .lines()
        .map(|line| line.split_once('\t').expect("two columns"))
        .collect();
    assert_eq!(rows.len(), 6, "map should have 6 pairs, got: {map:?}");
    assert_eq!(
        rows.iter().filter(|(leaf, _)| *leaf == "A").count(),
        2,
        "A belongs to both ranks, so it appears twice: {map:?}"
    );
    assert!(
        rows.contains(&("A", "s1||2")),
        "species pair missing: {map:?}"
    );
    assert!(
        rows.contains(&("A", "F||4")),
        "family pair missing: {map:?}"
    );
}

#[test]
fn map_out_alone_writes_the_map() {
    // `--map-out` implies `--map`: asking where to write the map is asking for
    // the map, so neither flag has to be repeated.
    let dir = tempdir().unwrap();
    let tree = fixture(dir.path(), "t.nwk", TREE_ONE_CLADE);
    let taxon = fixture(dir.path(), "t.tsv", TAXON_AB_SAME);
    let map_out = dir.path().join("custom.map.tsv");
    let map_arg = map_out.to_str().unwrap();

    let out = condense(&tree, &taxon, dir.path(), &["--map-out", map_arg]);
    assert!(
        out.status.success(),
        "pl condense failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    assert!(
        map_out.exists(),
        "--map-out must write the map to the given path"
    );
    assert_eq!(
        fs::read_to_string(&map_out).unwrap(),
        "A\ts1||2\nB\ts1||2\n",
        "map rows must be member<TAB>label in first-occurrence order"
    );
    assert!(
        !dir.path().join("condensed.tsv").exists(),
        "--map-out must not also write the default path"
    );
}

#[test]
fn map_out_equal_to_outfile_is_rejected() {
    // Both would be File::create'd on the same path, so the map would silently
    // destroy the trees (or the reverse).
    let dir = tempdir().unwrap();
    let tree = fixture(dir.path(), "t.nwk", TREE_ONE_CLADE);
    let taxon = fixture(dir.path(), "t.tsv", TAXON_AB_SAME);
    let shared = dir.path().join("out.nwk");
    let shared_arg = shared.to_str().unwrap();

    let out = condense(
        &tree,
        &taxon,
        dir.path(),
        &["--map-out", shared_arg, "-o", shared_arg],
    );
    assert!(
        !out.status.success(),
        "--map-out and --outfile on one path must fail"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("conflicts with the --outfile"),
        "error should name the conflict: {stderr}"
    );
}

#[test]
fn map_only_writes_the_default_path_like_an_explicit_map_out() {
    // The default location is resolved in `execute`, not by a clap
    // `default_value` (which would make `--map` alone look like an explicit
    // `--map-out`). Pin both the path and the bytes.
    let implicit_dir = tempdir().unwrap();
    let tree = fixture(implicit_dir.path(), "t.nwk", TREE_ONE_CLADE);
    let taxon = fixture(implicit_dir.path(), "t.tsv", TAXON_AB_SAME);

    let out = condense(&tree, &taxon, implicit_dir.path(), &["--map"]);
    assert!(
        out.status.success(),
        "pl condense failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let default_map = implicit_dir.path().join("condensed.tsv");
    assert!(
        default_map.exists(),
        "--map alone must still write condensed.tsv in the working directory"
    );
    let default_content = fs::read_to_string(&default_map).unwrap();

    let explicit_dir = tempdir().unwrap();
    let tree = fixture(explicit_dir.path(), "t.nwk", TREE_ONE_CLADE);
    let taxon = fixture(explicit_dir.path(), "t.tsv", TAXON_AB_SAME);
    let explicit_map = explicit_dir.path().join("condensed.tsv");
    let out = condense(
        &tree,
        &taxon,
        explicit_dir.path(),
        &["--map-out", explicit_map.to_str().unwrap()],
    );
    assert!(out.status.success());

    assert_eq!(
        fs::read_to_string(&explicit_map).unwrap(),
        default_content,
        "the default path must behave exactly like naming it"
    );
}

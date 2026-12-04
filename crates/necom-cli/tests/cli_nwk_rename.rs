#[macro_use]
#[path = "common/mod.rs"]
mod common;

use common::NecomCmd;
use std::io::Write;
use tempfile::Builder;

#[test]
fn command_nwk_rename_lca_three_names_targets_common_ancestor() {
    let mut file = Builder::new().suffix(".nwk").tempfile().unwrap();
    writeln!(file, "((A,B),(C,D));").unwrap();

    let (stdout, _) = NecomCmd::new()
        .args(&[
            "nwk",
            "rename",
            file.path().to_str().unwrap(),
            "--lca",
            "A,B,C",
            "--rename",
            "CladeX",
        ])
        .run();

    // The LCA of A, B, and C is the root, which should now be named CladeX.
    assert!(stdout.contains("CladeX"));
}

/// A duplicated name must resolve to the same node everywhere: `-l` / `--node`
/// go through `name_id`, while `nwk replace` goes through `node_by_name`. They
/// disagreed on which duplicate wins before `name_id` stopped overwriting.
#[test]
fn command_nwk_rename_and_replace_pick_the_same_duplicate_name() {
    let mut file = Builder::new().suffix(".nwk").tempfile().unwrap();
    writeln!(file, "((A:1,A:2):1,B:3);").unwrap();

    let (renamed, _) = NecomCmd::new()
        .args(&[
            "nwk",
            "rename",
            file.path().to_str().unwrap(),
            "--node",
            "A",
            "--rename",
            "X",
        ])
        .run();
    assert!(
        renamed.contains("(X:1,A:2)"),
        "rename should hit the first duplicate: {renamed}"
    );

    let mut map = Builder::new().suffix(".tsv").tempfile().unwrap();
    writeln!(map, "A\tY").unwrap();

    let (replaced, _) = NecomCmd::new()
        .args(&[
            "nwk",
            "replace",
            file.path().to_str().unwrap(),
            map.path().to_str().unwrap(),
        ])
        .run();
    assert!(
        replaced.contains("(Y:1,A:2)"),
        "replace should hit the same duplicate: {replaced}"
    );
}

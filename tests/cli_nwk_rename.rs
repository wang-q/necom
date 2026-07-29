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

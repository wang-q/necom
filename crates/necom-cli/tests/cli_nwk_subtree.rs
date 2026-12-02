#[macro_use]
#[path = "common/mod.rs"]
mod common;

use common::NecomCmd;

#[test]
fn command_subtree_basic() {
    let (stdout, _) = NecomCmd::new()
        .args(&[
            "nwk",
            "subtree",
            "tests/newick/hg38.7way.nwk",
            "-n",
            "Human",
            "-n",
            "Rhesus",
            "-M",
        ])
        .run();

    assert_eq!(stdout.lines().count(), 0);

    let (stdout, _) = NecomCmd::new()
        .args(&[
            "nwk",
            "subtree",
            "tests/newick/hg38.7way.nwk",
            "-n",
            "Human",
            "-n",
            "Rhesus",
            "-x",
            "^ch",
            "-M",
        ])
        .run();

    assert_eq!(stdout.lines().count(), 1);
    assert!(stdout.contains("((Human:0.007,Chimp:0.00684):0.027,Rhesus:0.037601):0.11;"));

    let (stdout, _) = NecomCmd::new()
        .args(&[
            "nwk",
            "subtree",
            "tests/newick/hg38.7way.nwk",
            "-n",
            "Human",
            "-n",
            "Rhesus",
            "-x",
            "^ch",
            "-M",
            "-C",
            "Primates",
        ])
        .run();

    // necom outputs NHX style comments
    assert!(stdout.contains("Primates:0.11[&&NHX:member=3:tri=white]"));
}

#[test]
fn command_subtree_context() {
    let (stdout, _) = NecomCmd::new()
        .args(&[
            "nwk",
            "subtree",
            "tests/newick/hg38.7way.nwk",
            "-n",
            "Human",
            "-n",
            "Chimp",
            "-c",
            "1",
        ])
        .run();

    // Context 1 should include Rhesus
    assert!(stdout.contains("Rhesus"));
}

#[test]
fn command_subtree_multiple() {
    let (stdout, _) = NecomCmd::new()
        .args(&[
            "nwk",
            "subtree",
            "tests/newick/catarrhini_wrong_mult.nwk",
            "-n",
            "Cebus",
            "-n",
            "Papio",
        ])
        .run();

    assert_eq!(stdout.lines().count(), 3);
    for line in stdout.lines() {
        assert!(line.contains("(((Cercopithecus,(Macaca,Papio)),Simias),Cebus);"));
    }
}

#[test]
fn command_subtree_monophyly() {
    let (stdout, _) = NecomCmd::new()
        .args(&[
            "nwk",
            "subtree",
            "tests/newick/catarrhini_wrong.nwk",
            "-n",
            "Simias",
            "-n",
            "Papio",
            "-n",
            "Macaca",
            "-n",
            "Cercopithecus",
            "-M",
        ])
        .run();

    assert!(stdout.contains("((Cercopithecus,(Macaca,Papio)),Simias);"));
}

#[test]
fn command_subtree_monophyly_fail() {
    let (stdout, _) = NecomCmd::new()
        .args(&[
            "nwk",
            "subtree",
            "tests/newick/catarrhini_wrong.nwk",
            "-n",
            "Simias",
            "-n",
            "Papio",
            "-n",
            "Cercopithecus",
            "-M",
        ])
        .run();

    assert!(stdout.trim().is_empty());
}

#[test]
fn command_subtree_regex() {
    let (stdout, _) = NecomCmd::new()
        .args(&["nwk", "subtree", "tests/newick/HRV.nwk", "-x", "^HRV.*"])
        .run();

    // Only checking the structure briefly to avoid super long string matching issues
    assert!(stdout.contains(
        "(((((HRV85_1:0.114608,(HRV89_1:0.219212,HRV1B_1:0.123339):0.076821):0.043577,"
    ));
    // necom formats floats without trailing zeros
    assert!(stdout.contains("HRV39_1:0.044427):0.65675,"));
    assert!(stdout.contains("):0.317738;"));
}

#[test]
fn command_subtree_no_selector_no_output() {
    // Without any name-based selector, subtree should produce no output rather
    // than defaulting to the whole tree.
    let input = "((A,B),(C,D));";
    let (stdout, _) = NecomCmd::new()
        .args(&["nwk", "subtree", "stdin"])
        .stdin(input)
        .run();

    assert!(stdout.trim().is_empty());
}

#[test]
fn command_subtree_monophyly_requires_two_leaves() {
    // -M requires at least two selected terminal (leaf) nodes, not just any
    // two nodes that form a clade.
    let (stdout, _) = NecomCmd::new()
        .args(&["nwk", "subtree", "stdin", "-n", "X", "-n", "A", "-M"])
        .stdin("((A,B)X,(C,D)Y);")
        .run();

    assert!(stdout.trim().is_empty());
}

#[test]
fn command_subtree_default() {
    let (stdout, _) = NecomCmd::new()
        .args(&[
            "nwk",
            "subtree",
            "tests/newick/catarrhini.nwk",
            "-n",
            "Hominidae",
        ])
        .run();

    // Check if it matches def_r (with branch length)
    assert!(stdout.contains(
        "((Gorilla:16,(Pan:10,Homo:10)Hominini:10)Homininae:15,Pongo:30)Hominidae:15;"
    ));
}

#[test]
fn command_subtree_condense_basic() {
    // Create a tree with species annotations and condense
    // Use a simpler approach - condense by node name first to verify the mechanism works
    let (stdout, _) = NecomCmd::new()
        .args(&[
            "nwk",
            "subtree",
            "tests/newick/catarrhini.nwk",
            "-n",
            "Gorilla",
            "-n",
            "Pan",
            "-n",
            "Homo",
            "-M",
            "--condense",
            "Homininae",
        ])
        .run();

    // Should condense Gorilla, Pan, Homo into Homininae
    assert!(stdout.contains("Homininae"));
    // Check NHX annotations
    assert!(stdout.contains("member=3"));
    assert!(stdout.contains("tri=white"));
    // Pongo should still be there (not in the condensed group)
    assert!(stdout.contains("Pongo"));
}

#[test]
fn command_subtree_single_node_monophyly() {
    // A single selected internal node should not pass the -M monophyly check.
    let (stdout, _) = NecomCmd::new()
        .args(&["nwk", "subtree", "stdin", "-n", "X", "-M"])
        .stdin("((A,B)X,(C,D)Y);")
        .run();

    assert!(stdout.trim().is_empty());
}

#[test]
fn command_subtree_condense_named_member_count() {
    // member=<count> should count only named nodes in the selected subtree.
    let (stdout, _) = NecomCmd::new()
        .args(&[
            "nwk",
            "subtree",
            "stdin",
            "-n",
            "Root",
            "-D",
            "--condense",
            "Z",
        ])
        .stdin("((A,B)X,(C,D)Y)Root;")
        .run();

    // Named nodes: A, B, X, C, D, Y, Root = 7
    assert!(stdout.contains("member=7"));
}

#[test]
fn command_subtree_no_selector_warns_and_writes_nothing() {
    let (stdout, stderr) = NecomCmd::new()
        .args(&["nwk", "subtree", "stdin"])
        .stdin("(A,B);")
        .run();

    assert_eq!(stdout, "");
    assert!(
        stderr.contains("no --node/--name-list/--regex provided"),
        "expected a selector warning, got stderr: {}",
        stderr
    );
}

#[test]
fn command_subtree_monophyly_rejection_warns() {
    // `-M` rejects a non-clade selection; the empty result must be announced.
    let (stdout, stderr) = NecomCmd::new()
        .args(&["nwk", "subtree", "stdin", "-n", "A", "-M"])
        .stdin("((A,B),C);")
        .run();

    assert_eq!(stdout, "");
    assert!(
        stderr.contains("do not form a clade"),
        "expected a monophyly warning, got stderr: {}",
        stderr
    );
}

#[test]
fn command_subtree_monophyly_too_few_leaves_warns() {
    // Ancestor + descendant is monophyletic but has only one leaf, so `-M`
    // rejects it; that case must be warned about too.
    let (stdout, stderr) = NecomCmd::new()
        .args(&["nwk", "subtree", "stdin", "-n", "Root", "-n", "X", "-M"])
        .stdin("((A,B)X,C)Root;")
        .run();

    assert_eq!(stdout, "");
    assert!(
        stderr.contains("fewer than two leaves"),
        "expected a leaf-count warning, got stderr: {}",
        stderr
    );
}

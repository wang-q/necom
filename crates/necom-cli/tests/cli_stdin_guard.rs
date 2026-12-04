#[macro_use]
#[path = "common/mod.rs"]
mod common;

use common::NecomCmd;

const GUARD: &str = "only one input file may be \"stdin\" per invocation";

/// Every command that reads two inputs must reject `stdin` on both: the second
/// reader would otherwise see EOF and report an empty file, or silently process
/// nothing. The table doubles as the list of commands to update when a new
/// two-input command is added.
#[test]
fn every_two_input_command_rejects_two_stdin_inputs() {
    let cases: &[&[&str]] = &[
        &["eval", "compare", "stdin", "stdin"],
        &["eval", "partition", "stdin", "--other", "stdin"],
        &["eval", "replicate", "stdin", "stdin"],
        &["mat", "compare", "stdin", "stdin"],
        &["mat", "subset", "stdin", "stdin"],
        &["mat", "from-vector", "stdin", "stdin"],
        &["pl", "condense", "stdin", "--taxon", "stdin"],
        &["nwk", "distance", "stdin", "-l", "stdin"],
        &["nwk", "label", "stdin", "-l", "stdin"],
        &["nwk", "order", "stdin", "-l", "stdin"],
        &["nwk", "order", "stdin", "--olo", "stdin"],
        &["nwk", "prune", "stdin", "-l", "stdin"],
        &["nwk", "subtree", "stdin", "-l", "stdin"],
        &["nwk", "replace", "stdin", "stdin"],
        &[
            "cut",
            "hybrid",
            "stdin",
            "--matrix",
            "stdin",
            "--min-size",
            "2",
        ],
    ];

    for args in cases {
        let (_, stderr) = NecomCmd::new().args(args).run_fail();
        assert!(
            stderr.contains(GUARD),
            "expected the stdin guard for {args:?}, got: {stderr}"
        );
    }
}

/// A single `stdin` stays legal, and only an exact `stdin` counts: `STDIN` is a
/// file name, so the guard must not read the pair as two stdin inputs. (The
/// command still fails — `STDIN` does not exist here — but on the loader, not
/// on this check.)
#[test]
fn one_stdin_and_an_unrelated_name_are_not_rejected_by_the_guard() {
    let (_, stderr) = NecomCmd::new()
        .args(&["mat", "compare", "stdin", "STDIN"])
        .run_fail();
    assert!(
        !stderr.contains(GUARD),
        "a single stdin must not trip the guard: {stderr}"
    );
}

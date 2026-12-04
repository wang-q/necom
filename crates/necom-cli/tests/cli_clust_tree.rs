#[macro_use]
#[path = "common/mod.rs"]
mod common;

use common::NecomCmd;

#[test]
fn command_clust_upgma() {
    let temp = tempfile::TempDir::new().unwrap();
    let input = temp.path().join("input.phy");
    let output = temp.path().join("output.nwk");

    let content = "4
A 0 7 11 14
B 7 0 6 9
C 11 6 0 7
D 14 9 7 0
";
    std::fs::write(&input, content).unwrap();

    NecomCmd::new()
        .args(&[
            "clust",
            "upgma",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
        ])
        .assert()
        .success();

    let nwk = std::fs::read_to_string(&output).unwrap();
    assert!(nwk.contains("A:"));
    assert!(nwk.contains("B:"));
    assert!(nwk.contains("C:"));
    assert!(nwk.contains("D:"));

    // Check topology structure
    // For this matrix: B-C=6 (min), so B and C merge first at height 3.
    // Then D merges with (B,C) at height 4.
    // Finally A merges with ((B,C),D) at height 5.333.

    // Check for B:3 and C:3
    assert!(nwk.contains("B:3") || nwk.contains("B:3.0"));
    assert!(nwk.contains("C:3") || nwk.contains("C:3.0"));

    // Check for D:4
    assert!(nwk.contains("D:4") || nwk.contains("D:4.0"));

    // Check for A:5.33
    assert!(nwk.contains("A:5.33"));

    // Check groupings
    assert!(nwk.contains("(B:3"));
    assert!(nwk.contains("C:3)"));
}

#[test]
fn command_clust_hier() {
    let temp = tempfile::TempDir::new().unwrap();
    let input = temp.path().join("input.phy");
    let output = temp.path().join("output.nwk");

    let content = "4
A 0 7 11 14
B 7 0 6 9
C 11 6 0 7
D 14 9 7 0
";
    std::fs::write(&input, content).unwrap();

    // 1. Test UPGMA (Average Linkage)
    // Should produce identical results to `clust upgma` (topology & branch lengths logic)
    // In `hier`, branch length = distance/2 - child_height
    // For B-C (d=6): height=3. B,C leaves height=0. Branch=3.
    NecomCmd::new()
        .args(&[
            "clust",
            "hier",
            input.to_str().unwrap(),
            "--method",
            "average",
            "-o",
            output.to_str().unwrap(),
        ])
        .assert()
        .success();

    let nwk = std::fs::read_to_string(&output).unwrap();
    assert!(nwk.contains("B:3") || nwk.contains("B:3.0"));
    assert!(nwk.contains("C:3") || nwk.contains("C:3.0"));
    assert!(nwk.contains("D:4") || nwk.contains("D:4.0"));
    assert!(nwk.contains("A:5.33"));

    // 2. Test Single Linkage
    // B-C (d=6) -> (B,C)
    // (B,C)-D: min(d(B,D)=9, d(C,D)=7) = 7. Merge at d=7. Height=3.5.
    // ((B,C),D)-A: min(d(B,A)=7, d(C,A)=11, d(D,A)=14) = 7. Merge at d=7. Height=3.5.
    // Wait, D-A is 14. B-A is 7. C-A is 11.
    // min(d(BC, A)) = min(7, 11) = 7.
    // min(d(BC, D)) = min(9, 7) = 7.
    // So (B,C) can merge with D or A at d=7.
    // Ties? B-C is 6. Next min is 7 (B-A, C-D).
    // If we merge B-C first (d=6).
    // Matrix becomes:
    //    BC   D   A
    // BC 0    7   7
    // D  7    0   14
    // A  7    14  0
    //
    // Next min is 7. We can merge (BC)-D or (BC)-A.
    // Let's see what happens.
    let output_single = temp.path().join("output_single.nwk");
    NecomCmd::new()
        .args(&[
            "clust",
            "hier",
            input.to_str().unwrap(),
            "--method",
            "single",
            "-o",
            output_single.to_str().unwrap(),
        ])
        .assert()
        .success();

    // Just verify it runs and produces output
    let nwk_single = std::fs::read_to_string(&output_single).unwrap();
    assert!(nwk_single.starts_with("("));
    assert!(nwk_single.trim().ends_with(";"));

    // 3. Test Ward (default)
    let output_ward = temp.path().join("output_ward.nwk");
    NecomCmd::new()
        .args(&[
            "clust",
            "hier",
            input.to_str().unwrap(),
            "-o",
            output_ward.to_str().unwrap(),
        ])
        .assert()
        .success();

    let nwk_ward = std::fs::read_to_string(&output_ward).unwrap();
    assert!(!nwk_ward.is_empty());
}

#[test]
fn command_clust_nj() {
    let temp = tempfile::TempDir::new().unwrap();
    let input = temp.path().join("input.phy");
    let output = temp.path().join("output.nwk");

    let content = "4
A 0 7 11 14
B 7 0 6 9
C 11 6 0 7
D 14 9 7 0
";
    std::fs::write(&input, content).unwrap();

    NecomCmd::new()
        .args(&[
            "clust",
            "nj",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
        ])
        .assert()
        .success();

    let nwk = std::fs::read_to_string(&output).unwrap();
    assert!(nwk.contains("A:"));
    assert!(nwk.contains("B:"));
    assert!(nwk.contains("C:"));
    assert!(nwk.contains("D:"));

    // Check topology structure
    // NJ on this additive matrix should recover ((A,B),(C,D))
    // Note: The exact string depends on rooting and child order, but (A,B) and (C,D) should be clades
    // Current NJ implementation roots at midpoint of last edge, so we expect a rooted tree.

    // We can also verify via pipe
    let (stdout, _) = NecomCmd::new()
        .args(&["clust", "nj", "stdin"])
        .stdin(content)
        .run();

    assert!(stdout.contains("A:"));
    assert!(stdout.contains("B:"));
}

#[test]
fn command_tree_builders_read_pair_lists() {
    // `mat from-vector | clust nj` used to fail: nj / upgma / hier only read
    // PHYLIP, so the most natural pipeline needed an explicit `mat to-phylip`.
    // The same matrix in both layouts must give the same tree.
    let phylip = "4
A 0 7 11 14
B 7 0 6 9
C 11 6 0 7
D 14 9 7 0
";
    let pairs = "A\tB\t7
A\tC\t11
A\tD\t14
B\tC\t6
B\tD\t9
C\tD\t7
";

    for cmd in ["nj", "upgma", "hier"] {
        let (from_phylip, _) = NecomCmd::new()
            .args(&["clust", cmd, "stdin"])
            .stdin(phylip)
            .run();
        let (from_pairs, _) = NecomCmd::new()
            .args(&["clust", cmd, "stdin", "--input-format", "pair"])
            .stdin(pairs)
            .run();

        assert_eq!(
            from_phylip, from_pairs,
            "clust {cmd}: pair and PHYLIP input disagree"
        );
    }
}

#[test]
fn command_tree_builder_warns_that_fill_values_need_pair_input() {
    // `--same` / `--missing` only fill gaps in a pairwise list; with the
    // default PHYLIP reader they do nothing, so say so instead of dropping them.
    let phylip = "2
A 0 7
B 7 0
";
    let (_, stderr) = NecomCmd::new()
        .args(&["clust", "nj", "stdin", "--same", "0.5"])
        .stdin(phylip)
        .run();

    assert!(
        stderr.contains("--same is ignored"),
        "expected a fill-value warning, got: {stderr}"
    );
}

#[test]
fn test_clust_hier_empty_matrix() {
    let temp = tempfile::TempDir::new().unwrap();
    let input = temp.path().join("empty.phy");
    std::fs::write(&input, "").unwrap();

    let (stdout, _) = NecomCmd::new()
        .args(&["clust", "hier", input.to_str().unwrap()])
        .run();

    assert!(
        stdout.trim().is_empty(),
        "expected empty output for empty matrix, got: {}",
        stdout
    );
}

#[test]
fn test_clust_hier_single_sample() {
    let temp = tempfile::TempDir::new().unwrap();
    let input = temp.path().join("single.phy");
    std::fs::write(&input, "1\nA 0.0\n").unwrap();

    let (stdout, _) = NecomCmd::new()
        .args(&["clust", "hier", input.to_str().unwrap()])
        .run();

    assert_eq!(stdout.trim(), "A;");
}

#[test]
fn test_clust_hier_invalid_method() {
    let temp = tempfile::TempDir::new().unwrap();
    let input = temp.path().join("single.phy");
    std::fs::write(&input, "1\nA 0.0\n").unwrap();

    let (_, stderr) = NecomCmd::new()
        .args(&[
            "clust",
            "hier",
            input.to_str().unwrap(),
            "--method",
            "unknown",
        ])
        .run_fail();

    assert!(
        stderr.to_lowercase().contains("invalid"),
        "expected invalid method error, got: {}",
        stderr
    );
    // The user-facing flag is `--method` (internal arg name is `clust_method`).
    // The error message must reference the user-facing flag, not the internal name.
    assert!(
        stderr.contains("--method"),
        "expected --method in error, got: {}",
        stderr
    );
}

#[test]
fn test_clust_hier_average_equals_upgma_alias() {
    let temp = tempfile::TempDir::new().unwrap();
    let input = temp.path().join("input.phy");

    let content = "4\nA 0 7 11 14\nB 7 0 6 9\nC 11 6 0 7\nD 14 9 7 0\n";
    std::fs::write(&input, content).unwrap();

    let out_average = temp.path().join("average.nwk");
    NecomCmd::new()
        .args(&[
            "clust",
            "hier",
            input.to_str().unwrap(),
            "--method",
            "average",
            "-o",
            out_average.to_str().unwrap(),
        ])
        .assert()
        .success();

    let out_upgma_alias = temp.path().join("upgma_alias.nwk");
    NecomCmd::new()
        .args(&[
            "clust",
            "hier",
            input.to_str().unwrap(),
            "--method",
            "upgma",
            "-o",
            out_upgma_alias.to_str().unwrap(),
        ])
        .assert()
        .success();

    let nwk_average = std::fs::read_to_string(&out_average).unwrap();
    let nwk_upgma = std::fs::read_to_string(&out_upgma_alias).unwrap();
    assert_eq!(nwk_average, nwk_upgma);
}

fn run_hier_method(method: &str) -> String {
    let temp = tempfile::TempDir::new().unwrap();
    let input = temp.path().join("input.phy");
    let output = temp.path().join("output.nwk");

    let content = "4\nA 0 7 11 14\nB 7 0 6 9\nC 11 6 0 7\nD 14 9 7 0\n";
    std::fs::write(&input, content).unwrap();

    NecomCmd::new()
        .args(&[
            "clust",
            "hier",
            input.to_str().unwrap(),
            "--method",
            method,
            "-o",
            output.to_str().unwrap(),
        ])
        .assert()
        .success();

    std::fs::read_to_string(&output).unwrap()
}

fn assert_valid_newick(nwk: &str) {
    let trimmed = nwk.trim();
    assert!(!trimmed.is_empty());
    assert!(trimmed.starts_with('('));
    assert!(trimmed.ends_with(';'));
    assert!(nwk.contains("A:"));
    assert!(nwk.contains("B:"));
    assert!(nwk.contains("C:"));
    assert!(nwk.contains("D:"));
}

#[test]
fn command_clust_hier_complete() {
    let nwk = run_hier_method("complete");
    assert_valid_newick(&nwk);
}

#[test]
fn command_clust_hier_weighted() {
    let nwk = run_hier_method("weighted");
    assert_valid_newick(&nwk);
}

#[test]
fn command_clust_hier_centroid() {
    let nwk = run_hier_method("centroid");
    assert_valid_newick(&nwk);
}

#[test]
fn command_clust_hier_median() {
    let nwk = run_hier_method("median");
    assert_valid_newick(&nwk);
}

#[test]
fn test_clust_hier_all_zero() {
    let temp = tempfile::TempDir::new().unwrap();
    let input = temp.path().join("zeros.phy");

    let content = "3\nA 0 0 0\nB 0 0 0\nC 0 0 0\n";
    std::fs::write(&input, content).unwrap();

    let (stdout, _) = NecomCmd::new()
        .args(&["clust", "hier", input.to_str().unwrap()])
        .run();

    let trimmed = stdout.trim();
    assert!(!trimmed.is_empty());
    assert!(trimmed.starts_with('('));
    assert!(trimmed.ends_with(';'));
    assert!(stdout.contains('A'));
    assert!(stdout.contains('B'));
    assert!(stdout.contains('C'));
    // Zero branch lengths are omitted on output, so no `:0` should appear.
    assert!(!stdout.contains(":0"));
}

#[test]
fn test_clust_hier_two_samples() {
    let temp = tempfile::TempDir::new().unwrap();
    let input = temp.path().join("two.phy");

    let content = "2\nA 0 0.5\nB 0.5 0\n";
    std::fs::write(&input, content).unwrap();

    let (stdout, _) = NecomCmd::new()
        .args(&["clust", "hier", input.to_str().unwrap()])
        .run();

    let trimmed = stdout.trim();
    assert!(!trimmed.is_empty());
    assert!(trimmed.starts_with('('));
    assert!(trimmed.ends_with(';'));
    assert!(stdout.contains("A:"));
    assert!(stdout.contains("B:"));
}

#[test]
fn test_clust_hier_hclust_alias() {
    let temp = tempfile::TempDir::new().unwrap();
    let input = temp.path().join("input.phy");
    let content = "4\nA 0 7 11 14\nB 7 0 6 9\nC 11 6 0 7\nD 14 9 7 0\n";
    std::fs::write(&input, content).unwrap();

    let out_hier = temp.path().join("hier.nwk");
    NecomCmd::new()
        .args(&[
            "clust",
            "hier",
            input.to_str().unwrap(),
            "-o",
            out_hier.to_str().unwrap(),
        ])
        .assert()
        .success();

    let out_hclust = temp.path().join("hclust.nwk");
    NecomCmd::new()
        .args(&[
            "clust",
            "hclust",
            input.to_str().unwrap(),
            "-o",
            out_hclust.to_str().unwrap(),
        ])
        .assert()
        .success();

    let nwk_hier = std::fs::read_to_string(&out_hier).unwrap();
    let nwk_hclust = std::fs::read_to_string(&out_hclust).unwrap();
    assert_eq!(
        nwk_hier, nwk_hclust,
        "hclust alias should produce identical output to hier"
    );
}

#[test]
fn test_clust_hier_method_aliases() {
    let temp = tempfile::TempDir::new().unwrap();
    let input = temp.path().join("input.phy");
    let content = "4\nA 0 7 11 14\nB 7 0 6 9\nC 11 6 0 7\nD 14 9 7 0\n";
    std::fs::write(&input, content).unwrap();

    for (canonical, alias) in [
        ("average", "upgma"),
        ("weighted", "wpgma"),
        ("centroid", "upgmc"),
        ("median", "wpgmc"),
        ("ward", "ward.d2"),
    ] {
        let out_canonical = temp.path().join(format!("{}.nwk", canonical));
        NecomCmd::new()
            .args(&[
                "clust",
                "hier",
                input.to_str().unwrap(),
                "--method",
                canonical,
                "-o",
                out_canonical.to_str().unwrap(),
            ])
            .assert()
            .success();

        let out_alias = temp.path().join(format!("{}.nwk", alias));
        NecomCmd::new()
            .args(&[
                "clust",
                "hier",
                input.to_str().unwrap(),
                "--method",
                alias,
                "-o",
                out_alias.to_str().unwrap(),
            ])
            .assert()
            .success();

        let nwk_canonical = std::fs::read_to_string(&out_canonical).unwrap();
        let nwk_alias = std::fs::read_to_string(&out_alias).unwrap();
        assert_eq!(
            nwk_canonical, nwk_alias,
            "method '{}' and alias '{}' should produce identical output",
            canonical, alias
        );
    }
}

#[test]
fn test_clust_upgma_empty() {
    let temp = tempfile::TempDir::new().unwrap();
    let input = temp.path().join("empty.phy");
    std::fs::write(&input, "").unwrap();

    let (stdout, stderr) = NecomCmd::new()
        .args(&["clust", "upgma", input.to_str().unwrap()])
        .run();

    assert!(stderr.is_empty(), "expected no stderr, got: {}", stderr);
    assert!(
        stdout.trim().is_empty(),
        "expected empty output, got: {}",
        stdout
    );
}

#[test]
fn test_clust_nj_empty() {
    let temp = tempfile::TempDir::new().unwrap();
    let input = temp.path().join("empty.phy");
    std::fs::write(&input, "").unwrap();

    let (stdout, stderr) = NecomCmd::new()
        .args(&["clust", "nj", input.to_str().unwrap()])
        .run();

    assert!(stderr.is_empty(), "expected no stderr, got: {}", stderr);
    assert!(
        stdout.trim().is_empty(),
        "expected empty output, got: {}",
        stdout
    );
}

#[test]
fn test_clust_upgma_single() {
    let temp = tempfile::TempDir::new().unwrap();
    let input = temp.path().join("single.phy");
    std::fs::write(&input, "1\nA 0.0\n").unwrap();

    let (stdout, _) = NecomCmd::new()
        .args(&["clust", "upgma", input.to_str().unwrap()])
        .run();

    assert_eq!(stdout.trim(), "A;");
}

#[test]
fn test_clust_nj_single() {
    let temp = tempfile::TempDir::new().unwrap();
    let input = temp.path().join("single.phy");
    std::fs::write(&input, "1\nA 0.0\n").unwrap();

    let (stdout, _) = NecomCmd::new()
        .args(&["clust", "nj", input.to_str().unwrap()])
        .run();

    assert_eq!(stdout.trim(), "A;");
}

// ========================================================================
// SciPy parity test for `clust hier` CLI on ytdist data.
//
// Mirrors the SciPy `linkage_ytdist_single` reference dendrogram. We do not
// compare the full Newick string (branch-length formatting may differ); we
// check that the two earliest merges (2-5 at d=138 and 3-4 at d=219) appear
// as adjacent pairs with the expected half-distance branch lengths, since
// `clust hier` emits branch length = merge_distance / 2.
// ========================================================================

#[test]
fn test_scipy_clust_hier_ytdist_single() {
    let (stdout, stderr) = NecomCmd::new()
        .args(&[
            "clust",
            "hier",
            "tests/scipy/ytdist.phy",
            "--method",
            "single",
        ])
        .run();

    assert!(
        !stdout.trim().is_empty(),
        "necom clust hier output is empty. stderr: {}",
        stderr
    );

    // SciPy Z[0] = [2, 5, 138, 2] -> branch length = 138 / 2 = 69.
    assert!(
        stdout.contains("2:69") || stdout.contains("2:69.0"),
        "expected leaf 2 with branch length 69, got: {}",
        stdout
    );
    assert!(
        stdout.contains("5:69") || stdout.contains("5:69.0"),
        "expected leaf 5 with branch length 69, got: {}",
        stdout
    );

    // SciPy Z[1] = [3, 4, 219, 2] -> branch length = 219 / 2 = 109.5.
    assert!(
        stdout.contains("3:109.5") || stdout.contains("3:109.50"),
        "expected leaf 3 with branch length 109.5, got: {}",
        stdout
    );
    assert!(
        stdout.contains("4:109.5") || stdout.contains("4:109.50"),
        "expected leaf 4 with branch length 109.5, got: {}",
        stdout
    );
}

#[test]
fn command_clust_tree_rejects_non_finite_matrix() {
    // A non-finite cell used to slip into the distance table and surface as a
    // confusing internal error ("node already has parent", "distance table is
    // missing the pair"). The reader now names the cell instead.
    let temp = tempfile::TempDir::new().unwrap();
    let input = temp.path().join("nan.phy");
    let content = "3
A 0 nan 2
B nan 0 1
C 2 1 0
";
    std::fs::write(&input, content).unwrap();

    for sub in ["upgma", "nj", "hier"] {
        let (_, stderr) = NecomCmd::new()
            .args(&["clust", sub, input.to_str().unwrap()])
            .run_fail();
        assert!(
            stderr.contains("not finite"),
            "{sub} should reject a NaN cell, got: {stderr}"
        );
    }
}

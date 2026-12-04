mod common;
use crate::common::*;
use std::collections::HashSet;
use std::fs;
use tempfile::Builder;

// --- Helper Functions ---

fn parse_clusters(output: &str) -> Vec<HashSet<String>> {
    let mut clusters = Vec::new();
    for line in output.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let parts: Vec<String> =
            line.split_whitespace().map(|s| s.to_string()).collect();
        let set: HashSet<String> = parts.into_iter().collect();
        clusters.push(set);
    }

    clusters.sort_by(|a, b| {
        let min_a = a.iter().min().unwrap();
        let min_b = b.iter().min().unwrap();

        let num_a = min_a.parse::<i32>();
        let num_b = min_b.parse::<i32>();

        match (num_a, num_b) {
            (Ok(na), Ok(nb)) => na.cmp(&nb),
            _ => min_a.cmp(min_b),
        }
    });
    clusters
}

fn create_expected_clusters(groups: Vec<Vec<&str>>) -> Vec<HashSet<String>> {
    let mut clusters = Vec::new();
    for group in groups {
        let set: HashSet<String> = group.iter().map(|&s| s.to_string()).collect();
        clusters.push(set);
    }
    clusters.sort_by(|a, b| {
        let min_a = a.iter().min().unwrap();
        let min_b = b.iter().min().unwrap();

        let num_a = min_a.parse::<i32>();
        let num_b = min_b.parse::<i32>();

        match (num_a, num_b) {
            (Ok(na), Ok(nb)) => na.cmp(&nb),
            _ => min_a.cmp(min_b),
        }
    });
    clusters
}

// --- Tests ---

#[test]
fn test_nwk_cut_k() {
    let (stdout, _stderr) = NecomCmd::new()
        .args(&["cut", "simple", "tests/newick/abcde.nwk", "--k", "2"])
        .run();

    // Default format is 'cluster'.
    // K=2 -> {A,B} and {C}.
    // Sorted by size desc, then name.
    // {A,B} (size 2), {C} (size 1).

    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0], "A\tB");
    assert_eq!(lines[1], "C");
}

#[test]
fn test_cut_simple_k_exceeds_leaves_warns() {
    // `--k` larger than the leaf count degrades to one cluster per leaf; the
    // degradation must be announced on stderr instead of being silent.
    let (stdout, stderr) = NecomCmd::new()
        .args(&["cut", "simple", "stdin", "--k", "10"])
        .stdin("(A:1,B:1)Root;\n")
        .run();

    assert_eq!(stdout, "A\nB\n");
    assert!(
        stderr.contains("exceeds the number of leaves"),
        "expected a warning, got stderr: {}",
        stderr
    );
}

#[test]
fn test_nwk_cut_leaf_dist_max() {
    // Tree: ((A:1,B:1)D:1,C:1)E;
    // Depths: C=1, A=2, B=2. Max=2.
    // Cut at leaf-dist-max 1.5 => Cutoff = 2 - 1.5 = 0.5.
    // C(1) > 0.5 -> Cut {C}.
    // D(1) > 0.5 -> Cut {A, B}.
    // Result: {A, B}, {C}.

    let (stdout, _stderr) = NecomCmd::new()
        .args(&[
            "cut",
            "simple",
            "tests/newick/abcde.nwk",
            "--leaf-dist-max",
            "1.5",
        ])
        .run();

    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0], "A\tB");
    assert_eq!(lines[1], "C");
}

#[test]
fn test_nwk_cut_max_edge() {
    // Tree: ((A:1,B:1)D:1,C:1)E;
    // Edges are all 1.
    // Cut at max-edge 0.5 -> All edges cut. {A}, {B}, {C}.

    let (stdout, _) = NecomCmd::new()
        .args(&[
            "cut",
            "simple",
            "tests/newick/abcde.nwk",
            "--max-edge",
            "0.5",
        ])
        .run();

    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0], "A");
    assert_eq!(lines[1], "B");
    assert_eq!(lines[2], "C");
}

#[test]
fn test_nwk_cut_single_linkage_alias_matches_max_edge() {
    // `--single-linkage` is a hidden alias of `--max-edge`; both must reach
    // `MethodKind::SingleLinkage` and produce identical output.
    let (max_edge, _) = NecomCmd::new()
        .args(&[
            "cut",
            "simple",
            "tests/newick/abcde.nwk",
            "--max-edge",
            "0.5",
        ])
        .run();
    let (alias, _) = NecomCmd::new()
        .args(&[
            "cut",
            "simple",
            "tests/newick/abcde.nwk",
            "--single-linkage",
            "0.5",
        ])
        .run();

    assert_eq!(
        alias, max_edge,
        "--single-linkage must behave like --max-edge"
    );
}

#[test]
fn test_nwk_cut_pair_rep() {
    // K=2 -> {A, B}, {C}
    // Tree: ((A:1,B:1)D:1,C:1)E;
    // Dist from root: A=2, B=2, C=1.

    // 1. Default (root):
    // Cluster {A, B}: A(2), B(2). Tie. Alphabetical -> A.
    // Cluster {C}: C(1). -> C.
    let (stdout, _) = NecomCmd::new()
        .args(&[
            "cut",
            "simple",
            "tests/newick/abcde.nwk",
            "--k",
            "2",
            "--format",
            "pair",
        ])
        .run();
    let lines: Vec<_> = stdout.lines().collect();
    assert_eq!(lines.len(), 3);
    // {A,B} sorted first (size 2)
    assert_eq!(lines[0], "A\tA");
    assert_eq!(lines[1], "A\tB");
    // {C}
    assert_eq!(lines[2], "C\tC");

    // 2. Medoid:
    // Cluster {A, B}:
    // dist(A,B) = 2.
    // Sum for A: 2. Sum for B: 2.
    // Tie. Alphabetical -> A.
    // Same result.
    let (stdout, _) = NecomCmd::new()
        .args(&[
            "cut",
            "simple",
            "tests/newick/abcde.nwk",
            "--k",
            "2",
            "--format",
            "pair",
            "--rep",
            "medoid",
        ])
        .run();
    let lines: Vec<_> = stdout.lines().collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0], "A\tA");
    assert_eq!(lines[1], "A\tB");
    assert_eq!(lines[2], "C\tC");

    // 3. First:
    // Cluster {A, B}. First is A.
    // Same result.
}

#[test]
fn test_nwk_cut_cluster_rep() {
    // K=2 -> {A, B}, {C}
    // Tree: ((A:10,B:1)D:1,C:1)E;
    // Dist from root: A=11, B=2.
    // Rep(root): B should be rep (closer to root).
    // Rep(first): A should be rep (alphabetically first).

    let nwk = "((A:10,B:1)D:1,C:1)E;";
    let mut tree_file = Builder::new().suffix(".nwk").tempfile().unwrap();
    use std::io::Write;
    write!(tree_file, "{}", nwk).unwrap();

    // 1. --rep first: A is alphabetically first in {A,B}
    let (stdout, _) = NecomCmd::new()
        .args(&[
            "cut",
            "simple",
            tree_file.path().to_str().unwrap(),
            "--k",
            "2",
            "--rep",
            "first",
        ])
        .run();
    let lines: Vec<_> = stdout.lines().collect();
    // {A,B} cluster: A is rep, listed first
    assert_eq!(lines[0], "A\tB");

    // 2. --rep root: B is closer to root (dist=2 vs dist=11)
    let (stdout, _) = NecomCmd::new()
        .args(&[
            "cut",
            "simple",
            tree_file.path().to_str().unwrap(),
            "--k",
            "2",
            "--rep",
            "root",
        ])
        .run();
    let lines: Vec<_> = stdout.lines().collect();
    // {A,B} cluster: B is rep, listed first
    assert_eq!(lines[0], "B\tA");
}

#[test]
fn test_nwk_cut_height_pair() {
    let (stdout, _stderr) = NecomCmd::new()
        .args(&[
            "cut",
            "simple",
            "tests/newick/abcde.nwk",
            "--height",
            "0.5",
            "--format",
            "pair",
        ])
        .run();

    // Height=0.5 -> {A}, {B}, {C} (all separate).
    // Format pair: Rep\tMember.
    // {A}: Rep A. Line: A\tA
    // {B}: Rep B. Line: B\tB
    // {C}: Rep C. Line: C\tC
    // Sorted by size (all 1), then name (A, B, C).

    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0], "A\tA");
    assert_eq!(lines[1], "B\tB");
    assert_eq!(lines[2], "C\tC");
}

#[test]
fn test_nwk_cut_root_dist() {
    let (stdout, _stderr) = NecomCmd::new()
        .args(&[
            "cut",
            "simple",
            "tests/newick/abcde.nwk",
            "--root-dist",
            "0.5",
        ])
        .run();

    // Root dist 0.5 -> {A,B}, {C}.
    // Output (cluster):
    // A\tB
    // C

    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0], "A\tB");
    assert_eq!(lines[1], "C");
}

#[test]
fn test_nwk_cut_max_clade() {
    let (stdout, _stderr) = NecomCmd::new()
        .args(&[
            "cut",
            "simple",
            "tests/newick/abcde.nwk",
            "--max-clade",
            "2.5",
        ])
        .run();

    // Max clade 2.5 -> {A,B} (diam 2), {C} (diam 0).
    // Output (cluster):
    // A\tB
    // C

    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0], "A\tB");
    assert_eq!(lines[1], "C");
}

#[test]
fn test_avg_clade() {
    // Tree: ((A:0.1,B:0.1):0.4,C:0.5);
    // Dist(A,B) = 0.2
    // Dist(A,C) = 0.1 + 0.4 + 0.5 = 1.0
    // Dist(B,C) = 0.1 + 0.4 + 0.5 = 1.0
    //
    // Root ((A,B),C):
    // Max dist = 1.0
    // Avg dist = (0.2 + 1.0 + 1.0) / 3 = 0.7333...

    let nwk = "((A:0.1,B:0.1):0.4,C:0.5);";
    let temp = Builder::new()
        .prefix("necom_test_avg_clade")
        .tempdir()
        .unwrap();
    let nwk_path = temp.path().join("avg_test.nwk");
    fs::write(&nwk_path, nwk).expect("Failed to write nwk");
    let nwk_file = nwk_path.to_str().unwrap();

    // 1. Max clade 0.8 -> Split ((A,B),C) because 1.0 > 0.8
    // Expect: {A,B}, {C} (2 clusters)
    let (out_max, _) = NecomCmd::new()
        .args(&["cut", "simple", nwk_file, "--max-clade", "0.8"])
        .run();
    let clusters_max = parse_clusters(&out_max);
    assert_eq!(clusters_max.len(), 2, "Max clade should split");

    // 2. Avg clade 0.8 -> Keep ((A,B),C) because 0.733 < 0.8
    // Expect: {A,B,C} (1 cluster)
    let (out_avg, _) = NecomCmd::new()
        .args(&["cut", "simple", nwk_file, "--avg-clade", "0.8"])
        .run();
    let clusters_avg = parse_clusters(&out_avg);
    assert_eq!(clusters_avg.len(), 1, "Avg clade should keep");
    assert_eq!(clusters_avg[0].len(), 3);
}

#[test]
fn test_scipy_workflow() {
    // 1. Generate Newick tree from Q_X using necom clust hier
    // The input file tests/cut/scipy_Q_X.phy must exist (generated by python script)
    let phy_file = "tests/cut/scipy_Q_X.phy";
    if !std::path::Path::new(phy_file).exists() {
        return;
    }

    let (stdout, stderr) = NecomCmd::new()
        .args(&["clust", "hier", phy_file, "--method", "single"])
        .run();

    assert!(
        !stdout.trim().is_empty(),
        "necom clust hier output is empty. stderr: {}",
        stderr
    );

    // Write the generated tree to a temporary file so we do not overwrite the
    // version-controlled fixture in tests/cut/scipy_tree.nwk.
    let temp = tempfile::TempDir::new().unwrap();
    let nwk_file = temp.path().join("scipy_tree.nwk");
    fs::write(&nwk_file, &stdout).expect("Failed to write tree file");
    let nwk_file_str = nwk_file.to_str().unwrap();

    // 2. Verify fcluster_distance (t=0.6)
    // Note: necom clust hier outputs tree where height = distance / 2.
    // So for SciPy t=0.6, we cut at height 0.3.
    // Expected clusters:
    // 4: {0..6, 8..9} -> {0,1,2,3,4,5,6,8,9}
    // 5: {7}
    // 6: {10..14, 16..19} -> {10,11,12,13,14,16,17,18,19}
    // 7: {15}
    // 3: {20}
    // 1: {21..23, 25..29} -> {21,22,23,25,26,27,28,29}
    // 2: {24}
    let expected_dist_0_6 = create_expected_clusters(vec![
        vec!["0", "1", "2", "3", "4", "5", "6", "8", "9"],
        vec!["7"],
        vec!["10", "11", "12", "13", "14", "16", "17", "18", "19"],
        vec!["15"],
        vec!["20"],
        vec!["21", "22", "23", "25", "26", "27", "28", "29"],
        vec!["24"],
    ]);

    let (cut_out, stderr) = NecomCmd::new()
        .args(&["cut", "simple", nwk_file_str, "--height", "0.3"])
        .run();

    let actual_dist_0_6 = parse_clusters(&cut_out);
    assert_eq!(
        actual_dist_0_6, expected_dist_0_6,
        "Distance t=0.6 (h=0.3) failed. stderr: {}",
        stderr
    );

    // 3. Verify fcluster_maxclust (k=4)
    // Expected clusters:
    // 3: {0..9}
    // 4: {10..19}
    // 2: {20}
    // 1: {21..29}
    let expected_maxclust_4 = create_expected_clusters(vec![
        vec!["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"],
        vec!["10", "11", "12", "13", "14", "15", "16", "17", "18", "19"],
        vec!["20"],
        vec!["21", "22", "23", "24", "25", "26", "27", "28", "29"],
    ]);

    let (cut_out_k4, _) = NecomCmd::new()
        .args(&["cut", "simple", nwk_file_str, "--k", "4"])
        .run();

    let actual_maxclust_4 = parse_clusters(&cut_out_k4);
    assert_eq!(
        actual_maxclust_4, expected_maxclust_4,
        "Maxclust k=4 failed"
    );

    // 4. Verify fcluster_maxclust (k=8)
    // 8.0: array([5, 5, 5, 5, 5, 5, 5, 6, 5, 5, 7, 7, 7, 7, 7, 8, 7, 7, 7, 7, 4,
    //             1, 1, 1, 3, 1, 1, 1, 1, 2]),
    // Clusters:
    // 5: {0..6, 8..9} (same as dist 0.6 cluster 4)
    // 6: {7}
    // 7: {10..14, 16..19} (same as dist 0.6 cluster 6)
    // 8: {15}
    // 4: {20}
    // 1: {21..23, 25..28} -> {21,22,23,25,26,27,28} ? Wait, index 29 is 2.
    // Index 24 is 3.
    // Index 29 is 2.
    // So:
    // 1: {21,22,23,25,26,27,28}
    // 2: {29}
    // 3: {24}
    // 4: {20}
    // 5: {0..6, 8..9}
    // 6: {7}
    // 7: {10..14, 16..19}
    // 8: {15}
    // Total 8 clusters.
    let expected_maxclust_8 = create_expected_clusters(vec![
        vec!["0", "1", "2", "3", "4", "5", "6", "8", "9"],
        vec!["7"],
        vec!["10", "11", "12", "13", "14", "16", "17", "18", "19"],
        vec!["15"],
        vec!["20"],
        vec!["21", "22", "23", "25", "26", "27", "28"],
        vec!["29"],
        vec!["24"],
    ]);

    let (cut_out_k8, _) = NecomCmd::new()
        .args(&["cut", "simple", nwk_file_str, "--k", "8"])
        .run();

    let actual_maxclust_8 = parse_clusters(&cut_out_k8);
    assert_eq!(
        actual_maxclust_8, expected_maxclust_8,
        "Maxclust k=8 failed"
    );

    // 5. Verify fcluster_inconsistent (t=0.8, depth=2)
    // SciPy's `d` counts the cluster itself, so depth 2 compares each node with
    // its immediate internal children. necom's topology still differs slightly
    // from SciPy due to tie-breaking, so this pins necom's own stable output.
    let expected_inc_0_8 = create_expected_clusters(vec![
        vec!["0", "4"],
        vec!["1", "2", "5"],
        vec!["3"],
        vec!["6", "8"],
        vec!["7"],
        vec!["9"],
        vec!["10", "11", "12", "13", "14", "15", "16", "17", "18", "19"],
        vec!["20", "21", "22", "23", "24", "25", "26", "27", "28", "29"],
    ]);

    let (cut_out_inc, _stderr) = NecomCmd::new()
        .args(&["cut", "simple", nwk_file_str, "--inconsistent", "0.8"])
        .run();

    let actual_inc_0_8 = parse_clusters(&cut_out_inc);
    assert_eq!(
        actual_inc_0_8, expected_inc_0_8,
        "Inconsistent t=0.8 failed"
    );
}

#[test]
fn test_cut_support_filter() {
    // Tree: ((A:0.1,B:0.1)90:0.1,C:0.2);
    // Internal node (A,B) has support 90.
    // Edge (A,B)->Root has length 0.1.
    // If support < 95, this edge length becomes INF.
    let nwk = "((A:0.1,B:0.1)90:0.1,C:0.2);";
    let temp = Builder::new()
        .prefix("necom_test_cut_support")
        .tempdir()
        .unwrap();
    let nwk_path = temp.path().join("support_test.nwk");
    fs::write(&nwk_path, nwk).expect("Failed to write nwk");
    let nwk_file = nwk_path.to_str().unwrap();

    // Case 1: No support filter (or low threshold)
    // Max pairwise distance: dist(A,C) = 0.1 + 0.1 + 0.2 = 0.4.
    // Threshold 0.5 > 0.4.
    // Result: 1 cluster {A,B,C}.
    let (stdout, _) = NecomCmd::new()
        .args(&[
            "cut",
            "simple",
            nwk_file,
            "--max-clade",
            "0.5",
            "--support",
            "0", // Threshold 0 < 90, so edge is kept
        ])
        .run();

    let out_lines: Vec<&str> = stdout.lines().collect();
    // Expect 1 line (1 cluster)
    assert_eq!(
        out_lines.len(),
        1,
        "Expected 1 cluster without support filter"
    );
    assert_eq!(out_lines[0], "A\tB\tC");

    // Case 2: High support threshold
    // Threshold 95 > 90. Edge (A,B)->Root becomes INF.
    // dist(A,C) = 0.1 + INF + 0.2 = INF.
    // INF > 0.5.
    // Root node split.
    // (A,B) subtree: dist(A,B) = 0.2 <= 0.5. Kept as cluster.
    // C is singleton.
    // Result: {A,B}, {C}.
    let (stdout, _) = NecomCmd::new()
        .args(&[
            "cut",
            "simple",
            nwk_file,
            "--max-clade",
            "0.5",
            "--support",
            "95",
        ])
        .run();

    let mut out_lines: Vec<&str> = stdout.lines().collect();
    out_lines.sort(); // Ensure deterministic order for assertion
                      // Expected: "A\tB", "C"
    assert_eq!(
        out_lines.len(),
        2,
        "Expected 2 clusters with support filter"
    );
    assert_eq!(out_lines[0], "A\tB");
    assert_eq!(out_lines[1], "C");
}

#[test]
fn test_cut_empty_tree_input() {
    let temp = Builder::new()
        .prefix("necom_test_cut_empty")
        .tempdir()
        .unwrap();
    let nwk_path = temp.path().join("empty.nwk");
    fs::write(&nwk_path, "").expect("Failed to write empty nwk");
    let nwk_file = nwk_path.to_str().unwrap();

    let (_, stderr) = NecomCmd::new()
        .args(&["cut", "simple", nwk_file, "--k", "2"])
        .run_fail();

    assert!(
        stderr.to_lowercase().contains("no tree")
            || stderr.to_lowercase().contains("parse error"),
        "Expected 'no tree' or 'parse error', got: {}",
        stderr
    );
}

#[test]
fn test_cut_multitree_input_rejected() {
    let temp = Builder::new()
        .prefix("necom_test_cut_multitree")
        .tempdir()
        .unwrap();
    let nwk_path = temp.path().join("multi.nwk");
    fs::write(&nwk_path, "(A,B);\n(C,D);\n").expect("Failed to write multi-tree nwk");
    let nwk_file = nwk_path.to_str().unwrap();

    let (_, stderr) = NecomCmd::new()
        .args(&["cut", "simple", nwk_file, "--k", "2"])
        .run_fail();

    assert!(
        stderr.contains("expected exactly one tree, found 2"),
        "Expected single-tree error, got: {}",
        stderr
    );
}

#[test]
fn test_cut_missing_matrix_for_hybrid() {
    let (_, stderr) = NecomCmd::new()
        .args(&["cut", "hybrid", "tests/newick/abcde.nwk", "--min-size", "1"])
        .run_fail();

    assert!(
        stderr.to_lowercase().contains("matrix")
            && stderr.to_lowercase().contains("required"),
        "Expected missing matrix error, got: {}",
        stderr
    );
}

#[test]
fn test_negative_threshold_rejected() {
    let negative_methods = [
        "height",
        "root-dist",
        "max-clade",
        "avg-clade",
        "med-clade",
        "sum-branch",
        "leaf-dist-max",
        "leaf-dist-min",
        "leaf-dist-avg",
        "max-edge",
        "inconsistent",
    ];

    for method in &negative_methods {
        let arg = format!("--{}={}", method, "-1.0");
        let (_, stderr) = NecomCmd::new()
            .args(&["cut", "simple", "tests/newick/abcde.nwk", &arg])
            .run_fail();

        assert!(
            stderr.to_lowercase().contains("non-negative"),
            "Expected non-negative error for {} {}, got: {}",
            method,
            "-1.0",
            stderr
        );
    }
}

#[test]
fn test_cut_support_avg_clade() {
    // Tree: ((A:0.1,B:0.1)90:0.1,C:0.2);
    // Internal node (A,B) has support 90.
    // Avg clade distance at root = (0.2 + 1.0 + 1.0) / 3 ≈ 0.733.
    // Without --support: threshold 0.8 keeps root -> 1 cluster {A,B,C}.
    // With --support 95: edge (A,B)->Root masked to 1e20.
    //   avg dist at root becomes (0.2 + ~1e20 + ~1e20) / 3 ≈ 6.7e19 > 0.8 -> split.
    //   {A,B} (avg 0.2 <= 0.8) and {C}.
    let nwk = "((A:0.1,B:0.1)90:0.1,C:0.2);";
    let temp = Builder::new()
        .prefix("necom_test_cut_support_avg")
        .tempdir()
        .unwrap();
    let nwk_path = temp.path().join("support_avg_test.nwk");
    fs::write(&nwk_path, nwk).expect("Failed to write nwk");
    let nwk_file = nwk_path.to_str().unwrap();

    // Without --support: 1 cluster
    let (stdout, _) = NecomCmd::new()
        .args(&["cut", "simple", nwk_file, "--avg-clade", "0.8"])
        .run();
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 1, "Expected 1 cluster without --support");
    assert_eq!(lines[0], "A\tB\tC");

    // With --support 95: 2 clusters
    let (stdout, _) = NecomCmd::new()
        .args(&[
            "cut",
            "simple",
            nwk_file,
            "--avg-clade",
            "0.8",
            "--support",
            "95",
        ])
        .run();
    let mut lines: Vec<&str> = stdout.lines().collect();
    lines.sort();
    assert_eq!(lines.len(), 2, "Expected 2 clusters with --support");
    assert_eq!(lines[0], "A\tB");
    assert_eq!(lines[1], "C");
}

#[test]
fn test_cut_support_invalid_threshold_rejected() {
    // Regression: `--support` must reject NaN, negative, and infinite values.
    // Previously, NaN silently disabled the filter (no `support < NaN`
    // comparison succeeds), and negative values masked every internal node.
    let nwk_file = "tests/newick/abcde.nwk";

    // Use `--support=X` form because `-1` / `-inf` would be parsed as flags.
    for bad in ["NaN", "-1", "inf", "-inf"] {
        let support_arg = format!("--support={}", bad);
        let (_stdout, stderr) = NecomCmd::new()
            .args(&["cut", "simple", nwk_file, "--k", "2", &support_arg])
            .run_fail();

        assert!(
            stderr.to_lowercase().contains("non-negative finite number"),
            "Expected 'support filter must be a non-negative finite number' for {}, got: {}",
            bad,
            stderr
        );
    }
}

#[test]
fn test_cut_simple_missing_method() {
    let (_, stderr) = NecomCmd::new()
        .args(&["cut", "simple", "tests/newick/abcde.nwk"])
        .run_fail();

    assert!(
        stderr.to_lowercase().contains("--k")
            || stderr.to_lowercase().contains("--height")
            || stderr.to_lowercase().contains("required"),
        "Expected missing method option error, got: {}",
        stderr
    );
}

#[test]
fn test_cut_simple_missing_threshold() {
    let (_, stderr) = NecomCmd::new()
        .args(&["cut", "simple", "tests/newick/abcde.nwk", "--k"])
        .run_fail();

    assert!(
        stderr.to_lowercase().contains("--k")
            || stderr.to_lowercase().contains("required"),
        "Expected missing --k value error, got: {}",
        stderr
    );
}

#[test]
fn test_cut_simple_unknown_method() {
    let (_, stderr) = NecomCmd::new()
        .args(&[
            "cut",
            "simple",
            "tests/newick/abcde.nwk",
            "--not-a-method",
            "1.0",
        ])
        .run_fail();

    assert!(
        stderr.to_lowercase().contains("unexpected argument")
            || stderr.to_lowercase().contains("not-a-method"),
        "Expected unknown method error, got: {}",
        stderr
    );
}

#[test]
fn test_cut_simple_k_non_integer_threshold() {
    let (_, stderr) = NecomCmd::new()
        .args(&["cut", "simple", "tests/newick/abcde.nwk", "--k", "1.5"])
        .run_fail();

    assert!(
        stderr.to_lowercase().contains("invalid value")
            || stderr.to_lowercase().contains("invalid digit"),
        "Expected invalid integer error for k, got: {}",
        stderr
    );
}

#[test]
fn test_cut_simple_k_zero_rejected_by_library() {
    // `--k` is a `usize`, so zero is the only invalid value clap cannot catch.
    // The rejection comes from the library (`cut_k`), which is the single place
    // that validates the payload.
    let (_, stderr) = NecomCmd::new()
        .args(&["cut", "simple", "tests/newick/abcde.nwk", "--k", "0"])
        .run_fail();

    assert!(
        stderr.contains("K must be >= 1, got 0"),
        "Expected library K validation error, got: {}",
        stderr
    );
}

#[test]
fn test_cut_overview_help() {
    let (_, stderr) = NecomCmd::new().args(&["cut"]).run_fail();
    assert!(
        stderr.contains("simple")
            && stderr.contains("dynamic")
            && stderr.contains("hybrid")
            && stderr.contains("scan-simple")
            && stderr.contains("scan-dynamic"),
        "Expected cut subcommand overview, got: {}",
        stderr
    );
}

#[test]
fn test_cut_scan_simple_oversized_range_no_stats_header() {
    // Regression: `run_scan` must validate the scan range *before* any writer
    // is opened. An oversized range is rejected while parsing `--range`, so an
    // existing `--stats-out` file must keep its contents untouched rather than
    // being truncated to an empty (or header-only) file.
    use std::io::Write;

    let mut stats_file = Builder::new().suffix(".tsv").tempfile().unwrap();
    let stats_path = stats_file.path().to_str().unwrap().to_string();
    writeln!(stats_file, "MARKER_LINE").unwrap();
    stats_file.as_file().sync_all().unwrap();

    // Range too large: (1e308 - 0.0) / 1e-10 > i64::MAX.
    let (_stdout, stderr) = NecomCmd::new()
        .args(&[
            "cut",
            "scan-simple",
            "tests/newick/abcde.nwk",
            "--height",
            "--range",
            "0,1e308,1e-10",
            "--stats-out",
            &stats_path,
        ])
        .run_fail();

    // The failure has to be the range check. The handle above is still open, so
    // a "could not open --stats-out" error would also fail the run; naming the
    // cause keeps the assertion from passing for the wrong reason.
    assert!(
        stderr.contains("scan range too large"),
        "expected the range to be rejected, got stderr: {stderr}"
    );

    let contents = fs::read_to_string(&stats_path).expect("stats file readable");
    assert_eq!(
        contents, "MARKER_LINE\n",
        "stats file must be untouched when range validation fails"
    );
}

#[test]
fn test_cut_scan_simple_negative_threshold_no_stats_header() {
    // Regression: the range itself parses, but the height threshold is
    // rejected before any writer is opened. An existing stats file must keep
    // its contents untouched (not merely lack a header).
    use std::io::Write;

    let mut stats_file = Builder::new().suffix(".tsv").tempfile().unwrap();
    let stats_path = stats_file.path().to_str().unwrap().to_string();
    writeln!(stats_file, "MARKER_LINE").unwrap();
    stats_file.as_file().sync_all().unwrap();

    let (_stdout, _stderr) = NecomCmd::new()
        .args(&[
            "cut",
            "scan-simple",
            "tests/newick/abcde.nwk",
            "--height",
            "--range=-1,1,1",
            "--stats-out",
            &stats_path,
        ])
        .run_fail();

    let contents = fs::read_to_string(&stats_path).expect("stats file readable");
    assert_eq!(
        contents, "MARKER_LINE\n",
        "stats file must be untouched when threshold validation fails"
    );
}

#[test]
fn test_cut_scan_simple_leaf_dist_end_too_large_keeps_stats() {
    // Regression: the range itself parses, but its end exceeds the maximum
    // leaf depth. Both ends are validated before any writer is opened, so an
    // existing stats file must keep its contents untouched.
    use std::io::Write;

    let mut stats_file = Builder::new().suffix(".tsv").tempfile().unwrap();
    let stats_path = stats_file.path().to_str().unwrap().to_string();
    writeln!(stats_file, "MARKER_LINE").unwrap();
    stats_file.as_file().sync_all().unwrap();

    // `abcde.nwk` has leaf depths 2, 2, 1: a threshold of 3 is out of range.
    let (_stdout, stderr) = NecomCmd::new()
        .args(&[
            "cut",
            "scan-simple",
            "tests/newick/abcde.nwk",
            "--leaf-dist-max",
            "--range",
            "0,3,1",
            "--stats-out",
            &stats_path,
        ])
        .run_fail();

    assert!(
        stderr.contains("leaf_dist_max threshold 3 exceeds maximum leaf depth"),
        "expected the range end to be rejected, got: {}",
        stderr
    );
    let contents = fs::read_to_string(&stats_path).expect("stats file readable");
    assert_eq!(
        contents, "MARKER_LINE\n",
        "stats file must be untouched when the range end is invalid"
    );
}

#[test]
fn test_cut_scan_dynamic_invalid_max_tree_height_no_stats_header() {
    // Regression: `--max-tree-height` is validated before any output writer
    // is opened, so the stats file must keep its pre-existing contents and
    // must never receive a header.
    use std::io::Write;

    let mut stats_file = Builder::new().suffix(".tsv").tempfile().unwrap();
    let stats_path = stats_file.path().to_str().unwrap().to_string();
    writeln!(stats_file, "MARKER_LINE").unwrap();
    stats_file.as_file().sync_all().unwrap();

    let (_stdout, _stderr) = NecomCmd::new()
        .args(&[
            "cut",
            "scan-dynamic",
            "tests/newick/abcde.nwk",
            "--range=1,2,1",
            "--max-tree-height=-1",
            "--stats-out",
            &stats_path,
        ])
        .run_fail();

    let contents = fs::read_to_string(&stats_path).expect("stats file readable");
    assert_eq!(
        contents, "MARKER_LINE\n",
        "stats file must be left untouched on validation failure"
    );
}

#[test]
fn command_cut_simple_deep_without_inconsistent_warns() {
    // `--deep` has a default, so it is always present; only an explicit value
    // next to a method that ignores it is worth reporting.
    let (_, stderr) = NecomCmd::new()
        .args(&[
            "cut",
            "simple",
            "tests/newick/abcde.nwk",
            "--height",
            "0.5",
            "--deep",
            "3",
        ])
        .run();

    assert!(
        stderr.contains("--deep only applies to --inconsistent"),
        "expected a --deep warning, got stderr: {}",
        stderr
    );
}

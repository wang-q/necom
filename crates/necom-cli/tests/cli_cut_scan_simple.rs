mod common;
use crate::common::*;
use std::fs;
use tempfile::Builder;

#[test]
fn test_scan_height() {
    // Tree: ((A:0.1,B:0.1):0.1,C:0.2);
    // Node heights (distance from leaves):
    // A, B, C: 0.0
    // (A,B): 0.1
    // Root ((A,B),C): 0.2
    let nwk = "((A:0.1,B:0.1):0.1,C:0.2);";
    let temp = Builder::new()
        .prefix("necom_test_scan_simple")
        .tempdir()
        .unwrap();
    let nwk_path = temp.path().join("scan_test.nwk");
    fs::write(&nwk_path, nwk).expect("Failed to write nwk");
    let nwk_file = nwk_path.to_str().unwrap();

    let stats_path = temp.path().join("scan_stats.tsv");
    let stats_file = stats_path.to_str().unwrap();

    let (stdout, _) = NecomCmd::new()
        .args(&[
            "cut",
            "scan-simple",
            nwk_file,
            "--height",
            "--range",
            "0,0.2,0.1",
            "--stats-out",
            stats_file,
        ])
        .run();

    // Verify stdout (Long Format)
    let out_lines: Vec<&str> = stdout.lines().collect();
    assert!(out_lines.len() > 1);
    assert_eq!(out_lines[0], "Group\tClusterID\tSampleID");

    // Verify stats file
    let stats_content =
        fs::read_to_string(stats_file).expect("Failed to read stats file");
    let lines: Vec<&str> = stats_content.lines().collect();

    // Header + 3 rows
    assert_eq!(lines.len(), 4, "Expected 4 lines output in stats file");
    assert_eq!(
        lines[0],
        "Group\tClusters\tSingletons\tNon-Singletons\tMaxSize"
    );

    // t=0
    let row0: Vec<&str> = lines[1].split('\t').collect();
    assert_eq!(row0[0], "height=0");
    assert_eq!(row0[1], "3"); // Clusters
    assert_eq!(row0[2], "3"); // Singletons
    assert_eq!(row0[3], "0"); // Non-Single
    assert_eq!(row0[4], "1"); // MaxSize

    // t=0.1
    let row1: Vec<&str> = lines[2].split('\t').collect();
    assert_eq!(row1[0], "height=0.1");
    assert_eq!(row1[1], "2");
    assert_eq!(row1[2], "1"); // {C}
    assert_eq!(row1[3], "1"); // {A,B}
    assert_eq!(row1[4], "2");

    // t=0.2
    let row2: Vec<&str> = lines[3].split('\t').collect();
    assert_eq!(row2[0], "height=0.2");
    assert_eq!(row2[1], "1");
    assert_eq!(row2[2], "0");
    assert_eq!(row2[3], "1"); // {A,B,C}
    assert_eq!(row2[4], "3");
}

#[test]
fn test_scan_simple_bad_range_format() {
    let (_, stderr) = NecomCmd::new()
        .args(&[
            "cut",
            "scan-simple",
            "tests/newick/abcde.nwk",
            "--height",
            "--range",
            "0,1",
        ])
        .run_fail();

    assert!(
        stderr.to_lowercase().contains("format")
            && stderr.to_lowercase().contains("range"),
        "Expected bad range format error, got: {}",
        stderr
    );
}

#[test]
fn test_scan_simple_non_positive_step() {
    let (_, stderr) = NecomCmd::new()
        .args(&[
            "cut",
            "scan-simple",
            "tests/newick/abcde.nwk",
            "--height",
            "--range",
            "0,1,0",
        ])
        .run_fail();

    assert!(
        stderr.to_lowercase().contains("step")
            && stderr.to_lowercase().contains("positive"),
        "Expected positive step error, got: {}",
        stderr
    );
}

#[test]
fn test_scan_k_integer_range() {
    let nwk = "((A:0.1,B:0.1):0.1,C:0.2);";
    let temp = Builder::new()
        .prefix("necom_test_scan_k")
        .tempdir()
        .unwrap();
    let nwk_path = temp.path().join("scan_k_test.nwk");
    fs::write(&nwk_path, nwk).expect("Failed to write nwk");
    let nwk_file = nwk_path.to_str().unwrap();

    let (stdout, _) = NecomCmd::new()
        .args(&["cut", "scan-simple", nwk_file, "--k", "--range", "1,3,1"])
        .run();

    let out_lines: Vec<&str> = stdout.lines().collect();
    assert!(out_lines.len() > 1);
    assert_eq!(out_lines[0], "Group\tClusterID\tSampleID");
    assert!(out_lines.iter().any(|line| line.starts_with("k=1\t")));
    assert!(out_lines.iter().any(|line| line.starts_with("k=2\t")));
    assert!(out_lines.iter().any(|line| line.starts_with("k=3\t")));
}

#[test]
fn test_scan_k_range_rejects_float() {
    let (_, stderr) = NecomCmd::new()
        .args(&[
            "cut",
            "scan-simple",
            "tests/newick/abcde.nwk",
            "--k",
            "--range",
            "1.5,3,1",
        ])
        .run_fail();

    assert!(
        stderr.to_lowercase().contains("integer")
            || stderr.to_lowercase().contains("invalid digit"),
        "Expected integer range error for k, got: {}",
        stderr
    );
}

#[test]
fn test_scan_k_range_rejects_zero_start() {
    let (_, stderr) = NecomCmd::new()
        .args(&[
            "cut",
            "scan-simple",
            "tests/newick/abcde.nwk",
            "--k",
            "--range",
            "0,3,1",
        ])
        .run_fail();

    assert!(
        stderr.to_lowercase().contains("at least 1")
            || stderr.to_lowercase().contains("cluster count"),
        "Expected start >= 1 error for k scan, got: {}",
        stderr
    );
}

#[test]
fn test_scan_simple_missing_range() {
    // Without --range, clap must reject the invocation rather than panicking
    // on the later `args.get_one::<String>("range").unwrap()` call.
    let (_, stderr) = NecomCmd::new()
        .args(&["cut", "scan-simple", "tests/newick/abcde.nwk", "--height"])
        .run_fail();

    let lowered = stderr.to_lowercase();
    assert!(
        lowered.contains("--range") || lowered.contains("required"),
        "Expected missing --range error, got: {}",
        stderr
    );
}

#[test]
fn test_scan_simple_start_greater_than_end_rejected() {
    let (_, stderr) = NecomCmd::new()
        .args(&[
            "cut",
            "scan-simple",
            "tests/newick/abcde.nwk",
            "--height",
            "--range",
            "0.5,0.2,0.1",
        ])
        .run_fail();

    assert!(
        stderr.to_lowercase().contains("start must not exceed end"),
        "Expected start<=end error, got: {}",
        stderr
    );
}

#[test]
fn test_scan_simple_non_finite_range_rejected() {
    let (_, stderr) = NecomCmd::new()
        .args(&[
            "cut",
            "scan-simple",
            "tests/newick/abcde.nwk",
            "--height",
            "--range",
            "inf,1,0.1",
        ])
        .run_fail();

    assert!(
        stderr.to_lowercase().contains("finite"),
        "Expected finite range error, got: {}",
        stderr
    );
}

/// Regression test for nondeterministic `cut_single_linkage` renumbering.
///
/// `--max-edge` cuts long branches and renumbers cluster IDs based on HashMap
/// iteration. Before the fix, the cluster_label <-> member mapping in scan
/// output varied across runs. Run the same scan N times and require byte-level
/// identical output.
#[test]
fn test_scan_max_edge_deterministic_across_runs() {
    let nwk = "((A:0.3,B:0.3):0.1,(C:0.3,D:0.3):0.1);";
    let temp = Builder::new()
        .prefix("necom_test_scan_max_edge")
        .tempdir()
        .unwrap();
    let nwk_path = temp.path().join("scan_max_edge_det.nwk");
    fs::write(&nwk_path, nwk).expect("Failed to write nwk");
    let nwk_file = nwk_path.to_str().unwrap();

    let args: [&str; 6] = [
        "cut",
        "scan-simple",
        nwk_file,
        "--max-edge",
        "--range",
        "0.2,0.2,0.1",
    ];

    let baseline = {
        let (stdout, _) = NecomCmd::new().args(&args[..]).run();
        stdout
    };

    // Multiple runs must produce identical output. HashMap iteration order
    // varies across processes, so nondeterministic renumbering would surface
    // as different cluster_label assignments in the scan rows.
    for run in 1..=10 {
        let (stdout, _) = NecomCmd::new().args(&args[..]).run();
        assert_eq!(
            stdout, baseline,
            "run {}: scan-simple --max-edge output differs from baseline",
            run,
        );
    }
}

#[test]
fn test_scan_simple_outfile_matches_stdout() {
    let nwk = "((A:0.1,B:0.1):0.1,C:0.2);";
    let temp = Builder::new()
        .prefix("necom_test_scan_outfile")
        .tempdir()
        .unwrap();
    let nwk_path = temp.path().join("scan_out.nwk");
    fs::write(&nwk_path, nwk).expect("Failed to write nwk");
    let nwk_file = nwk_path.to_str().unwrap();

    let out_path = temp.path().join("partitions.tsv");
    let out_file = out_path.to_str().unwrap();

    let (stdout, _) = NecomCmd::new()
        .args(&[
            "cut",
            "scan-simple",
            nwk_file,
            "--height",
            "--range",
            "0,0.2,0.1",
        ])
        .run();

    let (stdout_with_o, _) = NecomCmd::new()
        .args(&[
            "cut",
            "scan-simple",
            nwk_file,
            "--height",
            "--range",
            "0,0.2,0.1",
            "-o",
            out_file,
        ])
        .run();

    assert!(stdout_with_o.is_empty(), "expected no stdout with -o");
    assert_eq!(
        fs::read_to_string(out_file).expect("Failed to read partition file"),
        stdout,
        "-o output must match stdout byte for byte"
    );
}

#[test]
fn test_scan_simple_outfile_and_stats_out_coexist() {
    let nwk = "((A:0.1,B:0.1):0.1,C:0.2);";
    let temp = Builder::new()
        .prefix("necom_test_scan_two_out")
        .tempdir()
        .unwrap();
    let nwk_path = temp.path().join("scan_two.nwk");
    fs::write(&nwk_path, nwk).expect("Failed to write nwk");
    let nwk_file = nwk_path.to_str().unwrap();

    let out_path = temp.path().join("partitions.tsv");
    let stats_path = temp.path().join("stats.tsv");

    NecomCmd::new()
        .args(&[
            "cut",
            "scan-simple",
            nwk_file,
            "--height",
            "--range",
            "0,0.2,0.1",
            "-o",
            out_path.to_str().unwrap(),
            "--stats-out",
            stats_path.to_str().unwrap(),
        ])
        .run();

    let partitions = fs::read_to_string(out_path).expect("Failed to read partitions");
    let stats = fs::read_to_string(stats_path).expect("Failed to read stats");
    assert!(partitions.starts_with("Group\tClusterID\tSampleID"));
    assert!(stats.starts_with("Group\tClusters\tSingletons"));
    assert_ne!(partitions, stats, "-o must not overwrite --stats-out");
}

#[test]
fn test_scan_simple_same_outfile_and_stats_out_rejected() {
    let nwk = "((A:0.1,B:0.1):0.1,C:0.2);";
    let temp = Builder::new()
        .prefix("necom_test_scan_same_out")
        .tempdir()
        .unwrap();
    let nwk_path = temp.path().join("same_out.nwk");
    fs::write(&nwk_path, nwk).expect("Failed to write nwk");
    let nwk_file = nwk_path.to_str().unwrap();

    let out_path = temp.path().join("both.tsv");
    let out_file = out_path.to_str().unwrap();

    let (_, stderr) = NecomCmd::new()
        .args(&[
            "cut",
            "scan-simple",
            nwk_file,
            "--height",
            "--range",
            "0,0.2,0.1",
            "-o",
            out_file,
            "--stats-out",
            out_file,
        ])
        .run_fail();

    assert!(
        stderr.contains("name the same file"),
        "expected a same-file error, got: {stderr}"
    );
    assert!(
        !out_path.exists(),
        "the command must fail before opening the shared file"
    );
}

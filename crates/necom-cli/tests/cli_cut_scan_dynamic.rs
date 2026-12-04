mod common;
use crate::common::*;
use std::fs;
use tempfile::Builder;

#[test]
fn test_scan_dynamic_tree() {
    // Tree with two well-separated pairs: ((A:0.1,B:0.1):0.8,(C:0.1,D:0.1):0.8);
    // min_module_size=2 -> {A,B},{C,D}
    // min_module_size=5 -> all unassigned (cluster 0)
    let nwk = "((A:0.1,B:0.1):0.8,(C:0.1,D:0.1):0.8);";
    let temp = Builder::new()
        .prefix("necom_test_scan_dynamic")
        .tempdir()
        .unwrap();
    let nwk_path = temp.path().join("scan_dyn_test.nwk");
    fs::write(&nwk_path, nwk).expect("Failed to write nwk");
    let nwk_file = nwk_path.to_str().unwrap();

    let (stdout, _) = NecomCmd::new()
        .args(&[
            "cut",
            "scan-dynamic",
            nwk_file,
            "--range",
            "2,5,3", // val=2, then val=5
        ])
        .run();

    let lines: Vec<&str> = stdout.lines().collect();
    assert!(lines.len() > 1);
    assert_eq!(lines[0], "Group\tClusterID\tSampleID");

    // Collect group labels
    let groups: Vec<&str> = lines[1..]
        .iter()
        .map(|l| l.split('\t').next().unwrap_or(""))
        .collect();
    let unique_groups: std::collections::HashSet<&str> = groups.into_iter().collect();
    // Must see two distinct scan groups (dynamic-tree=2 and dynamic-tree=5)
    assert_eq!(
        unique_groups.len(),
        2,
        "scan should produce 2 groups, got: {:?}",
        unique_groups
    );
}

#[test]
fn test_scan_dynamic_float_range_rejected() {
    let (_, stderr) = NecomCmd::new()
        .args(&[
            "cut",
            "scan-dynamic",
            "tests/newick/abcde.nwk",
            "--range",
            "2.0,5.0,1.0",
        ])
        .run_fail();

    assert!(
        stderr.to_lowercase().contains("integer")
            || stderr.to_lowercase().contains("non-negative"),
        "Expected integer range error, got: {}",
        stderr
    );
}

#[test]
fn test_scan_dynamic_bad_range_format() {
    let (_, stderr) = NecomCmd::new()
        .args(&[
            "cut",
            "scan-dynamic",
            "tests/newick/abcde.nwk",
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
fn test_scan_dynamic_negative_range_rejected() {
    let (_, stderr) = NecomCmd::new()
        .args(&[
            "cut",
            "scan-dynamic",
            "tests/newick/abcde.nwk",
            "--range=-1,2,1",
        ])
        .run_fail();

    assert!(
        stderr.to_lowercase().contains("non-negative"),
        "Expected non-negative range error, got: {}",
        stderr
    );
}

#[test]
fn test_scan_dynamic_zero_start_rejected() {
    let (_, stderr) = NecomCmd::new()
        .args(&[
            "cut",
            "scan-dynamic",
            "tests/newick/abcde.nwk",
            "--range",
            "0,2,1",
        ])
        .run_fail();

    assert!(
        stderr.to_lowercase().contains("start")
            && stderr.to_lowercase().contains("at least 1"),
        "Expected start>=1 error, got: {}",
        stderr
    );
}

#[test]
fn test_scan_dynamic_missing_range() {
    let (_, stderr) = NecomCmd::new()
        .args(&["cut", "scan-dynamic", "tests/newick/abcde.nwk"])
        .run_fail();

    let lowered = stderr.to_lowercase();
    assert!(
        lowered.contains("--range") || lowered.contains("required"),
        "Expected missing --range error, got: {}",
        stderr
    );
}

#[test]
fn test_scan_dynamic_start_greater_than_end_rejected() {
    let (_, stderr) = NecomCmd::new()
        .args(&[
            "cut",
            "scan-dynamic",
            "tests/newick/abcde.nwk",
            "--range",
            "5,2,1",
        ])
        .run_fail();

    assert!(
        stderr.to_lowercase().contains("start must not exceed end"),
        "Expected start<=end error, got: {}",
        stderr
    );
}

#[test]
fn test_scan_dynamic_outfile_matches_stdout() {
    let temp = Builder::new()
        .prefix("necom_test_scan_dynamic_out")
        .tempdir()
        .unwrap();
    let out_path = temp.path().join("partitions.tsv");
    let out_file = out_path.to_str().unwrap();

    let (stdout, _) = NecomCmd::new()
        .args(&[
            "cut",
            "scan-dynamic",
            "tests/newick/abcde.nwk",
            "--range",
            "2,3,1",
        ])
        .run();

    let (stdout_with_o, _) = NecomCmd::new()
        .args(&[
            "cut",
            "scan-dynamic",
            "tests/newick/abcde.nwk",
            "--range",
            "2,3,1",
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
fn test_scan_dynamic_same_outfile_and_stats_out_rejected() {
    let temp = Builder::new()
        .prefix("necom_test_scan_dyn_same_out")
        .tempdir()
        .unwrap();
    let out_path = temp.path().join("both.tsv");
    let out_file = out_path.to_str().unwrap();

    let (_, stderr) = NecomCmd::new()
        .args(&[
            "cut",
            "scan-dynamic",
            "tests/newick/abcde.nwk",
            "--range",
            "2,3,1",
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

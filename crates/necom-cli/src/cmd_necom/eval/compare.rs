use clap::{Arg, ArgAction, ArgMatches, Command};
use necom::phylo::tree::Tree;
use std::io::Write;

/// Build the clap subcommand for compare.
pub fn make_subcommand() -> Command {
    Command::new("compare")
        .about("Compares trees (RF, WRF, KF distances)")
        .after_help(include_str!("../../../help/eval/compare.md"))
        .arg(crate::libs::args::infile_arg_required_with_help(
            "First input filename (or stdin)",
        ))
        .arg(
            Arg::new("compare_file")
                .index(2)
                .num_args(1)
                .help("Second input filename (or stdin)"),
        )
        .arg(
            Arg::new("include_trivial")
                .long("include-trivial")
                .action(ArgAction::SetTrue)
                .help("Include trivial splits (single-leaf branches) in WRF/KF"),
        )
        .arg(crate::libs::args::outfile_arg())
}
/// Validate that all trees share the same leaf set before any output exists.
///
/// `compute_tree_metrics` requires exact leaf-set equality for every pair.
/// Running the check upfront avoids writing a partial output file (header plus
/// some rows) when a later pair fails. Both files are checked in one pass: the
/// per-file loops only compared each file against its own first tree, so a
/// cross-file mismatch surfaced later, mid-write.
fn validate_leaf_consistency(
    trees1: &[Tree],
    trees2: &[Tree],
    second_label: Option<&str>,
) -> anyhow::Result<()> {
    let labels1: Vec<String> = (1..=trees1.len())
        .map(|i| format!("tree {i} in first input file"))
        .collect();
    let mut labelled: Vec<(&str, &Tree)> = labels1
        .iter()
        .map(String::as_str)
        .zip(trees1.iter())
        .collect();

    let labels2: Vec<String> = match second_label {
        Some(label) => (1..=trees2.len())
            .map(|i| format!("tree {i} in {label}"))
            .collect(),
        None => Vec::new(),
    };
    labelled.extend(labels2.iter().map(String::as_str).zip(trees2.iter()));

    necom::phylo::tree::support::leaf_map_for_trees(
        &labelled,
        "tree 1 in first input file",
    )?;
    Ok(())
}

/// Execute the compare command.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    // 1. Load first file
    let infile = args
        .get_one::<String>("infile")
        .ok_or_else(|| anyhow::anyhow!("missing required argument: infile"))?;
    let compare_file = args.get_one::<String>("compare_file");
    crate::libs::io::ensure_single_stdin(&[
        Some(infile.as_str()),
        compare_file.map(|s| s.as_str()),
    ])?;
    let trees1 = crate::libs::io::read_trees_allow_empty(infile)?;

    // 2. Load second file (if provided) or self-compare against trees1
    let trees2_owned: Vec<Tree> = if let Some(f2) = compare_file {
        crate::libs::io::read_trees_allow_empty(f2)?
    } else {
        Vec::new()
    };
    let trees2: &[Tree] = if compare_file.is_some() {
        &trees2_owned
    } else {
        &trees1
    };

    // Single-file mode requires at least 2 trees for pairwise comparison.
    // Two-file mode can proceed with a single tree on each side.
    // Check before opening the writer so a failed run does not leave an
    // empty output file behind. Empty-file checks fire first so users get a
    // precise "no trees found" message rather than a misleading "need at
    // least 2 trees" when the input is actually empty.
    if trees1.is_empty() {
        anyhow::bail!("no trees found in first input file");
    }
    if compare_file.is_some() && trees2.is_empty() {
        anyhow::bail!("no trees found in second input file");
    }
    if compare_file.is_none() && trees1.len() < 2 {
        anyhow::bail!(
            "need at least 2 trees for pairwise comparison, got {}",
            trees1.len()
        );
    }

    // Pre-validate leaf-set consistency across all trees that will be
    // compared. `compute_tree_metrics` requires exact leaf-set equality; doing
    // this check before opening the writer avoids leaving a partial output
    // file (header + some rows) when a later pair mismatches. Both files go
    // through one pass so a cross-file mismatch is reported per tree instead
    // of only for the first tree of each side.
    let second_label = compare_file.as_ref().map(|_| "second input file");
    let second_trees: &[Tree] = if compare_file.is_some() { trees2 } else { &[] };
    validate_leaf_consistency(&trees1, second_trees, second_label)?;

    // 3. Output writer
    let outfile = crate::libs::args::get_outfile(args);
    let mut writer = crate::libs::io::writer(outfile)?;

    let include_trivial = args.get_flag("include_trivial");

    // 4. Compare. The header and the row layout live in `eval::format`; the
    // metrics come back already formatted, so this streams one row at a time
    // instead of collecting the whole table (N=5000 trees is millions of rows).
    writer.write_all(necom::eval::TREE_PAIR_HEADER.as_bytes())?;

    // Single-file mode: skip self-comparisons (j == i) and duplicate pairs
    // (j < i) since RF is symmetric. Two-file mode: full cross comparison.
    for (i, t1) in trees1.iter().enumerate() {
        let start_j = if compare_file.is_some() { 0 } else { i + 1 };
        for (j, t2) in trees2.iter().enumerate().skip(start_j) {
            let metrics =
                necom::phylo::cmp::compute_tree_metrics(t1, t2, include_trivial)?;
            writer.write_all(
                necom::eval::format_tree_pair_row(i, j, &metrics).as_bytes(),
            )?;
        }
    }

    writer.flush()?;
    Ok(())
}

use anyhow::Result;
use clap::{ArgGroup, ArgMatches, Command};
use necom::cut;

use crate::cmd_necom::cut::{
    load_tree, resolve_method, write_clusters, DispatchBuilder, OutputOptions,
};
use crate::libs::args;

/// Build the `cut simple` subcommand.
pub fn make_subcommand() -> Command {
    let mut cmd = Command::new("simple")
        .about("Cuts a tree using a static threshold method")
        .after_help(include_str!("../../../help/cut/simple.md"))
        .arg(args::infile_arg_required_with_help("Input Newick file"))
        .arg(args::k_arg())
        .arg(args::cut_threshold_arg(
            "height",
            "height",
            None,
            "Cut at specific height (max distance to leaves)",
        ))
        .arg(args::cut_threshold_arg(
            "root_dist",
            "root-dist",
            None,
            "Cut at specific distance from root",
        ))
        .arg(args::cut_threshold_arg(
            "max_clade",
            "max-clade",
            None,
            "Max pairwise distance in cluster threshold",
        ))
        .arg(args::cut_threshold_arg(
            "avg_clade",
            "avg-clade",
            None,
            "Average pairwise distance in cluster threshold",
        ))
        .arg(args::cut_threshold_arg(
            "med_clade",
            "med-clade",
            None,
            "Median pairwise distance in cluster threshold",
        ))
        .arg(args::cut_threshold_arg(
            "sum_branch",
            "sum-branch",
            None,
            "Sum of branch lengths in cluster threshold",
        ))
        .arg(args::cut_threshold_arg(
            "leaf_dist_max",
            "leaf-dist-max",
            None,
            "Max distance from cluster root to any leaf",
        ))
        .arg(args::cut_threshold_arg(
            "leaf_dist_min",
            "leaf-dist-min",
            None,
            "Min distance from cluster root to any leaf",
        ))
        .arg(args::cut_threshold_arg(
            "leaf_dist_avg",
            "leaf-dist-avg",
            None,
            "Average distance from cluster root to leaves",
        ))
        .arg(args::cut_threshold_arg(
            "max_edge",
            "max-edge",
            Some("single-linkage"),
            "Cut branches longer than threshold (Single Linkage)",
        ))
        .arg(args::cut_threshold_arg(
            "inconsistent",
            "inconsistent",
            None,
            "Cut by inconsistent coefficient threshold",
        ))
        .arg(args::deep_arg())
        .arg(args::output_format_arg())
        .arg(args::rep_arg())
        .arg(args::outfile_arg())
        .arg(args::support_arg());

    cmd = cmd.group(
        ArgGroup::new("method")
            .args([
                "k",
                "height",
                "root_dist",
                "max_clade",
                "avg_clade",
                "med_clade",
                "sum_branch",
                "leaf_dist_max",
                "leaf_dist_min",
                "leaf_dist_avg",
                "max_edge",
                "inconsistent",
            ])
            .required(true),
    );
    cmd
}

/// Execute the `cut simple` subcommand.
pub fn execute(args: &ArgMatches) -> Result<()> {
    let tree = load_tree(args)?;

    let (name, val) = detect_method_and_threshold(args)?;
    // `cut_k` silently degrades to one cluster per leaf when k exceeds the leaf
    // count; warn here (not in the library) so `cut scan-simple` does not spam
    // one warning per scanned value.
    if name == "k" {
        let n_leaves = tree.get_leaves().len();
        if val as usize > n_leaves {
            log::warn!(
                "k ({}) exceeds the number of leaves ({}); output will contain one cluster per leaf",
                val as usize,
                n_leaves
            );
        }
    }
    let deep = *args.get_one::<usize>("deep").unwrap();

    let method = resolve_method(name, val, deep, &tree)?;
    let spec = DispatchBuilder::standard(method).build()?;
    let partition = cut::dispatch_cut(&tree, spec)?;

    let opts = OutputOptions::from_args(args)?;
    let clusters = cut::partition_to_clusters(&partition, &tree, opts.rep_mode);
    write_clusters(&clusters, &opts)?;

    Ok(())
}

/// Detect which static cut method was requested and return its normalized name
/// and threshold value.
fn detect_method_and_threshold(args: &ArgMatches) -> Result<(&'static str, f64)> {
    if let Some(&k) = args.get_one::<usize>("k") {
        if k < 1 {
            anyhow::bail!("k must be a positive integer, got {}", k);
        }
        return Ok(("k", k as f64));
    }

    for &name in &[
        "height",
        "root_dist",
        "max_clade",
        "avg_clade",
        "med_clade",
        "sum_branch",
        "leaf_dist_max",
        "leaf_dist_min",
        "leaf_dist_avg",
        "max_edge",
        "inconsistent",
    ] {
        if let Some(&val) = args.get_one::<f64>(name) {
            return Ok((name, val));
        }
    }

    anyhow::bail!("no cut method specified")
}

use anyhow::Context;
use clap::{Arg, ArgAction, ArgMatches, Command};
use necom::phylo::tree::{support, Tree};
use std::io::Write;

/// Build the clap subcommand for replicate.
pub fn make_subcommand() -> Command {
    Command::new("replicate")
        .about("Assigns support values to internal nodes from replicate trees")
        .after_help(include_str!("../../../help/eval/replicate.md"))
        .arg(crate::libs::args::target_tree_arg("Target tree file"))
        .arg(
            Arg::new("replicates")
                .required(true)
                .num_args(1)
                .index(2)
                .help("Replicate trees file"),
        )
        .arg(
            Arg::new("percent")
                .short('p')
                .long("percent")
                .action(ArgAction::SetTrue)
                .help("Print values as percentages"),
        )
        .arg(
            Arg::new("override_root")
                .short('r')
                .long("override-root")
                .action(ArgAction::SetTrue)
                .help("Override the root node label with its support value"),
        )
        .arg(crate::libs::args::outfile_arg())
}
/// Execute the replicate command.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    let target_file = args
        .get_one::<String>("target")
        .ok_or_else(|| anyhow::anyhow!("missing required argument: target"))?;
    let replicates_file = args
        .get_one::<String>("replicates")
        .ok_or_else(|| anyhow::anyhow!("missing required argument: replicates"))?;
    crate::libs::io::ensure_single_stdin(&[
        Some(target_file.as_str()),
        Some(replicates_file.as_str()),
    ])?;
    let percent = args.get_flag("percent");
    let override_root = args.get_flag("override_root");

    // We read replicates first to build the leaf map and counts, similar to nw_support logic
    let replicates = crate::libs::io::read_trees_allow_empty(replicates_file)?;
    if replicates.is_empty() {
        anyhow::bail!("No replicate trees found");
    }
    let total_reps = replicates.len();

    // 2. Read Target Trees
    let mut targets = crate::libs::io::read_trees_allow_empty(target_file)?;
    if targets.is_empty() {
        anyhow::bail!("No target trees found");
    }

    // 3. Build the shared leaf index. The library rejects unnamed leaves,
    //    duplicate names, and replicate trees whose leaf set differs from the
    //    first one, naming the offending input in the error.
    let rep_labels: Vec<String> = (0..replicates.len())
        .map(|i| format!("replicate tree {}", i + 1))
        .collect();
    let labelled_reps: Vec<(&str, &Tree)> = rep_labels
        .iter()
        .map(String::as_str)
        .zip(replicates.iter())
        .collect();
    let leaf_map = support::prepare_replicates(&labelled_reps)?;

    // 4. Every target tree must cover the same leaf set as the replicates.
    for (i, target) in targets.iter().enumerate() {
        let label = format!("target tree {}", i + 1);
        support::ensure_leaf_set(&label, target, "replicate trees", &leaf_map)?;
    }

    // 5. Count Clades in Replicates
    let counts = support::count_clades(&replicates, &leaf_map)
        .with_context(|| "count_clades failed")?;

    // Open the output writer only after all input loading and clade counting
    // has succeeded, so that any failure during those steps does not truncate
    // an existing output file.
    let outfile = crate::libs::args::get_outfile(args);
    let mut writer = crate::libs::io::writer(outfile)?;

    // 5. Annotate Target Trees
    for target in &mut targets {
        support::annotate_support(
            target,
            &leaf_map,
            &counts,
            total_reps,
            percent,
            override_root,
        )
        .with_context(|| "annotate_support failed")?;
        writeln!(writer, "{}", target.to_newick())?;
    }

    writer.flush()?;
    Ok(())
}

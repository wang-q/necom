use anyhow::Context;
use clap::{ArgMatches, Command};
use std::io::Write;

use necom::clust::{linkage_inplace, to_tree, Linkage};

/// Build the clap subcommand for hier.
pub fn make_subcommand() -> Command {
    Command::new("hier")
        .about("Clusters entries via hierarchical clustering")
        .visible_alias("hclust")
        .after_help(include_str!("../../../help/clust/hier.md"))
        .arg(crate::libs::args::infile_arg_required_with_help(
            "Input distance matrix: PHYLIP (default) or pairwise TSV with --input-format pair. [stdin] for standard input",
        ))
        .arg(crate::libs::args::clust_method_arg())
        .arg(crate::libs::args::matrix_input_format_arg())
        .arg(crate::libs::args::same_arg("0.0"))
        .arg(crate::libs::args::missing_arg("1.0"))
        .arg(crate::libs::args::outfile_arg())
}
/// Execute the hier command.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    let infile = args
        .get_one::<String>("infile")
        .ok_or_else(|| anyhow::anyhow!("missing required argument: infile"))?;
    // clust_method has a clap default value, so unwrap is safe.
    let method_str = args.get_one::<String>("clust_method").unwrap();
    let outfile = crate::libs::args::get_outfile(args);

    // Parse method
    let method = method_str
        .parse::<Linkage>()
        .with_context(|| format!("invalid --method '{}'", method_str))?;

    // Read matrix
    let matrix = crate::libs::matrix::read_named_matrix(args, infile)?;

    // Perform clustering
    let (names, condensed, _) = matrix.into_parts();
    let steps = linkage_inplace(condensed, method)?;

    // Convert to tree
    let tree = to_tree(&steps, &names)?;

    // Format output
    let newick = tree.to_newick();

    // Write output
    let mut writer = crate::libs::io::writer(outfile)?;
    writer.write_all((newick + "\n").as_ref())?;

    writer.flush()?;
    Ok(())
}

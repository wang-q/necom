use clap::{ArgMatches, Command};
use std::io::Write;

/// Build the clap subcommand for upgma.
pub fn make_subcommand() -> Command {
    Command::new("upgma")
        .about("Constructs a phylogenetic tree using UPGMA")
        .after_help(include_str!("../../../help/clust/upgma.md"))
        .arg(crate::libs::args::infile_arg_required_with_help(
            "Input distance matrix: PHYLIP (default) or pairwise TSV with --input-format pair. [stdin] for standard input",
        ))
        .arg(crate::libs::args::matrix_input_format_arg())
        .arg(crate::libs::args::same_arg("0.0"))
        .arg(crate::libs::args::missing_arg("1.0"))
        .arg(crate::libs::args::outfile_arg())
}
/// Execute the upgma command.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    let infile = args
        .get_one::<String>("infile")
        .ok_or_else(|| anyhow::anyhow!("missing required argument: infile"))?;
    let outfile = crate::libs::args::get_outfile(args);

    // Load matrix
    let matrix = crate::libs::matrix::read_named_matrix(args, infile)?;

    // Build tree
    let tree = necom::clust::upgma(&matrix)?;

    // Output tree
    let mut writer = crate::libs::io::writer(outfile)?;
    writer.write_all((tree.to_newick() + "\n").as_ref())?;

    writer.flush()?;
    Ok(())
}

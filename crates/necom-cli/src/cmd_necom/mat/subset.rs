use anyhow::Context;
use clap::{ArgMatches, Command};
use std::io::Write;
/// Build the clap subcommand for subset.
pub fn make_subcommand() -> Command {
    Command::new("subset")
        .about("Extracts a submatrix from a PHYLIP matrix using a list of names")
        .after_help(include_str!("../../../help/mat/subset.md"))
        .arg(crate::libs::args::infile_arg_required_with_help(
            "Input matrix: PHYLIP (default) or pairwise TSV with --input-format pair",
        ))
        .arg(crate::libs::args::mat_name_list_arg(true))
        .arg(crate::libs::args::matrix_input_format_arg())
        .arg(crate::libs::args::same_arg("0.0"))
        .arg(crate::libs::args::missing_arg("1.0"))
        .arg(crate::libs::args::outfile_arg())
}
/// Execute the subset command.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    let infile = args
        .get_one::<String>("infile")
        .context("missing required argument: infile")?;
    let list_file = args
        .get_one::<String>("name_list")
        .context("missing required argument: name_list")?;
    crate::libs::io::ensure_single_stdin(&[
        Some(infile.as_str()),
        Some(list_file.as_str()),
    ])?;

    // Load the name list and matrix before opening the writer so input-loading
    // failures do not truncate an existing outfile.
    let wanted_names = crate::libs::io::read_names::<Vec<String>>(list_file)?;
    let matrix = crate::libs::matrix::read_named_matrix(args, infile)?;

    let outfile = crate::libs::args::get_outfile(args);
    let mut writer = crate::libs::io::writer(outfile)?;

    let missing =
        necom::pairmat::write_subset(&matrix, &wanted_names, Some(6), &mut writer)?;
    for name in &missing {
        log::warn!("Name not found in matrix: {}", name);
    }

    writer.flush()?;
    Ok(())
}

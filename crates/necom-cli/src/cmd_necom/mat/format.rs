use anyhow::Context;
use clap::{ArgMatches, Command};
use std::io::Write;
/// Build the clap subcommand for format.
pub fn make_subcommand() -> Command {
    Command::new("format")
        .about("Converts between different PHYLIP matrix formats")
        .after_help(include_str!("../../../help/mat/format.md"))
        .arg(crate::libs::args::infile_arg_required_with_help(
            "Input matrix: PHYLIP (default) or pairwise TSV with --input-format pair",
        ))
        .arg(crate::libs::args::mat_format_arg())
        .arg(crate::libs::args::matrix_input_format_arg())
        .arg(crate::libs::args::same_arg("0.0"))
        .arg(crate::libs::args::missing_arg("1.0"))
        .arg(crate::libs::args::outfile_arg())
}
/// Execute the format command.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    let infile = args
        .get_one::<String>("infile")
        .context("missing required argument: infile")?;
    let opt_mode = args
        .get_one::<String>("mat_format")
        .context("missing required argument: mat_format")?;

    // Load the matrix before opening the writer so input-loading failures do
    // not truncate an existing outfile.
    let matrix = crate::libs::matrix::read_named_matrix(args, infile)?;
    let fmt = opt_mode.parse::<necom::pairmat::MatrixFormat>()?;
    // Validate strict name truncation before opening the writer so a name
    // collision cannot truncate an existing outfile.
    if fmt == necom::pairmat::MatrixFormat::Strict {
        necom::pairmat::check_strict_names(&matrix)?;
    }

    let outfile = crate::libs::args::get_outfile(args);
    let mut writer = crate::libs::io::writer(outfile)?;

    necom::pairmat::write_phylip_matrix(&matrix, fmt, None, &mut writer)?;

    writer.flush()?;
    Ok(())
}

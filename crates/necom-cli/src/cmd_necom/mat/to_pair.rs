use anyhow::Context;
use clap::{ArgMatches, Command};
use std::io::Write;

/// Build the clap subcommand for to-pair.
pub fn make_subcommand() -> Command {
    Command::new("to-pair")
        .about("Converts a PHYLIP distance matrix to pairwise distances")
        .after_help(include_str!("../../../help/mat/to-pair.md"))
        .arg(crate::libs::args::infile_arg_required_with_help(
            "Input file containing a PHYLIP distance matrix",
        ))
        .arg(crate::libs::args::outfile_arg())
}

/// Execute the to-pair command.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    let infile = args
        .get_one::<String>("infile")
        .context("missing required argument: infile")?;

    // Load the matrix before opening the writer so input-loading failures do
    // not truncate an existing outfile.
    let matrix = necom::pairmat::NamedMatrix::from_relaxed_phylip_reader(
        crate::libs::io::reader(infile)?,
    )?;

    let outfile = crate::libs::args::get_outfile(args);
    let mut writer = crate::libs::io::writer(outfile)?;

    // `NA` keeps the TSV parseable by downstream tools (the same token
    // `mat compare` uses). It is not readable by `necom` itself: reading the
    // file back turns those cells into the `missing` default, which is why the
    // library also offers `NonFiniteToken::Error`.
    necom::pairmat::write_pair_scores(
        &matrix,
        necom::pairmat::NonFiniteToken::Na,
        &mut writer,
    )?;

    writer.flush()?;
    Ok(())
}

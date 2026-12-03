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
    let names = matrix.get_names();

    let outfile = crate::libs::args::get_outfile(args);
    let mut writer = crate::libs::io::writer(outfile)
        .with_context(|| format!("Failed to open writer for {}", outfile))?;

    // Output pairwise distances (lower triangle including diagonal).
    // Non-finite values (NaN/Inf) are emitted as "NA" to keep the TSV
    // parseable by downstream tools, matching `mat compare`'s convention.
    for i in 0..matrix.size() {
        for j in 0..=i {
            match matrix.get(i, j) {
                Some(distance) if distance.is_finite() => {
                    writeln!(writer, "{}\t{}\t{}", names[j], names[i], distance)?;
                }
                _ => writeln!(writer, "{}\t{}\tNA", names[j], names[i])?,
            }
        }
    }

    writer.flush()?;
    Ok(())
}

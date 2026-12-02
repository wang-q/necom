use anyhow::Context;
use clap::{ArgMatches, Command};

/// Build the clap subcommand for to-phylip.
pub fn make_subcommand() -> Command {
    Command::new("to-phylip")
        .about("Converts pairwise distances to a phylip distance matrix")
        .after_help(include_str!("../../../help/mat/to-phylip.md"))
        .arg(crate::libs::args::infile_arg_required_with_help(
            "Input file containing pairwise distances",
        ))
        .arg(crate::libs::args::same_arg("0.0"))
        .arg(crate::libs::args::missing_arg("1.0"))
        .arg(crate::libs::args::outfile_arg())
}

/// Execute the to-phylip command.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    let infile = args
        .get_one::<String>("infile")
        .context("missing required argument: infile")?;
    let opt_same = *args
        .get_one::<f32>("same")
        .context("missing required argument: same")?;
    let opt_missing = *args
        .get_one::<f32>("missing")
        .context("missing required argument: missing")?;

    // Load matrix from pairwise distances before opening the writer so
    // input-loading failures do not truncate an existing outfile.
    let matrix = necom::pairmat::NamedMatrix::from_pair_scores_reader(
        crate::libs::io::reader(infile)?,
        opt_same,
        opt_missing,
    )?;

    let outfile = crate::libs::args::get_outfile(args);
    let mut writer = crate::libs::io::writer(outfile)
        .with_context(|| format!("Failed to open writer for {}", outfile))?;

    necom::pairmat::write_phylip_matrix(
        &matrix,
        necom::pairmat::MatrixFormat::Full,
        None,
        &mut writer,
    )?;

    writer.flush()?;
    Ok(())
}

use anyhow::Context;
use clap::{
    builder::PossibleValue, parser::ValueSource, value_parser, Arg, ArgAction,
    ArgMatches, Command,
};
/// Build the clap subcommand for transform.
pub fn make_subcommand() -> Command {
    Command::new("transform")
        .about("Applies mathematical transformations to a matrix")
        .after_help(include_str!("../../../help/mat/transform.md"))
        .arg(crate::libs::args::infile_arg_required_with_help(
            "Input PHYLIP matrix or pairwise TSV file",
        ))
        .arg(
            Arg::new("op")
                .long("op")
                .default_value("linear")
                .value_parser(
                    necom::pairmat::TransformMethod::ALL
                        .iter()
                        .map(|m| PossibleValue::new(m.name()))
                        .collect::<Vec<_>>(),
                )
                .help("Transformation operation"),
        )
        .arg(
            Arg::new("max_val")
                .long("max-val")
                .default_value("1.0")
                .value_parser(value_parser!(f32))
                .help("Maximum value for inv-linear"),
        )
        .arg(
            Arg::new("scale")
                .long("scale")
                .default_value("1.0")
                .value_parser(value_parser!(f32))
                .help("Scale factor for linear"),
        )
        .arg(
            Arg::new("offset")
                .long("offset")
                .default_value("0.0")
                .value_parser(value_parser!(f32))
                .help("Offset value for linear"),
        )
        .arg(
            Arg::new("normalize")
                .long("normalize")
                .action(ArgAction::SetTrue)
                .help("Normalize based on diagonal values"),
        )
        .arg(crate::libs::args::matrix_input_format_arg())
        .arg(crate::libs::args::same_arg("0.0"))
        .arg(crate::libs::args::missing_arg("1.0"))
        .arg(crate::libs::args::outfile_arg())
}
/// Execute the transform command.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    let infile = args
        .get_one::<String>("infile")
        .context("missing required argument: infile")?;
    let op = args
        .get_one::<String>("op")
        .context("missing required argument: op")?
        .parse::<necom::pairmat::TransformMethod>()?;
    let max_val = *args
        .get_one::<f32>("max_val")
        .context("missing required argument: max_val")?;
    let scale = *args
        .get_one::<f32>("scale")
        .context("missing required argument: scale")?;
    let offset = *args
        .get_one::<f32>("offset")
        .context("missing required argument: offset")?;
    let normalize = args.get_flag("normalize");
    let format = args
        .get_one::<String>("mat_input_format")
        .context("missing required argument: mat_input_format")?
        .as_str();
    let opt_same = *args
        .get_one::<f32>("same")
        .context("missing required argument: same")?;
    let opt_missing = *args
        .get_one::<f32>("missing")
        .context("missing required argument: missing")?;

    // Warn when --max-val / --scale / --offset are explicitly provided but the
    // selected --op does not use them, mirroring the --same / --missing warning
    // behavior so the silent ignore does not surprise the user.
    let max_val_cli = args
        .value_source("max_val")
        .map(|s| s == ValueSource::CommandLine)
        .unwrap_or(false);
    let scale_cli = args
        .value_source("scale")
        .map(|s| s == ValueSource::CommandLine)
        .unwrap_or(false);
    let offset_cli = args
        .value_source("offset")
        .map(|s| s == ValueSource::CommandLine)
        .unwrap_or(false);
    if max_val_cli && !op.uses_max_val() {
        log::warn!(
            "--max-val is ignored with --op {} (only used by --op inv-linear)",
            op
        );
    }
    if scale_cli && !op.uses_affine() {
        log::warn!(
            "--scale is ignored with --op {} (only used by --op linear)",
            op
        );
    }
    if offset_cli && !op.uses_affine() {
        log::warn!(
            "--offset is ignored with --op {} (only used by --op linear)",
            op
        );
    }

    // Load and Transform the matrix before opening the writer so input-loading
    // (and transform) failures do not truncate an existing outfile.
    let matrix = if format == "pair" {
        necom::pairmat::NamedMatrix::from_pair_scores_reader(
            crate::libs::io::reader(infile)?,
            opt_same,
            opt_missing,
        )?
    } else {
        // --same / --missing only apply to pairwise input; warn if the user
        // explicitly provided them with PHYLIP input so the silent ignore
        // does not surprise them.
        let same_cli = args
            .value_source("same")
            .map(|s| s == ValueSource::CommandLine)
            .unwrap_or(false);
        let missing_cli = args
            .value_source("missing")
            .map(|s| s == ValueSource::CommandLine)
            .unwrap_or(false);
        if same_cli {
            log::warn!(
                "--same is ignored with --input-format phylip (diagonals are read from the input)"
            );
        }
        if missing_cli {
            log::warn!(
                "--missing is ignored with --input-format phylip (all pairs are read from the input)"
            );
        }
        necom::pairmat::NamedMatrix::from_relaxed_phylip_reader(
            crate::libs::io::reader(infile)?,
        )?
    };

    let spec = necom::pairmat::TransformSpec::new(op)
        .with_max_val(max_val)
        .with_scale(scale)
        .with_offset(offset)
        .with_normalize(normalize);
    let matrix = necom::pairmat::transform_matrix(&matrix, spec)?;

    let outfile = crate::libs::args::get_outfile(args);
    let mut writer = crate::libs::io::writer(outfile)
        .with_context(|| format!("Failed to open writer for {}", outfile))?;

    necom::pairmat::write_phylip_matrix(
        &matrix,
        necom::pairmat::MatrixFormat::Full,
        Some(6),
        &mut writer,
    )?;

    writer.flush()?;
    Ok(())
}

use clap::{ArgMatches, Command};
use necom::phylo::tree::AnnotationMode;
use std::io::Write;

/// Build the clap subcommand for replace.
pub fn make_subcommand() -> Command {
    Command::new("replace")
        .about("Replaces node names or comments in a Newick file")
        .after_help(include_str!("../../../help/nwk/replace.md"))
        .arg(crate::libs::args::infile_arg_required())
        .arg(crate::libs::args::replace_tsv_arg())
        .arg(crate::libs::args::no_internal_arg())
        .arg(crate::libs::args::no_leaf_arg())
        .arg(crate::libs::args::method_arg(
            "label",
            &["label", "taxid", "species", "asis"],
            "Where the replacement is placed: label, taxid, species, or asis (see Notes)",
        ))
        .arg(crate::libs::args::outfile_arg())
}

/// Execute the replace command.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    let infile = args
        .get_one::<String>("infile")
        .ok_or_else(|| anyhow::anyhow!("missing required argument: infile"))?;
    crate::libs::io::ensure_single_stdin(&[
        Some(infile.as_str()),
        args.get_one::<String>("replace_tsv").map(String::as_str),
    ])?;
    let method = args
        .get_one::<String>("method")
        .ok_or_else(|| anyhow::anyhow!("missing required argument: method"))?;
    let annotation_mode = match method.as_str() {
        "label" => AnnotationMode::Label,
        "taxid" => AnnotationMode::TaxId,
        "species" => AnnotationMode::Species,
        "asis" => AnnotationMode::AsIs,
        other => anyhow::bail!("unknown property method: {}", other),
    };

    let skip_internal = args.get_flag("no_internal");
    let skip_leaf = args.get_flag("no_leaf");

    let rfile = args
        .get_one::<String>("replace_tsv")
        .ok_or_else(|| anyhow::anyhow!("missing required argument: replace_tsv"))?;
    let replace_map = crate::libs::io::read_replace_tsv(rfile)?;

    let mut trees = crate::libs::io::read_trees(infile)?;

    let outfile = crate::libs::args::get_outfile(args);
    let mut writer = crate::libs::io::writer(outfile)?;

    for tree in &mut trees {
        tree.replace_annotations(
            annotation_mode,
            &replace_map,
            skip_internal,
            skip_leaf,
        )?;

        let out_string = tree.to_newick();
        writer.write_fmt(format_args!("{}\n", out_string))?;
    }

    writer.flush()?;
    Ok(())
}

use anyhow::Context;
use clap::{ArgMatches, Command};
use necom::libs::phylo::tree::io::to_forest;
use necom::libs::phylo::tree::Tree;
use std::io::Write;

/// Build the clap subcommand for to-forest.
pub fn make_subcommand() -> Command {
    Command::new("to-forest")
        .about("Converts Newick trees to raw LaTeX Forest code")
        .after_help(include_str!("../../../../../docs/help/nwk/to-forest.md"))
        .arg(crate::cmd_necom::args::infile_arg_required())
        .arg(crate::cmd_necom::args::bl_arg())
        .arg(crate::cmd_necom::args::outfile_arg())
}

/// Execute the to-forest command.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    let is_bl = args.get_flag("bl");

    let infile = args
        .get_one::<String>("infile")
        .ok_or_else(|| anyhow::anyhow!("missing required argument: infile"))?;

    let trees = Tree::from_file(infile)?;
    if trees.len() > 1 {
        log::warn!(
            "file contains {} trees, only the first will be processed",
            trees.len()
        );
    }
    let tree = trees
        .into_iter()
        .next()
        .ok_or_else(|| anyhow::anyhow!("no trees found in {}", infile))?;

    let height = super::common::display_height(&tree, is_bl);

    let out_string = to_forest(&tree, height)
        .map_err(|e| anyhow::anyhow!("to_forest failed: {}", e))?;

    let outfile = crate::cmd_necom::args::get_outfile(args);
    let mut writer = necom::writer(outfile)
        .with_context(|| format!("Failed to open writer for {}", outfile))?;

    writer.write_fmt(format_args!("{}\n", out_string))?;

    writer.flush()?;
    Ok(())
}

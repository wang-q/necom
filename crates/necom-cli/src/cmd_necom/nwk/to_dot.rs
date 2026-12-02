use anyhow::Context;
use clap::{ArgMatches, Command};
use necom::phylo::tree::Tree;
use std::io::Write;

/// Build the clap subcommand for to-dot.
pub fn make_subcommand() -> Command {
    Command::new("to-dot")
        .about("Converts Newick trees to Graphviz DOT format")
        .after_help(include_str!("../../../help/nwk/to-dot.md"))
        .arg(crate::libs::args::infile_arg_required())
        .arg(crate::libs::args::outfile_arg())
}

/// Execute the to-dot command.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    let infile = args
        .get_one::<String>("infile")
        .ok_or_else(|| anyhow::anyhow!("missing required argument: infile"))?;
    let trees = Tree::from_reader(crate::libs::io::reader(infile)?)?;

    let outfile = crate::libs::args::get_outfile(args);
    let mut writer = crate::libs::io::writer(outfile)
        .with_context(|| format!("Failed to open writer for {}", outfile))?;

    for tree in trees {
        let out_string = tree.to_dot();
        writer.write_fmt(format_args!("{}\n", out_string))?;
    }

    writer.flush()?;
    Ok(())
}

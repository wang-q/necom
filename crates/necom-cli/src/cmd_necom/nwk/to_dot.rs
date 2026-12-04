use clap::{ArgMatches, Command};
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
    // One DOT file holds one graph, so a second tree would be written as a
    // second `digraph` in the same stream — invalid DOT that Graphviz either
    // rejects or silently truncates. `to-svg` / `to-tex` take the first tree
    // and warn; do the same instead of emitting a file no renderer can use.
    let tree = crate::libs::io::read_first_tree(infile)?;

    let outfile = crate::libs::args::get_outfile(args);
    let mut writer = crate::libs::io::writer(outfile)?;

    writer.write_fmt(format_args!("{}\n", tree.to_dot()))?;

    writer.flush()?;
    Ok(())
}

use anyhow::Context;
use clap::{Arg, ArgAction, ArgMatches, Command};
use necom::phylo::tree::Tree;
use std::io::Write;

/// Build the clap subcommand for topo.
pub fn make_subcommand() -> Command {
    Command::new("topo")
        .about("Manipulates tree topology and attributes")
        .after_help(include_str!("../../../help/nwk/topo.md"))
        .arg(crate::libs::args::infile_arg_required())
        .arg(crate::libs::args::bl_arg())
        .arg(
            Arg::new("comment")
                .long("comment")
                .short('c')
                .action(ArgAction::SetTrue)
                .help("Keep comments"),
        )
        .arg(crate::libs::args::internal_arg())
        .arg(crate::libs::args::leaf_arg())
        .arg(crate::libs::args::outfile_arg())
}

/// Execute the topo command.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    // Every `StripTopology` field is a `keep_*` flag, while the CLI flags are
    // phrased as "skip", so `--internal` / `--leaf` invert here — once, in one
    // place, instead of at the call site of a four-boolean function.
    let mut opts = necom::phylo::tree::StripTopology::default();
    opts.keep_length = args.get_flag("bl");
    opts.keep_comment = args.get_flag("comment");
    opts.keep_internal_labels = !args.get_flag("internal");
    opts.keep_leaf_labels = !args.get_flag("leaf");

    let infile = args
        .get_one::<String>("infile")
        .ok_or_else(|| anyhow::anyhow!("missing required argument: infile"))?;
    let trees = Tree::from_reader(crate::libs::io::reader(infile)?)?;

    let outfile = crate::libs::args::get_outfile(args);
    let mut writer = crate::libs::io::writer(outfile)
        .with_context(|| format!("Failed to open writer for {}", outfile))?;

    for mut tree in trees {
        tree.strip_topology(opts);

        let out_string = tree.to_newick();
        writer.write_fmt(format_args!("{}\n", out_string))?;
    }

    writer.flush()?;
    Ok(())
}

use anyhow::Result;
use clap::{ArgMatches, Command};
use necom::cut;
use std::io::{BufWriter, Write};

use crate::cmd_necom::cut::{
    ensure_distinct_outputs, init_stats_writer, load_tree, DispatchBuilder,
};
use crate::libs::args;

/// Build the `cut scan-dynamic` subcommand.
pub fn make_subcommand() -> Command {
    Command::new("scan-dynamic")
        .about("Scans dynamic tree cut min cluster sizes")
        .after_help(include_str!("../../../help/cut/scan-dynamic.md"))
        .arg(args::infile_arg_required_with_help("Input Newick file"))
        .arg(args::range_arg().required(true))
        .arg(args::deep_split_arg())
        .arg(args::max_tree_height_arg())
        .arg(args::outfile_arg())
        .arg(args::stats_out_arg())
        .arg(args::support_arg())
}

/// Execute the `cut scan-dynamic` subcommand.
pub fn execute(args: &ArgMatches) -> Result<()> {
    let tree = load_tree(args)?;
    let outfile = args::get_outfile(args);
    ensure_distinct_outputs(
        outfile,
        args.get_one::<String>("stats_out").map(String::as_str),
    )?;

    let range_str = args.get_one::<String>("range").unwrap();
    let range = args::parse_scan_range_usize(range_str)?;
    if range.start() == 0 {
        anyhow::bail!("--range start must be at least 1 for dynamic-tree min cluster size scanning");
    }

    let deep_split = args.get_flag("deep_split");
    let max_tree_height = args.get_one::<f64>("max_tree_height").copied();

    // Validate the options that stay constant across the scan before opening any
    // writer. `build` runs the library's `DynamicTreeOptions::validate`, so an
    // invalid `--max-tree-height` fails here instead of after the first step has
    // already truncated an existing `--stats-out` file.
    DispatchBuilder::dynamic(range.start())
        .deep_split(deep_split)
        .max_tree_height(max_tree_height)
        .build()?;

    let mut writer = BufWriter::new(crate::libs::io::writer(outfile)?);
    let mut stats_writer = init_stats_writer(args)?;

    cut::scan::run_count_scan(
        &tree,
        &mut writer,
        &mut stats_writer,
        "dynamic-tree",
        &range,
        |min_size| {
            DispatchBuilder::dynamic(min_size)
                .deep_split(deep_split)
                .max_tree_height(max_tree_height)
                .build()
                .map_err(crate::libs::err::to_necom)
        },
    )?;
    writer.flush()?;

    Ok(())
}

use anyhow::Result;
use clap::{ArgGroup, ArgMatches, Command};
use necom::cut;
use std::io::{BufWriter, Write};

use crate::cmd_necom::cut::{
    ensure_distinct_outputs, init_stats_writer, load_tree, METHOD_FLAGS,
};
use crate::libs::args::{self, parse_scan_range, parse_scan_range_usize};

/// Build the `cut scan-simple` subcommand.
pub fn make_subcommand() -> Command {
    let mut cmd = Command::new("scan-simple")
        .about("Scans static threshold cut parameters")
        .after_help(include_str!("../../../help/cut/scan-simple.md"))
        .arg(args::infile_arg_required_with_help("Input Newick file"))
        .arg(args::cut_scan_flag_arg(
            "k",
            "k",
            None,
            "Sweep over cluster count K",
        ));

    for method in METHOD_FLAGS {
        cmd = cmd.arg(args::cut_scan_flag_arg(
            method.key,
            method.flag,
            method.alias,
            method.scan_help,
        ));
    }

    cmd = cmd
        .arg(args::range_arg().required(true))
        .arg(args::deep_arg())
        .arg(args::outfile_arg())
        .arg(args::stats_out_arg())
        .arg(args::support_arg());

    cmd = cmd.group(
        ArgGroup::new("method")
            .args(["k"])
            .args(METHOD_FLAGS.iter().map(|m| m.key))
            .required(true),
    );
    cmd
}

/// Execute the `cut scan-simple` subcommand.
pub fn execute(args: &ArgMatches) -> Result<()> {
    let tree = load_tree(args)?;
    let outfile = args::get_outfile(args);
    ensure_distinct_outputs(
        outfile,
        args.get_one::<String>("stats_out").map(String::as_str),
    )?;

    let name = detect_method(args)?;
    let range_str = args.get_one::<String>("range").unwrap();

    let deep = *args.get_one::<usize>("deep").unwrap();

    // `-k` is an integer sweep: keep it in `CountRange` all the way to
    // `run_count_scan` instead of round-tripping through `ScanRange`.
    if name == "k" {
        let range = parse_scan_range_usize(range_str)?;
        if range.start() < 1 {
            anyhow::bail!("--range start must be at least 1 for cluster count scanning");
        }

        // All method bounds are monotone in the scan value, so checking start
        // and end covers every intermediate step; an invalid range must not
        // truncate an existing `--stats-out` file.
        for bound in [range.start(), range.end()] {
            cut::validate_method(&tree, &cut::Method::K(bound))?;
        }

        let mut writer = BufWriter::new(crate::libs::io::writer(outfile)?);
        let mut stats_writer = init_stats_writer(args)?;
        cut::scan::run_count_scan(
            &tree,
            &mut writer,
            &mut stats_writer,
            name,
            &range,
            // Build `Method::K` from the `usize` itself. Going through
            // `resolve_method` would convert back to `f64`, where a `k` above
            // 2^53 rounds to a neighbour and the cut would no longer match the
            // integer the row is labelled with.
            |val| Ok(cut::CutSpec::Standard(cut::Method::K(val))),
        )?;
        writer.flush()?;
        return Ok(());
    }

    let range = parse_scan_range(range_str)?;
    let (start, end) = (range.start(), range.end());

    // Validate both ends of the range before opening the stats writer. All
    // method bounds are monotone in the scan value, so checking start and end
    // covers every intermediate step and an invalid range cannot truncate an
    // existing `--stats-out` file. `cut::validate_method` checks the
    // library-owned bounds (e.g. `leaf_dist_*`) without running a throwaway cut.
    for bound in [start, end] {
        cut::validate_method(&tree, &super::resolve_method(name, bound, deep)?)?;
    }

    let params = cut::scan::ScanParams::new(start, end, range.step(), name);
    let mut writer = BufWriter::new(crate::libs::io::writer(outfile)?);
    let mut stats_writer = init_stats_writer(args)?;

    cut::scan::run_scan(&tree, &mut writer, &mut stats_writer, &params, |val| {
        super::resolve_method(name, val, deep)
            .map(cut::CutSpec::Standard)
            .map_err(crate::libs::err::to_necom)
    })?;
    writer.flush()?;

    Ok(())
}

/// Detect which static cut method flag was requested and return its normalized name.
fn detect_method(args: &ArgMatches) -> Result<&'static str> {
    if args.get_flag("k") {
        return Ok("k");
    }
    for method in METHOD_FLAGS {
        if args.get_flag(method.key) {
            return Ok(method.key);
        }
    }
    anyhow::bail!("no cut method specified")
}

use anyhow::Result;
use clap::{ArgGroup, ArgMatches, Command};
use necom::cut;

use crate::cmd_necom::cut::{init_stats_writer, load_tree};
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
        ))
        .arg(args::cut_scan_flag_arg(
            "height",
            "height",
            None,
            "Sweep over height threshold",
        ))
        .arg(args::cut_scan_flag_arg(
            "root_dist",
            "root-dist",
            None,
            "Sweep over root-distance threshold",
        ))
        .arg(args::cut_scan_flag_arg(
            "max_clade",
            "max-clade",
            None,
            "Sweep over max pairwise distance threshold",
        ))
        .arg(args::cut_scan_flag_arg(
            "avg_clade",
            "avg-clade",
            None,
            "Sweep over average pairwise distance threshold",
        ))
        .arg(args::cut_scan_flag_arg(
            "med_clade",
            "med-clade",
            None,
            "Sweep over median pairwise distance threshold",
        ))
        .arg(args::cut_scan_flag_arg(
            "sum_branch",
            "sum-branch",
            None,
            "Sweep over sum-of-branch-length threshold",
        ))
        .arg(args::cut_scan_flag_arg(
            "leaf_dist_max",
            "leaf-dist-max",
            None,
            "Sweep over max leaf-distance threshold",
        ))
        .arg(args::cut_scan_flag_arg(
            "leaf_dist_min",
            "leaf-dist-min",
            None,
            "Sweep over min leaf-distance threshold",
        ))
        .arg(args::cut_scan_flag_arg(
            "leaf_dist_avg",
            "leaf-dist-avg",
            None,
            "Sweep over average leaf-distance threshold",
        ))
        .arg(args::cut_scan_flag_arg(
            "max_edge",
            "max-edge",
            Some("single-linkage"),
            "Sweep over max edge-length threshold",
        ))
        .arg(args::cut_scan_flag_arg(
            "inconsistent",
            "inconsistent",
            None,
            "Sweep over inconsistency coefficient threshold",
        ))
        .arg(args::range_arg().required(true))
        .arg(args::deep_arg())
        .arg(args::stats_out_arg())
        .arg(args::support_arg());

    cmd = cmd.group(
        ArgGroup::new("method")
            .args([
                "k",
                "height",
                "root_dist",
                "max_clade",
                "avg_clade",
                "med_clade",
                "sum_branch",
                "leaf_dist_max",
                "leaf_dist_min",
                "leaf_dist_avg",
                "max_edge",
                "inconsistent",
            ])
            .required(true),
    );
    cmd
}

/// Execute the `cut scan-simple` subcommand.
pub fn execute(args: &ArgMatches) -> Result<()> {
    let tree = load_tree(args)?;

    let name = detect_method(args)?;
    let range_str = args.get_one::<String>("range").unwrap();

    let (start, end, step) = if name == "k" {
        let (s, e, st) = parse_scan_range_usize(range_str)?;
        if s < 1 {
            anyhow::bail!("--range start must be at least 1 for cluster count scanning");
        }
        (s as f64, e as f64, st as f64)
    } else {
        parse_scan_range(range_str)?
    };

    let deep = *args.get_one::<usize>("deep").unwrap();

    // Validate both ends of the range before opening any writer. All method
    // bounds are monotone in the scan value, so checking start and end covers
    // every intermediate step and an invalid range cannot truncate an existing
    // `--stats-out` file.
    super::resolve_method(name, start, deep, &tree)?;
    super::resolve_method(name, end, deep, &tree)?;

    let params = cut::scan::ScanParams {
        start,
        end,
        step,
        label: name,
    };

    let mut writer = crate::libs::io::writer("stdout")?;
    let mut stats_writer = init_stats_writer(args)?;

    cut::scan::run_scan(&tree, &mut writer, &mut stats_writer, &params, |val| {
        let method = super::resolve_method(name, val, deep, &tree)?;
        Ok(cut::CutSpec::Standard(method))
    })
}

/// Detect which static cut method flag was requested and return its normalized name.
fn detect_method(args: &ArgMatches) -> Result<&'static str> {
    for &name in cut::METHOD_NAMES {
        if args.get_flag(name) {
            return Ok(name);
        }
    }
    anyhow::bail!("no cut method specified")
}

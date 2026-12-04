//! Shared clap argument builders for subcommands.

use clap::{builder, Arg, ArgAction, ArgMatches};
use necom::eval::PartitionFormat;
use necom::scan::{CountRange, ScanRange};

/// Standard `-o/--outfile` argument defaulting to stdout.
pub fn outfile_arg() -> Arg {
    Arg::new("outfile")
        .long("outfile")
        .short('o')
        .num_args(1)
        .default_value("stdout")
        .help("Output filename. [stdout] or [-] for screen")
}

/// Required positional `infile` argument (caller must provide, may pass "stdin").
pub fn infile_arg_required() -> Arg {
    infile_arg_required_with_help("Input filename. [stdin] or [-] for standard input")
}

/// Required positional `infile` argument with a custom help text.
/// Index is auto-assigned by clap — do not add `.index(N)` to other positionals
/// unless this is the only positional or all positionals use explicit indices.
pub fn infile_arg_required_with_help(help: &'static str) -> Arg {
    Arg::new("infile").required(true).num_args(1).help(help)
}

/// `-i/--invert` flag with a custom help text.
pub fn invert_arg_with_help(help: &'static str) -> Arg {
    Arg::new("invert")
        .long("invert")
        .short('i')
        .action(ArgAction::SetTrue)
        .help(help)
}

/// `--seed` argument (u64) with an optional default, short flag, and help text.
pub fn seed_arg(
    default: Option<&'static str>,
    short: Option<char>,
    help: &'static str,
) -> Arg {
    let arg = Arg::new("seed")
        .long("seed")
        .num_args(1)
        .value_parser(clap::value_parser!(u64))
        .help(help);
    let arg = match default {
        Some(d) => arg.default_value(d),
        None => arg,
    };
    match short {
        Some(c) => arg.short(c),
        None => arg,
    }
}

/// Extract the `outfile` value from `args` as `&str`.
pub fn get_outfile(args: &ArgMatches) -> &str {
    args.get_one::<String>("outfile")
        .map(|s| s.as_str())
        .unwrap_or("stdout")
}

// ============================================================================
// nwk subcommand builders
// ============================================================================

/// Positional `target` tree file argument (required, index 1).
pub fn target_tree_arg(help: &'static str) -> Arg {
    Arg::new("target")
        .required(true)
        .index(1)
        .num_args(1)
        .help(help)
}

/// Standard `--node` (`-n`) selector for nwk subcommands.
pub fn node_arg() -> Arg {
    Arg::new("node")
        .long("node")
        .short('n')
        .num_args(1)
        .action(ArgAction::Append)
        .help("Select nodes by exact name")
}

/// Standard `--name-list` (`-l`) selector for nwk subcommands.
pub fn name_list_arg() -> Arg {
    Arg::new("name_list")
        .long("name-list")
        .short('l')
        .num_args(1)
        .help("Select nodes from a name-list file")
}

/// Standard `--regex` (`-x`) selector for nwk subcommands.
pub fn regex_arg() -> Arg {
    Arg::new("regex")
        .long("regex")
        .short('x')
        .num_args(1)
        .action(ArgAction::Append)
        .help("Select nodes by regular expression (case insensitive)")
}

/// Standard `--descendants` (`-D`) flag for nwk subcommands.
pub fn descendants_arg() -> Arg {
    Arg::new("descendants")
        .long("descendants")
        .short('D')
        .action(ArgAction::SetTrue)
        .help("Include all descendants of selected internal nodes")
}

/// Standard `--no-internal` (`-I`) exclusion flag for nwk subcommands.
///
/// Each command defines what "excluding" means: dropped from a selection
/// (`label`, `distance`), from replacement (`replace`), or from the output
/// (`topo`). The negation is in the name, not only in the help text: `-I`
/// alone reads as "internal", which is the opposite of what the flag does.
/// The letter comes from `internal` (the word that carries the meaning), not
/// from `no`.
pub fn no_internal_arg() -> Arg {
    Arg::new("no_internal")
        .long("no-internal")
        .short('I')
        .action(ArgAction::SetTrue)
        .help("Exclude internal nodes (or their labels)")
}

/// Standard `--no-leaf` (`-L`) exclusion flag for nwk subcommands.
///
/// See [`no_internal_arg`] for the per-command meaning of "exclude".
pub fn no_leaf_arg() -> Arg {
    Arg::new("no_leaf")
        .long("no-leaf")
        .short('L')
        .action(ArgAction::SetTrue)
        .help("Exclude leaf nodes (or their labels)")
}

/// `-M/--monophyly` flag with a custom help text.
pub fn monophyly_arg(help: &'static str) -> Arg {
    Arg::new("monophyly")
        .long("monophyly")
        .short('M')
        .action(ArgAction::SetTrue)
        .help(help)
}

/// Standard `-b/--bl` flag for nwk subcommands (keep branch lengths in output).
pub fn bl_arg() -> Arg {
    Arg::new("bl")
        .long("bl")
        .short('b')
        .action(ArgAction::SetTrue)
        .help("Keep branch lengths")
}

/// Standard `--lca` argument for nwk subcommands (lowest common ancestor).
///
/// Long-only: `-l` means [`name_list_arg`] everywhere, so a name list typed
/// where an LCA was meant fails on the flag instead of opening `A,B` as a path.
pub fn lca_arg() -> Arg {
    Arg::new("lca")
        .long("lca")
        .num_args(1)
        .action(ArgAction::Append)
        .help("Lowest common ancestor of two or more nodes")
}

// ============================================================================
// clust subcommand builders
// ============================================================================

/// `--matrix` argument for clust commands (distance matrix file).
pub fn matrix_arg() -> Arg {
    Arg::new("matrix")
        .long("matrix")
        .num_args(1)
        .help("Distance matrix file")
}

/// `--format` argument for flat partition output (`cluster` or `pair`).
///
/// Used by `clust` and `cut`; default `cluster`. Matrix output uses
/// [`mat_format_arg`] (`--matrix-format`), a different domain under a
/// different name.
pub fn output_format_arg() -> Arg {
    Arg::new("clust_format")
        .long("format")
        .action(ArgAction::Set)
        .value_parser(
            necom::clust::ClusterFormat::ALL
                .iter()
                .map(|f| builder::PossibleValue::new(f.name()))
                .collect::<Vec<_>>(),
        )
        .default_value("cluster")
        .help("Row layout of the flat result: cluster or pair")
}

/// Read `--format` as a [`ClusterFormat`](necom::clust::ClusterFormat).
pub fn cluster_format(args: &ArgMatches) -> anyhow::Result<necom::clust::ClusterFormat> {
    let raw = args
        .get_one::<String>("clust_format")
        .ok_or_else(|| anyhow::anyhow!("missing argument: clust_format"))?;
    Ok(raw.parse()?)
}

/// Standard `--same` argument. `default` varies by algorithm (mcl=1.0, dbscan/k-medoids=0.0).
pub fn same_arg(default: &'static str) -> Arg {
    Arg::new("same")
        .long("same")
        .num_args(1)
        .default_value(default)
        .value_parser(clap::value_parser!(f32))
        .help("Default score of identical element pairs")
}

/// Standard `--missing` argument. `default` varies by algorithm (mcl=0.0, dbscan/k-medoids=1.0).
pub fn missing_arg(default: &'static str) -> Arg {
    Arg::new("missing")
        .long("missing")
        .num_args(1)
        .default_value(default)
        .value_parser(clap::value_parser!(f32))
        .help("Default score of missing pairs")
}

/// `--max-iter` argument (maximum iterations, default 100).
pub fn max_iter_arg() -> Arg {
    Arg::new("max_iter")
        .long("max-iter")
        .num_args(1)
        .default_value("100")
        .value_parser(clap::value_parser!(usize))
        .help("Maximum number of iterations")
}

/// `--method` argument for hierarchical clustering (default: ward).
pub fn clust_method_arg() -> Arg {
    Arg::new("clust_method")
        .long("method")
        .short('m')
        .default_value("ward")
        .help("Clustering method (single, complete, average, weighted, centroid, median, ward)")
}

/// `--partition-format` argument for reading flat partition files
/// (`cluster`, `pair`, or `long`); default `pair`. Used by `eval partition`.
///
/// `--input-format` is reserved for distance matrices ([`matrix_input_format_arg`]).
/// The same word `pair` means a different layout in each, so the two readers do
/// not share a flag name.
pub fn partition_format_arg() -> Arg {
    Arg::new("partition_format")
        .long("partition-format")
        .value_parser(
            PartitionFormat::ALL
                .iter()
                .map(|f| builder::PossibleValue::new(f.name()))
                .collect::<Vec<_>>(),
        )
        .default_value("pair")
        .help(
            "Format of the partition file: pair (representative<TAB>member), \
             cluster (one cluster per line), or long (batch output of cut scan-*)",
        )
}

/// `--other-format` argument for the `--other` partition file (default: same as `--partition-format`).
///
/// In batch mode (`--partition-format long`), p1 is the Long multi-partition file
/// while `--other` is a single truth partition; this option lets the user
/// independently select `cluster` or `pair` for the truth file.
pub fn other_format_arg() -> Arg {
    Arg::new("other_format")
        .long("other-format")
        .value_parser(
            PartitionFormat::ALL
                .iter()
                // `--other` is a single truth partition, so `long` (a
                // multi-partition table) is not a valid choice here.
                .filter(|f| **f != PartitionFormat::Long)
                .map(|f| builder::PossibleValue::new(f.name()))
                .collect::<Vec<_>>(),
        )
        .help("Format for the `--other` file (default: same as --partition-format, or `cluster` in batch mode)")
}

/// `--eps` argument for DBSCAN (default: 0.05).
pub fn eps_arg() -> Arg {
    Arg::new("eps")
        .long("eps")
        .num_args(1)
        .default_value("0.05")
        .value_parser(clap::value_parser!(f32))
        .help("The maximum distance between two points for DBSCAN clustering")
}

/// `--min-points` argument for DBSCAN (default: 4).
pub fn min_points_arg() -> Arg {
    Arg::new("min_points")
        .long("min-points")
        .num_args(1)
        .default_value("4")
        .value_parser(clap::value_parser!(usize))
        .help("Minimum number of points to form a dense region in DBSCAN")
}

/// `--min-pct` argument: alternative way to specify `min_points` as a fraction
/// of the total number of samples.
pub fn min_pct_arg() -> Arg {
    Arg::new("min_pct")
        .long("min-pct")
        .num_args(1)
        .value_parser(clap::value_parser!(f64))
        .help("Minimum points as a fraction of total samples in (0, 1]. Alternative to --min-points")
}

/// `--inflation` argument for MCL (default: 2.0).
///
/// Long-only: `-I` is `--no-internal` (an exclusion filter) everywhere else,
/// and a clustering kernel parameter is not worth a letter shared with a
/// filter.
pub fn mcl_inflation_arg() -> Arg {
    Arg::new("inflation")
        .long("inflation")
        .short('I')
        .num_args(1)
        .default_value("2.0")
        .value_parser(clap::value_parser!(f64))
        .help("Inflation parameter. Controls the granularity of clusters. Higher values = tighter/more clusters.")
}

/// `--prune` argument for MCL (default: 1e-5).
pub fn mcl_prune_arg() -> Arg {
    Arg::new("prune")
        .long("prune")
        .num_args(1)
        .default_value("1e-5")
        .value_parser(clap::value_parser!(f64))
        .help(
            "Pruning threshold applied to matrix entries between iterations. \
             Similarities at or below 1e-5 are already dropped when the matrix is built, \
             so --prune 0 does not restore them.",
        )
}

/// `--runs` argument for randomized clustering (default: 10).
pub fn runs_arg() -> Arg {
    Arg::new("runs")
        .long("runs")
        .num_args(1)
        .default_value("10")
        .value_parser(clap::value_parser!(usize))
        .help("Number of random initializations")
}

/// `--rep` argument for tree-cut representative selection (default: root).
pub fn rep_arg() -> Arg {
    Arg::new("rep")
        .long("rep")
        .num_args(1)
        .value_parser([
            builder::PossibleValue::new("root"),
            builder::PossibleValue::new("first"),
            builder::PossibleValue::new("medoid"),
        ])
        .default_value("root")
        .help(
            "Representative of each tree-cut cluster: root (cluster root), \
             first (first leaf), or medoid",
        )
}

/// `--rep` argument for flat clustering representative selection (default: medoid).
pub fn flat_rep_arg() -> Arg {
    Arg::new("flat_rep")
        .long("rep")
        .num_args(1)
        .value_parser(
            necom::clust::FlatRepMode::ALL
                .iter()
                .map(|m| builder::PossibleValue::new(m.name()))
                .collect::<Vec<_>>(),
        )
        .default_value("medoid")
        .help(
            "Representative of each flat cluster: medoid (smallest average \
             distance to members) or first",
        )
}

/// `--range` argument for parameter sweep (format: start,end,step).
pub fn range_arg() -> Arg {
    Arg::new("range")
        .long("range")
        .num_args(1)
        .help("Scan range (format: start,end,step)")
}

/// `--stats-out` argument for scan summary output.
pub fn stats_out_arg() -> Arg {
    Arg::new("stats_out")
        .long("stats-out")
        .num_args(1)
        .help("Write a summary table to a separate file (scan output is always the long table)")
}

/// `--support` argument for branch support threshold.
///
/// The library masks low-support edges with a finite sentinel (`1e20`), not
/// infinity, and the filtering is not a uniform contract across methods; see
/// `cut::apply_support_filter`. The per-command help carries the caveats.
pub fn support_arg() -> Arg {
    Arg::new("support")
        .long("support")
        .num_args(1)
        .value_parser(clap::value_parser!(f64))
        .help(
            "Branch support threshold: edges with support below S have their length set to a \
             finite sentinel (1e20), not to infinity. Internal node names that cannot be parsed \
             as numbers count as support = 100.0. S must be a non-negative finite number; see \
             the command help for method-specific caveats.",
        )
}

/// `--min-size` argument for dynamic/hybrid cut (minimum cluster size).
pub fn min_size_arg() -> Arg {
    Arg::new("min_size")
        .long("min-size")
        .num_args(1)
        .value_parser(clap::value_parser!(usize))
        .help("Minimum cluster size")
}

/// `--deep` argument for inconsistent coefficient depth (default: 2).
pub fn deep_arg() -> Arg {
    Arg::new("deep")
        .long("deep")
        .num_args(1)
        .default_value("2")
        .value_parser(clap::value_parser!(usize))
        .help("Depth for inconsistent coefficient calculation")
}

/// `--max-pam-dist` argument for hybrid cut PAM reassignment.
pub fn max_pam_dist_arg() -> Arg {
    Arg::new("max_pam_dist")
        .long("max-pam-dist")
        .num_args(1)
        .value_parser(clap::value_parser!(f64))
        .help("Maximum distance to medoid for PAM reassignment")
}

/// `--no-pam-dendro` flag for hybrid cut.
pub fn no_pam_dendro_arg() -> Arg {
    Arg::new("no_pam_dendro")
        .long("no-pam-dendro")
        .action(ArgAction::SetTrue)
        .help("Disable dendrogram respect in PAM stage (allow assigning to clusters across high branches)")
}

/// `--deep-split` flag for dynamic tree cut.
pub fn deep_split_arg() -> Arg {
    Arg::new("deep_split")
        .long("deep-split")
        .action(ArgAction::SetTrue)
        .help("Enable deep split for dynamic tree cut (default: false)")
}

/// `--max-tree-height` argument for dynamic tree cut.
pub fn max_tree_height_arg() -> Arg {
    Arg::new("max_tree_height")
        .long("max-tree-height")
        .num_args(1)
        .value_parser(clap::value_parser!(f64))
        .help(
            "Maximum joining height for dynamic tree cut (default: 99% of tree height)",
        )
}

/// `--other` argument for external partition evaluation (visible alias: `--truth`).
pub fn other_partition_arg() -> Arg {
    Arg::new("other")
        .long("other")
        .visible_alias("truth")
        .num_args(1)
        .help("Other partition file (for external evaluation)")
}

/// `--tree` argument for internal evaluation using patristic distance.
pub fn tree_arg() -> Arg {
    Arg::new("tree").long("tree").num_args(1).help(
        "Tree file (for internal evaluation: Silhouette, Dunn, C-Index, Gamma, Tau)",
    )
}

/// `--coords` argument for internal evaluation using Davies-Bouldin.
pub fn coords_arg() -> Arg {
    Arg::new("coords")
        .long("coords")
        .num_args(1)
        .help("Coordinate matrix file (for internal evaluation: Davies-Bouldin, Calinski-Harabasz, PBM, Ball-Hall, Xie-Beni, Wemmert-Gancarski)")
}

/// `--no-singletons` flag for external evaluation.
pub fn no_singletons_arg() -> Arg {
    Arg::new("no_singletons")
        .long("no-singletons")
        .action(ArgAction::SetTrue)
        .help("Exclude true singletons (from Reference/Ground Truth) from evaluation")
}

// ============================================================================
// mat subcommand builders
// ============================================================================

/// `--method` argument for matrix comparison (default: pearson).
/// Accepts comma-separated methods (e.g. "pearson,cosine") or "all".
/// `help` lists the supported methods; validation is done by the caller.
pub fn mat_method_arg(help: String) -> Arg {
    Arg::new("mat_method")
        .long("method")
        .short('m')
        .action(ArgAction::Set)
        .default_value("pearson")
        .help(help)
}

/// `--matrix-format` argument for matrix output (default: full).
///
/// Named `--matrix-format`, not `--format`: `--format` everywhere else selects
/// the flat cluster layout (`cluster` / `pair`). Both describe a row layout, but
/// of different objects, and a value from the wrong domain only produces a
/// clap "invalid value" far from the cause.
pub fn mat_format_arg() -> Arg {
    Arg::new("mat_format")
        .long("matrix-format")
        .action(ArgAction::Set)
        .value_parser([
            builder::PossibleValue::new("full"),
            builder::PossibleValue::new("lower"),
            builder::PossibleValue::new("strict"),
        ])
        .default_value("full")
        .help("Matrix output format: full, lower, or strict")
}

/// `--input-format` argument for distance matrices (`phylip` or `pair`);
/// default `phylip`. Used by `mat transform`, `compare`, `format`, and `subset`.
pub fn matrix_input_format_arg() -> Arg {
    Arg::new("mat_input_format")
        .long("input-format")
        .default_value("phylip")
        .value_parser([
            builder::PossibleValue::new("phylip"),
            builder::PossibleValue::new("pair"),
        ])
        .help("Input matrix format: phylip, or pair (name1<TAB>name2<TAB>score)")
}

// ============================================================================
// Additional common builders
// ============================================================================

/// Positional `replace_tsv` argument (required) for replace commands.
pub fn replace_tsv_arg() -> Arg {
    Arg::new("replace_tsv")
        .required(true)
        .index(2)
        .num_args(1)
        .help("TSV file of original_name and replacement_name(s)")
}

/// `--method` argument with possible values, a default, and a custom help text.
///
/// One name for "which algorithm/comparison/placement to run" across the CLI;
/// `nwk distance`, `nwk replace`, `mat from-vector` and `mat transform` used to
/// spell it `--mode` / `--op`. Long-only: `nwk distance` was the only `-m`, and
/// the other `--method` options (`clust hier`, `mat compare`) never had one.
pub fn method_arg(
    default: &'static str,
    possible: &'static [&'static str],
    help: &'static str,
) -> Arg {
    let values: Vec<builder::PossibleValue> = possible
        .iter()
        .map(|v| builder::PossibleValue::new(*v))
        .collect();
    Arg::new("method")
        .long("method")
        .short('m')
        .num_args(1)
        .action(ArgAction::Set)
        .default_value(default)
        .value_parser(values)
        .help(help)
}

// ============================================================================
// mat subcommand additional builders
// ============================================================================

/// Positional `name_list` file argument (used by `mat subset`).
pub fn mat_name_list_arg(required: bool) -> Arg {
    Arg::new("name_list")
        .required(required)
        .index(2)
        .num_args(1)
        .help(if required {
            "File containing one sequence name per line"
        } else {
            "File containing one sequence name per line (optional)"
        })
}

// ============================================================================
// clust subcommand additional builders
// ============================================================================

/// `-k/--k` number of clusters argument.
pub fn k_arg() -> Arg {
    Arg::new("k")
        .long("k")
        .short('k')
        .num_args(1)
        .value_parser(clap::value_parser!(usize))
        .help("Number of clusters")
}

// ============================================================================
// cut simple / scan-simple shared method selectors
// ============================================================================

/// A cut method threshold argument (f64 value) for `cut simple`.
/// `alias` is used for `--max-edge`, which also accepts `--single-linkage`
/// as a hidden alias (accepted on the command line, not listed in `--help`).
pub fn cut_threshold_arg(
    name: &'static str,
    long: &'static str,
    alias: Option<&'static str>,
    help: &'static str,
) -> Arg {
    let arg = Arg::new(name)
        .long(long)
        .num_args(1)
        .value_parser(clap::value_parser!(f64));
    match alias {
        Some(a) => arg.alias(a),
        None => arg,
    }
    .help(help)
}

/// A cut method sweep flag (SetTrue) for `cut scan-simple`.
/// `alias` mirrors `cut_threshold_arg` to keep long names consistent.
pub fn cut_scan_flag_arg(
    name: &'static str,
    long: &'static str,
    alias: Option<&'static str>,
    help: &'static str,
) -> Arg {
    let arg = Arg::new(name).long(long).action(ArgAction::SetTrue);
    match alias {
        Some(a) => arg.alias(a),
        None => arg,
    }
    .help(help)
}

// ============================================================================
// Cross-domain shared builders
// ============================================================================

/// `--color` argument (no short flag, optional default value).
pub fn color_arg(default: Option<&'static str>, help: &'static str) -> Arg {
    let arg = Arg::new("color").long("color").num_args(1);
    match default {
        Some(d) => arg.default_value(d),
        None => arg,
    }
    .help(help)
}

// ============================================================================
// mat from-vector shared builders
// ============================================================================

/// Positional `infiles` argument accepting 1-2 files for pairwise comparison.
pub fn pair_infiles_arg() -> Arg {
    Arg::new("infiles")
        .required(true)
        .num_args(1..=2)
        .help("Input vector file(s). One for self-comparison, two for cross-comparison")
}

/// `--sim` flag to convert distance to similarity.
pub fn sim_arg() -> Arg {
    Arg::new("sim")
        .long("sim")
        .action(ArgAction::SetTrue)
        .help("Convert distance to similarity")
}

/// `--parallel <N>` argument for thread count, default 1.
pub fn parallel_arg() -> Arg {
    Arg::new("parallel")
        .long("parallel")
        .short('p')
        .num_args(1)
        .default_value("1")
        .value_parser(clap::value_parser!(usize))
        .help("Number of parallel threads")
}

/// Collect positional `infiles` values from `args` as `Vec<&str>`.
pub fn collect_infiles(args: &ArgMatches) -> Vec<&str> {
    args.get_many::<String>("infiles")
        .map(|vals| vals.map(|s| s.as_str()).collect())
        .unwrap_or_default()
}

/// Split a `start,end,step` argument for the command-line flag `flag`.
///
/// Only the string form is parsed here; the range rules (finite bounds,
/// `start <= end`, positive step, step cap) live in [`ScanRange`] /
/// [`CountRange`].
fn split_scan_range<'a>(scan_str: &'a str, flag: &str) -> anyhow::Result<[&'a str; 3]> {
    let parts: Vec<&str> = scan_str.split(',').collect();
    if parts.len() != 3 {
        anyhow::bail!("{} format must be start,end,step", flag);
    }
    Ok([parts[0], parts[1], parts[2]])
}

/// Parse a `--range` argument of the form `start,end,step` for floating-point methods.
pub fn parse_scan_range(scan_str: &str) -> anyhow::Result<ScanRange> {
    parse_scan_range_named(scan_str, "--range")
}

/// Parse a `start,end,step` scan argument for the command-line flag `flag`.
pub fn parse_scan_range_named(scan_str: &str, flag: &str) -> anyhow::Result<ScanRange> {
    let [start, end, step] = split_scan_range(scan_str, flag)?;
    let parse = |part: &str, name: &str| -> anyhow::Result<f64> {
        part.parse::<f64>().map_err(|_| {
            anyhow::anyhow!("{} {} must be a number, got {}", flag, name, part)
        })
    };
    let start = parse(start, "start")?;
    let end = parse(end, "end")?;
    let step = parse(step, "step")?;

    ScanRange::new(start, end, step).map_err(|err| anyhow::anyhow!("{}: {}", flag, err))
}

/// Parse a `--range` argument of the form `start,end,step` for integer methods.
pub fn parse_scan_range_usize(scan_str: &str) -> anyhow::Result<CountRange> {
    let [start, end, step] = split_scan_range(scan_str, "--range")?;
    let parse = |part: &str, name: &str| -> anyhow::Result<usize> {
        part.parse::<usize>().map_err(|_| {
            anyhow::anyhow!(
                "--range {} must be a non-negative integer, got {}",
                name,
                part
            )
        })
    };
    let start = parse(start, "start")?;
    let end = parse(end, "end")?;
    let step = parse(step, "step")?;

    CountRange::new(start, end, step).map_err(|err| anyhow::anyhow!("--range: {}", err))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_scan_range_basic() {
        let range = parse_scan_range("0,0.2,0.1").unwrap();
        assert!((range.start() - 0.0).abs() < 1e-9);
        assert!((range.end() - 0.2).abs() < 1e-9);
        assert!((range.step() - 0.1).abs() < 1e-9);
        assert_eq!(range.values(), vec![0.0, 0.1, 0.2]);
    }

    #[test]
    fn test_parse_scan_range_reports_the_library_rule_with_the_flag_name() {
        // The range rules live in `ScanRange`; the CLI only prefixes the flag.
        let err = parse_scan_range("0,1,0").unwrap_err().to_string();
        assert!(err.starts_with("--range: "), "got: {err}");
        assert!(err.contains("step must be positive"), "got: {err}");
    }

    #[test]
    fn test_parse_scan_range_rejects_non_positive_step() {
        assert!(parse_scan_range("0,1,0").is_err());
        assert!(parse_scan_range("0,1,-0.1").is_err());
    }

    #[test]
    fn test_parse_scan_range_rejects_bad_format() {
        assert!(parse_scan_range("0,1").is_err());
        assert!(parse_scan_range("0,1,2,3").is_err());
    }

    #[test]
    fn test_parse_scan_range_rejects_start_greater_than_end() {
        let err = parse_scan_range("0.5,0.2,0.1").unwrap_err().to_string();
        assert!(err.contains("start must not exceed end"), "got: {}", err);
    }

    #[test]
    fn test_parse_scan_range_rejects_non_finite_values() {
        assert!(parse_scan_range("inf,1,0.1").is_err());
        assert!(parse_scan_range("0,inf,0.1").is_err());
        assert!(parse_scan_range("0,1,inf").is_err());
        assert!(parse_scan_range("nan,1,0.1").is_err());
    }

    #[test]
    fn test_parse_scan_range_usize_rejects_start_greater_than_end() {
        let err = parse_scan_range_usize("5,2,1").unwrap_err().to_string();
        assert!(err.contains("start must not exceed end"), "got: {}", err);
    }
}

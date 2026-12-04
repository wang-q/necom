use anyhow::Result;
use clap::{ArgMatches, Command};
use necom::clust::ClusterFormat;
use necom::cut::{
    self as cut, CutSpec, DynamicTreeOptions, HybridOptions, Method, MethodKind, RepMode,
};
use necom::pairmat::NamedMatrix;
use necom::phylo::tree::Tree;
use std::io::Write;

pub mod dynamic;
pub mod hybrid;
pub mod scan_dynamic;
pub mod scan_simple;
pub mod simple;

/// One static cut method as exposed on the command line.
///
/// The table is the single source for the flag spelling, the visible alias,
/// the detection order, and both help strings, so `cut simple` and
/// `cut scan-simple` cannot drift apart. `--k` is not in the table: it takes an
/// integer count instead of a threshold and has its own argument builder.
pub struct MethodFlag {
    /// clap argument key; also the [`MethodKind`] name [`resolve_method`]
    /// accepts, and the source of `flag` (`-` for `_`).
    pub key: &'static str,
    /// Long flag without the leading `--`.
    pub flag: &'static str,
    /// Hidden alias, if any (`--max-edge` also accepts `--single-linkage`,
    /// which `--help` does not list).
    pub alias: Option<&'static str>,
    /// Help text for the value-taking flag used by `cut simple`.
    pub help: &'static str,
    /// Help text for the sweep flag used by `cut scan-simple`.
    pub scan_help: &'static str,
}

/// Static cut methods, in detection priority order.
///
/// This order is the CLI's own: flags are tried from most specific to least
/// specific, which is unrelated to `Method`'s declaration order (`MethodKind`'s
/// `ALL`) and to the CLI key list. `key` is [`MethodKind::name`] and `flag` is
/// that name with `-` for `_` — both enforced by tests, so the table cannot
/// drift from the library's spelling. `max_edge` therefore is
/// `MethodKind::SingleLinkage`. Excludes `dynamic-tree` and
/// `dynamic-hybrid`.
pub const METHOD_FLAGS: &[MethodFlag] = &[
    MethodFlag {
        key: "height",
        flag: "height",
        alias: None,
        help: "Cut at specific height (max distance to leaves)",
        scan_help: "Sweep over height threshold",
    },
    MethodFlag {
        key: "root_dist",
        flag: "root-dist",
        alias: None,
        help: "Cut at specific distance from root",
        scan_help: "Sweep over root-distance threshold",
    },
    MethodFlag {
        key: "max_clade",
        flag: "max-clade",
        alias: None,
        help: "Max pairwise distance in cluster threshold",
        scan_help: "Sweep over max pairwise distance threshold",
    },
    MethodFlag {
        key: "avg_clade",
        flag: "avg-clade",
        alias: None,
        help: "Average pairwise distance in cluster threshold",
        scan_help: "Sweep over average pairwise distance threshold",
    },
    MethodFlag {
        key: "med_clade",
        flag: "med-clade",
        alias: None,
        help: "Median pairwise distance in cluster threshold",
        scan_help: "Sweep over median pairwise distance threshold",
    },
    MethodFlag {
        key: "sum_branch",
        flag: "sum-branch",
        alias: None,
        help: "Sum of branch lengths in cluster threshold",
        scan_help: "Sweep over sum-of-branch-length threshold",
    },
    MethodFlag {
        key: "leaf_dist_max",
        flag: "leaf-dist-max",
        alias: None,
        help: "Max distance from cluster root to any leaf",
        scan_help: "Sweep over max leaf-distance threshold",
    },
    MethodFlag {
        key: "leaf_dist_min",
        flag: "leaf-dist-min",
        alias: None,
        help: "Min distance from cluster root to any leaf",
        scan_help: "Sweep over min leaf-distance threshold",
    },
    MethodFlag {
        key: "leaf_dist_avg",
        flag: "leaf-dist-avg",
        alias: None,
        help: "Average distance from cluster root to leaves",
        scan_help: "Sweep over average leaf-distance threshold",
    },
    MethodFlag {
        key: "max_edge",
        flag: "max-edge",
        alias: Some("single-linkage"),
        help: "Cut branches longer than threshold (Single Linkage)",
        scan_help: "Sweep over max edge-length threshold",
    },
    MethodFlag {
        key: "inconsistent",
        flag: "inconsistent",
        alias: None,
        help: "Cut by inconsistent coefficient threshold",
        scan_help: "Sweep over inconsistency coefficient threshold",
    },
];

/// Build the clap subcommand for cut.
pub fn make_subcommand() -> Command {
    Command::new("cut")
        .about("Cuts a tree into flat partitions")
        .after_help(include_str!("../../../help/cut.md"))
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(simple::make_subcommand())
        .subcommand(dynamic::make_subcommand())
        .subcommand(hybrid::make_subcommand())
        .subcommand(scan_simple::make_subcommand())
        .subcommand(scan_dynamic::make_subcommand())
}

/// Execute the cut command.
pub fn execute(args: &ArgMatches) -> Result<()> {
    match args.subcommand() {
        Some(("simple", sub_matches)) => simple::execute(sub_matches),
        Some(("dynamic", sub_matches)) => dynamic::execute(sub_matches),
        Some(("hybrid", sub_matches)) => hybrid::execute(sub_matches),
        Some(("scan-simple", sub_matches)) => scan_simple::execute(sub_matches),
        Some(("scan-dynamic", sub_matches)) => scan_dynamic::execute(sub_matches),
        _ => anyhow::bail!("unrecognized cut subcommand"),
    }
}

/// Load the input tree and apply optional support filtering.
pub fn load_tree(args: &ArgMatches) -> Result<Tree> {
    let infile = args
        .get_one::<String>("infile")
        .ok_or_else(|| anyhow::anyhow!("missing required argument: infile"))?;

    let mut tree = crate::libs::io::read_single_tree(infile)?;

    if let Some(&support_threshold) = args.get_one::<f64>("support") {
        cut::apply_support_filter(&mut tree, support_threshold)?;
    }

    Ok(tree)
}

/// Common output options for simple/dynamic/hybrid cuts.
pub struct OutputOptions<'a> {
    /// Output filename (`stdout` for screen).
    pub outfile: &'a str,
    /// Output layout.
    pub format: ClusterFormat,
    /// Representative selection mode.
    pub rep_mode: RepMode,
}

impl<'a> OutputOptions<'a> {
    /// Extract output options from parsed arguments.
    pub fn from_args(args: &'a ArgMatches) -> Result<Self> {
        let outfile = crate::libs::args::get_outfile(args);
        let format = crate::libs::args::cluster_format(args)?;
        let rep_method = args.get_one::<String>("rep").unwrap().as_str();
        let rep_mode = rep_method.parse::<RepMode>()?;
        Ok(Self {
            outfile,
            format,
            rep_mode,
        })
    }
}

/// Write formatted clusters to the configured output destination.
pub fn write_clusters(clusters: &[cut::Cluster], opts: &OutputOptions) -> Result<()> {
    let output = cut::format_clusters(clusters, opts.format);
    let mut writer = crate::libs::io::writer(opts.outfile)?;
    writer.write_all(output.as_bytes())?;
    Ok(())
}

/// Reject `-o` and `--stats-out` that name the same file.
///
/// Two writers on one path truncate and overwrite each other's output: the
/// second open resets the file and the interleaved writes leave neither table
/// intact. Failing before either file is opened keeps the mistake visible.
pub fn ensure_distinct_outputs(outfile: &str, stats_out: Option<&str>) -> Result<()> {
    let Some(stats) = stats_out else {
        return Ok(());
    };
    if outfile == "stdout" || stats == "stdout" {
        return Ok(());
    }
    if crate::libs::absolute_path(outfile)? == crate::libs::absolute_path(stats)? {
        anyhow::bail!(
            "-o '{outfile}' and --stats-out '{stats}' name the same file; give one of them a different path"
        );
    }
    Ok(())
}

/// Open the `--stats-out` writer for scan commands.
pub fn init_stats_writer(args: &ArgMatches) -> Result<Option<Box<dyn Write>>> {
    if let Some(stats_file) = args.get_one::<String>("stats_out") {
        let w = crate::libs::io::writer(stats_file)?;
        Ok(Some(w))
    } else {
        Ok(None)
    }
}

/// Resolve a method name and payload into a typed `Method`.
///
/// The name table and the payload rules are the library's:
/// [`MethodKind::from_name`] accepts the canonical underscored spellings, and
/// [`MethodKind::with_value`] builds the variant, rejecting a `K` that is not a
/// whole number `>= 1`. Threshold ranges are then validated by
/// `cut::validate_method`; dynamic/hybrid options by
/// `DynamicTreeOptions::validate` / `HybridOptions::validate` inside the
/// library entry points.
pub fn resolve_method(name: &str, val: f64, deep: usize) -> Result<Method> {
    Ok(MethodKind::from_name(name)?.with_value(val, deep)?)
}

/// Command-layer builder for `cut::CutSpec`.
pub struct DispatchBuilder {
    method: Option<Method>,
    dynamic_tree: Option<usize>,
    dynamic_hybrid: Option<usize>,
    max_tree_height: Option<f64>,
    deep_split: bool,
    no_pam_dendro: bool,
    max_pam_dist: Option<f64>,
    matrix: Option<NamedMatrix>,
}

impl DispatchBuilder {
    /// Builder for standard (simple) methods.
    pub fn standard(method: Method) -> Self {
        Self {
            method: Some(method),
            dynamic_tree: None,
            dynamic_hybrid: None,
            max_tree_height: None,
            deep_split: false,
            no_pam_dendro: false,
            max_pam_dist: None,
            matrix: None,
        }
    }

    /// Builder for dynamic tree cut.
    pub fn dynamic(min_size: usize) -> Self {
        Self {
            method: None,
            dynamic_tree: Some(min_size),
            dynamic_hybrid: None,
            max_tree_height: None,
            deep_split: false,
            no_pam_dendro: false,
            max_pam_dist: None,
            matrix: None,
        }
    }

    /// Builder for hybrid cut.
    pub fn hybrid(min_size: usize, matrix: NamedMatrix) -> Self {
        Self {
            method: None,
            dynamic_tree: None,
            dynamic_hybrid: Some(min_size),
            max_tree_height: None,
            deep_split: false,
            no_pam_dendro: false,
            max_pam_dist: None,
            matrix: Some(matrix),
        }
    }

    /// Set the maximum tree height.
    pub fn max_tree_height(mut self, height: Option<f64>) -> Self {
        self.max_tree_height = height;
        self
    }

    /// Enable deep split.
    pub fn deep_split(mut self, enable: bool) -> Self {
        self.deep_split = enable;
        self
    }

    /// Disable dendrogram respect in PAM stage.
    pub fn no_pam_dendro(mut self, disable: bool) -> Self {
        self.no_pam_dendro = disable;
        self
    }

    /// Set maximum PAM reassignment distance.
    pub fn max_pam_dist(mut self, dist: Option<f64>) -> Self {
        self.max_pam_dist = dist;
        self
    }

    /// Build the `CutSpec`.
    ///
    /// The option values are checked by the library's own
    /// `DynamicTreeOptions::validate` / `HybridOptions::validate` (called here
    /// as well as at the entry points, so a caller that builds a spec early can
    /// still fail before opening an output file). Do not restate those rules
    /// here — the ranges belong to the library.
    pub fn build(self) -> Result<CutSpec> {
        if let Some(min_module_size) = self.dynamic_tree {
            let mut options = DynamicTreeOptions::new(min_module_size);
            options.deep_split = self.deep_split;
            options.max_tree_height = self.max_tree_height;
            options.validate()?;
            return Ok(CutSpec::DynamicTree(options));
        }

        if let Some(min_cluster_size) = self.dynamic_hybrid {
            let dist_matrix = self.matrix.ok_or_else(|| {
                anyhow::anyhow!("dynamic-hybrid requires a distance matrix")
            })?;
            let mut options = HybridOptions::new(dist_matrix);
            options.min_cluster_size = min_cluster_size;
            options.cut_height = self.max_tree_height;
            options.deep_split = self.deep_split;
            options.pam_respects_dendro = !self.no_pam_dendro;
            options.max_pam_dist = self.max_pam_dist;
            options.validate()?;
            return Ok(CutSpec::DynamicHybrid(options));
        }

        let method = self
            .method
            .ok_or_else(|| anyhow::anyhow!("no cut method specified"))?;
        Ok(CutSpec::Standard(method))
    }
}

#[cfg(test)]
mod tests {
    use super::{cut, resolve_method, DispatchBuilder, METHOD_FLAGS};
    use necom::cut::{Method, MethodKind};
    use necom::phylo::tree::Tree;

    fn tiny_tree() -> Tree {
        Tree::from_newick("((A:1,B:1):1,C:2);").expect("valid newick")
    }

    const THRESHOLD_METHODS: &[&str] = &[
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
    ];

    #[test]
    fn test_threshold_methods_match_flag_table() {
        // Pins the *detection* order, which is the CLI's own priority list and
        // deliberately differs from `MethodKind::ALL`.
        let from_table: Vec<&str> = METHOD_FLAGS.iter().map(|m| m.key).collect();
        assert_eq!(from_table, THRESHOLD_METHODS);
    }

    #[test]
    fn test_method_flags_cover_every_kind() {
        // Look up by name, never by position: `MethodKind::ALL` is in `Method`
        // declaration order while `METHOD_FLAGS` is in detection priority, so a
        // positional pairing would fail for reasons unrelated to coverage.
        for kind in MethodKind::ALL {
            if kind == MethodKind::K {
                // `--k` takes a cluster count and has its own argument builder.
                continue;
            }
            let hits = METHOD_FLAGS.iter().filter(|m| m.key == kind.name()).count();
            assert_eq!(
                hits,
                1,
                "{} must appear exactly once in METHOD_FLAGS",
                kind.name()
            );
        }
        // ...and the reverse: every row names a real kind, so no key can be a
        // CLI-only invention that the library would reject.
        for m in METHOD_FLAGS {
            assert!(
                MethodKind::from_name(m.key).is_ok(),
                "{} is not a MethodKind name",
                m.key
            );
        }
    }

    #[test]
    fn test_method_flags_derive_flag_from_key() {
        // The flag is the kind name with `-` for `_`; this is what keeps the
        // two spellings in step without a second table.
        for m in METHOD_FLAGS {
            assert_eq!(m.flag, m.key.replace('_', "-"), "key {}", m.key);
        }
        let max_edge = METHOD_FLAGS
            .iter()
            .find(|m| m.key == "max_edge")
            .expect("max_edge row");
        assert_eq!(max_edge.flag, "max-edge");
        assert_eq!(max_edge.alias, Some("single-linkage"));
    }

    #[test]
    fn test_resolved_method_rejects_negative_threshold() {
        let tree = tiny_tree();
        for name in THRESHOLD_METHODS {
            let method = resolve_method(name, -1.0, 2).expect(name);
            let err = cut::validate_method(&tree, &method)
                .expect_err(name)
                .to_string();
            assert!(
                err.contains("non-negative"),
                "{} should reject a negative threshold, got: {}",
                name,
                err
            );
        }
    }

    #[test]
    fn test_resolved_method_rejects_non_finite_threshold() {
        let tree = tiny_tree();
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let method =
                resolve_method("height", bad, 2).expect("resolve checks only the name");
            let err = cut::validate_method(&tree, &method)
                .expect_err("non-finite threshold should fail")
                .to_string();
            assert!(err.contains("non-negative finite"), "got: {}", err);
        }
    }

    #[test]
    fn test_resolved_method_allows_zero_threshold() {
        let tree = tiny_tree();
        assert!(
            cut::validate_method(&tree, &resolve_method("height", 0.0, 2).unwrap())
                .is_ok()
        );
        assert!(cut::validate_method(
            &tree,
            &resolve_method("max_clade", 0.0, 2).unwrap()
        )
        .is_ok());
    }

    #[test]
    fn test_resolve_method_k_maps_to_payload() {
        // `--k` is parsed as `usize` and then carried through the shared
        // threshold path as `f64`, so `MethodKind::with_value` is the last place
        // that still knows it was a count: `as usize` would floor `1.5` to `1`
        // and turn `-1.0` into `0`.
        assert_eq!(resolve_method("k", 2.0, 2).unwrap(), Method::K(2));
        assert!(resolve_method("k", 1.5, 2).is_err());
        assert!(resolve_method("k", 0.0, 2).is_err());
        assert!(resolve_method("k", -1.0, 2).is_err());
    }

    #[test]
    fn test_resolve_method_leaf_dist_variants() {
        assert_eq!(
            resolve_method("leaf_dist_max", 0.5, 2).unwrap(),
            Method::LeafDistMax(0.5)
        );
        assert_eq!(
            resolve_method("leaf_dist_min", 0.5, 2).unwrap(),
            Method::LeafDistMin(0.5)
        );
        assert_eq!(
            resolve_method("leaf_dist_avg", 0.5, 2).unwrap(),
            Method::LeafDistAvg(0.5)
        );
    }

    #[test]
    fn test_resolve_method_rejects_unknown_name() {
        assert!(resolve_method("nope", 1.0, 2).is_err());
    }

    #[test]
    fn test_dispatch_builder_requires_matrix_for_hybrid() {
        // `DispatchBuilder::hybrid` always supplies a matrix, so build the
        // invalid state directly to cover the defensive branch.
        let builder = DispatchBuilder {
            method: None,
            dynamic_tree: None,
            dynamic_hybrid: Some(5),
            max_tree_height: None,
            deep_split: false,
            no_pam_dendro: false,
            max_pam_dist: None,
            matrix: None,
        };
        let err = builder
            .build()
            .expect_err("hybrid without a matrix must fail");
        assert_eq!(err.to_string(), "dynamic-hybrid requires a distance matrix");
    }
}

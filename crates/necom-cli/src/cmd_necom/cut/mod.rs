use anyhow::{Context, Result};
use clap::{ArgMatches, Command};
use necom::clust::ClusterFormat;
use necom::cut::{
    self as cut, CutSpec, DynamicTreeOptions, HybridOptions, Method, RepMode,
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
    /// clap argument key; also the name [`resolve_method`] accepts.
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
/// `max_edge` is a CLI-only name for `Method::SingleLinkage`; `leaf_dist_*`
/// map to `Method::LeafDist*`. Neither form can be parsed from a bare name, so
/// the mapping lives in [`resolve_method`]. Excludes `dynamic-tree` and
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

    let mut trees = Tree::from_reader(crate::libs::io::reader(infile)?)?;
    if trees.len() > 1 {
        anyhow::bail!(
            "Input file contains multiple trees. Only single tree input is supported."
        );
    }
    if trees.is_empty() {
        anyhow::bail!("Input file contains no tree");
    }

    if let Some(&support_threshold) = args.get_one::<f64>("support") {
        cut::apply_support_filter(&mut trees[0], support_threshold)?;
    }

    trees
        .into_iter()
        .next()
        .ok_or_else(|| anyhow::anyhow!("expected single tree"))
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
    let output = cut::format_clusters(clusters, opts.format)?;
    let mut writer = crate::libs::io::writer(opts.outfile)
        .with_context(|| format!("Failed to open writer for {}", opts.outfile))?;
    writer.write_all(output.as_bytes())?;
    Ok(())
}

/// Open the `--stats-out` writer for scan commands.
pub fn init_stats_writer(args: &ArgMatches) -> Result<Option<Box<dyn Write>>> {
    if let Some(stats_file) = args.get_one::<String>("stats_out") {
        let w = Box::new(
            crate::libs::io::writer(stats_file)
                .with_context(|| format!("Failed to open writer for {}", stats_file))?,
        );
        Ok(Some(w))
    } else {
        Ok(None)
    }
}

/// Resolve a method name and threshold into a typed `Method`.
///
/// Only the name and the shape of `val` (a positive integer for `k`) are
/// checked here. Numeric thresholds and `deep` are validated by
/// `cut::validate_method` / the library entry points, so the bounds and their
/// error messages live in one place.
pub fn resolve_method(name: &str, val: f64, deep: usize) -> Result<Method> {
    match name {
        "k" => {
            if val < 1.0 || val.fract() != 0.0 {
                anyhow::bail!("k must be a positive integer, got {}", val);
            }
            Ok(Method::K(val as usize))
        }
        "height" => Ok(Method::Height(val)),
        "root_dist" => Ok(Method::RootDist(val)),
        "max_clade" => Ok(Method::MaxClade(val)),
        "avg_clade" => Ok(Method::AvgClade(val)),
        "med_clade" => Ok(Method::MedClade(val)),
        "sum_branch" => Ok(Method::SumBranch(val)),
        "leaf_dist_max" => Ok(Method::LeafDistMax(val)),
        "leaf_dist_min" => Ok(Method::LeafDistMin(val)),
        "leaf_dist_avg" => Ok(Method::LeafDistAvg(val)),
        "max_edge" => Ok(Method::SingleLinkage(val)),
        "inconsistent" => Ok(Method::Inconsistent(val, deep)),
        other => anyhow::bail!("unknown method: {}", other),
    }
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
    pub fn build(self) -> Result<CutSpec> {
        if let Some(h) = self.max_tree_height {
            if !h.is_finite() || h < 0.0 {
                anyhow::bail!(
                    "max-tree-height must be a non-negative finite number, got {}",
                    h
                );
            }
        }
        if let Some(d) = self.max_pam_dist {
            if !d.is_finite() || d < 0.0 {
                anyhow::bail!(
                    "max-pam-dist must be a non-negative finite number, got {}",
                    d
                );
            }
        }

        if let Some(min_module_size) = self.dynamic_tree {
            if min_module_size == 0 {
                anyhow::bail!("dynamic-tree min cluster size must be greater than 0");
            }
            let mut options = DynamicTreeOptions::new(min_module_size);
            options.deep_split = self.deep_split;
            options.max_tree_height = self.max_tree_height;
            return Ok(CutSpec::DynamicTree(options));
        }

        if let Some(min_cluster_size) = self.dynamic_hybrid {
            if min_cluster_size == 0 {
                anyhow::bail!("dynamic-hybrid min cluster size must be greater than 0");
            }
            let dist_matrix = self.matrix.ok_or_else(|| {
                anyhow::anyhow!("dynamic-hybrid requires a distance matrix")
            })?;
            let mut options = HybridOptions::new(dist_matrix);
            options.min_cluster_size = min_cluster_size;
            options.cut_height = self.max_tree_height;
            options.deep_split = self.deep_split;
            options.pam_respects_dendro = !self.no_pam_dendro;
            options.max_pam_dist = self.max_pam_dist;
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
    use necom::cut::Method;
    use necom::pairmat::NamedMatrix;
    use necom::phylo::tree::Tree;

    fn tiny_tree() -> Tree {
        Tree::from_newick("((A:1,B:1):1,C:2);").expect("valid newick")
    }

    fn tiny_matrix() -> NamedMatrix {
        NamedMatrix::new_from_values(vec!["A".to_string(), "B".to_string()], vec![0.5])
            .expect("valid matrix")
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
        let from_table: Vec<&str> = METHOD_FLAGS.iter().map(|m| m.key).collect();
        assert_eq!(from_table, THRESHOLD_METHODS);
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
    fn test_resolve_method_k_requires_positive_integer() {
        for bad in [0.0, -1.0, 1.5] {
            assert!(
                resolve_method("k", bad, 2).is_err(),
                "k should reject {}",
                bad
            );
        }
        assert!(resolve_method("k", 2.0, 2).is_ok());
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
    fn test_dispatch_builder_rejects_zero_min_cluster_size() {
        assert!(DispatchBuilder::dynamic(0).build().is_err());
        assert!(DispatchBuilder::hybrid(0, tiny_matrix()).build().is_err());
    }

    #[test]
    fn test_dispatch_builder_rejects_invalid_max_tree_height() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0] {
            assert!(
                DispatchBuilder::dynamic(2)
                    .max_tree_height(Some(bad))
                    .build()
                    .is_err(),
                "max-tree-height should reject {}",
                bad
            );
        }
    }

    #[test]
    fn test_dispatch_builder_rejects_invalid_max_pam_dist() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0] {
            assert!(
                DispatchBuilder::hybrid(2, tiny_matrix())
                    .max_pam_dist(Some(bad))
                    .build()
                    .is_err(),
                "max-pam-dist should reject {}",
                bad
            );
        }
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
            .err()
            .expect("hybrid without a matrix must fail");
        assert_eq!(err.to_string(), "dynamic-hybrid requires a distance matrix");
    }
}

//! Cut trees into flat partitions.
//!
//! The public cut entry points, cluster types, and option structs are
//! re-exported here and the submodules are private, so `necom::cut::foo` is
//! the only public path. `cut::scan::ScanParams`, `cut::scan::run_scan`,
//! `cut::scan::run_count_scan`, and `cut::scan::MAX_SCAN_STEPS` are the
//! documented exception: they remain reachable only through the `scan` module.
//! `MAX_SCAN_STEPS` is defined in [`crate::scan`] (a location neither `cut` nor
//! `clust` owns) and re-exported here for callers written against the old path.
//!
//! # Example
//!
//! ```
//! use necom::cut::cut_k;
//! use necom::phylo::Tree;
//!
//! let tree = Tree::from_newick("((A:1,B:1):2,C:3);")?;
//! let partition = cut_k(&tree, 2)?;
//!
//! assert_eq!(partition.num_clusters(), 2);
//!
//! // Membership is keyed by `NodeId`; names come from the tree.
//! let ids = tree.name_id();
//! let cluster_of = |name: &str| partition.assignment()[&ids[name]];
//! assert_eq!(cluster_of("A"), cluster_of("B"));
//! assert_ne!(cluster_of("A"), cluster_of("C"));
//! # Ok::<(), necom::Error>(())
//! ```

use crate::error::{Error, Result};
use crate::phylo::node::NodeId;
use crate::phylo::tree::Tree;
use std::collections::HashMap;

mod clade;
mod dynamic;
mod hybrid;
mod inconsistent;
mod link;
mod method;
mod partition;
pub mod scan;
mod simple;

pub use clade::{cut_avg_clade, cut_max_clade, cut_median_clade, cut_sum_branch};
pub use dynamic::{cut_dynamic_tree, DynamicTreeOptions};
pub use hybrid::{cut_hybrid, HybridOptions};
pub use inconsistent::cut_inconsistent;
pub use link::cut_single_linkage;
pub use method::Method;
pub use partition::{
    find_representative, format_clusters, format_scan_rows, partition_to_clusters,
    partition_to_labels, Cluster, ClusterId, Partition, RepMode,
};
pub use simple::{cut_height, cut_k, cut_root_dist};

/// A fully resolved tree-cut request. Callers resolve their own options into
/// this type and let `dispatch_cut` execute the corresponding algorithm.
#[derive(Debug)]
#[non_exhaustive]
pub enum CutSpec {
    /// Dynamic Tree Cut.
    DynamicTree(DynamicTreeOptions),
    /// Dynamic Hybrid Cut (with a pre-loaded distance matrix).
    DynamicHybrid(HybridOptions),
    /// One of the standard `Method` variants.
    Standard(Method),
}

/// Execute the cut specified by `spec` on `tree`.
///
/// # Errors
///
/// Propagates the error of the chosen strategy: an invalid scalar parameter, a
/// `LeafDist*` threshold above the tree's leaf depth, a hybrid cut whose matrix
/// misses leaf names, or a node id that stops resolving.
pub fn dispatch_cut(tree: &Tree, spec: CutSpec) -> Result<Partition> {
    match spec {
        CutSpec::DynamicTree(opts) => cut_dynamic_tree(tree, opts),
        CutSpec::DynamicHybrid(opts) => cut_hybrid(tree, opts),
        CutSpec::Standard(method) => cut(tree, method),
    }
}

/// Cut the tree according to the specified method.
///
/// # Arguments
///
/// *   `tree` - The phylogenetic tree to cut.
/// *   `method` - The cutting method/strategy.
///
/// # Returns
///
/// A `Result` containing the `Partition` or an error message.
///
/// # Errors
///
/// Returns an error for an invalid parameter — `K` below 1, a negative or
/// non-finite threshold, `Inconsistent` with a depth below 2 — even when the
/// tree is empty, so a bad request never reads as "no clusters".
pub fn cut(tree: &Tree, method: Method) -> Result<Partition> {
    if tree.is_empty() {
        // Validate before the shortcut: an empty tree used to mask a NaN or
        // negative threshold with `Ok(Partition::new())`.
        validate_scalar_params(&method)?;
        return Ok(Partition::new());
    }

    match method {
        Method::K(k) => simple::cut_k(tree, k),
        Method::Height(h) => simple::cut_height(tree, h),
        Method::RootDist(d) => simple::cut_root_dist(tree, d),
        Method::LeafDistMax(t) => cut_leaf_dist(tree, LeafDepth::Max, t),
        Method::LeafDistMin(t) => cut_leaf_dist(tree, LeafDepth::Min, t),
        Method::LeafDistAvg(t) => cut_leaf_dist(tree, LeafDepth::Avg, t),
        Method::MaxClade(t) => clade::cut_max_clade(tree, t),
        Method::AvgClade(t) => clade::cut_avg_clade(tree, t),
        Method::MedClade(t) => clade::cut_median_clade(tree, t),
        Method::SumBranch(t) => clade::cut_sum_branch(tree, t),
        Method::Inconsistent(t, d) => inconsistent::cut_inconsistent(tree, t, d),
        Method::SingleLinkage(t) => link::cut_single_linkage(tree, t),
    }
}

/// Validate a cut method against a tree without performing the cut.
///
/// Checks every scalar parameter (a positive `K`, each threshold, and
/// `Inconsistent`'s depth) and, for
/// `LeafDist*` methods, that the threshold does not exceed the tree's
/// corresponding leaf-depth statistic. Scanners use this to reject an invalid
/// range before opening an output file, instead of running a full cut whose
/// result is discarded.
///
/// # Errors
///
/// Returns the same errors as [`cut`]: an invalid scalar parameter, or a
/// `LeafDist*` threshold above the tree's corresponding leaf-depth statistic.
/// An empty tree accepts every scalar-valid method.
pub fn validate_method(tree: &Tree, method: &Method) -> Result<()> {
    validate_scalar_params(method)?;
    if tree.is_empty() {
        return Ok(());
    }
    match method {
        Method::LeafDistMax(t) => {
            leaf_dist_magnitude(tree, LeafDepth::Max, *t).map(|_| ())
        }
        Method::LeafDistMin(t) => {
            leaf_dist_magnitude(tree, LeafDepth::Min, *t).map(|_| ())
        }
        Method::LeafDistAvg(t) => {
            leaf_dist_magnitude(tree, LeafDepth::Avg, *t).map(|_| ())
        }
        _ => Ok(()),
    }
}

/// Reject a `K`, threshold, or depth that would silently yield a degenerate
/// result.
fn validate_scalar_params(method: &Method) -> Result<()> {
    match method {
        Method::K(k) => {
            if *k < 1 {
                return Err(Error::InvalidParameter("K must be >= 1".to_string()));
            }
            Ok(())
        }
        Method::Height(h) => ensure_threshold("height", *h),
        Method::RootDist(d) => ensure_threshold("root-dist", *d),
        Method::LeafDistMax(t) => ensure_threshold("leaf-dist-max", *t),
        Method::LeafDistMin(t) => ensure_threshold("leaf-dist-min", *t),
        Method::LeafDistAvg(t) => ensure_threshold("leaf-dist-avg", *t),
        Method::MaxClade(t) => ensure_threshold("max-clade", *t),
        Method::AvgClade(t) => ensure_threshold("avg-clade", *t),
        Method::MedClade(t) => ensure_threshold("med-clade", *t),
        Method::SumBranch(t) => ensure_threshold("sum-branch", *t),
        Method::Inconsistent(t, d) => {
            ensure_threshold("inconsistent", *t)?;
            ensure_depth(*d)
        }
        Method::SingleLinkage(t) => ensure_threshold("max-edge", *t),
    }
}

/// Leaf-depth statistic behind the `LeafDist*` cut methods.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LeafDepth {
    Max,
    Min,
    Avg,
}

impl LeafDepth {
    /// CLI-facing label used in error messages.
    fn label(self) -> &'static str {
        match self {
            LeafDepth::Max => "leaf-dist-max",
            LeafDepth::Min => "leaf-dist-min",
            LeafDepth::Avg => "leaf-dist-avg",
        }
    }

    /// Adjective for the "exceeds ... leaf depth" error message.
    fn adjective(self) -> &'static str {
        match self {
            LeafDepth::Max => "maximum",
            LeafDepth::Min => "minimum",
            LeafDepth::Avg => "average",
        }
    }
}

/// Cut at `statistic - threshold` root distance.
///
/// The `LeafDist*` methods express the threshold as a distance below the
/// deepest, shallowest, or average leaf depth; this converts them into the
/// equivalent `RootDist` cut after rejecting thresholds larger than the
/// statistic itself (which would otherwise produce one cluster).
fn cut_leaf_dist(tree: &Tree, which: LeafDepth, threshold: f64) -> Result<Partition> {
    let magnitude = leaf_dist_magnitude(tree, which, threshold)?;
    simple::cut_root_dist(tree, magnitude - threshold)
}

/// Validate a leaf-distance threshold and return the matching depth statistic.
///
/// A threshold above the statistic would make `statistic - threshold` negative
/// and silently produce one cluster, so it is rejected instead.
fn leaf_dist_magnitude(tree: &Tree, which: LeafDepth, threshold: f64) -> Result<f64> {
    ensure_threshold(which.label(), threshold)?;
    let (min, max, avg) = crate::phylo::tree::stat::leaf_depth_stats(tree);
    let magnitude = match which {
        LeafDepth::Max => max,
        LeafDepth::Min => min,
        LeafDepth::Avg => avg,
    };
    if threshold > magnitude {
        return Err(Error::InvalidParameter(format!(
            "{} threshold {threshold} exceeds {} leaf depth {magnitude}",
            which.label(),
            which.adjective()
        )));
    }
    Ok(magnitude)
}

// --- Helpers ---

/// Reject thresholds that would silently yield a degenerate partition.
///
/// Every numeric `cut_*` entry point calls this before touching the tree, so a
/// `NaN` or negative threshold fails instead of returning "one cluster" or "all
/// singletons". `name` is the CLI-facing label (`height`, `root-dist`, ...) and
/// is only used in the error message.
pub(crate) fn ensure_threshold(name: &str, value: f64) -> Result<()> {
    if !value.is_finite() || value < 0.0 {
        return Err(Error::InvalidParameter(format!(
            "{name} threshold must be a non-negative finite number, got {value}"
        )));
    }
    Ok(())
}

/// Reject a `depth` that leaves the inconsistency coefficient undefined.
///
/// `depth` counts the cut node itself as the first level, so at least one level
/// below it is required; `1` leaves every coefficient at zero.
pub(crate) fn ensure_depth(depth: usize) -> Result<()> {
    if depth < 2 {
        return Err(Error::InvalidParameter(format!(
            "depth must be at least 2 (the cut node itself counts as the first level), got {depth}"
        )));
    }
    Ok(())
}

/// Compute max distance from each node to its leaves
pub(crate) fn compute_heights(
    tree: &Tree,
    root: NodeId,
) -> Result<HashMap<NodeId, f64>> {
    let mut heights = HashMap::new();
    let post_order = crate::phylo::tree::traversal::postorder(tree, root);

    for id in post_order {
        let node = tree.node(id).ok_or(Error::NodeNotFound { id })?;
        if node.children.is_empty() {
            heights.insert(id, 0.0);
        } else {
            let mut max_h = 0.0;
            for &child in &node.children {
                let child_node =
                    tree.node(child).ok_or(Error::NodeNotFound { id: child })?;
                let len = child_node.finite_length();
                let h = heights.get(&child).copied().unwrap_or(0.0) + len;
                if h > max_h {
                    max_h = h;
                }
            }
            heights.insert(id, max_h);
        }
    }
    Ok(heights)
}

/// Assign leaves to clusters based on cluster roots
pub(crate) fn assign_clusters(
    tree: &Tree,
    cluster_roots: Vec<NodeId>,
) -> Result<Partition> {
    let mut assignment: HashMap<NodeId, usize> = HashMap::new();
    let mut cluster_id = 0;

    for root in cluster_roots {
        cluster_id += 1;
        let leaves = crate::phylo::tree::stat::leaves(tree, root);
        for leaf in leaves {
            assignment.insert(leaf, cluster_id);
        }
    }

    Partition::from_raw_assignment(assignment)
}

/// Branch length used to mask low-support edges.
///
/// Must be finite so that `Node::finite_length()` (used by stat/balance/query
/// modules) propagates it as-is rather than collapsing it to 0.0. The value
/// 1e20 is large enough to exceed any realistic cut threshold while staying
/// within the finite range (1e20 + 1e20 = 2e20, no overflow).
const SUPPORT_FILTER_SENTINEL: f64 = 1e20;

/// Mask low-support internal nodes by setting branch length to a sentinel
/// value that pushes the masked edge above the cut threshold of the scalar
/// methods (TreeCluster semantics).
///
/// This is **not** a uniform contract across every method:
///
/// * `dynamic` computes its default cut height as `0.99 × max_h`, and the
///   sentinel scales `max_h` by the same factor, so the masked edge is not
///   excluded and the output can be identical to the unfiltered one.
/// * Under `root-dist`, the masked side collapses into one cluster while the
///   other side still follows the absolute threshold, so the result is not
///   "the same partition with one edge uncut".
///
/// Treat the sentinel as "large enough for absolute thresholds", not as a
/// guarantee that filtering only removes one split.
///
/// An internal node whose name does not parse as a support value counts as
/// `100.0` and is never masked; the root is skipped because it has no parent
/// edge to mask.
///
/// Uses a finite sentinel (`SUPPORT_FILTER_SENTINEL`) rather than `f64::INFINITY`
/// because `Node::finite_length()` — used by `stat::compute_node_heights`,
/// `balance::compute_avg_clade_distances`, `query::height`, etc. — maps
/// non-finite lengths to `0.0`, which would silently disable the filter for
/// `avg-clade`/`inconsistent`/`dynamic`/`hybrid` cut methods.
///
/// # Errors
///
/// Returns an error if `threshold` is negative or not finite.
pub fn apply_support_filter(tree: &mut Tree, threshold: f64) -> Result<()> {
    if !threshold.is_finite() || threshold < 0.0 {
        return Err(Error::InvalidParameter(format!(
            "support filter must be a non-negative finite number, got {threshold}"
        )));
    }

    let root = match tree.root() {
        Some(r) => r,
        None => return Ok(()),
    };

    // First pass: collect internal node IDs whose support is below the threshold.
    // A tree traversal is used instead of `0..tree.len()` so the function does not
    // rely on node IDs being contiguous. The root is skipped because it has no
    // parent edge to mask — masking its `length` field would be a meaningless no-op.
    let mut to_mask = Vec::new();
    let mut stack = Vec::new();
    if let Some(node) = tree.node(root) {
        for &child in &node.children {
            stack.push(child);
        }
    }
    while let Some(id) = stack.pop() {
        if let Some(node) = tree.node(id) {
            if !node.children.is_empty() {
                let support = node
                    .name
                    .as_ref()
                    .and_then(|n| n.parse::<f64>().ok())
                    .unwrap_or(100.0);
                if support < threshold {
                    to_mask.push(id);
                }
            }
            for &child in &node.children {
                stack.push(child);
            }
        }
    }

    // Second pass: apply the mask. This is kept separate so the first pass can
    // hold a shared borrow of the tree.
    for id in to_mask {
        if let Some(node) = tree.node_mut(id) {
            node.length = Some(SUPPORT_FILTER_SENTINEL);
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny_tree() -> Tree {
        Tree::from_newick("((A:0.1,B:0.1):0.1,C:0.2);").expect("valid newick")
    }

    /// has no parent edge, so masking its `length` field is a meaningless
    /// no-op. Previously the root was checked and its `length` could be set
    /// to the sentinel value when its name parsed as a sub-threshold support.
    #[test]
    fn test_apply_support_filter_skips_root() {
        // Root carries a sub-threshold support value in its name (50 < 60).
        // Before the fix, `apply_support_filter` would set root.length to the
        // sentinel; after the fix, root.length must remain None.
        let nwk = "((A:0.1,B:0.1):0.1,C:0.2)50;";
        let mut tree = Tree::from_newick(nwk).expect("valid newick");
        let root_id = tree.root().expect("tree has root");
        assert!(tree.node(root_id).unwrap().length.is_none());

        apply_support_filter(&mut tree, 60.0).expect("valid threshold");

        let root = tree.node(root_id).unwrap();
        assert!(
            root.length.is_none(),
            "root length must remain None after support filter, got {:?}",
            root.length
        );
    }

    /// `apply_support_filter` must still mask low-support internal (non-root)
    /// nodes. This guards against the previous fix over-correcting and
    /// skipping all nodes.
    #[test]
    fn test_apply_support_filter_masks_low_support_internal() {
        // Internal node (C,D) carries support 50; with threshold 60, its
        // length must be masked to the sentinel value.
        let nwk = "((A:0.1,B:0.1):0.1,(C:0.1,D:0.1)50:0.1);";
        let mut tree = Tree::from_newick(nwk).expect("valid newick");

        apply_support_filter(&mut tree, 60.0).expect("valid threshold");

        // Find the (C,D) internal node via its support-as-name label "50".
        let node_id = tree.node_by_name("50").expect("(C,D) node should exist");
        let node = tree.node(node_id).unwrap();
        assert_eq!(
            node.length,
            Some(SUPPORT_FILTER_SENTINEL),
            "expected (C,D) node length to be masked to sentinel"
        );
    }

    /// `apply_support_filter` must reject NaN, negative, and infinite
    /// thresholds. Without this validation, `--support NaN` silently disabled
    /// the filter (no `support < threshold` comparisons succeed) and
    /// `--support -1` masked every internal node including those at full
    /// support.
    #[test]
    fn test_apply_support_filter_rejects_invalid_threshold() {
        let mut tree = tiny_tree();
        for bad in [f64::NAN, -1.0, f64::NEG_INFINITY, f64::INFINITY] {
            let result = apply_support_filter(&mut tree, bad);
            assert!(result.is_err(), "expected error for threshold {}", bad);
            let msg = result.err().unwrap().to_string();
            assert!(
                msg.contains("support filter must be a non-negative finite number"),
                "got: {}",
                msg
            );
        }
    }

    /// `apply_support_filter` must accept boundary values 0.0 and large finite
    /// values. `0.0` masks every internal node whose support is < 0 (none,
    /// since the default is 100.0); a large value masks all sub-full-support
    /// nodes.
    #[test]
    fn test_apply_support_filter_accepts_zero_threshold() {
        let mut tree = tiny_tree();
        apply_support_filter(&mut tree, 0.0).expect("0.0 is valid");
        // Threshold 0.0 means support < 0 is masked — no internal node has
        // negative support, so no node should be masked. Just verify the call
        // succeeds without altering the tree topology.
        assert!(tree.root().is_some());
    }

    #[test]
    fn test_leaf_dist_methods_match_root_dist() {
        let tree = tiny_tree();
        let (min, max, avg) = crate::phylo::tree::stat::leaf_depth_stats(&tree);
        assert_eq!(
            cut(&tree, Method::LeafDistMax(0.05)).unwrap(),
            cut(&tree, Method::RootDist(max - 0.05)).unwrap()
        );
        assert_eq!(
            cut(&tree, Method::LeafDistMin(0.05)).unwrap(),
            cut(&tree, Method::RootDist(min - 0.05)).unwrap()
        );
        assert_eq!(
            cut(&tree, Method::LeafDistAvg(0.05)).unwrap(),
            cut(&tree, Method::RootDist(avg - 0.05)).unwrap()
        );
    }

    #[test]
    fn test_leaf_dist_rejects_threshold_above_statistic() {
        let tree = tiny_tree();
        let (min, max, avg) = crate::phylo::tree::stat::leaf_depth_stats(&tree);
        for method in [
            Method::LeafDistMax(max + 0.01),
            Method::LeafDistMin(min + 0.01),
            Method::LeafDistAvg(avg + 0.01),
        ] {
            let err = cut(&tree, method).unwrap_err().to_string();
            assert!(err.contains("exceeds"), "unexpected error: {}", err);
        }
    }

    #[test]
    fn test_empty_tree_still_rejects_bad_parameters() {
        let tree = Tree::new();
        // The empty-tree shortcut must not hide an invalid threshold, depth, or K.
        assert!(cut(&tree, Method::Height(-1.0)).is_err());
        assert!(cut(&tree, Method::Height(f64::NAN)).is_err());
        assert!(cut(&tree, Method::Inconsistent(0.5, 1)).is_err());
        assert!(cut(&tree, Method::K(0)).is_err());
        // A valid method on an empty tree still yields an empty partition.
        assert_eq!(cut(&tree, Method::Height(0.5)).unwrap(), Partition::new());
    }

    #[test]
    fn test_validate_covers_every_scalar_parameter() {
        let tree = tiny_tree();
        assert!(validate_method(&tree, &Method::K(0)).is_err());
        assert!(validate_method(&tree, &Method::Height(-1.0)).is_err());
        assert!(validate_method(&tree, &Method::Inconsistent(0.5, 1)).is_err());
        assert!(validate_method(&tree, &Method::K(2)).is_ok());
    }
}

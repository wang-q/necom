use crate::phylo::node::NodeId;
use crate::phylo::tree::Tree;
use anyhow::Result;
use std::collections::HashMap;

/// Clade-size cut strategies (maximum, average, and median clade size).
pub mod clade;
/// cutreeDynamic-style dynamic tree cutting.
pub mod dynamic;
/// Hybrid dynamic cutting with a PAM reassignment stage.
pub mod hybrid;
/// Inconsistency-based edge cutting.
pub mod inconsistent;
/// Single-linkage edge cutting for dendrograms.
pub mod link;
/// Cut method names, validation, and typed dispatch values.
pub mod method;
/// Partition representation, representative selection, and output formatting.
pub mod partition;
pub mod scan;
/// Simple threshold cuts: K, height, root distance, clade, and leaf-distance methods.
pub mod simple;

pub use method::{Method, METHOD_NAMES};
pub use partition::{
    find_representative, format_clusters, format_scan_rows, partition_to_clusters,
    Cluster, Partition, RepMode,
};

use dynamic::cutree_dynamic_tree;
pub use dynamic::DynamicTreeOptions;
use hybrid::cutree_hybrid;
pub use hybrid::HybridOptions;

/// A fully resolved tree-cut request. Callers resolve their own options into
/// this type and let `dispatch_cut` execute the corresponding algorithm.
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
pub fn dispatch_cut(tree: &Tree, spec: CutSpec) -> Result<Partition> {
    match spec {
        CutSpec::DynamicTree(opts) => cutree_dynamic_tree(tree, opts),
        CutSpec::DynamicHybrid(opts) => cutree_hybrid(tree, opts),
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
pub fn cut(tree: &Tree, method: Method) -> Result<Partition> {
    if tree.is_empty() {
        return Ok(Partition::new());
    }

    match method {
        Method::K(k) => simple::cut_k(tree, k),
        Method::Height(h) => simple::cut_height(tree, h),
        Method::RootDist(d) => simple::cut_root_dist(tree, d),
        Method::MaxClade(t) => clade::cut_max_clade(tree, t),
        Method::AvgClade(t) => clade::cut_avg_clade(tree, t),
        Method::MedClade(t) => clade::cut_med_clade(tree, t),
        Method::SumBranch(t) => clade::cut_sum_branch(tree, t),
        Method::Inconsistent(t, d) => inconsistent::cut_inconsistent(tree, t, d),
        Method::SingleLinkage(t) => link::cut_single_linkage(tree, t),
    }
}

// --- Helpers ---

/// Compute max distance from each node to its leaves
pub(crate) fn compute_heights(
    tree: &Tree,
    root: NodeId,
) -> Result<HashMap<NodeId, f64>> {
    let mut heights = HashMap::new();
    let post_order = crate::phylo::tree::traversal::postorder(tree, root);

    for id in post_order {
        let node = tree
            .get_node(id)
            .ok_or_else(|| anyhow::anyhow!("node {} not found", id))?;
        if node.children.is_empty() {
            heights.insert(id, 0.0);
        } else {
            let mut max_h = 0.0;
            for &child in &node.children {
                let child_node = tree
                    .get_node(child)
                    .ok_or_else(|| anyhow::anyhow!("node {} not found", child))?;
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
    let mut part = Partition::new();
    let mut cluster_id = 0;

    for root in cluster_roots {
        cluster_id += 1;
        let leaves = crate::phylo::tree::stat::get_leaves(tree, root);
        for leaf in leaves {
            part.assignment.insert(leaf, cluster_id);
        }
    }

    part.num_clusters = cluster_id;
    Ok(part)
}

/// Branch length used to mask low-support edges.
///
/// Must be finite so that `Node::finite_length()` (used by stat/balance/query
/// modules) propagates it as-is rather than collapsing it to 0.0. The value
/// 1e20 is large enough to exceed any realistic cut threshold while staying
/// within the finite range (1e20 + 1e20 = 2e20, no overflow).
const SUPPORT_FILTER_SENTINEL: f64 = 1e20;

/// Mask low-support internal nodes by setting branch length to a sentinel
/// value that behaves as "effectively infinite" across all cut methods
/// (TreeCluster semantics).
///
/// Uses a finite sentinel (`SUPPORT_FILTER_SENTINEL`) rather than `f64::INFINITY`
/// because `Node::finite_length()` — used by `stat::compute_node_heights`,
/// `balance::compute_avg_clade_distances`, `query::get_height`, etc. — maps
/// non-finite lengths to `0.0`, which would silently disable the filter for
/// `avg-clade`/`inconsistent`/`dynamic`/`hybrid` cut methods.
pub fn apply_support_filter(tree: &mut Tree, threshold: f64) -> Result<()> {
    if !threshold.is_finite() || threshold < 0.0 {
        anyhow::bail!(
            "support filter must be a non-negative finite number, got {}",
            threshold
        );
    }

    let root = match tree.get_root() {
        Some(r) => r,
        None => return Ok(()),
    };

    // First pass: collect internal node IDs whose support is below the threshold.
    // A tree traversal is used instead of `0..tree.len()` so the function does not
    // rely on node IDs being contiguous. The root is skipped because it has no
    // parent edge to mask — masking its `length` field would be a meaningless no-op.
    let mut to_mask = Vec::new();
    let mut stack = Vec::new();
    if let Some(node) = tree.get_node(root) {
        for &child in &node.children {
            stack.push(child);
        }
    }
    while let Some(id) = stack.pop() {
        if let Some(node) = tree.get_node(id) {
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
        if let Some(node) = tree.get_node_mut(id) {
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
        let root_id = tree.get_root().expect("tree has root");
        assert!(tree.get_node(root_id).unwrap().length.is_none());

        apply_support_filter(&mut tree, 60.0).expect("valid threshold");

        let root = tree.get_node(root_id).unwrap();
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
        let node_id = tree
            .get_node_by_name("50")
            .expect("(C,D) node should exist");
        let node = tree.get_node(node_id).unwrap();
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
        assert!(tree.get_root().is_some());
    }
}

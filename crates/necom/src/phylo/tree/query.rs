use std::collections::{BTreeSet, HashMap};

use super::{Tree, Weighting};
use crate::error::{Error, Result};
use crate::phylo::node::{Node, NodeId};

/// Return the path from root to `id` (inclusive).
///
/// # Errors
///
/// Returns an error if `id` does not resolve, if the walk hits a cycle, or if
/// the node turns out to be detached from the root.
pub fn path_from_root(tree: &Tree, id: NodeId) -> Result<Vec<NodeId>> {
    let mut path = Vec::new();
    let mut current = id;
    let mut visited = BTreeSet::new();

    if tree.node(current).is_none() {
        return Err(Error::NodeNotFound { id: current });
    }

    loop {
        if !visited.insert(current) {
            return Err(Error::TreeInvariant(format!(
                "cycle detected on the path to the root at node {current}"
            )));
        }
        path.push(current);
        let node = tree
            .node(current)
            .ok_or(Error::NodeNotFound { id: current })?;
        match node.parent {
            Some(p) => current = p,
            None => break,
        }
    }

    path.reverse();
    // Validate root
    let root = tree.root.ok_or(Error::NoRoot)?;
    if path.first() != Some(&root) {
        return Err(Error::TreeInvariant(format!(
            "node {id} is detached from the root"
        )));
    }

    Ok(path)
}

/// Find Lowest Common Ancestor (LCA) of two nodes.
///
/// # Errors
///
/// Returns an error if either id does not resolve or is detached from the root.
pub fn common_ancestor(tree: &Tree, a: NodeId, b: NodeId) -> Result<NodeId> {
    let path_a = path_from_root(tree, a)?;
    let path_b = path_from_root(tree, b)?;

    let mut lca = None;

    for (u, v) in path_a.iter().zip(path_b.iter()) {
        if u == v {
            lca = Some(*u);
        } else {
            break;
        }
    }

    lca.ok_or_else(|| {
        Error::TreeInvariant(format!("nodes {a} and {b} share no common ancestor"))
    })
}

/// Find the Lowest Common Ancestor (LCA) of multiple nodes.
///
/// # Errors
///
/// Returns an error if `nodes` is empty, or if a node id does not resolve.
pub fn lca(tree: &Tree, nodes: &[NodeId]) -> Result<NodeId> {
    if nodes.is_empty() {
        return Err(Error::InvalidParameter(
            "the LCA of an empty node set is undefined".to_string(),
        ));
    }
    let mut lca = nodes[0];
    for &n in &nodes[1..] {
        lca = common_ancestor(tree, lca, n)?;
    }
    Ok(lca)
}

/// Calculate distance between two nodes.
/// Returns (weighted_distance, topological_distance).
///
/// # Errors
///
/// Returns an error if either id does not resolve, if the two nodes are not
/// connected through a common ancestor, or if a cycle is found on the path.
pub fn distance(tree: &Tree, a: NodeId, b: NodeId) -> Result<(f64, usize)> {
    let lca = common_ancestor(tree, a, b)?;

    let dist_to_lca = |start: NodeId, end: NodeId| -> Result<(f64, usize)> {
        let mut weighted = 0.0;
        let mut topo = 0;
        let mut curr = start;
        let mut visited = BTreeSet::new();

        while curr != end {
            if !visited.insert(curr) {
                return Err(Error::TreeInvariant(format!(
                    "cycle detected while measuring the distance to node {end} at {curr}"
                )));
            }
            let node = tree.node(curr).ok_or(Error::NodeNotFound { id: curr })?;
            weighted += node.finite_length();
            topo += 1;
            curr = node.parent.ok_or_else(|| {
                Error::TreeInvariant(format!(
                    "reached the root before node {end} (start was {start})"
                ))
            })?;
        }
        Ok((weighted, topo))
    };

    let (w1, t1) = dist_to_lca(a, lca)?;
    let (w2, t2) = dist_to_lca(b, lca)?;

    Ok((w1 + w2, t1 + t2))
}

/// Distance between two nodes in an explicit unit.
///
/// [`Weighting::Weighted`] returns the sum of branch lengths along the path;
/// [`Weighting::Unweighted`] returns the number of edges.
///
/// # Errors
///
/// Same as [`distance`].
pub fn node_distance_in(
    tree: &Tree,
    a: NodeId,
    b: NodeId,
    weighting: Weighting,
) -> Result<f64> {
    let (edge_sum, num_edges) = distance(tree, a, b)?;
    Ok(if weighting.is_weighted() {
        edge_sum
    } else {
        num_edges as f64
    })
}

/// Distance between two nodes.
///
/// The unit is decided once for the whole tree via
/// [`has_branch_lengths`](super::stat::has_branch_lengths): trees with any
/// non-root branch length use the sum of branch lengths, cladograms use the
/// number of edges. Loops should call [`node_distance_in`] with a
/// [`Weighting`] computed once, so that a single tree never mixes the two
/// units.
///
/// # Errors
///
/// Same as [`distance`].
pub fn node_distance(tree: &Tree, a: NodeId, b: NodeId) -> Result<f64> {
    node_distance_in(tree, a, b, Weighting::for_tree(tree))
}

/// Return the LCA of `nodes` when they form a monophyletic group.
///
/// `None` when the set is empty or the leaves under the LCA are not exactly
/// the leaves reachable from the input nodes. [`is_monophyletic`] and
/// [`is_clade`] are both defined through this, so the two can never disagree,
/// and `phylo::condense` takes the root from here instead of calling
/// `is_clade(&ids)` and then `lca(&ids)` on the same set — the LCA it needs is
/// already the answer.
pub(crate) fn clade_root(tree: &Tree, nodes: &[NodeId]) -> Option<NodeId> {
    if nodes.is_empty() {
        return None;
    }

    // 1. Find LCA
    let mut lca = nodes[0];
    for &n in &nodes[1..] {
        lca = common_ancestor(tree, lca, n).ok()?;
    }

    // 2. Get all leaves under LCA
    let lca_leaves: BTreeSet<NodeId> = crate::phylo::tree::stat::leaves(tree, lca)
        .into_iter()
        .collect();

    // 3. Get all leaves from input nodes
    let mut input_leaves = BTreeSet::new();
    for &n in nodes {
        for leaf in crate::phylo::tree::stat::leaves(tree, n) {
            input_leaves.insert(leaf);
        }
    }

    // 4. Compare
    (lca_leaves == input_leaves).then_some(lca)
}

/// Check if a set of nodes is monophyletic.
///
/// A set is monophyletic if the set of leaves in the subtree of their LCA
/// is exactly the same as the set of leaves reachable from the input nodes.
/// A single node is considered monophyletic with respect to itself; an empty
/// set is not monophyletic. For CLI use cases that require at least two nodes,
/// use [`is_clade`] instead.
pub fn is_monophyletic(tree: &Tree, nodes: &[NodeId]) -> bool {
    clade_root(tree, nodes).is_some()
}

/// Check if a set of nodes forms a clade.
///
/// A clade is a monophyletic group containing at least two nodes. This is
/// stricter than [`is_monophyletic`], which considers a single node (and an
/// empty set as non-monophyletic) monophyletic with respect to itself.
pub fn is_clade(tree: &Tree, nodes: &[NodeId]) -> bool {
    nodes.len() >= 2 && is_monophyletic(tree, nodes)
}

/// Collect IDs of all named leaves (children.is_empty() && name.is_some()) in
/// the subtree rooted at `id`, in document order.
pub fn named_leaves(tree: &Tree, id: NodeId) -> Vec<NodeId> {
    let mut result = Vec::new();
    for nid in tree.subtree(id) {
        if let Some(node) = tree.node(nid) {
            if node.children.is_empty() && node.name.is_some() {
                result.push(nid);
            }
        }
    }
    result
}

/// Get height of a node (max distance to any leaf in its subtree).
///
/// [`Weighting::Weighted`] sums branch lengths, [`Weighting::Unweighted`]
/// counts edges. `None` when `id` is missing or deleted.
pub fn height(tree: &Tree, id: NodeId, weighting: Weighting) -> Option<f64> {
    let weighted = weighting.is_weighted();
    let mut heights: HashMap<NodeId, f64> = HashMap::new();
    for node_id in tree.postorder(id) {
        if let Some(node) = tree.node(node_id) {
            if node.children.is_empty() {
                heights.insert(node_id, 0.0);
            } else {
                let h = node
                    .children
                    .iter()
                    .map(|&child| {
                        let dist = if weighted {
                            tree.node(child).map_or(0.0, |n| n.finite_length())
                        } else {
                            1.0
                        };
                        dist + heights.get(&child).copied().unwrap_or(0.0)
                    })
                    .fold(0.0, f64::max);
                heights.insert(node_id, h);
            }
        }
    }
    heights.get(&id).copied()
}

/// Count number of descendants (all nodes in subtree excluding self).
///
/// The counts are rebuilt by a postorder walk on every call, so asking for
/// many nodes is O(n) each time; the cost is a consequence of `Tree` not
/// caching subtree sizes.
pub fn count_descendants(tree: &Tree, id: NodeId) -> usize {
    let mut counts: HashMap<NodeId, usize> = HashMap::new();
    for node_id in tree.postorder(id) {
        if let Some(node) = tree.node(node_id) {
            let count = node
                .children
                .iter()
                .map(|&child| 1 + counts.get(&child).copied().unwrap_or(0))
                .sum();
            counts.insert(node_id, count);
        }
    }
    counts.get(&id).copied().unwrap_or(0)
}

/// Find nodes matching a predicate.
pub fn find_nodes<F>(tree: &Tree, predicate: F) -> Vec<NodeId>
where
    F: Fn(&Node) -> bool,
{
    tree.nodes
        .iter()
        .filter(|n| !n.deleted && predicate(n))
        .map(|n| n.id)
        .collect()
}

/// Get node ID by name. Returns first match.
pub fn node_by_name(tree: &Tree, name: &str) -> Option<NodeId> {
    tree.nodes
        .iter()
        .find(|n| !n.deleted && n.name.as_deref() == Some(name))
        .map(|n| n.id)
}

/// Find the medoid index among `ids` (min sum of pairwise branch-length distances).
///
/// Used by `cut::find_representative` for `--rep medoid` in `necom cut`.
pub(crate) fn tree_medoid(tree: &Tree, ids: &[NodeId]) -> Option<usize> {
    if ids.is_empty() {
        return None;
    }
    if ids.len() == 1 {
        return Some(0);
    }
    let mut min_sum_dist = f64::MAX;
    let mut best_idx = 0;
    for i in 0..ids.len() {
        let mut current_sum = 0.0;
        for j in 0..ids.len() {
            if i == j {
                continue;
            }
            let dist = distance(tree, ids[i], ids[j])
                .map(|(d, _)| d)
                .unwrap_or(f64::MAX);
            current_sum += dist;
        }
        if current_sum < min_sum_dist {
            min_sum_dist = current_sum;
            best_idx = i;
        }
    }
    Some(best_idx)
}

/// Lax-mode complement LCA: when the LCA of `specified_ids` equals `root_id`,
/// treat the unspecified leaves as the ingroup and return their LCA.
///
/// Returns `Some(comp_lca)` when the complement is non-empty and its LCA
/// differs from `root_id`; otherwise returns `None`.
pub(crate) fn lax_complement_lca(
    tree: &Tree,
    specified_ids: &BTreeSet<NodeId>,
    root_id: NodeId,
) -> Option<NodeId> {
    // Leaves under each specified node
    let mut specified_leaves = BTreeSet::new();
    for &id in specified_ids {
        let subtree = tree.subtree(id);
        for sub_id in subtree {
            if let Some(node) = tree.node(sub_id) {
                if node.children.is_empty() {
                    specified_leaves.insert(sub_id);
                }
            }
        }
    }

    let all_leaves: BTreeSet<NodeId> = tree.leaves().into_iter().collect();
    let complement_leaves: Vec<NodeId> =
        all_leaves.difference(&specified_leaves).cloned().collect();

    if complement_leaves.is_empty() {
        return None;
    }

    let mut comp_nodes = complement_leaves.clone();
    let mut comp_lca = comp_nodes.pop()?;
    for id in &comp_nodes {
        comp_lca = tree.common_ancestor(comp_lca, *id).ok()?;
    }

    if comp_lca == root_id {
        None
    } else {
        Some(comp_lca)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phylo::tree::Tree;

    #[test]
    fn node_distance_all_zero_lengths_uses_topology() {
        // All branch lengths are zero/normalized to None; distance should be edge count.
        // A -> internal -> root -> C is 3 edges.
        let tree = Tree::from_newick("((A:0.0,B:0.0):0.0,C:0.0);").unwrap();
        let a = tree.node_by_name("A").unwrap();
        let c = tree.node_by_name("C").unwrap();
        assert_eq!(node_distance(&tree, a, c).unwrap(), 3.0);
    }

    #[test]
    fn node_distance_tiny_length_stays_weighted() {
        // Any positive non-root branch length switches the whole tree to
        // weighted units, even when the resulting distances are tiny.
        let tree = Tree::from_newick("((A:1e-10,B:1e-10):1e-10,C:1e-10);").unwrap();
        let a = tree.node_by_name("A").unwrap();
        let c = tree.node_by_name("C").unwrap();
        let dist = node_distance(&tree, a, c).unwrap();
        assert!(
            (dist - 3e-10).abs() < 1e-15,
            "unexpected distance: {}",
            dist
        );
    }

    #[test]
    fn node_distance_in_forces_topology() {
        // An explicit unit overrides the tree-level decision.
        let tree = Tree::from_newick("((A:1,B:1):1,C:1);").unwrap();
        let a = tree.node_by_name("A").unwrap();
        let c = tree.node_by_name("C").unwrap();
        assert_eq!(
            node_distance_in(&tree, a, c, Weighting::Unweighted).unwrap(),
            3.0
        );
        assert!(
            (node_distance_in(&tree, a, c, Weighting::Weighted).unwrap() - 3.0).abs()
                < 1e-12
        );
    }

    #[test]
    fn node_distance_positive_lengths_use_weighted_sum() {
        // A-C path: A->internal (0.1) + internal->root (0.2) + root->C (0.3) = 0.6
        let tree = Tree::from_newick("((A:0.1,B:0.1):0.2,C:0.3);").unwrap();
        let a = tree.node_by_name("A").unwrap();
        let c = tree.node_by_name("C").unwrap();
        assert!((node_distance(&tree, a, c).unwrap() - 0.6).abs() < 1e-9);
    }

    #[test]
    fn node_distance_mixed_lengths() {
        // The tree has positive non-root lengths, so the whole tree uses
        // patristic units: A-C = 0.1 + 0.2 + 0.0 = 0.3, B-C = 0.0 + 0.2 + 0.0 = 0.2.
        let tree = Tree::from_newick("((A:0.1,B:0.0):0.2,C:0.0);").unwrap();
        let a = tree.node_by_name("A").unwrap();
        let b = tree.node_by_name("B").unwrap();
        let c = tree.node_by_name("C").unwrap();
        assert!((node_distance(&tree, a, c).unwrap() - 0.3).abs() < 1e-9);
        assert!((node_distance(&tree, b, c).unwrap() - 0.2).abs() < 1e-9);
    }

    #[test]
    fn count_descendants_excludes_self() {
        // Root of `((A,B),(C,D));` has six descendants: two cherries and four leaves.
        let tree = Tree::from_newick("((A,B),(C,D));").unwrap();
        let root = tree.root().unwrap();
        assert_eq!(count_descendants(&tree, root), 6);
        // Counting the root itself would make it `tree.len()`.
        assert_eq!(count_descendants(&tree, root) + 1, tree.len());
        // Leaves have no descendants.
        assert_eq!(count_descendants(&tree, tree.node_by_name("A").unwrap()), 0);
    }

    #[test]
    fn count_descendants_from_internal_node() {
        // `(((A,B),C),D);` — the ((A,B),C) clade holds four descendants.
        let tree = Tree::from_newick("(((A,B),C),D);").unwrap();
        let root = tree.root().unwrap();
        let clade = tree.node(root).unwrap().children[0];
        assert_eq!(count_descendants(&tree, clade), 4);
        let cherry = tree.node(clade).unwrap().children[0];
        assert_eq!(count_descendants(&tree, cherry), 2);
    }
}

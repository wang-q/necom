use std::collections::{BTreeSet, HashMap};

use super::Tree;
use crate::phylo::node::{Node, NodeId};

/// Return the path from root to `id` (inclusive).
///
/// # Errors
///
/// Returns an error if `id` does not resolve, if the walk hits a cycle, or if
/// the node turns out to be detached from the root.
pub fn get_path_from_root(tree: &Tree, id: NodeId) -> anyhow::Result<Vec<NodeId>> {
    let mut path = Vec::new();
    let mut current = id;
    let mut visited = BTreeSet::new();

    if tree.get_node(current).is_none() {
        anyhow::bail!("Node {} not found", current);
    }

    loop {
        if !visited.insert(current) {
            anyhow::bail!("cycle detected on path to root at node {}", current);
        }
        path.push(current);
        let node = tree.get_node(current).ok_or_else(|| {
            anyhow::anyhow!(
                "Node {} not found or deleted while building root path",
                current
            )
        })?;
        match node.parent {
            Some(p) => current = p,
            None => break,
        }
    }

    path.reverse();
    // Validate root
    let root = tree
        .root
        .ok_or_else(|| anyhow::anyhow!("Tree has no root"))?;
    if path.first() != Some(&root) {
        anyhow::bail!("Node is detached from root");
    }

    Ok(path)
}

/// Find Lowest Common Ancestor (LCA) of two nodes.
///
/// # Errors
///
/// Returns an error if either id does not resolve or is detached from the root.
pub fn get_common_ancestor(tree: &Tree, a: NodeId, b: NodeId) -> anyhow::Result<NodeId> {
    let path_a = get_path_from_root(tree, a)?;
    let path_b = get_path_from_root(tree, b)?;

    let mut lca = None;

    for (u, v) in path_a.iter().zip(path_b.iter()) {
        if u == v {
            lca = Some(*u);
        } else {
            break;
        }
    }

    lca.ok_or_else(|| {
        anyhow::anyhow!("Nodes are not in the same tree (no common ancestor)")
    })
}

/// Find the Lowest Common Ancestor (LCA) of multiple nodes.
///
/// # Errors
///
/// Returns an error if `nodes` is empty, or if a node id does not resolve.
pub fn get_lca(tree: &Tree, nodes: &[NodeId]) -> anyhow::Result<NodeId> {
    if nodes.is_empty() {
        anyhow::bail!("Cannot find LCA of empty node set");
    }
    let mut lca = nodes[0];
    for &n in &nodes[1..] {
        lca = get_common_ancestor(tree, lca, n)?;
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
pub fn get_distance(tree: &Tree, a: NodeId, b: NodeId) -> anyhow::Result<(f64, usize)> {
    let lca = get_common_ancestor(tree, a, b)?;

    let dist_to_lca = |start: NodeId, end: NodeId| -> anyhow::Result<(f64, usize)> {
        let mut weighted = 0.0;
        let mut topo = 0;
        let mut curr = start;
        let mut visited = BTreeSet::new();

        while curr != end {
            if !visited.insert(curr) {
                anyhow::bail!(
                    "cycle detected while computing distance to LCA at node {}",
                    curr
                );
            }
            let node = tree.get_node(curr).ok_or_else(|| {
                anyhow::anyhow!(
                    "Node {} not found or deleted while computing distance to LCA",
                    curr
                )
            })?;
            weighted += node.finite_length();
            topo += 1;
            curr = node.parent.ok_or_else(|| {
                anyhow::anyhow!(
                    "Reached root before finding LCA node {} (start was {})",
                    end,
                    start
                )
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
/// `weighted = true` returns the sum of branch lengths along the path;
/// `false` returns the number of edges.
///
/// # Errors
///
/// Same as [`get_distance`].
pub fn node_distance_in(
    tree: &Tree,
    a: NodeId,
    b: NodeId,
    weighted: bool,
) -> anyhow::Result<f64> {
    let (edge_sum, num_edges) = get_distance(tree, a, b)?;
    Ok(if weighted { edge_sum } else { num_edges as f64 })
}

/// Distance between two nodes.
///
/// The unit is decided once for the whole tree via
/// [`has_branch_lengths`](super::stat::has_branch_lengths): trees with any
/// non-root branch length use the sum of branch lengths, cladograms use the
/// number of edges. Loops should call [`node_distance_in`] with a unit
/// computed once, so that a single tree never mixes the two units.
///
/// # Errors
///
/// Same as [`get_distance`].
pub fn node_distance(tree: &Tree, a: NodeId, b: NodeId) -> anyhow::Result<f64> {
    let weighted = super::stat::has_branch_lengths(tree);
    node_distance_in(tree, a, b, weighted)
}

/// Check if a set of nodes is monophyletic.
///
/// A set is monophyletic if the set of leaves in the subtree of their LCA
/// is exactly the same as the set of leaves reachable from the input nodes.
/// A single node is considered monophyletic with respect to itself; an empty
/// set is not monophyletic. For CLI use cases that require at least two nodes,
/// use [`is_clade`] instead.
pub fn is_monophyletic(tree: &Tree, nodes: &[NodeId]) -> bool {
    if nodes.is_empty() {
        return false;
    }
    if nodes.len() == 1 {
        // A single node is monophyletic with respect to itself
        return true;
    }

    // 1. Find LCA
    let mut lca = nodes[0];
    for &n in &nodes[1..] {
        match get_common_ancestor(tree, lca, n) {
            Ok(anc) => lca = anc,
            Err(_) => return false, // Not in same tree
        }
    }

    // 2. Get all leaves under LCA
    let lca_leaves: BTreeSet<NodeId> = crate::phylo::tree::stat::get_leaves(tree, lca)
        .into_iter()
        .collect();

    // 3. Get all leaves from input nodes
    let mut input_leaves = BTreeSet::new();
    for &n in nodes {
        let leaves = crate::phylo::tree::stat::get_leaves(tree, n);
        for leaf in leaves {
            input_leaves.insert(leaf);
        }
    }

    // 4. Compare
    lca_leaves == input_leaves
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
pub fn get_named_leaves(tree: &Tree, id: NodeId) -> Vec<NodeId> {
    let mut result = Vec::new();
    for nid in tree.get_subtree(id) {
        if let Some(node) = tree.get_node(nid) {
            if node.children.is_empty() && node.name.is_some() {
                result.push(nid);
            }
        }
    }
    result
}

/// Get height of a node (max distance to any leaf in its subtree).
///
/// `None` when `id` is missing or deleted.
pub fn get_height(tree: &Tree, id: NodeId, weighted: bool) -> Option<f64> {
    let mut heights: HashMap<NodeId, f64> = HashMap::new();
    for node_id in tree.postorder(id) {
        if let Some(node) = tree.get_node(node_id) {
            if node.children.is_empty() {
                heights.insert(node_id, 0.0);
            } else {
                let h = node
                    .children
                    .iter()
                    .map(|&child| {
                        let dist = if weighted {
                            tree.get_node(child).map_or(0.0, |n| n.finite_length())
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
pub fn count_descendants(tree: &Tree, id: NodeId) -> usize {
    let mut counts: HashMap<NodeId, usize> = HashMap::new();
    for node_id in tree.postorder(id) {
        if let Some(node) = tree.get_node(node_id) {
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
pub fn get_node_by_name(tree: &Tree, name: &str) -> Option<NodeId> {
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
            let dist = get_distance(tree, ids[i], ids[j])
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
        let subtree = tree.get_subtree(id);
        for sub_id in subtree {
            if let Some(node) = tree.get_node(sub_id) {
                if node.children.is_empty() {
                    specified_leaves.insert(sub_id);
                }
            }
        }
    }

    let all_leaves: BTreeSet<NodeId> = tree.get_leaves().into_iter().collect();
    let complement_leaves: Vec<NodeId> =
        all_leaves.difference(&specified_leaves).cloned().collect();

    if complement_leaves.is_empty() {
        return None;
    }

    let mut comp_nodes = complement_leaves.clone();
    let mut comp_lca = comp_nodes.pop()?;
    for id in &comp_nodes {
        comp_lca = tree.get_common_ancestor(comp_lca, *id).ok()?;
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
        let a = tree.get_node_by_name("A").unwrap();
        let c = tree.get_node_by_name("C").unwrap();
        assert_eq!(node_distance(&tree, a, c).unwrap(), 3.0);
    }

    #[test]
    fn node_distance_tiny_length_stays_weighted() {
        // Any positive non-root branch length switches the whole tree to
        // weighted units, even when the resulting distances are tiny.
        let tree = Tree::from_newick("((A:1e-10,B:1e-10):1e-10,C:1e-10);").unwrap();
        let a = tree.get_node_by_name("A").unwrap();
        let c = tree.get_node_by_name("C").unwrap();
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
        let a = tree.get_node_by_name("A").unwrap();
        let c = tree.get_node_by_name("C").unwrap();
        assert_eq!(node_distance_in(&tree, a, c, false).unwrap(), 3.0);
        assert!((node_distance_in(&tree, a, c, true).unwrap() - 3.0).abs() < 1e-12);
    }

    #[test]
    fn node_distance_positive_lengths_use_weighted_sum() {
        // A-C path: A->internal (0.1) + internal->root (0.2) + root->C (0.3) = 0.6
        let tree = Tree::from_newick("((A:0.1,B:0.1):0.2,C:0.3);").unwrap();
        let a = tree.get_node_by_name("A").unwrap();
        let c = tree.get_node_by_name("C").unwrap();
        assert!((node_distance(&tree, a, c).unwrap() - 0.6).abs() < 1e-9);
    }

    #[test]
    fn node_distance_mixed_lengths() {
        // The tree has positive non-root lengths, so the whole tree uses
        // patristic units: A-C = 0.1 + 0.2 + 0.0 = 0.3, B-C = 0.0 + 0.2 + 0.0 = 0.2.
        let tree = Tree::from_newick("((A:0.1,B:0.0):0.2,C:0.0);").unwrap();
        let a = tree.get_node_by_name("A").unwrap();
        let b = tree.get_node_by_name("B").unwrap();
        let c = tree.get_node_by_name("C").unwrap();
        assert!((node_distance(&tree, a, c).unwrap() - 0.3).abs() < 1e-9);
        assert!((node_distance(&tree, b, c).unwrap() - 0.2).abs() < 1e-9);
    }

    #[test]
    fn count_descendants_excludes_self() {
        // Root of `((A,B),(C,D));` has six descendants: two cherries and four leaves.
        let tree = Tree::from_newick("((A,B),(C,D));").unwrap();
        let root = tree.get_root().unwrap();
        assert_eq!(count_descendants(&tree, root), 6);
        // Counting the root itself would make it `tree.len()`.
        assert_eq!(count_descendants(&tree, root) + 1, tree.len());
        // Leaves have no descendants.
        assert_eq!(
            count_descendants(&tree, tree.get_node_by_name("A").unwrap()),
            0
        );
    }

    #[test]
    fn count_descendants_from_internal_node() {
        // `(((A,B),C),D);` — the ((A,B),C) clade holds four descendants.
        let tree = Tree::from_newick("(((A,B),C),D);").unwrap();
        let root = tree.get_root().unwrap();
        let clade = tree.get_node(root).unwrap().children[0];
        assert_eq!(count_descendants(&tree, clade), 4);
        let cherry = tree.get_node(clade).unwrap().children[0];
        assert_eq!(count_descendants(&tree, cherry), 2);
    }
}

use super::{assign_clusters, compute_heights, ensure_threshold, Partition};
use crate::phylo::node::NodeId;
use crate::phylo::tree::Tree;
use anyhow::Result;

/// Cut tree into K clusters.
///
/// When `k` is greater than or equal to the number of leaves, every leaf
/// becomes its own cluster (no error is returned).
///
/// # Errors
///
/// Returns an error if `k` is zero, or if the tree has no root.
pub fn cut_k(tree: &Tree, k: usize) -> Result<Partition> {
    if k == 0 {
        anyhow::bail!("K must be >= 1");
    }

    let root = tree
        .get_root()
        .ok_or_else(|| anyhow::anyhow!("Tree has no root"))?;
    let leaves = crate::phylo::tree::stat::get_leaves(tree, root);
    let n_leaves = leaves.len();

    if k >= n_leaves {
        // Return all leaves as individual clusters
        let mut assignment = std::collections::HashMap::new();
        for (i, leaf) in leaves.into_iter().enumerate() {
            assignment.insert(leaf, i + 1);
        }
        return Partition::from_raw_assignment(assignment);
    }

    // Compute heights (distance from leaves) for all nodes
    // Assumes ultrametric-ish: height = max distance to any leaf
    let heights = compute_heights(tree, root)?;

    // Priority queue of (height, node_id)
    // We want to split the node with the largest height
    use std::cmp::Ordering;
    use std::collections::{BinaryHeap, HashSet};

    #[derive(PartialEq)]
    struct NodeHeight {
        h: f64,
        id: NodeId,
    }

    impl Eq for NodeHeight {}

    impl PartialOrd for NodeHeight {
        fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
            Some(self.cmp(other))
        }
    }

    impl Ord for NodeHeight {
        fn cmp(&self, other: &Self) -> Ordering {
            match self.h.partial_cmp(&other.h) {
                Some(Ordering::Equal) | None => self.id.cmp(&other.id),
                Some(order) => order,
            }
        }
    }

    // Nodes whose edge to their parent has been cut. A leaf belongs to the
    // nearest cut ancestor (or to the root when no ancestor was cut), so the
    // number of clusters is `1 + cuts` minus the clusters that lose all their
    // leaves when every child of their root is cut.
    let mut cut_children: HashSet<NodeId> = HashSet::new();
    let mut num_clusters = 1;

    let mut active_queue = BinaryHeap::new();
    active_queue.push(NodeHeight {
        h: heights[&root],
        id: root,
    });

    while num_clusters < k {
        let Some(top) = active_queue.pop() else {
            break;
        };
        let node = tree
            .get_node(top.id)
            .ok_or_else(|| anyhow::anyhow!("node {} not found", top.id))?;
        if node.children.is_empty() {
            continue;
        }
        if node.children.len() == 1 {
            // Unary nodes cannot increase the cluster count; descend through them.
            let child = node.children[0];
            active_queue.push(NodeHeight {
                h: heights[&child],
                id: child,
            });
            continue;
        }

        let children = node.children.clone();
        let needed = k - num_clusters;
        if children.len() - 1 <= needed {
            // Split the whole node: every child becomes a cluster of its own.
            num_clusters += children.len() - 1;
            for &child in &children {
                cut_children.insert(child);
                if tree
                    .get_node(child)
                    .map(|n| !n.children.is_empty())
                    .unwrap_or(false)
                {
                    active_queue.push(NodeHeight {
                        h: heights[&child],
                        id: child,
                    });
                }
            }
        } else {
            // Multifurcation would overshoot `k`: cut only as many child edges
            // as needed, preferring the tallest subtrees. The node itself keeps
            // the remaining children and stays a cluster.
            let mut kids = children;
            kids.sort_by(|&a, &b| {
                heights[&b]
                    .partial_cmp(&heights[&a])
                    .unwrap_or(Ordering::Equal)
                    .then(b.cmp(&a))
            });
            for &child in kids.iter().take(needed) {
                cut_children.insert(child);
            }
            break;
        }
    }

    let mut assignment = std::collections::HashMap::new();
    let mut next_cluster = 0usize;
    let mut stack = vec![(root, 0usize)];
    while let Some((node_id, cluster_id)) = stack.pop() {
        let node = tree
            .get_node(node_id)
            .ok_or_else(|| anyhow::anyhow!("node {} not found", node_id))?;
        if node.children.is_empty() {
            assignment.insert(node_id, cluster_id);
            continue;
        }
        for &child in node.children.iter().rev() {
            if cut_children.contains(&child) {
                next_cluster += 1;
                stack.push((child, next_cluster));
            } else {
                stack.push((child, cluster_id));
            }
        }
    }

    // Renumber from 1 so that the root cluster (id 0) and any cluster that lost
    // all of its leaves do not leave gaps. Sorting by the old id and bumping the
    // counter on every change gives the same ranks as a lookup in the sorted
    // distinct list, without an index that the assignment itself guarantees.
    let mut entries: Vec<_> = assignment.into_iter().collect();
    entries.sort_unstable_by_key(|&(_, cid)| cid);
    let mut new_id = 0;
    let mut previous: Option<usize> = None;
    for (_, cid) in entries.iter_mut() {
        if previous != Some(*cid) {
            new_id += 1;
            previous = Some(*cid);
        }
        *cid = new_id;
    }
    Partition::from_raw_assignment(entries.into_iter().collect())
}

/// Cut tree at specific height (distance from leaves)
///
/// # Errors
///
/// Returns an error if `h` is negative or not finite, or if the tree has no
/// root.
pub fn cut_height(tree: &Tree, h: f64) -> Result<Partition> {
    ensure_threshold("height", h)?;

    let root = tree
        .get_root()
        .ok_or_else(|| anyhow::anyhow!("Tree has no root"))?;
    let heights = compute_heights(tree, root)?;

    let mut clusters = Vec::new();
    let mut stack = vec![root];

    while let Some(node_id) = stack.pop() {
        let height = heights[&node_id];
        let node = tree
            .get_node(node_id)
            .ok_or_else(|| anyhow::anyhow!("node {} not found", node_id))?;

        if height <= h {
            // This node is below threshold, it forms a cluster
            clusters.push(node_id);
        } else {
            // Node is above threshold
            if node.children.is_empty() {
                // Leaf but height > h? Should not happen if h >= 0, as leaf height is 0.
                clusters.push(node_id);
            } else {
                // Continue down
                for &child in &node.children {
                    stack.push(child);
                }
            }
        }
    }

    assign_clusters(tree, clusters)
}

/// Cut tree at specific distance from root
///
/// # Errors
///
/// Returns an error if `d` is negative or not finite, or if the tree has no
/// root.
pub fn cut_root_dist(tree: &Tree, d: f64) -> Result<Partition> {
    ensure_threshold("root-dist", d)?;

    let root = tree
        .get_root()
        .ok_or_else(|| anyhow::anyhow!("Tree has no root"))?;

    // We traverse from root.
    // If current_dist + edge_len > d, then the edge strictly exceeds the threshold.
    // The child node represents the cluster (or rather, the subtree at child).
    // Note: If root itself is already beyond d (unlikely if d>0), then root is cluster?

    let mut clusters = Vec::new();
    let mut stack = vec![(root, 0.0)]; // id, current_dist

    while let Some((node_id, dist)) = stack.pop() {
        // If we are already past distance, this shouldn't happen with the logic below,
        // unless root starts past d.
        if dist > d {
            clusters.push(node_id);
            continue;
        }

        let node = tree
            .get_node(node_id)
            .ok_or_else(|| anyhow::anyhow!("node {} not found", node_id))?;

        if node.children.is_empty() {
            // Leaf reached before cut distance. It's a cluster.
            clusters.push(node_id);
        } else {
            for &child in &node.children {
                let child_node = tree
                    .get_node(child)
                    .ok_or_else(|| anyhow::anyhow!("node {} not found", child))?;
                let len = child_node.finite_length();
                let child_dist = dist + len;

                if child_dist > d {
                    // The edge to child strictly exceeds the threshold, so cut here
                    // and make 'child' the root of a new cluster.
                    clusters.push(child);
                } else {
                    // Still within distance, continue traversing
                    stack.push((child, child_dist));
                }
            }
        }
    }

    assign_clusters(tree, clusters)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cut::ClusterId;
    use std::collections::HashMap;

    fn parse_tree(nwk: &str) -> Tree {
        Tree::from_newick(nwk).expect("valid newick")
    }

    fn cluster_names(part: &Partition, tree: &Tree) -> Vec<Vec<String>> {
        let mut groups: HashMap<ClusterId, Vec<String>> = HashMap::new();
        for (&leaf_id, &cid) in &part.assignment {
            let name = tree
                .get_node(leaf_id)
                .and_then(|n| n.name.clone())
                .unwrap_or_else(|| format!("Node_{}", leaf_id));
            groups.entry(cid).or_default().push(name);
        }
        let mut clusters: Vec<Vec<String>> = groups.into_values().collect();
        for c in &mut clusters {
            c.sort();
        }
        clusters.sort();
        clusters
    }

    #[test]
    fn test_cut_height_rejects_bad_threshold() {
        let tree = parse_tree("((A:1,B:1):1,C:1);");
        for bad in [-1.0, f64::NAN, f64::INFINITY] {
            let err = cut_height(&tree, bad).unwrap_err().to_string();
            assert!(
                err.contains("height threshold must be a non-negative finite number"),
                "unexpected error for {}: {}",
                bad,
                err
            );
        }
    }

    #[test]
    fn test_cut_root_dist_rejects_bad_threshold() {
        let tree = parse_tree("((A:1,B:1):1,C:1);");
        for bad in [-0.5, f64::NAN, f64::NEG_INFINITY] {
            let err = cut_root_dist(&tree, bad).unwrap_err().to_string();
            assert!(
                err.contains("root-dist threshold must be a non-negative finite number"),
                "unexpected error for {}: {}",
                bad,
                err
            );
        }
    }

    #[test]
    fn test_cut_k_two_clusters() {
        // Tree: ((A:1,B:1):1,C:1);
        // K=2 should split at root, giving {A,B} and {C}
        let tree = parse_tree("((A:1,B:1):1,C:1);");
        let part = cut_k(&tree, 2).unwrap();
        let clusters = cluster_names(&part, &tree);
        assert_eq!(clusters, vec![vec!["A", "B"], vec!["C"]]);
    }

    #[test]
    fn test_cut_k_tie_break_deterministic() {
        // Symmetric tree: both immediate children of the root have the same height.
        // K=3 must deterministically split one of them; the node-id tie-breaker in
        // NodeHeight::cmp makes the larger-id child split first.
        // Tree: ((A:1,B:1):1,(C:1,D:1):1);
        let tree = parse_tree("((A:1,B:1):1,(C:1,D:1):1);");
        let part = cut_k(&tree, 3).unwrap();
        let clusters = cluster_names(&part, &tree);
        assert_eq!(clusters, vec![vec!["A", "B"], vec!["C"], vec!["D"]]);
    }

    #[test]
    fn test_cut_k_all_singletons() {
        let tree = parse_tree("((A:1,B:1):1,C:1);");
        let part = cut_k(&tree, 3).unwrap();
        let mut clusters = cluster_names(&part, &tree);
        clusters.sort();
        assert_eq!(clusters, vec![vec!["A"], vec!["B"], vec!["C"]]);
    }

    #[test]
    fn test_cut_height_all_singletons() {
        let tree = parse_tree("((A:1,B:1):1,C:1);");
        // h=0.5 cuts all internal nodes
        let part = cut_height(&tree, 0.5).unwrap();
        let mut clusters = cluster_names(&part, &tree);
        clusters.sort();
        assert_eq!(clusters, vec![vec!["A"], vec!["B"], vec!["C"]]);
    }

    #[test]
    fn test_cut_height_one_cluster() {
        let tree = parse_tree("((A:1,B:1):1,C:1);");
        // h=2.0 keeps root (height 2)
        let part = cut_height(&tree, 2.0).unwrap();
        let clusters = cluster_names(&part, &tree);
        assert_eq!(clusters, vec![vec!["A", "B", "C"]]);
    }

    #[test]
    fn test_cut_root_dist_two_clusters() {
        let tree = parse_tree("((A:1,B:1):1,C:1);");
        // d=0.5 cuts both edges from the root, so D=(A,B) and C become cluster roots.
        let part = cut_root_dist(&tree, 0.5).unwrap();
        let mut clusters = cluster_names(&part, &tree);
        clusters.sort();
        assert_eq!(clusters, vec![vec!["A", "B"], vec!["C"]]);
    }

    #[test]
    fn test_cut_root_dist_all_singletons() {
        let tree = parse_tree("((A:1,B:1):1,C:1);");
        // d=1.5 is beyond the A/B internal edges, so every leaf becomes its own cluster.
        let part = cut_root_dist(&tree, 1.5).unwrap();
        let mut clusters = cluster_names(&part, &tree);
        clusters.sort();
        assert_eq!(clusters, vec![vec!["A"], vec!["B"], vec!["C"]]);
    }

    #[test]
    fn test_cut_root_dist_exact_threshold() {
        // Tree: ((A:1,B:1):1,C:1);
        // d=1 exactly matches the root-to-D and root-to-C edges, so those edges
        // must NOT be cut. Traversal continues into D, where A/B edges (length 1)
        // still sum to 2 > 1 and are cut, giving three singleton clusters.
        let tree = parse_tree("((A:1,B:1):1,C:1);");
        let part = cut_root_dist(&tree, 1.0).unwrap();
        let mut clusters = cluster_names(&part, &tree);
        clusters.sort();
        assert_eq!(clusters, vec![vec!["A"], vec!["B"], vec!["C"]]);
    }

    #[test]
    fn test_cut_k_multifurcation_does_not_overshoot() {
        // A star has no bipartitions: cutting the root splits into all leaves at
        // once, which would overshoot k. The cut must take only the edges needed.
        let tree = parse_tree("(A:1,B:1,C:1,D:1,E:1);");
        let part = cut_k(&tree, 2).unwrap();
        assert_eq!(part.num_clusters(), 2);
        let clusters = cluster_names(&part, &tree);
        assert_eq!(clusters.len(), 2);
        assert_eq!(clusters.iter().map(|c| c.len()).sum::<usize>(), 5);
    }

    #[test]
    fn test_cut_k_zero_rejected() {
        let tree = parse_tree("(A,B);");
        assert!(cut_k(&tree, 0).is_err());
    }
}

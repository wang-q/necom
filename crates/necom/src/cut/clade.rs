use super::{assign_clusters, ensure_threshold, MethodKind, Partition};
use crate::error::{Error, Result};
use crate::phylo::tree::Tree;
use std::collections::HashMap;

/// TreeCluster: Max pairwise distance in clade <= threshold
///
/// # Errors
///
/// Returns an error if `threshold` is negative or not finite.
pub fn cut_max_clade(tree: &Tree, threshold: f64) -> Result<Partition> {
    ensure_threshold(MethodKind::MaxClade.name(), threshold)?;

    let root = tree.root().ok_or(Error::NoRoot)?;

    // We need to compute diameters Bottom-Up.
    // Diameter of T(u) is max(Diameter(T(v)), Diameter(T(w)), MaxPathPassingThrough(u))
    // MaxPathPassingThrough(u) = Sum of two largest (MaxDepth(child) + len(u->child)).

    let mut cluster_roots = Vec::new();
    let mut diameters = HashMap::new();
    let mut max_depths = HashMap::new(); // Max distance from u to descendant leaf

    // Post-order for calculation
    let post_order = crate::phylo::tree::traversal::postorder(tree, root);

    for id in post_order {
        let node = tree.node(id).ok_or(Error::NodeNotFound { id })?;
        if node.children.is_empty() {
            max_depths.insert(id, 0.0);
            diameters.insert(id, 0.0);
        } else {
            let mut depths = Vec::new();
            let mut child_diams = Vec::new();

            for &child in &node.children {
                let child_node =
                    tree.node(child).ok_or(Error::NodeNotFound { id: child })?;
                let len = child_node.finite_length();
                let d = max_depths[&child];
                depths.push(d + len);
                child_diams.push(diameters[&child]);
            }

            // Max depth
            let my_max_depth = depths.iter().cloned().fold(0.0, f64::max);
            max_depths.insert(id, my_max_depth);

            // Diameter
            // 1. Max of children diameters
            let max_child_diam = child_diams.iter().cloned().fold(0.0, f64::max);

            // 2. Path through u: Sum of two largest depths
            let mut sorted_depths = depths;
            sorted_depths.sort_by(|a, b| b.total_cmp(a));
            let path_thru_u = if sorted_depths.len() >= 2 {
                sorted_depths[0] + sorted_depths[1]
            } else {
                0.0
            };

            let my_diam = max_child_diam.max(path_thru_u);
            diameters.insert(id, my_diam);
        }
    }

    // Top-Down to pick maximal clusters
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        let d = diameters[&id];
        if d <= threshold {
            cluster_roots.push(id);
        } else {
            let node = tree.node(id).ok_or(Error::NodeNotFound { id })?;
            for &child in &node.children {
                stack.push(child);
            }
        }
    }

    assign_clusters(tree, cluster_roots)
}

/// Cut tree where average pairwise distance in cluster <= threshold.
///
/// # Errors
///
/// Returns an error if `threshold` is negative or not finite.
pub fn cut_avg_clade(tree: &Tree, threshold: f64) -> Result<Partition> {
    ensure_threshold(MethodKind::AvgClade.name(), threshold)?;

    let root = tree.root().ok_or(Error::NoRoot)?;

    // 1. Compute avg distances
    let avg_dists = crate::phylo::tree::stat::compute_avg_clade_distances(tree);

    // 2. Top-down greedy cut
    let mut clusters = Vec::new();
    let mut stack = vec![root];

    while let Some(node_id) = stack.pop() {
        let avg_dist = *avg_dists.get(&node_id).unwrap_or(&0.0);

        if avg_dist <= threshold {
            clusters.push(node_id);
        } else {
            // Split
            if let Some(node) = tree.node(node_id) {
                if node.children.is_empty() {
                    clusters.push(node_id);
                } else {
                    for &child in &node.children {
                        stack.push(child);
                    }
                }
            }
        }
    }

    assign_clusters(tree, clusters)
}

/// Cut tree based on median pairwise distance in clade.
///
/// # Errors
///
/// Returns an error if `threshold` is negative or not finite.
pub fn cut_median_clade(tree: &Tree, threshold: f64) -> Result<Partition> {
    ensure_threshold(MethodKind::MedClade.name(), threshold)?;

    let root = tree.root().ok_or(Error::NoRoot)?;
    let mut clusters = Vec::new();

    // Bottom-up pass via post-order traversal.
    let post_order = crate::phylo::tree::traversal::postorder(tree, root);

    // Map NodeId -> (LeafDists, PairDists)
    // LeafDists: sorted list of distances from leaves to current node
    // PairDists: sorted list of all pairwise distances in subtree
    // Using simple Vec and sorting for now. Merging sorted lists is better but more code.
    struct NodeStat {
        leaf_dists: Vec<f64>,
        pair_dists: Vec<f64>,
        median: f64,
    }

    // The arena is dense, so `NodeId::index()` is the subscript. One vector
    // beats a hash per lookup; `None` means "not computed yet", which the
    // post-order can only hit on a malformed tree.
    let mut stats: Vec<Option<NodeStat>> =
        (0..tree.slot_count()).map(|_| None).collect();

    for &u in &post_order {
        let node = tree.node(u).ok_or(Error::NodeNotFound { id: u })?;
        if node.children.is_empty() {
            // Leaf
            stats[u.index()] = Some(NodeStat {
                leaf_dists: vec![0.0],
                pair_dists: Vec::new(),
                median: 0.0,
            });
        } else {
            // Merge children
            let mut my_leaf_dists = Vec::new();
            let mut my_pair_dists = Vec::new();

            // 1. Update leaf distances and accumulate pair distances from subtrees
            let mut child_leaf_dists_list = Vec::new();

            for &v in &node.children {
                let child_stat = stats[v.index()].as_ref().ok_or_else(|| {
                    Error::TreeInvariant(format!(
                        "missing subtree statistics for node {v}"
                    ))
                })?;
                let len = tree
                    .node(v)
                    .ok_or(Error::NodeNotFound { id: v })?
                    .finite_length();

                // Add child's pair dists
                my_pair_dists.extend_from_slice(&child_stat.pair_dists);

                // Shift child's leaf dists by edge length
                let shifted_leaf_dists: Vec<f64> =
                    child_stat.leaf_dists.iter().map(|d| d + len).collect();
                child_leaf_dists_list.push(shifted_leaf_dists.clone());
                my_leaf_dists.extend(shifted_leaf_dists);
            }

            // 2. Compute cross distances between subtrees
            for i in 0..child_leaf_dists_list.len() {
                for j in (i + 1)..child_leaf_dists_list.len() {
                    let list_a = &child_leaf_dists_list[i];
                    let list_b = &child_leaf_dists_list[j];

                    // Cross product: O(La * Lb)
                    for &da in list_a {
                        for &db in list_b {
                            my_pair_dists.push(da + db);
                        }
                    }
                }
            }

            // 3. Compute median
            if my_pair_dists.is_empty() {
                stats[u.index()] = Some(NodeStat {
                    leaf_dists: my_leaf_dists,
                    pair_dists: my_pair_dists,
                    median: 0.0,
                });
            } else {
                // Sort to find median
                my_pair_dists.sort_unstable_by(|a, b| a.total_cmp(b));

                let mid = my_pair_dists.len() / 2;
                let median = if my_pair_dists.len() % 2 == 1 {
                    my_pair_dists[mid]
                } else {
                    (my_pair_dists[mid - 1] + my_pair_dists[mid]) / 2.0
                };

                stats[u.index()] = Some(NodeStat {
                    leaf_dists: my_leaf_dists,
                    pair_dists: my_pair_dists,
                    median,
                });
            }
        }
    }

    // Top-down selection
    let mut queue = std::collections::VecDeque::new();
    queue.push_back(root);

    while let Some(u) = queue.pop_front() {
        let stat = stats[u.index()].as_ref().ok_or_else(|| {
            Error::TreeInvariant(format!("missing subtree statistics for node {u}"))
        })?;
        if stat.median <= threshold {
            clusters.push(u);
        } else {
            if let Some(node) = tree.node(u) {
                for &child in &node.children {
                    queue.push_back(child);
                }
            }
        }
    }

    assign_clusters(tree, clusters)
}

/// Cut tree based on sum of branch lengths in clade.
///
/// # Errors
///
/// Returns an error if `threshold` is negative or not finite.
pub fn cut_sum_branch(tree: &Tree, threshold: f64) -> Result<Partition> {
    ensure_threshold(MethodKind::SumBranch.name(), threshold)?;

    let root = tree.root().ok_or(Error::NoRoot)?;
    let mut clusters = Vec::new();

    // Subtree branch-length sum per node, indexed by `NodeId::index()`.
    let mut sums: Vec<Option<f64>> = vec![None; tree.slot_count()];

    // Post-order traversal for bottom-up calculation
    let post_order = crate::phylo::tree::traversal::postorder(tree, root);

    for &u in &post_order {
        let node = tree.node(u).ok_or(Error::NodeNotFound { id: u })?;
        if node.children.is_empty() {
            // Leaf has 0 internal branch length
            sums[u.index()] = Some(0.0);
        } else {
            let mut sum = 0.0;
            for &v in &node.children {
                let child_sum = sums[v.index()].ok_or_else(|| {
                    Error::TreeInvariant(format!("missing subtree sums for node {v}"))
                })?;
                let len = tree
                    .node(v)
                    .ok_or(Error::NodeNotFound { id: v })?
                    .finite_length();
                sum += child_sum + len;
            }
            sums[u.index()] = Some(sum);
        }
    }

    // Top-down selection
    let mut queue = std::collections::VecDeque::new();
    queue.push_back(root);

    while let Some(u) = queue.pop_front() {
        let sum = sums[u.index()].ok_or_else(|| {
            Error::TreeInvariant(format!("missing subtree sums for node {u}"))
        })?;
        if sum <= threshold {
            clusters.push(u);
        } else {
            if let Some(node) = tree.node(u) {
                for &child in &node.children {
                    queue.push_back(child);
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
    use crate::phylo::tree::Tree;
    use std::collections::HashMap;

    fn parse_tree(nwk: &str) -> Tree {
        Tree::from_newick(nwk).expect("valid newick")
    }

    fn cluster_names(part: &Partition, tree: &Tree) -> Vec<Vec<String>> {
        let mut groups: HashMap<ClusterId, Vec<String>> = HashMap::new();
        for (&leaf_id, &cid) in &part.assignment {
            let name = tree
                .node(leaf_id)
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
    fn test_cut_clade_rejects_bad_threshold() {
        let tree = parse_tree("((A:0.1,B:0.1):0.4,C:0.5);");
        let cases: [(&str, Result<Partition>); 4] = [
            ("max_clade", cut_max_clade(&tree, f64::NAN)),
            ("avg_clade", cut_avg_clade(&tree, -1.0)),
            ("med_clade", cut_median_clade(&tree, f64::NAN)),
            ("sum_branch", cut_sum_branch(&tree, -0.1)),
        ];
        for (name, result) in cases {
            let err = result.unwrap_err().to_string();
            assert!(
                err.contains(&format!(
                    "{} threshold must be a non-negative finite number",
                    name
                )),
                "unexpected error for {}: {}",
                name,
                err
            );
        }
    }

    #[test]
    fn test_cut_max_clade() {
        // Tree: ((A:0.1,B:0.1):0.4,C:0.5);
        // Max pairwise distance at root = 1.0 (A-C, B-C).
        let tree = parse_tree("((A:0.1,B:0.1):0.4,C:0.5);");

        let part_low = cut_max_clade(&tree, 0.5).unwrap();
        assert_eq!(
            cluster_names(&part_low, &tree),
            vec![vec!["A", "B"], vec!["C"]]
        );

        let part_high = cut_max_clade(&tree, 1.0).unwrap();
        assert_eq!(cluster_names(&part_high, &tree), vec![vec!["A", "B", "C"]]);
    }

    #[test]
    fn test_cut_avg_clade() {
        // Tree: ((A:0.1,B:0.1):0.4,C:0.5);
        // Avg pairwise distance at root = (0.2 + 1.0 + 1.0) / 3 = 0.733...
        let tree = parse_tree("((A:0.1,B:0.1):0.4,C:0.5);");

        let part_low = cut_avg_clade(&tree, 0.7).unwrap();
        assert_eq!(
            cluster_names(&part_low, &tree),
            vec![vec!["A", "B"], vec!["C"]]
        );

        let part_high = cut_avg_clade(&tree, 0.8).unwrap();
        assert_eq!(cluster_names(&part_high, &tree), vec![vec!["A", "B", "C"]]);
    }

    #[test]
    fn test_cut_sum_branch() {
        // Tree: ((A:0.1,B:0.1):0.4,C:0.5);
        // Sum of branch lengths at root = 0.1 + 0.1 + 0.4 + 0.5 = 1.1.
        let tree = parse_tree("((A:0.1,B:0.1):0.4,C:0.5);");

        let part_low = cut_sum_branch(&tree, 1.0).unwrap();
        assert_eq!(
            cluster_names(&part_low, &tree),
            vec![vec!["A", "B"], vec!["C"]]
        );

        let part_high = cut_sum_branch(&tree, 1.2).unwrap();
        assert_eq!(cluster_names(&part_high, &tree), vec![vec!["A", "B", "C"]]);
    }

    #[test]
    fn test_cut_median_clade() {
        // Tree: ((A:0.1,B:0.1):0.4,C:0.5);
        // Pairwise distances: 0.2, 1.0, 1.0 -> median = 1.0.
        let tree = parse_tree("((A:0.1,B:0.1):0.4,C:0.5);");

        let part_low = cut_median_clade(&tree, 0.5).unwrap();
        assert_eq!(
            cluster_names(&part_low, &tree),
            vec![vec!["A", "B"], vec!["C"]]
        );

        let part_high = cut_median_clade(&tree, 1.0).unwrap();
        assert_eq!(cluster_names(&part_high, &tree), vec![vec!["A", "B", "C"]]);
    }
}

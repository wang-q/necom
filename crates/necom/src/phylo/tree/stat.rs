use super::{Tree, Weighting};
use crate::phylo::node::NodeId;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet};

/// Get IDs of all leaves in subtree rooted at `id`, in document order
/// (left to right in the Newick string).
pub fn leaves(tree: &Tree, id: NodeId) -> Vec<NodeId> {
    let mut leaves = Vec::new();
    let mut stack = vec![id];

    while let Some(curr) = stack.pop() {
        if let Some(node) = tree.node(curr) {
            if node.children.is_empty() {
                leaves.push(curr);
            } else {
                // Push in reverse so the stack pops children in document order.
                for &child in node.children.iter().rev() {
                    stack.push(child);
                }
            }
        }
    }
    leaves
}

/// Get names of all leaves in subtree, in document order.
pub fn leaf_names(tree: &Tree, id: NodeId) -> Vec<Option<&str>> {
    leaves(tree, id)
        .into_iter()
        .map(|leaf_id| tree.node(leaf_id).and_then(|n| n.name.as_deref()))
        .collect()
}

/// Return all node names in the tree, in document order.
pub fn names(tree: &Tree) -> Vec<&str> {
    let Some(root) = tree.root() else {
        return Vec::new();
    };
    super::traversal::preorder(tree, root)
        .into_iter()
        .filter_map(|id| tree.node(id).and_then(|n| n.name.as_deref()))
        .collect()
}

/// Return a map from node name to node ID.
///
/// A duplicated name maps to the first node that carries it, matching
/// [`Tree::node_by_name`].
pub fn name_id(tree: &Tree) -> BTreeMap<String, NodeId> {
    let mut map = BTreeMap::new();
    for node in tree.nodes.iter().filter(|n| !n.deleted) {
        if let Some(name) = &node.name {
            map.entry(name.clone()).or_insert(node.id);
        }
    }
    map
}

/// Return the set of node names that appear more than once in the tree.
pub fn duplicate_names(tree: &Tree) -> HashSet<String> {
    let mut counts = HashMap::new();
    for node in &tree.nodes {
        if node.deleted {
            continue;
        }
        if let Some(name) = &node.name {
            *counts.entry(name.clone()).or_insert(0usize) += 1;
        }
    }
    counts
        .into_iter()
        .filter(|(_, count)| *count > 1)
        .map(|(name, _)| name)
        .collect()
}

/// Return a map from node ID to property value for a given key.
pub fn property_values(tree: &Tree, key: &str) -> BTreeMap<NodeId, String> {
    tree.nodes
        .iter()
        .filter(|n| !n.deleted)
        .filter_map(|n| {
            n.properties
                .as_ref()
                .and_then(|props| props.get(key))
                .map(|v| (n.id, v.clone()))
        })
        .collect()
}

/// Return the node ID with the longest edge length.
pub fn node_with_longest_edge(tree: &Tree) -> Option<NodeId> {
    let root_id = tree.root();
    tree.nodes
        .iter()
        .filter(|n| !n.deleted)
        .filter(|n| root_id.map(|r| n.id != r).unwrap_or(true))
        .max_by(|a, b| {
            // Treat non-finite lengths as 0.0 so they are never selected as the longest edge.
            let len_a = a.finite_length();
            let len_b = b.finite_length();
            match len_a.total_cmp(&len_b) {
                std::cmp::Ordering::Equal => {
                    // Tie-breaking: prefer internal nodes over leaves
                    let a_internal = !a.children.is_empty();
                    let b_internal = !b.children.is_empty();
                    if a_internal && !b_internal {
                        std::cmp::Ordering::Greater
                    } else if !a_internal && b_internal {
                        std::cmp::Ordering::Less
                    } else {
                        std::cmp::Ordering::Equal
                    }
                }
                ord => ord,
            }
        })
        .map(|n| n.id)
}

/// Check if tree is binary (all internal nodes have degree 2).
pub fn is_binary(tree: &Tree) -> bool {
    tree.nodes
        .iter()
        .all(|n| n.deleted || n.children.is_empty() || n.children.len() == 2)
}

/// Check whether the tree is "rooted" in the `nwk stat` sense: its root has
/// exactly two children.
///
/// This is a structural heuristic, not the phylogenetic notion of a rooted
/// tree: a multifurcating root is reported as unrooted even though the tree is
/// still directed.
pub fn is_rooted(tree: &Tree) -> bool {
    if let Some(root_id) = tree.root() {
        if let Some(node) = tree.node(root_id) {
            return node.children.len() == 2;
        }
    }
    false
}

/// Check whether the tree has any non-root branch lengths.
///
/// The root node's length has no parent edge, so it is ignored. Distance
/// calculations and visualization commands use this to decide between
/// patristic and topological units.
pub fn has_branch_lengths(tree: &Tree) -> bool {
    if let Some(root) = tree.root() {
        let ids = tree.preorder(root);
        ids.iter().any(|&id| {
            id != root
                && tree
                    .node(id)
                    .map(|n| n.finite_length() > 0.0)
                    .unwrap_or(false)
        })
    } else {
        false
    }
}

/// Calculate diameter (longest path between any two nodes).
///
/// [`Weighting::Weighted`] sums branch lengths, [`Weighting::Unweighted`]
/// counts edges. `None` for an empty tree.
pub fn diameter(tree: &Tree, weighting: Weighting) -> Option<f64> {
    let weighted = weighting.is_weighted();
    #[derive(Clone, Copy)]
    struct Dist(f64);

    impl PartialEq for Dist {
        fn eq(&self, other: &Self) -> bool {
            self.0.total_cmp(&other.0) == std::cmp::Ordering::Equal
        }
    }

    impl Eq for Dist {}

    impl Ord for Dist {
        fn cmp(&self, other: &Self) -> std::cmp::Ordering {
            self.0.total_cmp(&other.0)
        }
    }

    impl PartialOrd for Dist {
        fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
            Some(self.cmp(other))
        }
    }

    let root = tree.root()?;

    let get_furthest = |start: NodeId| -> (NodeId, f64) {
        let mut dist = HashMap::new();
        let mut heap = BinaryHeap::new();

        dist.insert(start, 0.0);
        heap.push((Reverse(Dist(0.0)), start));

        while let Some((Reverse(Dist(d)), u)) = heap.pop() {
            if dist.get(&u).map(|&cur| cur < d).unwrap_or(false) {
                continue;
            }

            let Some(node) = tree.node(u) else {
                continue;
            };
            let mut neighbors = node.children.clone();
            if let Some(p) = node.parent {
                neighbors.push(p);
            }

            for v in neighbors {
                let weight = if weighted {
                    if let (Some(v_node), Some(u_node)) = (tree.node(v), tree.node(u)) {
                        if v_node.parent == Some(u) {
                            v_node.finite_length()
                        } else {
                            u_node.finite_length()
                        }
                    } else {
                        0.0
                    }
                } else {
                    1.0
                };

                let new_dist = d + weight;
                let is_shorter = dist.get(&v).map(|&old| new_dist < old).unwrap_or(true);
                if is_shorter {
                    dist.insert(v, new_dist);
                    heap.push((Reverse(Dist(new_dist)), v));
                }
            }
        }

        dist.into_iter()
            .max_by(|(_, a), (_, b)| a.total_cmp(b))
            .unwrap_or((start, 0.0))
    };

    let (node_a, _) = get_furthest(root);
    let (_, diam) = get_furthest(node_a);
    Some(diam)
}

/// Compute height of each node (max distance to a leaf in its subtree).
///
/// Returns an empty map when the tree has no root, i.e. for an empty tree: a
/// caller that treats "empty tree" as "nothing to do" must not have to handle
/// an error here.
pub fn compute_node_heights(tree: &Tree) -> BTreeMap<NodeId, f64> {
    match tree.root() {
        // One implementation, two shapes: this keeps the public `BTreeMap`
        // (deterministic iteration) and collects once.
        Some(root) => node_heights_from(tree, root).into_iter().collect(),
        None => BTreeMap::new(),
    }
}

/// Compute the height of every node in the subtree rooted at `root`.
///
/// Height is the largest sum of edge lengths from the node down to one of its
/// leaves, with leaves at `0.0`. This is the single implementation behind
/// [`compute_node_heights`] and the height-driven `cut` strategies
/// (`cut_k`, `cut_height`); they used to keep separate copies that differed in
/// return type and error behaviour.
///
/// A child id that no longer resolves contributes `0.0` and is skipped. On a
/// tree read through `Tree` this cannot happen — the previous `cut` copy
/// returned `NodeNotFound` from here, a branch no valid tree could reach.
pub(crate) fn node_heights_from(tree: &Tree, root: NodeId) -> HashMap<NodeId, f64> {
    let mut heights: HashMap<NodeId, f64> = HashMap::new();

    for id in super::traversal::postorder(tree, root) {
        let Some(node) = tree.node(id) else {
            continue;
        };
        let height = if node.children.is_empty() {
            0.0
        } else {
            node.children
                .iter()
                .map(|&child| {
                    heights.get(&child).copied().unwrap_or(0.0)
                        + tree.node(child).map_or(0.0, |n| n.finite_length())
                })
                .fold(0.0, f64::max)
        };
        heights.insert(id, height);
    }

    heights
}

/// Calculate inconsistency index for each node.
pub fn calculate_inconsistency(
    tree: &Tree,
    heights: &BTreeMap<NodeId, f64>,
    depth: usize,
) -> HashMap<NodeId, f64> {
    super::balance::calculate_inconsistency(tree, heights, depth)
}

/// Count the number of cherries (pairs of sibling leaves) in the tree.
pub fn cherries(tree: &Tree) -> usize {
    super::balance::cherries(tree)
}

/// Compute the Sackin index (sum of leaf depths).
pub fn sackin(tree: &Tree) -> Option<f64> {
    super::balance::sackin(tree)
}

/// Compute the Colless index (sum of |left - right| subtree sizes).
pub fn colless(tree: &Tree) -> Option<f64> {
    super::balance::colless(tree)
}

/// Compute average clade distances for each internal node.
pub fn compute_avg_clade_distances(tree: &Tree) -> BTreeMap<NodeId, f64> {
    super::balance::compute_avg_clade_distances(tree)
}

/// Compute cumulative branch-length distance from root to each node.
pub fn compute_root_distances(tree: &Tree) -> BTreeMap<NodeId, f64> {
    let mut dists = BTreeMap::new();
    if let Some(root) = tree.root() {
        let mut stack = vec![(root, 0.0)];
        while let Some((node_id, d)) = stack.pop() {
            dists.insert(node_id, d);
            if let Some(node) = tree.node(node_id) {
                for &child in &node.children {
                    let len = tree.node(child).map_or(0.0, |n| n.finite_length());
                    stack.push((child, d + len));
                }
            }
        }
    }
    dists
}

/// Return (min, max, avg) root-to-leaf distances. Empty tree returns (0, 0, 0).
pub fn leaf_depth_stats(tree: &Tree) -> (f64, f64, f64) {
    let root_dists = compute_root_distances(tree);
    let mut depths = Vec::new();
    for (id, dist) in root_dists {
        if let Some(node) = tree.node(id) {
            if node.children.is_empty() {
                depths.push(dist);
            }
        }
    }
    if depths.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    let min = depths.iter().fold(f64::INFINITY, |a, &b| a.min(b));
    let max = depths.iter().fold(f64::NEG_INFINITY, |a, &b| a.max(b));
    let avg = depths.iter().sum::<f64>() / depths.len() as f64;
    (min, max, avg)
}

/// Coarse classification of a tree by its branch-length decoration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum TreeType {
    /// No edge has a length (all edges undecorated).
    Cladogram,
    /// All (or all-but-one, for the root) edges have a length.
    Phylogram,
    /// Mixed decorated/undecorated edges.
    Neither,
}

impl TreeType {
    /// Lowercase label used in `necom nwk stat` output.
    pub fn as_str(self) -> &'static str {
        match self {
            TreeType::Cladogram => "cladogram",
            TreeType::Phylogram => "phylogram",
            TreeType::Neither => "neither",
        }
    }
}

/// Aggregate statistics for a single tree, as reported by `necom nwk stat`.
///
/// `#[non_exhaustive]`: a new statistic is an additive change, and a caller that
/// builds one by hand would break on it.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct TreeSummary {
    /// Number of nodes reachable from the root (excluding soft-deleted nodes);
    /// unlike [`Tree::len`](crate::phylo::Tree::len), detached nodes are not counted.
    pub nodes: usize,
    /// Number of leaf nodes.
    pub leaves: usize,
    /// Number of internal nodes with exactly two children.
    pub dichotomies: usize,
    /// Number of leaves carrying a label.
    pub leaf_labels: usize,
    /// Number of internal nodes carrying a label.
    pub internal_labels: usize,
    /// Number of edges with a branch length.
    pub edges_with_length: usize,
    /// Number of edges without a branch length.
    pub edges_without_length: usize,
    /// Number of cherries (sibling leaf pairs).
    pub cherries: usize,
    /// Sackin index (sum of leaf depths), if the tree has a root.
    pub sackin: Option<f64>,
    /// Colless index, if the tree has a root.
    pub colless: Option<f64>,
    /// True when the root node has exactly two children.
    pub is_rooted: bool,
    /// Classification based on branch-length decoration.
    pub tree_type: TreeType,
}

impl TreeSummary {
    /// Return the TSV header used by `necom nwk stat --style line`.
    pub fn tsv_header() -> &'static str {
        "Type\tnodes\tleaves\trooted\tdichotomies\tleaf labels\tinternal labels\tedges with length\tedges without length\tcherries\tsackin\tcolless"
    }

    /// Return a single TSV data line for this summary.
    pub fn to_tsv_line(&self) -> String {
        let sackin_str = self
            .sackin
            .map(|v| v.to_string())
            .unwrap_or_else(|| "-".to_string());
        let colless_str = self
            .colless
            .map(|v| v.to_string())
            .unwrap_or_else(|| "-".to_string());
        format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            self.tree_type.as_str(),
            self.nodes,
            self.leaves,
            if self.is_rooted { "Yes" } else { "No" },
            self.dichotomies,
            self.leaf_labels,
            self.internal_labels,
            self.edges_with_length,
            self.edges_without_length,
            self.cherries,
            sackin_str,
            colless_str,
        )
    }

    /// Return key-value pair lines for this summary.
    pub fn to_kv_lines(&self) -> Vec<String> {
        let sackin_str = self
            .sackin
            .map(|v| v.to_string())
            .unwrap_or_else(|| "-".to_string());
        let colless_str = self
            .colless
            .map(|v| v.to_string())
            .unwrap_or_else(|| "-".to_string());
        vec![
            format!("Type\t{}", self.tree_type.as_str()),
            format!("nodes\t{}", self.nodes),
            format!("leaves\t{}", self.leaves),
            format!("rooted\t{}", if self.is_rooted { "Yes" } else { "No" }),
            format!("dichotomies\t{}", self.dichotomies),
            format!("leaf labels\t{}", self.leaf_labels),
            format!("internal labels\t{}", self.internal_labels),
            format!("edges with length\t{}", self.edges_with_length),
            format!("edges without length\t{}", self.edges_without_length),
            format!("cherries\t{}", self.cherries),
            format!("sackin\t{}", sackin_str),
            format!("colless\t{}", colless_str),
        ]
    }
}

/// Compute the full `necom nwk stat` summary for `tree`.
pub fn tree_summary(tree: &Tree) -> TreeSummary {
    let mut nodes = 0usize;
    let mut leaves = 0usize;
    let mut dichotomies = 0usize;
    let mut leaf_labels = 0usize;
    let mut internal_labels = 0usize;
    let mut edges_with_length = 0usize;
    let mut edges_without_length = 0usize;

    if let Some(root) = tree.root() {
        let ids = tree.preorder(root);
        for id in ids {
            let Some(node) = tree.node(id) else {
                continue;
            };
            nodes += 1;
            if node.is_leaf() {
                leaves += 1;
            }
            if node.children.len() == 2 {
                dichotomies += 1;
            }
            if node.name.is_some() {
                if node.is_leaf() {
                    leaf_labels += 1;
                } else {
                    internal_labels += 1;
                }
            }
            // Root node has no parent edge, so its length is not an edge.
            if id == root {
                continue;
            }
            // Only positive finite lengths count as decorated edges;
            // zero, missing, and non-finite lengths are treated as undecorated.
            if node.finite_length() > 0.0 {
                edges_with_length += 1;
            } else {
                edges_without_length += 1;
            }
        }
    }

    let tree_type = if edges_with_length == nodes.saturating_sub(1) && nodes > 1 {
        TreeType::Phylogram
    } else if edges_with_length == 0 {
        TreeType::Cladogram
    } else {
        TreeType::Neither
    };

    TreeSummary {
        nodes,
        leaves,
        dichotomies,
        leaf_labels,
        internal_labels,
        edges_with_length,
        edges_without_length,
        cherries: cherries(tree),
        sackin: sackin(tree),
        colless: colless(tree),
        is_rooted: is_rooted(tree),
        tree_type,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phylo::tree::Tree;

    #[test]
    fn node_with_longest_edge_nan() {
        // B has NaN length, C has a real length; the longest edge should be C.
        let mut tree = Tree::new();
        let root = tree.add_node();
        let a = tree.add_node();
        let b = tree.add_node();
        let c = tree.add_node();
        tree.set_root(root).unwrap();
        tree.add_child(root, a).unwrap();
        tree.add_child(root, b).unwrap();
        tree.add_child(root, c).unwrap();
        tree.node_mut(a).unwrap().set_name("A");
        tree.node_mut(b).unwrap().set_name("B");
        tree.node_mut(b).unwrap().length = Some(f64::NAN);
        tree.node_mut(c).unwrap().set_name("C");
        tree.node_mut(c).unwrap().length = Some(5.0);

        let longest = node_with_longest_edge(&tree);
        let c_id = tree.node_by_name("C").unwrap();
        assert_eq!(longest, Some(c_id));
    }

    #[test]
    fn tree_summary_ignores_root_length() {
        // Only the root has a length; all other edges are undecorated.
        // The root's length must not be counted as an edge.
        let tree = Tree::from_newick("(A,B)Root:100;").unwrap();
        let summary = tree_summary(&tree);
        assert_eq!(summary.nodes, 3);
        assert_eq!(summary.edges_with_length, 0);
        assert_eq!(summary.edges_without_length, 2);
        assert_eq!(summary.tree_type, TreeType::Cladogram);
    }

    #[test]
    fn node_with_longest_edge_ignores_root() {
        let mut tree = Tree::new();
        let root = tree.add_node();
        let a = tree.add_node();
        let b = tree.add_node();
        tree.set_root(root).unwrap();
        tree.add_child(root, a).unwrap();
        tree.add_child(root, b).unwrap();
        tree.node_mut(root).unwrap().length = Some(100.0);
        tree.node_mut(a).unwrap().length = Some(1.0);
        tree.node_mut(b).unwrap().length = Some(2.0);

        let longest = node_with_longest_edge(&tree);
        assert_eq!(longest, Some(b));
    }

    #[test]
    fn diameter_unweighted() {
        // ((A,B),(C,D)) - unweighted diameter is 4 edges between any two leaves
        // across the root (e.g., A to C).
        let tree = Tree::from_newick("((A,B),(C,D));").unwrap();
        assert_eq!(diameter(&tree, Weighting::Unweighted), Some(4.0));
    }

    #[test]
    fn diameter_weighted() {
        // ((A:0.1,B:0.5):0.2,(C:0.1,D:0.1):0.1);
        // BFS would prefer the node discovered first, but the true weighted
        // diameter is the longest root-to-leaf path sum: B -> root -> D = 0.9.
        let tree = Tree::from_newick("((A:0.1,B:0.5):0.2,(C:0.1,D:0.1):0.1);").unwrap();
        let diam = diameter(&tree, Weighting::Weighted).expect("non-empty tree");
        assert!(
            (diam - 0.9).abs() < 1e-9,
            "expected diameter 0.9, got {}",
            diam
        );
    }

    #[test]
    fn compute_node_heights_wraps_node_heights_from() {
        // The public wrapper and the `cut`-facing implementation must agree —
        // they used to be two copies with different return types and error
        // behaviour. Equality is asserted on the collected pair, so a future
        // change to one without the other fails here.
        let tree = Tree::from_newick("((A:1,B:2):0.5,(C:0.5):1);").unwrap();
        let public: BTreeMap<NodeId, f64> = compute_node_heights(&tree);

        let root = tree.root().expect("root");
        let from_root = node_heights_from(&tree, root).into_iter().collect();

        assert_eq!(public, from_root);
        assert_eq!(public.len(), tree.len(), "every node has a height");
    }

    #[test]
    fn node_heights_subtree_only_covers_descendants() {
        // Another reason the two copies had to merge: the old `cut` version
        // took an explicit root, and so does this one — the wrapper is the only
        // place that assumes the tree root.
        let tree = Tree::from_newick("((A:1,B:2)X:1,C:3);").unwrap();
        let inner = tree.node_by_name("X").expect("X");
        let heights = node_heights_from(&tree, inner);

        assert_eq!(heights.len(), 3, "X and its two leaves");
        assert!((heights[&inner] - 2.0).abs() < 1e-9);
        assert!(
            !heights.contains_key(&tree.node_by_name("C").unwrap()),
            "a node outside the subtree root must not get a height"
        );
    }

    #[test]
    fn compute_node_heights_of_empty_tree_is_empty() {
        let tree = Tree::new();
        assert!(compute_node_heights(&tree).is_empty());
    }
}

use super::Partition;
use crate::error::{Error, Result};
use crate::pairmat::{MatrixView, NamedMatrix};
use crate::phylo::node::NodeId;
use crate::phylo::tree::stat::compute_node_heights;
use crate::phylo::tree::traversal::postorder;
use crate::phylo::tree::Tree;
use std::collections::HashMap;

/// Options for hybrid tree cutting.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct HybridOptions {
    /// Minimum number of leaves required for a valid cluster.
    pub min_cluster_size: usize,
    /// Pre-loaded distance matrix for PAM stage.
    pub dist_matrix: NamedMatrix,
    /// Maximum joining height for initial tree cut (optional).
    pub cut_height: Option<f64>,
    /// Deep split flag (default: false).
    pub deep_split: bool,
    /// Maximum core scatter threshold (relative, 0..1).
    pub max_core_scatter: Option<f64>,
    /// Minimum gap threshold (relative, 0..1).
    pub min_gap: Option<f64>,
    /// Whether to enable PAM reassignment stage.
    pub pam_stage: bool,
    /// Whether PAM should respect dendrogram structure.
    pub pam_respects_dendro: bool,
    /// Maximum distance for PAM reassignment (optional).
    pub max_pam_dist: Option<f64>,
    /// Whether to respect small clusters during merging.
    pub respect_small_clusters: bool,
}

impl HybridOptions {
    /// Creates hybrid-cut options for the given matrix, with defaults elsewhere.
    ///
    /// Defaults: minimum cluster size 1, no height cap, deep split off, no
    /// scatter/gap thresholds, PAM stage on (respecting the dendrogram), no
    /// maximum PAM distance, small clusters respected.
    pub fn new(dist_matrix: NamedMatrix) -> Self {
        Self {
            min_cluster_size: 1,
            dist_matrix,
            cut_height: None,
            deep_split: false,
            max_core_scatter: None,
            min_gap: None,
            pam_stage: true,
            pam_respects_dendro: true,
            max_pam_dist: None,
            respect_small_clusters: true,
        }
    }

    /// Validate the option domain.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidParameter`] when `min_cluster_size` is zero, or
    /// when `cut_height` / `max_pam_dist` is negative or non-finite.
    pub fn validate(&self) -> Result<()> {
        if self.min_cluster_size == 0 {
            return Err(Error::InvalidParameter(
                "min cluster size must be greater than 0".to_string(),
            ));
        }
        if let Some(height) = self.cut_height {
            if !height.is_finite() || height < 0.0 {
                return Err(Error::InvalidParameter(format!(
                    "cut_height must be a non-negative finite number, got {height}"
                )));
            }
        }
        if let Some(dist) = self.max_pam_dist {
            if !dist.is_finite() || dist < 0.0 {
                return Err(Error::InvalidParameter(format!(
                    "max-pam-dist must be a non-negative finite number, got {dist}"
                )));
            }
        }
        Ok(())
    }
}

struct BranchInfo {
    members: Vec<usize>, // Matrix indices
    is_basic: bool,
    scatter: f64,
}

/// Performs hybrid tree cutting on a phylogenetic tree.
///
/// # Errors
///
/// Returns [`Error::InvalidParameter`] if [`HybridOptions::validate`] rejects
/// the options, if the distance matrix is empty, if it lacks a leaf name
/// present in the tree, or if a node id stops resolving during the traversal.
/// An empty tree yields an empty partition; so does a single-leaf tree, which
/// has no internal node to cut.
pub fn cut_hybrid(tree: &Tree, options: HybridOptions) -> Result<Partition> {
    options.validate()?;

    let matrix = &options.dist_matrix;
    let min_size = options.min_cluster_size;

    // 1. Calculate Cut Parameters (CutHeight, RefHeight)
    let node_heights = compute_node_heights(tree);

    // Get all merge heights (internal node heights)
    let mut merge_heights: Vec<f64> = node_heights
        .iter()
        .filter(|(&id, _)| {
            if let Some(node) = tree.node(id) {
                !node.is_leaf()
            } else {
                false
            }
        })
        .map(|(_, &h)| h)
        .collect();
    merge_heights.sort_by(f64::total_cmp);

    if merge_heights.is_empty() {
        // Single node tree?
        return Ok(Partition::new());
    }

    let n_merge = merge_heights.len();
    let ref_idx = (n_merge as f64 * 0.05).round() as usize;
    let ref_idx = ref_idx.max(1).min(n_merge - 1); // 5th percentile
    let ref_height = merge_heights[ref_idx];
    let max_height = merge_heights.last().copied().unwrap_or(0.0);

    let cut_height = options
        .cut_height
        .unwrap_or(0.99 * (max_height - ref_height) + ref_height);

    // 2. Calculate Absolute Thresholds
    // deep_split is a boolean flag: false = default thresholds, true = more
    // aggressive thresholds. Only the first two presets from the original
    // dynamicTreeCut implementation are exposed.
    let deep_split_idx = if options.deep_split { 1 } else { 0 };
    let def_mcs = [0.64, 0.73];
    let def_mg = [(1.0 - def_mcs[0]) * 0.75, (1.0 - def_mcs[1]) * 0.75];

    let rel_max_scatter = options.max_core_scatter.unwrap_or(def_mcs[deep_split_idx]);
    let rel_min_gap = options.min_gap.unwrap_or(def_mg[deep_split_idx]);

    let abs_max_scatter = ref_height + rel_max_scatter * (cut_height - ref_height);
    let abs_min_gap = rel_min_gap * (cut_height - ref_height);

    // 3. Map Leaves to Matrix Indices
    if matrix.size() == 0 {
        return Err(Error::InvalidParameter(
            "distance matrix is empty".to_string(),
        ));
    }

    let mut node_to_mat_idx = HashMap::new();
    let mut mat_idx_to_node = HashMap::new();
    let mut missing_names = Vec::new();
    for leaf_id in tree.leaves() {
        if let Some(node) = tree.node(leaf_id) {
            if let Some(name) = &node.name {
                if let Some(idx) = matrix.index_of(name) {
                    node_to_mat_idx.insert(leaf_id, idx);
                    mat_idx_to_node.insert(idx, leaf_id);
                } else {
                    missing_names.push(name.clone());
                }
            } else {
                missing_names.push(format!("unnamed leaf {}", leaf_id));
            }
        }
    }

    if !missing_names.is_empty() {
        return Err(Error::InvalidParameter(format!(
            "distance matrix is missing {} tree leaf name(s): {}",
            missing_names.len(),
            missing_names.join(", ")
        )));
    }

    // 4. Bottom-Up Traversal (Core Detection)
    // Indexed by `NodeId::index()`: the arena is dense, so a vector replaces the
    // hash for a value that exists for almost every node. `None` means the node
    // has no info yet (a leaf missing from the matrix, or an empty subtree).
    let mut branch_infos: Vec<Option<BranchInfo>> =
        (0..tree.slot_count()).map(|_| None).collect();
    let mut final_clusters: Vec<Vec<usize>> = Vec::new();
    let mut small_clusters: Vec<Vec<usize>> = Vec::new(); // Clusters that failed size check but passed shape

    let root_id = match tree.root() {
        Some(r) => r,
        None => {
            return Ok(Partition::new());
        }
    };

    let post_order = postorder(tree, root_id);

    for &node_id in &post_order {
        let node = tree
            .node(node_id)
            .ok_or(Error::NodeNotFound { id: node_id })?;

        if node.is_leaf() {
            if let Some(&mat_idx) = node_to_mat_idx.get(&node_id) {
                branch_infos[node_id.index()] = Some(BranchInfo {
                    members: vec![mat_idx],
                    is_basic: true,
                    scatter: 0.0,
                });
            }
            continue;
        }

        // Internal Node
        let mut child_infos = Vec::new();
        let mut all_members = Vec::new();
        for &child_id in &node.children {
            if let Some(info) = branch_infos[child_id.index()].take() {
                all_members.extend_from_slice(&info.members);
                child_infos.push(info);
            }
        }

        if child_infos.is_empty() {
            continue;
        }

        let node_height = *node_heights.get(&node_id).unwrap_or(&0.0);

        let current_scatter = if all_members.len() >= min_size {
            calculate_core_scatter(&all_members, matrix, min_size)
        } else {
            0.0
        };

        // Determine Merge Logic
        let do_merge;

        if node_height > cut_height {
            do_merge = false;
        } else {
            let mut all_basic = true;
            let mut any_fail = false;

            for info in &child_infos {
                if !info.is_basic {
                    all_basic = false;
                } else {
                    let gap = node_height - info.scatter;
                    let fail_shape = info.scatter > abs_max_scatter || gap < abs_min_gap;
                    let fail_size = info.members.len() < min_size;

                    if fail_shape || fail_size {
                        any_fail = true;
                    }
                }
            }

            if all_basic {
                // If all children are basic, we merge if ANY of them fails (size or shape).
                // This logic tries to grow clusters up until they break criteria.
                if any_fail {
                    do_merge = true;
                } else {
                    // If all children satisfy criteria, we do NOT merge, effectively stopping
                    // at the smallest valid clusters (matches R's bottom-up behavior).
                    do_merge = false;
                }
            } else {
                // Mixed Basic and Composite.
                do_merge = false;
            }
        }

        if do_merge {
            // Form Basic Cluster
            branch_infos[node_id.index()] = Some(BranchInfo {
                members: all_members,
                is_basic: true,
                scatter: current_scatter,
            });
        } else {
            // Form Composite Cluster
            // Finalize Strong Basic children
            for info in child_infos {
                if info.is_basic {
                    let gap = node_height - info.scatter;
                    let fail_shape = info.scatter > abs_max_scatter || gap < abs_min_gap;
                    let fail_size = info.members.len() < min_size;

                    if !fail_shape {
                        if !fail_size {
                            final_clusters.push(info.members);
                        } else if options.respect_small_clusters {
                            small_clusters.push(info.members);
                        }
                    }
                }
                // Composite children are already handled (their sub-clusters finalized).
            }

            branch_infos[node_id.index()] = Some(BranchInfo {
                members: all_members,
                is_basic: false,
                scatter: 0.0,
            });
        }
    }

    // Handle Root (or remaining top node).
    // Reuse `root_id` resolved earlier; the root has no parent merge, so gap is
    // undefined and only the scatter criterion applies here.
    if let Some(info) = branch_infos[root_id.index()].take() {
        if info.is_basic {
            let fail_shape = info.scatter > abs_max_scatter;
            let fail_size = info.members.len() < min_size;

            if !fail_shape {
                if !fail_size {
                    final_clusters.push(info.members);
                } else if options.respect_small_clusters {
                    small_clusters.push(info.members);
                }
            }
        }
    }

    // 5. Initial Assignment & Medoid Calculation
    let mut assignment: HashMap<crate::phylo::node::NodeId, usize> = HashMap::new();
    let mut medoids: HashMap<usize, usize> = HashMap::new(); // ClusterID -> MedoidIdx
    let mut medoid_node_ids: HashMap<usize, NodeId> = HashMap::new(); // ClusterID -> NodeId (for LCA check)

    // Assign initial clusters
    for (i, members) in final_clusters.iter().enumerate() {
        let cid = i + 1;

        // Find Medoid
        // Skip clusters with no members defensively (should not happen in
        // practice — `final_clusters` is populated only with non-empty member
        // lists, but we guard against a panic on `members[0]`).
        if members.is_empty() {
            continue;
        }
        let mut min_total_dist = f64::MAX;
        let mut best_medoid = members[0];

        for &candidate in members {
            let mut total_dist = 0.0;
            for &other in members {
                if candidate != other {
                    total_dist += matrix.get_or(candidate, other) as f64;
                }
            }
            if total_dist < min_total_dist {
                min_total_dist = total_dist;
                best_medoid = candidate;
            }
        }
        medoids.insert(cid, best_medoid);
        if let Some(&nid) = mat_idx_to_node.get(&best_medoid) {
            medoid_node_ids.insert(cid, nid);
        }

        for &idx in members {
            if let Some(&node_id) = mat_idx_to_node.get(&idx) {
                assignment.insert(node_id, cid);
            }
        }
    }

    // 6. PAM Stage
    if options.pam_stage && !medoids.is_empty() {
        let max_pam_dist = options.max_pam_dist.unwrap_or(cut_height);

        // Iterate cluster IDs in sorted order so ties in distance resolve
        // deterministically to the lowest cluster ID (HashMap iteration is
        // nondeterministic).
        let sorted_cids: Vec<usize> = {
            let mut v: Vec<usize> = medoids.keys().copied().collect();
            v.sort_unstable();
            v
        };

        // Identify unassigned nodes (Cluster 0).
        // If respect_small_clusters is true, we first try to assign small clusters as blocks
        // before handling individual objects.
        if options.respect_small_clusters {
            for members in &small_clusters {
                if members.is_empty() {
                    continue;
                }
                // Find best cluster for this block
                let mut best_cid = 0;
                let mut min_avg_dist = f64::MAX;

                for &cid in &sorted_cids {
                    let medoid_idx = match medoids.get(&cid) {
                        Some(&m) => m,
                        None => continue,
                    };
                    let mut total_dist = 0.0;
                    for &m in members {
                        total_dist += matrix.get_or(m, medoid_idx) as f64;
                    }
                    let avg_dist = total_dist / members.len() as f64;

                    if avg_dist < min_avg_dist {
                        // Check dendro constraint
                        let mut valid = true;
                        if options.pam_respects_dendro {
                            if let Some(&medoid_node) = medoid_node_ids.get(&cid) {
                                // Check dendrogram constraint: all members must share
                                // a common ancestor below the cut height with the medoid.
                                for &m in members {
                                    if let Some(&m_node) = mat_idx_to_node.get(&m) {
                                        if let Ok(lca) =
                                            tree.common_ancestor(m_node, medoid_node)
                                        {
                                            let h =
                                                *node_heights.get(&lca).unwrap_or(&0.0);
                                            if h > cut_height {
                                                valid = false;
                                                break;
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        if valid {
                            min_avg_dist = avg_dist;
                            best_cid = cid;
                        }
                    }
                }

                if min_avg_dist <= max_pam_dist {
                    for &idx in members {
                        if let Some(&node_id) = mat_idx_to_node.get(&idx) {
                            assignment.insert(node_id, best_cid);
                        }
                    }
                }
            }
        }

        // Now assign remaining individual objects (singleton outliers).
        // If respect_small_clusters is TRUE, we skip objects already assigned as part of a block.
        // This ensures we don't break the structure of small clusters identified in the first stage.

        let all_indices: Vec<usize> = node_to_mat_idx.values().cloned().collect();
        for &idx in &all_indices {
            let node_id = *mat_idx_to_node.get(&idx).ok_or_else(|| {
                Error::TreeInvariant(format!(
                    "matrix index {idx} has no corresponding tree node"
                ))
            })?;
            if assignment.contains_key(&node_id) {
                continue;
            }

            let mut best_cid = 0;
            let mut min_dist = f64::MAX;

            for &cid in &sorted_cids {
                let medoid_idx = match medoids.get(&cid) {
                    Some(&m) => m,
                    None => continue,
                };
                let d = matrix.get_or(idx, medoid_idx) as f64;

                if d < min_dist {
                    // Check dendro constraint
                    let mut valid = true;
                    if options.pam_respects_dendro {
                        if let Some(&medoid_node) = medoid_node_ids.get(&cid) {
                            if let Ok(lca) = tree.common_ancestor(node_id, medoid_node) {
                                let h = *node_heights.get(&lca).unwrap_or(&0.0);
                                if h > cut_height {
                                    valid = false;
                                }
                            }
                        }
                    }

                    if valid {
                        min_dist = d;
                        best_cid = cid;
                    }
                }
            }

            if min_dist <= max_pam_dist {
                assignment.insert(node_id, best_cid);
            }
        }
    }

    // Fill missing nodes with 0
    for node_id in tree.leaves() {
        assignment.entry(node_id).or_insert(0);
    }

    Partition::from_raw_assignment(assignment)
}

fn calculate_core_scatter(
    members: &[usize],
    matrix: &NamedMatrix,
    min_cluster_size: usize,
) -> f64 {
    let n = members.len();
    if n == 0 {
        return 0.0;
    }

    // Calculate average distance for each point to others
    let mut point_avg_dists = Vec::with_capacity(n);
    for &i in members {
        let mut sum = 0.0;
        for &j in members {
            if i != j {
                sum += matrix.get_or(i, j) as f64;
            }
        }
        point_avg_dists.push((sum / (n - 1).max(1) as f64, i));
    }

    point_avg_dists.sort_by(|a, b| a.0.total_cmp(&b.0));

    let base_core_size = (min_cluster_size as f64 / 2.0 + 1.0) as usize;
    let eff_core_size = if base_core_size < n {
        ((n as f64).sqrt() as usize + base_core_size).min(n)
    } else {
        n
    };

    let core_members: Vec<usize> = point_avg_dists
        .iter()
        .take(eff_core_size)
        .map(|x| x.1)
        .collect();

    // Calculate average distance within core
    let mut core_sum = 0.0;
    let mut count = 0;
    for i in 0..core_members.len() {
        for j in (i + 1)..core_members.len() {
            core_sum += matrix.get_or(core_members[i], core_members[j]) as f64;
            count += 1;
        }
    }

    if count == 0 {
        0.0
    } else {
        core_sum / count as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny_matrix() -> NamedMatrix {
        NamedMatrix::new_from_values(vec!["A".to_string(), "B".to_string()], vec![0.5])
            .expect("valid matrix")
    }

    #[test]
    fn validate_rejects_zero_min_cluster_size() {
        let mut options = HybridOptions::new(tiny_matrix());
        options.min_cluster_size = 0;
        let err = options.validate().unwrap_err();
        assert!(
            err.to_string()
                .contains("min cluster size must be greater than 0"),
            "unexpected message: {err}"
        );
    }

    #[test]
    fn validate_rejects_non_finite_thresholds() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0] {
            let mut options = HybridOptions::new(tiny_matrix());
            options.cut_height = Some(bad);
            assert!(options.validate().is_err(), "cut_height {bad}");

            let mut options = HybridOptions::new(tiny_matrix());
            options.max_pam_dist = Some(bad);
            assert!(options.validate().is_err(), "max_pam_dist {bad}");
        }
    }

    #[test]
    fn entry_point_validates_options() {
        let tree = Tree::from_newick("((A:1,B:1):0.5,C:2);").unwrap();
        let mut options = HybridOptions::new(tiny_matrix());
        options.min_cluster_size = 0;
        assert!(cut_hybrid(&tree, options).is_err());
    }
}

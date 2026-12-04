use std::collections::{BTreeMap, HashMap};

use crate::clust::ClusterFormat;
use crate::error::{Error, Result};
use crate::phylo::node::NodeId;
use crate::phylo::tree::Tree;

/// Identifier of one cluster in a partition.
///
/// [`ClusterId::UNASSIGNED`] (`0`) marks leaves that no cluster claimed. Any
/// other value is a cluster label; [`Partition`] constructors keep labels dense
/// in `1..=num_clusters()`, but that is a construction convention, not an
/// invariant of this type: [`Partition::from_assignment`] accepts gaps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClusterId(u32);

impl ClusterId {
    /// The id of a leaf that no cluster claimed.
    pub const UNASSIGNED: ClusterId = ClusterId(0);

    /// Builds an id from a raw number; `0` is [`ClusterId::UNASSIGNED`].
    pub fn from_u32(raw: u32) -> Self {
        ClusterId(raw)
    }

    /// Builds an id from a `usize`, erroring when it does not fit in `u32`.
    ///
    /// Partition constructors are dense in `1..=num_clusters()`, so this is the
    /// one place where the `usize -> u32` narrowing happens.
    ///
    /// # Errors
    ///
    /// Returns an error if `raw` exceeds `u32::MAX`.
    pub fn from_usize(raw: usize) -> Result<Self> {
        let raw = u32::try_from(raw).map_err(|_| {
            Error::InvalidParameter(format!("cluster id {raw} does not fit in u32"))
        })?;
        Ok(ClusterId(raw))
    }

    /// Returns the raw number used in the long-format output.
    pub fn as_u32(self) -> u32 {
        self.0
    }

    /// Returns `true` when this leaf was not assigned to any cluster.
    pub fn is_unassigned(self) -> bool {
        self.0 == 0
    }
}

impl std::fmt::Display for ClusterId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Result of a cut operation.
#[derive(Debug, Clone)]
pub struct Partition {
    /// Map from Leaf NodeId to Cluster ID (1-based; `0` means unassigned).
    pub(crate) assignment: BTreeMap<NodeId, ClusterId>,
}

/// Two partitions are equal when they have identical leaf-to-cluster-id maps.
///
/// Cluster ids are part of the value: relabelling every cluster in one
/// partition (for example `1, 2` to `2, 1`) makes the two partitions unequal
/// even though they contain the same blocks.
impl PartialEq for Partition {
    fn eq(&self, other: &Self) -> bool {
        self.assignment == other.assignment
    }
}

impl Eq for Partition {}

impl Default for Partition {
    fn default() -> Self {
        Self::new()
    }
}

impl Partition {
    /// Create a new empty partition.
    pub fn new() -> Self {
        Self {
            assignment: BTreeMap::new(),
        }
    }

    /// Build a partition from an assignment map.
    ///
    /// Cluster ID [`ClusterId::UNASSIGNED`] marks unassigned leaves and is not
    /// counted by [`num_clusters`](Self::num_clusters).
    pub fn from_assignment(assignment: HashMap<NodeId, ClusterId>) -> Self {
        Self {
            assignment: assignment.into_iter().collect(),
        }
    }

    /// Build a partition from raw 1-based cluster numbers.
    ///
    /// Cluster number `0` becomes [`ClusterId::UNASSIGNED`]; any number above
    /// `u32::MAX` is an error rather than a silent wraparound.
    pub(crate) fn from_raw_assignment(
        assignment: impl IntoIterator<Item = (NodeId, usize)>,
    ) -> Result<Self> {
        let mut out = BTreeMap::new();
        for (leaf, cid) in assignment {
            out.insert(leaf, ClusterId::from_usize(cid)?);
        }
        Ok(Self { assignment: out })
    }

    /// Read-only view of the leaf-to-cluster assignment.
    ///
    /// The map is a `BTreeMap`, so iteration is ordered by leaf id and two
    /// runs over the same tree produce byte-identical output.
    pub fn assignment(&self) -> &BTreeMap<NodeId, ClusterId> {
        &self.assignment
    }

    /// Number of distinct clusters in the assignment.
    ///
    /// Derived from the assignment on every call, so it cannot go stale.
    /// [`ClusterId::UNASSIGNED`] (unassigned leaves) is not counted.
    pub fn num_clusters(&self) -> usize {
        let mut ids: Vec<ClusterId> = self
            .assignment
            .values()
            .copied()
            .filter(|id| !id.is_unassigned())
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids.len()
    }

    /// Get members of each cluster.
    ///
    /// Returns a map where keys are cluster IDs and values are lists of Leaf
    /// NodeIds. Keys are normally 1-based; a [`ClusterId::UNASSIGNED`] key
    /// appears only when some leaves were left unassigned. Both levels are
    /// ordered: keys ascend by cluster ID, and each member list ascends by
    /// node ID.
    pub fn clusters(&self) -> BTreeMap<ClusterId, Vec<NodeId>> {
        let mut clusters = BTreeMap::new();
        for (&node_id, &cluster_id) in &self.assignment {
            clusters
                .entry(cluster_id)
                .or_insert_with(Vec::new)
                .push(node_id);
        }
        clusters
    }

    /// Compute summary statistics for the partition.
    /// Returns (num_clusters, num_singletons, num_non_singletons, max_cluster_size).
    pub fn stats(&self) -> (usize, usize, usize, usize) {
        let mut sizes = HashMap::new();
        for &cluster_id in self.assignment.values() {
            // Cluster 0 is reserved for unassigned leaves and is not a real cluster.
            if !cluster_id.is_unassigned() {
                *sizes.entry(cluster_id).or_insert(0) += 1;
            }
        }
        let mut singletons = 0;
        let mut non_singletons = 0;
        let mut max_size = 0;
        for &size in sizes.values() {
            if size == 1 {
                singletons += 1;
            } else {
                non_singletons += 1;
            }
            if size > max_size {
                max_size = size;
            }
        }
        (sizes.len(), singletons, non_singletons, max_size)
    }
}

/// Representative selection mode for clusters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RepMode {
    /// Member closest to root (alphabetical tie-break).
    Root,
    /// Alphabetically first member.
    First,
    /// Member with min sum of distances to others (alphabetical tie-break).
    Medoid,
}

impl RepMode {
    /// Returns the canonical name of the representative-selection mode.
    pub fn name(&self) -> &'static str {
        match self {
            RepMode::Root => "root",
            RepMode::First => "first",
            RepMode::Medoid => "medoid",
        }
    }
}

impl std::str::FromStr for RepMode {
    type Err = Error;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "root" => Ok(RepMode::Root),
            "first" => Ok(RepMode::First),
            "medoid" => Ok(RepMode::Medoid),
            _ => Err(Error::UnknownVariant {
                kind: "representative mode",
                value: s.to_string(),
            }),
        }
    }
}

impl std::fmt::Display for RepMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// A cluster of tree leaves with members sorted alphabetically by name.
///
/// `#[non_exhaustive]` so a future field (a label, a count) is additive; the
/// fields stay `pub` because callers read and reorder `members`.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Cluster {
    /// `(NodeId, name)` pairs, sorted alphabetically by name.
    pub members: Vec<(NodeId, String)>,
    /// Index of the representative in `members` (`None` if the cluster is empty).
    pub rep_index: Option<usize>,
}

impl Cluster {
    /// Get the representative name, if any.
    pub fn rep_name(&self) -> Option<&str> {
        self.rep_index
            .and_then(|i| self.members.get(i).map(|(_, n)| n.as_str()))
    }
}

/// Select the representative index for a cluster.
/// Returns `Some(index)` or `None` if the cluster is empty.
///
/// `root_dists` is only read by [`RepMode::Root`]; other modes accept an empty
/// map without changing the result.
pub fn find_representative(
    cluster: &Cluster,
    tree: &Tree,
    rep_mode: RepMode,
    root_dists: &BTreeMap<NodeId, f64>,
) -> Option<usize> {
    let members = &cluster.members;
    if members.is_empty() {
        return None;
    }
    match rep_mode {
        RepMode::First => Some(0),
        RepMode::Root => members
            .iter()
            .enumerate()
            .min_by(|(_, (id1, _)), (_, (id2, _))| {
                let d1 = root_dists.get(id1).copied().unwrap_or(f64::MAX);
                let d2 = root_dists.get(id2).copied().unwrap_or(f64::MAX);
                d1.total_cmp(&d2)
            })
            .map(|(idx, _)| idx),
        RepMode::Medoid => {
            let ids: Vec<NodeId> = members.iter().map(|(id, _)| *id).collect();
            crate::phylo::tree::query::tree_medoid(tree, &ids)
        }
    }
}

/// Convert a partition into clusters with representatives selected.
///
/// Unassigned leaves (cluster id `0`) are emitted as singleton clusters so the
/// "unassigned" state survives to the default output. [`partition_to_labels`]
/// deliberately does the opposite and drops them, because an unassigned sample
/// must not enter an evaluation. Clusters are sorted by size (descending), then
/// by first member name.
pub fn partition_to_clusters(
    partition: &Partition,
    tree: &Tree,
    rep_mode: RepMode,
) -> Vec<Cluster> {
    let clusters_map = partition.clusters();
    // Root distances cost a full traversal, so only compute them for the mode
    // that reads them.
    let root_dists = if rep_mode == RepMode::Root {
        crate::phylo::tree::stat::compute_root_distances(tree)
    } else {
        BTreeMap::new()
    };

    // Cluster ID 0 is reserved for unassigned leaves. To preserve the
    // "unassigned" semantics in the default output, each unassigned leaf is
    // emitted as its own singleton cluster rather than aggregated under an
    // arbitrary representative.
    let mut unassigned: Vec<NodeId> = clusters_map
        .get(&ClusterId::UNASSIGNED)
        .cloned()
        .unwrap_or_default();

    let mut clusters: Vec<Cluster> =
        Vec::with_capacity(clusters_map.len() + unassigned.len().saturating_sub(1));
    for (&cid, members) in &clusters_map {
        if cid.is_unassigned() {
            continue;
        }
        let mut member_info: Vec<(NodeId, String)> = Vec::with_capacity(members.len());
        for &mid in members {
            if let Some(node) = tree.node(mid) {
                let name = node.name.clone().unwrap_or_else(|| format!("Leaf_{}", mid));
                member_info.push((mid, name));
            }
        }
        member_info.sort_by(|a, b| a.1.cmp(&b.1));

        let mut cluster = Cluster {
            members: member_info,
            rep_index: None,
        };
        cluster.rep_index = find_representative(&cluster, tree, rep_mode, &root_dists);
        clusters.push(cluster);
    }

    unassigned.sort_by(|a, b| {
        let name_a = tree
            .node(*a)
            .and_then(|n| n.name.clone())
            .unwrap_or_else(|| format!("Leaf_{}", a));
        let name_b = tree
            .node(*b)
            .and_then(|n| n.name.clone())
            .unwrap_or_else(|| format!("Leaf_{}", b));
        name_a.cmp(&name_b)
    });
    for &mid in &unassigned {
        if let Some(node) = tree.node(mid) {
            let name = node.name.clone().unwrap_or_else(|| format!("Leaf_{}", mid));
            clusters.push(Cluster {
                members: vec![(mid, name.clone())],
                rep_index: Some(0),
            });
        }
    }

    // Sort clusters: first by size (descending), then by first member name.
    clusters.sort_by(|a, b| match b.members.len().cmp(&a.members.len()) {
        std::cmp::Ordering::Equal => {
            let name_a = a.members.first().map(|s| s.1.as_str()).unwrap_or("");
            let name_b = b.members.first().map(|s| s.1.as_str()).unwrap_or("");
            name_a.cmp(name_b)
        }
        other => other,
    });

    clusters
}

/// Convert a partition into `eval` labels (`sample name -> cluster id`).
///
/// Unnamed leaves fall back to `Leaf_{id}`, matching [`partition_to_clusters`].
/// Unlike that function, which emits unassigned leaves as singletons, cluster
/// id [`ClusterId::UNASSIGNED`] is skipped here: an unassigned sample must not
/// be counted as a cluster member during evaluation. Because the result is
/// keyed by leaf name, duplicate leaf names are an error rather than a silent
/// overwrite.
///
/// # Errors
///
/// Returns an error if two leaves share a name, or if a leaf id in the
/// partition no longer resolves (for example after [`Tree::compact`]).
///
/// [`Tree::compact`]: crate::phylo::tree::Tree::compact
pub fn partition_to_labels(
    partition: &Partition,
    tree: &Tree,
) -> Result<HashMap<String, u32>> {
    // Walk in node-id order so the duplicate-name error names the same two
    // nodes on every run.
    let mut entries: Vec<(NodeId, ClusterId)> = partition
        .assignment
        .iter()
        .map(|(&id, &cid)| (id, cid))
        .collect();
    entries.sort_unstable_by_key(|&(id, _)| id);

    let mut labels: HashMap<String, u32> = HashMap::with_capacity(entries.len());
    let mut owners: HashMap<String, NodeId> = HashMap::with_capacity(entries.len());
    for (node_id, cluster_id) in entries {
        if cluster_id.is_unassigned() {
            continue;
        }
        let node = tree
            .node(node_id)
            .ok_or(Error::NodeNotFound { id: node_id })?;
        let name = node
            .name
            .clone()
            .unwrap_or_else(|| format!("Leaf_{}", node_id));
        if let Some(&prev) = owners.get(&name) {
            log::debug!(
                "leaf name '{}' is shared by nodes {} and {}; collapsing to one label",
                name,
                prev,
                node_id
            );
            return Err(Error::DuplicateName {
                kind: "leaf name",
                name,
            });
        }
        owners.insert(name.clone(), node_id);
        labels.insert(name, cluster_id.as_u32());
    }
    Ok(labels)
}

/// Format clusters into output string.
///
/// Semantics mirror [`format_flat_clusters`](crate::clust::format_flat_clusters):
/// in [`ClusterFormat::Cluster`] the representative (if any) is moved to the
/// first column via remove+insert so the alphabetical order of the remaining
/// members is preserved. In [`ClusterFormat::Pair`] a cluster without a
/// selected representative is skipped, since the pair format needs a name in
/// the first column.
///
/// Returns the formatted text.
pub fn format_clusters(clusters: &[Cluster], format: ClusterFormat) -> String {
    let mut out = String::new();
    match format {
        ClusterFormat::Cluster => {
            for c in clusters {
                let mut names: Vec<&str> =
                    c.members.iter().map(|(_, n)| n.as_str()).collect();
                if let Some(rep_idx) = c.rep_index {
                    // `Cluster`'s fields are public, so `rep_index` can point
                    // past the end if a caller shortened `members` after the
                    // fact. Falling back to the stored order keeps the output
                    // consistent instead of panicking on an index nobody
                    // validates.
                    if rep_idx > 0 && rep_idx < names.len() {
                        let rep_name = names.remove(rep_idx);
                        names.insert(0, rep_name);
                    }
                }
                for (i, name) in names.iter().enumerate() {
                    if i > 0 {
                        out.push('\t');
                    }
                    out.push_str(name);
                }
                out.push('\n');
            }
        }
        ClusterFormat::Pair => {
            for c in clusters {
                if let Some(rep_name) = c.rep_name() {
                    for (_, member_name) in &c.members {
                        out.push_str(rep_name);
                        out.push('\t');
                        out.push_str(member_name);
                        out.push('\n');
                    }
                }
            }
        }
    }
    out
}

/// Format a partition as scan-mode TSV rows.
/// Each row is "group_label\tcluster_id\tmember_name", clusters ordered by ID.
///
/// Returns the formatted text.
pub fn format_scan_rows(
    partition: &Partition,
    tree: &Tree,
    group_label: &str,
) -> String {
    let clusters_map = partition.clusters();
    let mut cluster_ids: Vec<ClusterId> = clusters_map.keys().copied().collect();
    cluster_ids.sort();

    let mut out = String::new();
    let mut nonzero_label = 0usize;
    for &cid in &cluster_ids {
        // Unassigned keeps label 0; real clusters are renumbered 1..N.
        let cluster_label = if cid.is_unassigned() {
            0
        } else {
            nonzero_label += 1;
            nonzero_label
        };
        if let Some(members) = clusters_map.get(&cid) {
            let mut member_names: Vec<String> = Vec::with_capacity(members.len());
            for &mid in members {
                if let Some(node) = tree.node(mid) {
                    let name =
                        node.name.clone().unwrap_or_else(|| format!("Leaf_{}", mid));
                    member_names.push(name);
                }
            }
            member_names.sort();
            for name in member_names {
                out.push_str(group_label);
                out.push('\t');
                out.push_str(&cluster_label.to_string());
                out.push('\t');
                out.push_str(&name);
                out.push('\n');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phylo::tree::Tree;

    fn parse_tree(nwk: &str) -> Tree {
        Tree::from_newick(nwk).expect("valid newick")
    }

    /// Shorthand for the raw cluster numbers these tests write by hand.
    fn cid(n: u32) -> ClusterId {
        ClusterId::from_u32(n)
    }

    /// Shorthand for the arena indices these tests write by hand.
    fn nid(n: usize) -> NodeId {
        NodeId::new(n)
    }

    #[test]
    fn test_partition_to_labels_uses_names() {
        let tree = parse_tree("((A:1,B:1):1,C:1);");
        let mut part = Partition::new();
        for id in tree.leaves() {
            let name = tree.node(id).unwrap().name.clone().unwrap();
            let cid = if name == "C" { cid(2) } else { cid(1) };
            part.assignment.insert(id, cid);
        }

        let labels = partition_to_labels(&part, &tree).unwrap();
        assert_eq!(labels.get("A"), Some(&1));
        assert_eq!(labels.get("B"), Some(&1));
        assert_eq!(labels.get("C"), Some(&2));
        assert_eq!(labels.len(), 3);
    }

    #[test]
    fn test_partition_to_labels_skips_unassigned_and_names_unnamed() {
        let tree = parse_tree("((:1,:1):1,C:1);");
        let unnamed: Vec<_> = tree
            .leaves()
            .into_iter()
            .filter(|&id| tree.node(id).unwrap().name.is_none())
            .collect();
        assert_eq!(unnamed.len(), 2);

        let mut part = Partition::new();
        part.assignment.insert(unnamed[0], cid(1));
        part.assignment.insert(unnamed[1], cid(0));

        let labels = partition_to_labels(&part, &tree).unwrap();
        assert_eq!(labels.len(), 1);
        let name = format!("Leaf_{}", unnamed[0]);
        assert_eq!(labels.get(&name), Some(&1));
    }

    #[test]
    fn test_partition_get_stats() {
        let mut part = Partition::new();
        assert_eq!(part.stats(), (0, 0, 0, 0));

        part.assignment.insert(nid(0), cid(1));
        part.assignment.insert(nid(1), cid(1));
        part.assignment.insert(nid(2), cid(2));
        assert_eq!(part.stats(), (2, 1, 1, 2));
    }

    #[test]
    fn test_partition_get_stats_non_contiguous() {
        // Cluster IDs 1, 3, 5 (non-contiguous). sizes.len() = 3, but a naive
        // max-id implementation would report 5.
        let mut part = Partition::new();
        part.assignment.insert(nid(0), cid(1));
        part.assignment.insert(nid(1), cid(1));
        part.assignment.insert(nid(2), cid(3));
        part.assignment.insert(nid(3), cid(5));
        // (num_clusters, singletons, non_singletons, max_size)
        // Cluster 1 has 2 members (non-singleton); clusters 3 and 5 have 1 each.
        assert_eq!(part.stats(), (3, 2, 1, 2));
        assert_eq!(part.num_clusters(), 3);
    }

    #[test]
    fn test_partition_get_stats_with_unassigned() {
        // Cluster 0 is reserved for unassigned leaves and must not be counted.
        let mut part = Partition::new();
        part.assignment.insert(nid(0), cid(0)); // unassigned
        part.assignment.insert(nid(1), cid(0)); // unassigned
        part.assignment.insert(nid(2), cid(1)); // cluster 1 (size 1)
        part.assignment.insert(nid(3), cid(2)); // cluster 2 (size 2)
        part.assignment.insert(nid(4), cid(2));
        // 2 real clusters, 1 singleton, 1 non-singleton, max size 2.
        assert_eq!(part.stats(), (2, 1, 1, 2));
    }

    #[test]
    fn test_partition_from_assignment_recounts_clusters() {
        let mut assignment = HashMap::new();
        assignment.insert(nid(0), cid(1));
        assignment.insert(nid(1), cid(1));
        assignment.insert(nid(2), cid(3));
        assignment.insert(nid(3), cid(0)); // unassigned
        let part = Partition::from_assignment(assignment);
        assert_eq!(part.assignment().len(), 4);
        // Cluster IDs 1 and 3 are real; 0 is unassigned and not counted.
        assert_eq!(part.num_clusters(), 2);
    }

    #[test]
    fn test_find_representative_root() {
        // Tree: ((A:10,B:1):1,C:1);
        // Root distances: A=11, B=2, C=1.
        let tree = parse_tree("((A:10,B:1):1,C:1);");
        let root_dists = crate::phylo::tree::stat::compute_root_distances(&tree);
        let members = vec![
            (tree.node_by_name("A").unwrap(), "A".to_string()),
            (tree.node_by_name("B").unwrap(), "B".to_string()),
        ];
        let cluster = Cluster {
            members,
            rep_index: None,
        };
        let idx =
            find_representative(&cluster, &tree, RepMode::Root, &root_dists).unwrap();
        assert_eq!(cluster.members[idx].1, "B");
    }

    #[test]
    fn test_find_representative_first() {
        let tree = parse_tree("((A:1,B:1):1,C:1);");
        let root_dists = crate::phylo::tree::stat::compute_root_distances(&tree);
        let members = vec![
            (tree.node_by_name("B").unwrap(), "B".to_string()),
            (tree.node_by_name("A").unwrap(), "A".to_string()),
        ];
        let cluster = Cluster {
            members,
            rep_index: None,
        };
        let idx =
            find_representative(&cluster, &tree, RepMode::First, &root_dists).unwrap();
        // First member in the provided order, not alphabetical.
        assert_eq!(cluster.members[idx].1, "B");
    }

    #[test]
    fn test_partition_to_clusters_and_format() {
        // Tree: ((A:1,B:1):1,C:1);
        // K=2 -> {A,B}, {C}.
        let tree = parse_tree("((A:1,B:1):1,C:1);");
        let partition = crate::cut::cut_k(&tree, 2).unwrap();
        let clusters = partition_to_clusters(&partition, &tree, RepMode::First);
        assert_eq!(clusters.len(), 2);
        assert_eq!(clusters[0].members.len(), 2); // {A,B} first by size
        assert_eq!(clusters[1].members.len(), 1); // {C}

        let output = format_clusters(&clusters, ClusterFormat::Cluster);
        assert_eq!(output, "A\tB\nC\n");

        let pair_output = format_clusters(&clusters, ClusterFormat::Pair);
        assert_eq!(pair_output, "A\tA\nA\tB\nC\tC\n");
    }

    #[test]
    fn test_format_clusters_empty_input() {
        // No clusters is not an error: it just produces no output.
        let clusters = Vec::new();
        assert_eq!(format_clusters(&clusters, ClusterFormat::Cluster), "");
    }

    #[test]
    fn test_format_clusters_move_to_front_preserves_order() {
        // Members sorted alphabetically: A, B, C, D. Representative is C
        // (index 2). Move-to-front must yield "C A B D" (preserving the
        // alphabetical order of the remaining members), NOT "C B A D" which
        // a swap(0, rep_idx) would produce.
        let clusters = vec![Cluster {
            members: vec![
                (nid(0), "A".to_string()),
                (nid(1), "B".to_string()),
                (nid(2), "C".to_string()),
                (nid(3), "D".to_string()),
            ],
            rep_index: Some(2),
        }];
        let out = format_clusters(&clusters, ClusterFormat::Cluster);
        assert_eq!(out, "C\tA\tB\tD\n");
    }

    #[test]
    fn test_format_clusters_no_representative() {
        // When rep_index is None the cluster must still be written, in the
        // original (alphabetical) member order.
        let clusters = vec![Cluster {
            members: vec![
                (nid(0), "A".to_string()),
                (nid(1), "B".to_string()),
                (nid(2), "C".to_string()),
            ],
            rep_index: None,
        }];
        let out = format_clusters(&clusters, ClusterFormat::Cluster);
        assert_eq!(out, "A\tB\tC\n");
    }

    #[test]
    fn test_format_clusters_out_of_range_rep_index_keeps_order() {
        // `Cluster` fields are public, so a stale `rep_index` is constructible
        // from outside the builders below. It used to panic on `remove`; it now
        // falls back to the stored order.
        let clusters = vec![Cluster {
            members: vec![(nid(0), "A".to_string()), (nid(1), "B".to_string())],
            rep_index: Some(9),
        }];
        let out = format_clusters(&clusters, ClusterFormat::Cluster);
        assert_eq!(out, "A\tB\n");
    }

    #[test]
    fn test_format_clusters_rep_index_of_one_still_moves() {
        // The bounds check must not accidentally disable the valid case
        // closest to the edge.
        let clusters = vec![Cluster {
            members: vec![
                (nid(0), "A".to_string()),
                (nid(1), "B".to_string()),
                (nid(2), "C".to_string()),
            ],
            rep_index: Some(2),
        }];
        assert_eq!(
            format_clusters(&clusters, ClusterFormat::Cluster),
            "C\tA\tB\n"
        );
    }

    #[test]
    fn test_format_scan_rows_with_unassigned() {
        let tree = parse_tree("((A:1,B:1):1,(C:1,D:1):1);");
        let mut part = Partition::new();
        // Simulate dynamic-tree output: A,B in cluster 1; C,D unassigned (cluster 0).
        let a = tree.node_by_name("A").unwrap();
        let b = tree.node_by_name("B").unwrap();
        let c = tree.node_by_name("C").unwrap();
        let d = tree.node_by_name("D").unwrap();
        part.assignment.insert(a, cid(1));
        part.assignment.insert(b, cid(1));
        part.assignment.insert(c, cid(0));
        part.assignment.insert(d, cid(0));

        let out = format_scan_rows(&part, &tree, "test=1");
        let lines: Vec<&str> = out.lines().collect();
        // Cluster 0 must keep label 0; cluster 1 is label 1.
        assert!(lines.contains(&"test=1\t1\tA"));
        assert!(lines.contains(&"test=1\t1\tB"));
        assert!(lines.contains(&"test=1\t0\tC"));
        assert!(lines.contains(&"test=1\t0\tD"));
    }

    #[test]
    fn test_partition_to_clusters_splits_unassigned() {
        let tree = parse_tree("((A:1,B:1):1,(C:1,D:1):1);");
        let mut part = Partition::new();
        // Cluster 1: A,B. Cluster 0 (unassigned): C,D.
        let a = tree.node_by_name("A").unwrap();
        let b = tree.node_by_name("B").unwrap();
        let c = tree.node_by_name("C").unwrap();
        let d = tree.node_by_name("D").unwrap();
        part.assignment.insert(a, cid(1));
        part.assignment.insert(b, cid(1));
        part.assignment.insert(c, cid(0));
        part.assignment.insert(d, cid(0));

        let clusters = partition_to_clusters(&part, &tree, RepMode::Root);
        assert_eq!(clusters.len(), 3, "expected {{A,B}}, {{C}}, {{D}}");

        let names: Vec<Vec<&str>> = clusters
            .iter()
            .map(|c| c.members.iter().map(|(_, n)| n.as_str()).collect())
            .collect();
        assert!(names.contains(&vec!["A", "B"]));
        assert!(names.contains(&vec!["C"]));
        assert!(names.contains(&vec!["D"]));
    }

    #[test]
    fn test_partition_to_labels_rejects_duplicate_leaf_names() {
        // A name-keyed map cannot represent two leaves called "A"; silently
        // keeping one of them would drop a sample from every evaluation.
        let tree = parse_tree("((A:1,A:1):1,B:1);");
        let mut part = Partition::new();
        for id in tree.leaves() {
            part.assignment.insert(id, cid(1));
        }

        let err = partition_to_labels(&part, &tree)
            .expect_err("duplicate names must not collapse silently");
        assert!(
            matches!(
                &err,
                Error::DuplicateName { kind: "leaf name", name } if name == "A"
            ),
            "got: {err}"
        );
    }

    #[test]
    fn test_partition_num_clusters_is_derived() {
        let tree = parse_tree("((A:1,B:1):1,C:1);");
        let mut assignment = std::collections::HashMap::new();
        for id in tree.leaves() {
            assignment.insert(id, cid(1));
        }

        let a = Partition::from_assignment(assignment.clone());
        assert_eq!(a.num_clusters(), 1);
        assert_eq!(a, Partition::from_assignment(assignment));

        // Mutating the assignment is immediately visible in the count; there is
        // no cached value that can drift.
        let mut b = a.clone();
        let extra = tree.leaves()[0];
        b.assignment.insert(extra, cid(7));
        assert_eq!(b.num_clusters(), 2);
        assert_ne!(a, b, "different assignments must not compare equal");

        // Cluster 0 is not a cluster.
        let mut unassigned = Partition::new();
        unassigned.assignment.insert(nid(0), cid(0));
        assert_eq!(unassigned.num_clusters(), 0);
    }
}

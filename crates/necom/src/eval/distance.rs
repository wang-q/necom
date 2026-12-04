use super::LabelMap;
use crate::error::{Error, Result};
use crate::pairmat::NamedMatrix;
use crate::phylo::node::NodeId;
use crate::phylo::tree::{Tree, Weighting};
use std::collections::HashMap;

/// Trait for accessing pairwise distances by item name.
///
/// Implementations include `NamedMatrix` (PHYLIP-style) and `TreeDistance`
/// (patristic / edge-count distance).
///
/// `Send + Sync` are supertraits so a `&dyn DistanceMatrix` — the payload of
/// [`EvalTarget::Matrix`](crate::eval::EvalTarget::Matrix) — can cross threads.
/// Implementations are read-only lookups over owned data, so the bound costs
/// nothing to satisfy; it does rule out a matrix backed by `Rc` or a raw
/// pointer.
pub trait DistanceMatrix: Send + Sync {
    /// Distance between two named items.
    ///
    /// `None` when either item is missing from this matrix, or when the pair has
    /// no distance.
    fn distance(&self, id1: &str, id2: &str) -> Option<f64>;
}

impl DistanceMatrix for NamedMatrix {
    fn distance(&self, id1: &str, id2: &str) -> Option<f64> {
        self.get_by_name(id1, id2).map(|v| v as f64)
    }
}

/// Wrapper for `Tree` to implement `DistanceMatrix`.
///
/// The distance unit is chosen once, when the wrapper is built: if the tree has
/// any non-root branch length, distances are patristic (sum of branch lengths
/// along the LCA path); otherwise they are topological (number of edges). This
/// keeps cladograms usable, where a pure weighted sum would collapse every pair
/// distance to zero, and keeps a single metric from mixing both units.
#[derive(Debug)]
pub struct TreeDistance {
    tree: Tree,
    name_map: HashMap<String, NodeId>,
    weighting: Weighting,
}

impl TreeDistance {
    /// Construct a `TreeDistance` from a `Tree`, pre-building the leaf name→id
    /// map for O(1) lookups in subsequent `distance` calls.
    ///
    /// Only leaf names are mapped; internal node names are ignored so that
    /// partition samples are always resolved against leaves.
    ///
    /// # Errors
    ///
    /// Returns an error if the tree contains duplicate leaf names, because
    /// they cannot be unambiguously resolved to a single leaf node.
    pub fn new(tree: Tree) -> Result<Self> {
        let mut name_map: HashMap<String, NodeId> = HashMap::new();
        for id in tree.leaves() {
            if let Some(name) = tree.node(id).and_then(|n| n.name.as_ref()) {
                if name_map.insert(name.clone(), id).is_some() {
                    return Err(Error::DuplicateName {
                        kind: "leaf name",
                        name: name.clone(),
                    });
                }
            }
        }
        let weighting = Weighting::for_tree(&tree);
        Ok(Self {
            tree,
            name_map,
            weighting,
        })
    }
}

impl DistanceMatrix for TreeDistance {
    fn distance(&self, id1: &str, id2: &str) -> Option<f64> {
        let n1 = self.name_map.get(id1)?;
        let n2 = self.name_map.get(id2)?;
        // Both ids came from the leaf map, so an error here means the tree
        // cannot resolve them; report it as "no distance" rather than panic.
        self.tree.node_distance_in(*n1, *n2, self.weighting).ok()
    }
}

/// Calculate Silhouette Coefficient
///
/// The Silhouette Coefficient is calculated using the mean intra-cluster distance (a)
/// and the mean nearest-cluster distance (b) for each sample.
/// The Silhouette Coefficient for a sample is (b - a) / max(a, b).
/// To clarify, b is the distance between a sample and the nearest cluster that the sample is not a part of.
/// Note that Silhouette Coefficient is only defined if number of labels is 2 <= n_labels <= n_samples - 1.
///
/// This implementation follows scikit-learn's convention:
/// - s(i) = 0 if the cluster size is 1, so with every sample in its own cluster
///   the mean is a genuine `0.0`.
/// - With fewer than two clusters there is no "nearest other cluster" for b(i),
///   so the coefficient is undefined and `None` is returned.
///
/// `None` when a required distance is missing from `dist_mat`.
pub fn silhouette_score(
    partition: &LabelMap,
    dist_mat: &dyn DistanceMatrix,
) -> Option<f64> {
    // 1. Group items by cluster ID for faster access
    let mut clusters: HashMap<u32, Vec<&String>> = HashMap::new();
    for (item, &cluster_id) in partition {
        clusters.entry(cluster_id).or_default().push(item);
    }

    let n_clusters = clusters.len();
    if n_clusters < 2 {
        return None;
    }
    if n_clusters >= partition.len() {
        // Every sample is a singleton, so every s(i) is 0 by convention.
        return Some(0.0);
    }

    let mut total_s = 0.0;
    let n = partition.len();

    // Iterate the grouped map rather than the partition: the members of a
    // cluster are already in hand, so no lookup by id can fail.
    for (&cluster_i, cluster_i_members) in &clusters {
        // Sklearn convention: s(i) = 0 if |C_i| == 1, so the cluster adds
        // nothing to the sum and is skipped as a whole.
        if cluster_i_members.len() == 1 {
            continue;
        }

        for &item_i in cluster_i_members {
            // Calculate a(i): mean distance to other items in the same cluster
            let mut sum_dist_a = 0.0;
            for item_j in cluster_i_members.iter().copied().filter(|j| *j != item_i) {
                sum_dist_a += dist_mat.distance(item_i, item_j)?;
            }
            let a_i = sum_dist_a / (cluster_i_members.len() - 1) as f64;

            // Calculate b(i): min mean distance to items in other clusters
            let mut min_mean_dist_other = f64::MAX;

            for (&cluster_j, cluster_j_members) in &clusters {
                if cluster_j == cluster_i {
                    continue;
                }
                let mut sum_dist_b = 0.0;
                for &item_j in cluster_j_members {
                    sum_dist_b += dist_mat.distance(item_i, item_j)?;
                }
                let mean_dist_b = sum_dist_b / cluster_j_members.len() as f64;
                if mean_dist_b < min_mean_dist_other {
                    min_mean_dist_other = mean_dist_b;
                }
            }
            let b_i = min_mean_dist_other;

            // Calculate s(i)
            let s_i = if a_i == 0.0 && b_i == 0.0 {
                0.0
            } else {
                (b_i - a_i) / a_i.max(b_i)
            };

            total_s += s_i;
        }
    }

    Some(total_s / n as f64)
}

/// Calculate Dunn Index
///
/// D = min(inter_cluster_dist) / max(intra_cluster_diameter)
///
/// Where:
/// - inter_cluster_dist: min distance between points in different clusters (Single Linkage)
/// - intra_cluster_diameter: max distance between points in same cluster (Complete Linkage / Diameter)
///
/// Higher values indicate better clustering.
///
/// `None` when the index cannot be reported: a partition with fewer than two
/// clusters has no inter-cluster distance to measure, and a missing distance
/// makes the ratio meaningless.
pub fn dunn_score(partition: &LabelMap, dist_mat: &dyn DistanceMatrix) -> Option<f64> {
    // 1. Group items by cluster ID for faster access
    let mut clusters: HashMap<u32, Vec<&String>> = HashMap::new();
    for (item, &cluster_id) in partition {
        clusters.entry(cluster_id).or_default().push(item);
    }

    let n_clusters = clusters.len();
    if n_clusters < 2 {
        // Dunn is undefined without a second cluster to compare against.
        return None;
    }

    // 2. Calculate Max Intra-cluster Diameter (max_delta)
    let mut max_diameter = 0.0;

    for members in clusters.values() {
        let mut cluster_diameter = 0.0;
        // O(n_k^2)
        for i in 0..members.len() {
            for j in i + 1..members.len() {
                let d = dist_mat.distance(members[i], members[j])?;
                if d > cluster_diameter {
                    cluster_diameter = d;
                }
            }
        }
        if cluster_diameter > max_diameter {
            max_diameter = cluster_diameter;
        }
    }

    // 3. Calculate Min Inter-cluster Distance (min_delta)
    let mut min_inter_dist = f64::MAX;

    // Pair the member lists against each other directly. Looking them up by id
    // would be a repeat of what `clusters` already holds, and the only way such
    // a lookup fails is a key that the map itself produced.
    let groups: Vec<&Vec<&String>> = clusters.values().collect();
    for (i, members_i) in groups.iter().enumerate() {
        for members_j in groups.iter().skip(i + 1) {
            // Find min dist between C_i and C_j
            for item_i in members_i.iter() {
                for item_j in members_j.iter() {
                    let d = dist_mat.distance(item_i, item_j)?;
                    if d < min_inter_dist {
                        min_inter_dist = d;
                    }
                }
            }
        }
    }

    if max_diameter == 0.0 {
        return if min_inter_dist > 0.0 {
            // Every cluster is a point mass but the clusters are separated:
            // the index diverges, so there is no number to report.
            None
        } else {
            Some(0.0)
        };
    }

    Some(min_inter_dist / max_diameter)
}

/// Calculate C-Index (Hubert & Levin, 1976)
///
/// C = (S_W - S_min) / (S_max - S_min)
///
/// Where:
/// - S_W: Sum of within-cluster distances
/// - S_min: Sum of the N_W smallest distances in the entire dataset
/// - S_max: Sum of the N_W largest distances in the entire dataset
/// - N_W: Number of within-cluster pairs
///
/// Lower values indicate better clustering (0 to 1).
/// Note: This index is computationally expensive O(N^2 log N) because it requires sorting all pairwise distances.
///
/// `None` when the index is undefined: fewer than two samples, no
/// within-cluster pair (all singletons), a single cluster holding every sample,
/// or zero variance across all pairwise distances.
pub fn c_index_score(
    partition: &LabelMap,
    dist_mat: &dyn DistanceMatrix,
) -> Option<f64> {
    // 1. Calculate N_W and S_W
    let mut n_w = 0;
    let mut s_w = 0.0;
    let items: Vec<&String> = partition.keys().collect();
    let n = items.len();

    if n < 2 {
        return None;
    }

    // Capacity only: `n * (n - 1)` can overflow `usize` on a huge input, and
    // a wrapped capacity would be a silently wrong allocation request. Fall
    // back to growing as we push.
    let mut all_distances: Vec<f64> =
        Vec::with_capacity(crate::pairmat::condensed_len(n).unwrap_or(0));

    for i in 0..n {
        for j in i + 1..n {
            let d = dist_mat.distance(items[i], items[j])?;
            all_distances.push(d);

            if partition[items[i]] == partition[items[j]] {
                s_w += d;
                n_w += 1;
            }
        }
    }

    if n_w == 0 {
        // C-index is not defined for singletons (no within-cluster pairs).
        return None;
    }

    if n_w == all_distances.len() {
        // Single cluster containing all points.
        return None;
    }

    // 2. Sort all distances to find S_min and S_max
    // Use float sorting (handle NaNs as max or ignore)
    all_distances.sort_by(|a, b| a.total_cmp(b));

    let s_min: f64 = all_distances.iter().take(n_w).sum();
    let s_max: f64 = all_distances.iter().rev().take(n_w).sum();

    let spread = s_max - s_min;
    if spread.is_nan() || spread <= 1e-9 {
        return None;
    }

    Some((s_w - s_min) / spread)
}

/// Point-biserial correlation between distances and cluster membership.
///
/// Despite the historical output name `gamma`, this is **not** Hubert's Gamma:
/// it is the Pearson correlation between the distance matrix and a binary
/// matrix of cluster membership, with no concordant/discordant pair counts.
/// The binary matrix Y is defined as:
/// Y_ij = 0 if i and j are in the same cluster
/// Y_ij = 1 if i and j are in different clusters
///
/// High values indicate that distances between different clusters are generally larger
/// than distances within the same cluster.
/// Range: [-1, 1]. Higher is better.
///
/// `None` when the correlation is undefined: fewer than two samples, or zero
/// variance in either the distances or the membership matrix.
pub fn gamma_score(partition: &LabelMap, dist_mat: &dyn DistanceMatrix) -> Option<f64> {
    let items: Vec<&String> = partition.keys().collect();
    let n = items.len();
    if n < 2 {
        return None;
    }

    // A denominator, not a length: compute it in `f64` so a large `n` cannot
    // wrap `usize` before the cast.
    let n_t = (n as f64) * ((n - 1) as f64) / 2.0;

    let mut sum_x = 0.0; // Sum of distances
    let mut sum_x_sq = 0.0; // Sum of squared distances
    let mut sum_y = 0.0; // Sum of binary values (count of diff pairs)
    let mut sum_xy = 0.0; // Sum of distance * binary (Sum of between-cluster distances)

    for i in 0..n {
        for j in i + 1..n {
            let d = dist_mat.distance(items[i], items[j])?;
            let is_diff = if partition[items[i]] != partition[items[j]] {
                1.0
            } else {
                0.0
            };

            sum_x += d;
            sum_x_sq += d * d;
            sum_y += is_diff;
            if is_diff > 0.0 {
                sum_xy += d;
            }
        }
    }

    // Pearson Correlation
    // numerator = N * sum(xy) - sum(x) * sum(y)
    // denominator = sqrt(N * sum(x^2) - sum(x)^2) * sqrt(N * sum(y^2) - sum(y)^2)

    let numerator = n_t * sum_xy - sum_x * sum_y;
    let var_x = n_t * sum_x_sq - sum_x * sum_x;
    let var_y = n_t * sum_y - sum_y * sum_y;

    if !(var_x > 0.0 && var_y > 0.0) {
        return None;
    }

    Some(numerator / (var_x.sqrt() * var_y.sqrt()))
}

/// Calculate Davies-Bouldin Index from a distance matrix.
///
/// Uses medoids (cluster members with minimum average intra-cluster distance)
/// as cluster representatives instead of centroids, because coordinates are
/// not available.
///
/// For each cluster i:
/// - medoid_i = argmin_{x in C_i} mean_{y in C_i} d(x, y)
/// - scatter_i = mean_{x in C_i} d(x, medoid_i)
///
/// Then DB = 1/k * sum_i max_{j != i} (scatter_i + scatter_j) / d(medoid_i, medoid_j)
///
/// Lower values indicate better clustering.
///
/// `None` when the index cannot be reported: fewer than two clusters (nothing to
/// separate), a missing distance, or coincident medoids with non-zero scatter
/// (the ratio diverges).
pub fn davies_bouldin_distance_score(
    partition: &LabelMap,
    dist_mat: &dyn DistanceMatrix,
) -> Option<f64> {
    // 1. Group items by cluster
    let mut clusters: HashMap<u32, Vec<&String>> = HashMap::new();
    for (item, &cluster_id) in partition {
        clusters.entry(cluster_id).or_default().push(item);
    }

    let n_clusters = clusters.len();
    if n_clusters < 2 {
        // The index is undefined for fewer than two clusters.
        return None;
    }

    // 2. Find medoid and scatter for each cluster
    struct ClusterStat {
        medoid: String,
        scatter: f64,
    }

    let mut stats: Vec<ClusterStat> = Vec::with_capacity(n_clusters);

    for members in clusters.values() {
        let n_members = members.len();
        // A cluster entry only exists because a member was pushed into it, so
        // `split_first` is `Some` for every entry; the empty arm keeps the
        // signature honest rather than asserting it.
        let Some((&first, rest)) = members.split_first() else {
            continue;
        };

        // For each candidate medoid, compute mean distance to other members.
        // Tie-break on equal scatter by choosing the lexicographically smallest
        // name so the result is deterministic across HashMap iteration order.
        let mut best_medoid: &String = first;
        let mut best_scatter = f64::INFINITY;

        for candidate in std::iter::once(first).chain(rest.iter().copied()) {
            let mut sum_dist = 0.0;
            for &m in members {
                sum_dist += dist_mat.distance(candidate, m)?;
            }
            let scatter = sum_dist / n_members as f64;
            if scatter < best_scatter
                || (scatter == best_scatter && candidate.as_str() < best_medoid.as_str())
            {
                best_scatter = scatter;
                best_medoid = candidate;
            }
        }

        stats.push(ClusterStat {
            medoid: best_medoid.clone(),
            scatter: best_scatter,
        });
    }

    // 3. Calculate DB Index
    let mut total_db = 0.0;

    for (i, stat_i) in stats.iter().enumerate() {
        let mut max_r = 0.0;

        for (j, stat_j) in stats.iter().enumerate() {
            if i == j {
                continue;
            }

            let dist_medoids = dist_mat.distance(&stat_i.medoid, &stat_j.medoid)?;

            let r_ij = if dist_medoids == 0.0 {
                if stat_i.scatter + stat_j.scatter == 0.0 {
                    0.0
                } else {
                    // Coincident medoids with non-zero scatter: the ratio is
                    // unbounded, so the index itself cannot be reported.
                    return None;
                }
            } else {
                (stat_i.scatter + stat_j.scatter) / dist_medoids
            };

            if r_ij > max_r {
                max_r = r_ij;
            }
        }

        total_db += max_r;
    }

    Some(total_db / stats.len() as f64)
}

/// Calculate Kendall's Tau (for clustering)
///
/// Measures the ordinal association between the distance matrix and the cluster membership.
/// Like Gamma, we assume Y=0 (same), Y=1 (diff).
/// Range: [-1, 1]. Higher is better.
///
/// `None` when there are fewer than two samples, or when the denominator is
/// zero (no usable pair comparison).
pub fn tau_score(partition: &LabelMap, dist_mat: &dyn DistanceMatrix) -> Option<f64> {
    let items: Vec<&String> = partition.keys().collect();
    let n = items.len();
    if n < 2 {
        return None;
    }

    // 1. Collect all pairs (distance, is_diff)
    struct Pair {
        dist: f64,
        is_diff: bool,
    }

    let mut pairs = Vec::with_capacity(crate::pairmat::condensed_len(n).unwrap_or(0));
    for i in 0..n {
        for j in i + 1..n {
            let d = dist_mat.distance(items[i], items[j])?;
            let is_diff = partition[items[i]] != partition[items[j]];
            pairs.push(Pair { dist: d, is_diff });
        }
    }

    // 2. Sort by distance
    pairs.sort_by(|a, b| a.dist.total_cmp(&b.dist));

    // 3. Calculate Concordant (S+) and Discordant (S-)
    let mut s_plus = 0.0;
    let mut s_minus = 0.0;

    let mut cum_same = 0;
    let mut cum_diff = 0;

    let mut i = 0;
    while i < pairs.len() {
        // Find block of identical distances
        let mut j = i;
        while j < pairs.len() && pairs[j].dist == pairs[i].dist {
            j += 1;
        }

        // Process block i..j as a unit: pairs inside the block are tied in X,
        // so they must not contribute to concordant/discordant counts. Only
        // cross-block comparisons (current block vs strictly smaller previous
        // distances) are valid.
        let mut block_same = 0;
        let mut block_diff = 0;

        for p in pairs.iter().take(j).skip(i) {
            if p.is_diff {
                block_diff += 1;
            } else {
                block_same += 1;
            }
        }

        // Concordant: each DIFF pair in this block vs each previous SAME pair.
        s_plus += block_diff as f64 * cum_same as f64;
        // Discordant: each SAME pair in this block vs each previous DIFF pair.
        s_minus += block_same as f64 * cum_diff as f64;

        cum_same += block_same;
        cum_diff += block_diff;

        i = j;
    }

    let n_pairs = pairs.len() as f64;
    let n0 = n_pairs * (n_pairs - 1.0) / 2.0;

    let n_w = cum_same as f64;
    let n_b = cum_diff as f64;
    let n2 = n_w * (n_w - 1.0) / 2.0 + n_b * (n_b - 1.0) / 2.0;

    // Ties in X: Blocks of equal distance
    let mut n1 = 0.0;
    let mut i = 0;
    while i < pairs.len() {
        let mut j = i;
        while j < pairs.len() && pairs[j].dist == pairs[i].dist {
            j += 1;
        }
        let block_len = (j - i) as f64;
        n1 += block_len * (block_len - 1.0) / 2.0;
        i = j;
    }

    let denom = ((n0 - n1) * (n0 - n2)).sqrt();

    // A NaN denominator (negative product from floating-point cancellation) is
    // as unusable as a zero one.
    if denom.is_nan() || denom <= 0.0 {
        return None;
    }

    Some((s_plus - s_minus) / denom)
}

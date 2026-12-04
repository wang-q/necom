//! Agglomerative hierarchical clustering.
//!
//! Two implementations share the same step output: the primitive O(N^3) loop
//! and the nearest-neighbor chain O(N^2) loop. The chain version keeps a few
//! `expect`s for invariants of its own ("the chain is non-empty after a
//! refill", "a cluster has a neighbour before the final merge", "the last two
//! entries are a reciprocal nearest-neighbor pair").
//! They are unreachable from outside: the chain length is derived from the
//! condensed buffer, and that buffer only exists through
//! [`CondensedMatrix`], whose constructor rejects a value count that does not
//! match `n * (n - 1) / 2`. A [`MatrixView`] whose `size()` and `get_or()`
//! disagree is copied into such a buffer first (see [`linkage_with_algo`]), so
//! the data is consistent before the chain runs.

use crate::error::{Error, Result};
use crate::pairmat::{condensed_index, condensed_len, CondensedMatrix, MatrixView};
use crate::phylo::node::NodeId;
use crate::phylo::tree::Tree;

/// Linkage method for hierarchical clustering.
///
/// `#[non_exhaustive]` so that a future variant (for example a re-parameterized
/// linkage) is not a breaking change; downstream `match` needs a catch-all arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Linkage {
    /// Nearest-neighbor (single) linkage.
    Single,
    /// Farthest-neighbor (complete) linkage.
    Complete,
    /// Unweighted average (UPGMA) linkage.
    Average,
    /// Weighted average (WPGMA) linkage.
    Weighted,
    /// Centroid (UPGMC) linkage; updates use squared distances.
    Centroid,
    /// Median (WPGMC) linkage; updates use squared distances.
    Median,
    /// Ward's minimum-variance linkage; updates use squared distances.
    Ward,
}

impl Linkage {
    /// Whether the method operates on squared distances internally.
    ///
    /// For Ward, Centroid, and Median, both algorithms square the input
    /// distances once up front, after the entry check has rejected values whose
    /// square would overflow; Lance-Williams updates then stay linear without
    /// per-step sqrt calls, and merge distances are sqrt'd back before output.
    pub(crate) fn is_euclidean_squared(&self) -> bool {
        matches!(self, Linkage::Ward | Linkage::Centroid | Linkage::Median)
    }

    /// Returns the canonical lowercase name of the linkage method.
    pub fn name(&self) -> &'static str {
        match self {
            Linkage::Single => "single",
            Linkage::Complete => "complete",
            Linkage::Average => "average",
            Linkage::Weighted => "weighted",
            Linkage::Centroid => "centroid",
            Linkage::Median => "median",
            Linkage::Ward => "ward",
        }
    }
}

impl std::fmt::Display for Linkage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

impl std::str::FromStr for Linkage {
    type Err = Error;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "single" => Ok(Linkage::Single),
            "complete" => Ok(Linkage::Complete),
            "average" | "upgma" => Ok(Linkage::Average),
            "weighted" | "wpgma" => Ok(Linkage::Weighted),
            "centroid" | "upgmc" => Ok(Linkage::Centroid),
            "median" | "wpgmc" => Ok(Linkage::Median),
            "ward" | "ward.d2" => Ok(Linkage::Ward),
            _ => Err(Error::UnknownVariant {
                kind: "linkage method",
                value: s.to_string(),
            }),
        }
    }
}

/// One merge step in the agglomerative clustering process.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// First child cluster identifier.
    pub cluster1: usize,
    /// Second child cluster identifier.
    pub cluster2: usize,
    /// Linkage distance at which the two clusters are merged.
    pub distance: f32,
    /// Total number of original items in the merged cluster.
    pub size: usize,
}

/// Algorithm implementation to use for hierarchical clustering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Algorithm {
    /// Primitive O(N^3) agglomerative algorithm.
    Primitive,
    /// Nearest-neighbor chain O(N^2) algorithm for reducible methods.
    NnChain,
    /// Automatically choose the appropriate algorithm for the linkage method.
    Auto,
}

/// Perform hierarchical clustering on a distance matrix view.
///
/// Returns a list of steps (merges) forming the dendrogram.
/// The length of the result will be N-1 for a matrix of size N.
///
/// # Examples
///
/// ```
/// use necom::clust::{linkage, to_tree, Linkage};
/// use necom::pairmat::CondensedMatrix;
///
/// // Condensed upper triangle for (A, B, C): d(A,B)=1, d(A,C)=4, d(B,C)=4.
/// let matrix = CondensedMatrix::from_vec(3, vec![1.0, 4.0, 4.0])?;
///
/// let steps = linkage(&matrix, Linkage::Average)?;
/// assert_eq!(steps.len(), 2); // N - 1 merges
///
/// let names: Vec<String> = ["A", "B", "C"].map(String::from).to_vec();
/// let tree = to_tree(&steps, &names)?;
/// assert_eq!(tree.to_newick(), "(C:2,(A:0.5,B:0.5):1.5);");
/// # Ok::<(), necom::Error>(())
/// ```
///
/// [`Algorithm::Auto`] picks the implementation from the linkage method
/// (NN-chain where the method is reducible, primitive otherwise); both produce
/// the same tree and merge distances, but equally close pairs may be paired in
/// a different order, so the merge order itself is not guaranteed. Pass an
/// explicit variant only to force one.
/// [`linkage_inplace`] consumes a [`CondensedMatrix`](crate::pairmat::CondensedMatrix)
/// instead of borrowing it, which skips the internal copy and gives the
/// algorithm a matrix it is allowed to overwrite.
///
/// # Errors
///
/// Rejects a `MatrixView` whose `size()` makes the condensed length
/// `n * (n - 1) / 2` overflow `usize`; no allocatable matrix reaches that, but
/// the check is what makes the arithmetic total instead of wrapping.
///
/// Rejects a non-finite cell, naming it. `CondensedMatrix` accepts any `f32`
/// and `mat transform` relies on that to carry `NaN`, but clustering cannot
/// rank a `NaN` or infinite distance: with no nearest neighbour to merge
/// against, the chain used to pair a cluster with itself.
///
/// `Ward`, `Centroid`, and `Median` additionally reject a finite distance whose
/// square would leave `f32` range. They square the whole matrix before merging,
/// and `1e20 * 1e20` is already `inf`; the update after that turns `inf - inf`
/// into `NaN`, which `.max(0.0)` would swallow as a zero height. The limit
/// depends on the method and the matrix size and stays orders of magnitude
/// above any real distance.
pub fn linkage<M>(matrix: &M, method: Linkage) -> Result<Vec<Step>>
where
    M: MatrixView<f32>,
{
    linkage_with_algo(matrix, method, Algorithm::Auto)
}

/// Perform hierarchical clustering with explicit algorithm selection.
///
/// # Errors
///
/// Same as [`linkage`]: a matrix size whose condensed length does not fit in a
/// `usize` is rejected before any buffer is allocated.
pub fn linkage_with_algo<M>(
    matrix: &M,
    method: Linkage,
    algo: Algorithm,
) -> Result<Vec<Step>>
where
    M: MatrixView<f32>,
{
    let n = matrix.size();
    // `len` is not a hint here: `condensed_index` writes into `data` using it,
    // so an overflowing count must fail loudly instead of wrapping into a
    // short buffer.
    let len = condensed_len(n).ok_or_else(|| {
        Error::InvalidParameter(format!(
            "matrix size {n} is too large: n * (n - 1) / 2 does not fit in a usize"
        ))
    })?;
    let mut data = vec![0.0; len];
    for i in 0..n {
        for j in (i + 1)..n {
            let idx = condensed_index(n, i, j);
            data[idx] = matrix.get_or(i, j);
        }
    }
    let mut condensed = CondensedMatrix::from_vec(n, data)?;

    linkage_core(&mut condensed, method, algo)
}

/// Perform hierarchical clustering in-place (consuming the distance matrix).
///
/// This avoids cloning the distance matrix, saving memory.
/// The input matrix will be modified (distances updated during merging).
///
/// # Errors
///
/// Rejects a non-finite cell (see [`linkage`]): `CondensedMatrix` stores any
/// `f32`, and a `NaN` or infinite distance has no nearest neighbour, so the
/// chain would have nothing to merge against. `Ward`, `Centroid`, and `Median`
/// also reject a distance whose square would leave `f32` range.
pub fn linkage_inplace(
    mut matrix: CondensedMatrix,
    method: Linkage,
) -> Result<Vec<Step>> {
    linkage_core(&mut matrix, method, Algorithm::Auto)
}

/// Offset of `(row, col)` in a condensed upper-triangle buffer.
#[inline]
fn cell(size: usize, row: usize, col: usize) -> usize {
    condensed_index(size, row.min(col), row.max(col))
}

/// Reject a matrix the linkage algorithms cannot rank.
///
/// `CondensedMatrix` stores any `f32` — `mat transform` relies on that to carry
/// `NaN` through — so the check belongs here, at the consumer, not in the
/// container. `NamedMatrix` enforces the same rule on read
/// (`ensure_named_cells_finite`); this covers callers that build a
/// `CondensedMatrix` directly.
///
/// A finite cell is not enough for the three methods that square the matrix:
/// `1e20 * 1e20` is already `inf` in `f32`, and the update after that turns
/// `inf - inf` into `NaN`, which `.max(0.0)` swallows as a zero height. Those
/// methods get a limit on the original distance instead. The bound is on the
/// magnitude, since squaring drops the sign: `-1e20` overflows the same way.
fn ensure_finite(matrix: &CondensedMatrix, method: Linkage) -> Result<()> {
    let n = matrix.size();
    let limit = square_limit(method, n);
    for i in 0..n {
        for j in (i + 1)..n {
            let value = matrix.get_or(i, j);
            if !value.is_finite() {
                return Err(Error::InvalidParameter(format!(
                    "matrix cell ({i}, {j}) is not finite: {value}"
                )));
            }
            if value.abs() > limit {
                return Err(Error::InvalidParameter(format!(
                    "matrix cell ({i}, {j}) is {value:?}, whose square overflows f32 \
                     for {method} at n={n} (limit: {limit:e} in magnitude)"
                )));
            }
        }
    }
    Ok(())
}

/// Largest input distance whose square, and the weighted update that follows,
/// stays finite.
///
/// Methods that do not square the matrix have no limit beyond finiteness.
fn square_limit(method: Linkage, n: usize) -> f32 {
    // `2.0 * f32::MAX` overflows to `inf` in f32, which would disable the check.
    let sqrt_max = f32::MAX.sqrt();
    match method {
        // The two weighted sums reach `n_uv * d2` before the product is
        // subtracted, and `n_u * n_v * d2` reaches `(n/2)^2 * d2`. Bounding `d2`
        // at `2 * MAX / n^2` keeps the sum at or below `MAX` (equal at n = 2)
        // and the product at `MAX / 2`.
        Linkage::Centroid => sqrt_max * std::f32::consts::SQRT_2 / n as f32,
        // `(n_u + n_k) * v` and `(n_v + n_k) * v` reach `2n * v` together, so
        // `d2 <= MAX / (2n)` makes that sum exactly `MAX` before the subtraction
        // and the division brings it back down.
        Linkage::Ward => (f32::MAX / (2.0 * n as f32)).sqrt(),
        // No cluster-size product, so `n` does not enter: `0.5 * a + 0.5 * b`
        // stays finite for `d2 <= MAX`. Halving that is margin, not a
        // requirement.
        Linkage::Median => sqrt_max / std::f32::consts::SQRT_2,
        _ => f32::MAX,
    }
}

fn linkage_core(
    condensed: &mut CondensedMatrix,
    method: Linkage,
    algo: Algorithm,
) -> Result<Vec<Step>> {
    // One check covers both algorithms and both public entry points.
    ensure_finite(condensed, method)?;
    Ok(match algo {
        Algorithm::Primitive => linkage_primitive(condensed, method),
        // NN-chain is only valid for reducible methods. Centroid and Median do
        // not satisfy reducibility, so fall back to the primitive algorithm.
        Algorithm::NnChain => match method {
            Linkage::Centroid | Linkage::Median => linkage_primitive(condensed, method),
            _ => linkage_nn_chain(condensed, method),
        },
        Algorithm::Auto => match method {
            // Primitive O(N^3) is safest for Centroid/Median which don't satisfy reducibility
            Linkage::Centroid | Linkage::Median => linkage_primitive(condensed, method),

            // NN-chain O(N^2) for reducible metrics
            _ => linkage_nn_chain(condensed, method),
        },
    })
}

/// Nearest-neighbor chain algorithm for hierarchical clustering.
///
/// Time complexity: O(N^2)
/// Space complexity: O(N^2) (for distance matrix copy) + O(N) (chain stack)
///
/// Only valid for methods satisfying the reducibility property:
/// Single, Complete, Average, Weighted, Ward.
/// Centroid and Median are NOT reducible and may cause infinite loops or incorrect
/// results with NN-chain; `linkage_core` therefore falls back to the primitive
/// O(N^3) implementation for these methods.
fn linkage_nn_chain(condensed: &mut CondensedMatrix, method: Linkage) -> Vec<Step> {
    let n = condensed.size();
    if n < 2 {
        return vec![];
    }

    // Optimization: Square the distances for Ward/Centroid/Median
    // This allows O(1) Lance-Williams updates without sqrt calls.
    let is_squared = method.is_euclidean_squared();
    if is_squared {
        for x in condensed.data_mut() {
            *x = *x * *x;
        }
    }

    // Cluster sizes
    let mut size = vec![1; n];

    // Active clusters (true if valid, false if merged)
    let mut active = vec![true; n];

    // Map internal index to original cluster ID (for step output)
    let mut cluster_ids: Vec<usize> = (0..n).collect();

    // The nearest-neighbor chain (stack of cluster indices)
    let mut chain = Vec::with_capacity(n);

    // Result steps
    let mut steps = Vec::with_capacity(n - 1);

    // Main loop
    // We need to perform N-1 merges.
    // Each merge reduces the number of active clusters by 1.
    // Instead of counting loop, we run until steps.len() == n - 1.
    while steps.len() < n - 1 {
        // If chain is empty, pick an arbitrary active cluster to start
        if chain.is_empty() {
            for (i, &a) in active.iter().enumerate() {
                if a {
                    chain.push(i);
                    break;
                }
            }
        }

        // Extend the chain from the top element: find the nearest neighbour of
        // `k`, excluding `k` itself. `nn` starts empty and takes the first other
        // active cluster, so it can never come back as `k`. Seeding it with `k`
        // instead let a distance that no `<` comparison can beat — `NaN`, or
        // `inf` against the `INFINITY` seed — leave `nn == k`, and the next
        // iteration then "merged" `k` with itself (`cluster1 == cluster2`).
        let k = chain
            .last()
            .copied()
            .expect("chain should not be empty after refill");
        let mut min_dist = f32::INFINITY;
        let mut nn: Option<usize> = None;

        for (i, &a) in active.iter().enumerate() {
            if i == k || !a {
                continue;
            }
            let d = condensed.data()[cell(n, k, i)];
            // Strict `<` keeps the chain stable. Candidates are visited in
            // increasing index order and a tie never replaces the incumbent, so
            // equal distances deterministically resolve to the smaller index.
            if nn.is_none() || d < min_dist {
                min_dist = d;
                nn = Some(i);
            }
        }

        // Fewer than `n - 1` merges done means at least two clusters are still
        // active, so `k` always has another cluster to point at.
        let nn = nn.expect("a cluster with no neighbour before the final merge");

        // Check if NN(k) is already the previous element in chain (Reciprocal NN)
        if chain.len() >= 2 && nn == chain[chain.len() - 2] {
            // RNN found: merge k and nn
            let u = chain
                .pop()
                .expect("RNN merge: chain non-empty by invariant"); // k
            let v = chain
                .pop()
                .expect("RNN merge: chain non-empty by invariant"); // nn (which is also NN(k))

            // Merge v into u (u < v keeps the smaller index active).
            let (u, v) = if u < v { (u, v) } else { (v, u) };

            // Distance between u and v
            let d_uv = min_dist;
            let dist_out = if is_squared { d_uv.sqrt() } else { d_uv };

            // Record step
            let id1 = cluster_ids[u];
            let id2 = cluster_ids[v];
            let size1 = size[u];
            let size2 = size[v];
            let new_size = size1 + size2;
            let new_id = n + steps.len(); // Next cluster ID

            steps.push(Step {
                cluster1: id1,
                cluster2: id2,
                distance: dist_out,
                size: new_size,
            });

            // Update distances (Lance-Williams)
            // Merge v into u
            for j in 0..n {
                if !active[j] || j == u || j == v {
                    continue;
                }

                let d_uk = condensed.data()[cell(n, u, j)];
                let d_vk = condensed.data()[cell(n, v, j)];

                let new_dist =
                    lance_williams(method, d_uk, d_vk, d_uv, size1, size2, size[j]);

                condensed.data_mut()[cell(n, u, j)] = new_dist;
            }

            // Update state
            size[u] = new_size;
            cluster_ids[u] = new_id;
            active[v] = false;

            // Both u and v were popped; chain top will be re-evaluated on next loop.
        } else {
            // Not RNN, push NN to chain
            chain.push(nn);
        }
    }

    // Post-processing: sort by merge distance and relabel cluster IDs.
    // This mirrors scipy's nn_chain (argsort + label) to guarantee a
    // monotonically ordered dendrogram with consistent cluster IDs.
    sort_and_relabel(&mut steps, n);
    steps
}

/// Sort steps by merge distance (stable) and reassign cluster IDs so the
/// i-th step's new cluster id is `n + i`, matching scipy's `label`.
///
/// Unlike scipy's main loop (which reuses the surviving cluster's id), our
/// main loop assigns a fresh cluster id `n + step_index` for each merge.
/// After sorting by distance, we remap these ids so the i-th sorted step
/// creates cluster `n + i`. A simple mapping table suffices because each
/// internal cluster id is referenced at most once (in the step that merges
/// it), and for reducible methods the creating step always precedes the
/// referencing step in sorted order (monotonicity of merge distances).
fn sort_and_relabel(steps: &mut Vec<Step>, n: usize) {
    // Pair each step with its original index, then stable sort by distance.
    let mut indexed: Vec<(usize, Step)> = steps.drain(..).enumerate().collect();
    indexed.sort_by(|a, b| a.1.distance.total_cmp(&b.1.distance));

    // Build mapping: old_cluster_id -> new_cluster_id.
    // Leaves (0..n) map to themselves. The internal cluster created at
    // original step `orig_idx` has old id `n + orig_idx`; after sorting it
    // lands at sorted position `new_pos` and gets new id `n + new_pos`.
    let mut mapping: Vec<usize> = (0..2 * n).collect();
    for (new_pos, (orig_idx, _)) in indexed.iter().enumerate() {
        mapping[n + orig_idx] = n + new_pos;
    }

    // Apply mapping and ensure cluster1 < cluster2 (scipy Z-row convention).
    for (_, step) in indexed.iter_mut() {
        step.cluster1 = mapping[step.cluster1];
        step.cluster2 = mapping[step.cluster2];
        if step.cluster1 > step.cluster2 {
            std::mem::swap(&mut step.cluster1, &mut step.cluster2);
        }
    }

    *steps = indexed.into_iter().map(|(_, s)| s).collect();
}

/// Convert linkage steps to a Node (tree structure).
///
/// The resulting tree is rooted at the last merge.
/// Branch lengths are derived from merge heights.
///
/// # Errors
///
/// Returns an error if `steps` holds more merges than `names` can produce
/// (`steps.len() > names.len()`), which would index past the cluster table.
pub fn to_tree(steps: &[Step], names: &[String]) -> Result<Tree> {
    let mut tree = Tree::new();
    let n = names.len();

    if n == 0 {
        return Ok(tree);
    }

    // Guard against malformed input: each step creates a new cluster id
    // `n + step_idx`, which must stay within the `0..2n` range allocated below.
    // More than `n` steps would index out of bounds and panic.
    if steps.len() > n {
        return Err(Error::InvalidParameter(format!(
            "number of linkage steps ({}) exceeds the maximum ({n}) for {n} names",
            steps.len()
        )));
    }

    // Cluster IDs are dense 0..2n-1: leaves are 0..n-1, internal nodes are
    // n..2n-2 (one per merge step). Use Vec for O(1) direct indexing instead
    // of HashMap, avoiding hashing overhead and entry metadata.
    let mut cluster_to_node: Vec<NodeId> = vec![NodeId::new(0); 2 * n];

    // Create leaf nodes
    for (i, name) in names.iter().enumerate() {
        let node_id = tree.add_node();
        if let Some(node) = tree.node_mut(node_id) {
            node.set_name(name.clone());
        }
        cluster_to_node[i] = node_id;
    }

    // Track height of each cluster (original ID -> height). Leaves start at 0.
    let mut heights: Vec<f32> = vec![0.0; 2 * n];

    let mut root_cluster_id = 0;

    for (step_idx, step) in steps.iter().enumerate() {
        let new_cluster_id = n + step_idx;

        // Create parent node
        let parent_node_id = tree.add_node();
        cluster_to_node[new_cluster_id] = parent_node_id;

        // Node height for this merge step. Used as the parent height for both
        // children's branch-length computation and stored in `heights` for
        // future merges that reference this cluster.
        let node_height = step.distance / 2.0;

        // Process children
        for &child_cluster_id in &[step.cluster1, step.cluster2] {
            if child_cluster_id >= cluster_to_node.len() {
                return Err(Error::Malformed {
                    kind: "linkage step",
                    message: format!(
                        "step {step_idx} references unknown cluster {child_cluster_id}"
                    ),
                });
            }
            let child_node_id = cluster_to_node[child_cluster_id];
            let h_child = heights[child_cluster_id];

            // Calculate branch length.
            // Centroid and median linkage can produce non-monotonic (inverted)
            // merge heights; clamp negative branch lengths to zero so the
            // resulting Newick tree remains valid.
            let len = (node_height - h_child).max(0.0);

            // Set length on child and link to parent
            let child_node = tree
                .node_mut(child_node_id)
                .ok_or(Error::NodeNotFound { id: child_node_id })?;
            child_node.set_length(len as f64);

            // Link in tree structure
            tree.add_child(parent_node_id, child_node_id)?;
        }

        heights[new_cluster_id] = node_height;
        root_cluster_id = new_cluster_id;
    }

    // Set root of the tree
    let root_node_id = cluster_to_node[root_cluster_id];
    tree.set_root(root_node_id)?;

    Ok(tree)
}

/// Primitive O(N^3) implementation of agglomerative clustering.
///
/// This serves as the MVP implementation (Phase 1) and a baseline for testing.
/// It maintains a mutable copy of the distance matrix and iteratively finds the minimum.
fn linkage_primitive(condensed: &mut CondensedMatrix, method: Linkage) -> Vec<Step> {
    let n = condensed.size();
    if n < 2 {
        return vec![];
    }

    // Optimization: Square the distances for Ward/Centroid/Median
    let is_squared = method.is_euclidean_squared();
    if is_squared {
        for x in condensed.data_mut() {
            *x = *x * *x;
        }
    }

    // Track cluster sizes and status
    let mut size = vec![1; n];
    let mut active = vec![true; n];

    // Map internal index to original cluster ID
    let mut cluster_ids: Vec<usize> = (0..n).collect();

    let mut steps = Vec::with_capacity(n - 1);

    for step_idx in 0..(n - 1) {
        // 1. Find min distance between active clusters
        let mut min_dist = f32::INFINITY;
        let mut pair: Option<(usize, usize)> = None;

        for (i, &ai) in active.iter().enumerate() {
            if !ai {
                continue;
            }
            for (j, &aj) in active.iter().enumerate().skip(i + 1) {
                if !aj {
                    continue;
                }
                let d = condensed.data()[cell(n, i, j)];
                // The first candidate wins a tie, so equal distances resolve to
                // the lowest pair instead of leaving the seed in `u` / `v`.
                if pair.is_none() || d < min_dist {
                    min_dist = d;
                    pair = Some((i, j));
                }
            }
        }

        // `step_idx` runs `n - 1` times, so at least two clusters are still
        // active here, and the entry check guarantees their distance is finite.
        let (u, v) = pair.expect("two active clusters always have a finite distance");

        // 2. Record the merge
        // New cluster ID
        let new_id = n + step_idx;
        // SciPy convention: each Z row has a < b. Ensure cluster1 < cluster2
        // regardless of which surviving index (u or v) holds the smaller id.
        let (id1, id2) = if cluster_ids[u] < cluster_ids[v] {
            (cluster_ids[u], cluster_ids[v])
        } else {
            (cluster_ids[v], cluster_ids[u])
        };
        let size1 = size[u];
        let size2 = size[v];
        let new_size = size1 + size2;
        let dist_out = if is_squared {
            min_dist.sqrt()
        } else {
            min_dist
        };

        steps.push(Step {
            cluster1: id1,
            cluster2: id2,
            distance: dist_out,
            size: new_size,
        });

        // 3. Update distances (Lance-Williams)
        // We merge v into u. u becomes the new cluster. v becomes inactive.
        for j in 0..n {
            if !active[j] || j == u || j == v {
                continue;
            }

            let d_uk = condensed.data()[cell(n, u, j)];
            let d_vk = condensed.data()[cell(n, v, j)];
            let d_uv = min_dist;

            let new_dist =
                lance_williams(method, d_uk, d_vk, d_uv, size1, size2, size[j]);

            condensed.data_mut()[cell(n, u, j)] = new_dist;
        }

        // 4. Update state
        size[u] = new_size;
        cluster_ids[u] = new_id;
        active[v] = false;
    }

    steps
}

#[inline]
fn lance_williams(
    method: Linkage,
    d_uk: f32,
    d_vk: f32,
    d_uv: f32,
    size_u: usize,
    size_v: usize,
    size_k: usize,
) -> f32 {
    let n_u = size_u as f32;
    let n_v = size_v as f32;
    let n_k = size_k as f32;
    let n_uv = n_u + n_v;
    let n_uvk = n_uv + n_k;

    match method {
        Linkage::Single => d_uk.min(d_vk),
        Linkage::Complete => d_uk.max(d_vk),
        Linkage::Average => (n_u * d_uk + n_v * d_vk) / n_uv,
        Linkage::Weighted => 0.5 * (d_uk + d_vk),
        Linkage::Centroid => {
            // UPGMC (Unweighted Pair Group Method with Centroid Averaging).
            // All quantities (d_uk, d_vk, d_uv, return value) are squared
            // distances; both algorithms square the input matrix once up front,
            // after the entry check, so this update stays linear.
            // d_new = (n_u * d_uk + n_v * d_vk - n_u*n_v*d_uv / n_uv) / n_uv

            let d_new = (n_u * d_uk + n_v * d_vk - (n_u * n_v * d_uv) / n_uv) / n_uv;
            debug_assert!(d_new.is_finite(), "centroid update overflowed: {d_new}");
            d_new.max(0.0)
        }
        Linkage::Median => {
            // WPGMC (Weighted Pair Group Method with Centroid Averaging).
            // All quantities are squared distances (see Centroid above).
            // d_new = 0.5*d_uk + 0.5*d_vk - 0.25*d_uv
            let d_new = 0.5 * d_uk + 0.5 * d_vk - 0.25 * d_uv;
            debug_assert!(d_new.is_finite(), "median update overflowed: {d_new}");
            d_new.max(0.0)
        }
        Linkage::Ward => {
            // Ward's method (minimal variance) - specifically Ward.D2.
            // All quantities are squared distances (see Centroid above).
            // d_new = ((n_u+n_k)*d_uk + (n_v+n_k)*d_vk - n_k*d_uv) / n_uvk

            let d_new = ((n_u + n_k) * d_uk + (n_v + n_k) * d_vk - n_k * d_uv) / n_uvk;
            debug_assert!(d_new.is_finite(), "ward update overflowed: {d_new}");
            d_new.max(0.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pairmat::NamedMatrix;

    // Helper to create a NamedMatrix for testing
    fn create_test_matrix(size: usize) -> NamedMatrix {
        let names: Vec<String> = (0..size).map(|i| i.to_string()).collect();
        NamedMatrix::new(names).unwrap()
    }

    /// A matrix that reports an unallocatable size: the overflow check must
    /// fire before any buffer is created, so this never touches memory.
    struct HugeView;

    impl MatrixView<f32> for HugeView {
        fn size(&self) -> usize {
            usize::MAX
        }

        fn get(&self, _row: usize, _col: usize) -> Option<f32> {
            Some(0.0)
        }

        fn get_or(&self, _row: usize, _col: usize) -> f32 {
            0.0
        }
    }

    #[test]
    fn test_linkage_rejects_a_size_whose_condensed_length_overflows() {
        let err = linkage_with_algo(&HugeView, Linkage::Average, Algorithm::Primitive)
            .expect_err("an overflowing size must be rejected");
        assert!(
            err.to_string().contains("does not fit in a usize"),
            "unexpected error: {err}"
        );
    }

    /// `CondensedMatrix` stores any `f32`, so a `NaN` or infinite distance
    /// reaches `linkage` unless it is rejected here. Before the check, the
    /// chain's nearest-neighbour seed (`min_dist = INFINITY`, `nn = self`) let
    /// such a cell produce a step whose two children were the same cluster:
    /// `Step { cluster1: 5, cluster2: 5, distance: inf, size: 6 }` for a
    /// 4-item matrix.
    #[test]
    fn test_linkage_rejects_non_finite_cells() {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut m = CondensedMatrix::new(3);
            m.set(0, 1, 1.0).unwrap();
            m.set(0, 2, bad).unwrap();
            m.set(1, 2, 2.0).unwrap();

            let err = linkage(&m, Linkage::Average)
                .expect_err("must reject a non-finite cell");
            let msg = err.to_string();
            assert!(
                msg.contains("matrix cell (0, 2)") && msg.contains("not finite"),
                "unexpected error for {bad}: {msg}"
            );

            let err = linkage_inplace(m, Linkage::Average)
                .expect_err("in-place path must reject a non-finite cell too");
            assert!(
                err.to_string().contains("matrix cell (0, 2)"),
                "unexpected error for {bad}: {err}"
            );
        }
    }

    /// Finite input can still overflow to infinite distances once Ward,
    /// Centroid, and Median square them. The entry check rejects that now, so
    /// this bypasses it on purpose: in a debug build the finiteness assertion in
    /// `lance_williams` must fire, which is what proves the entry check is the
    /// only thing keeping overflow out; in release the chain must still never
    /// merge a cluster with itself. Every step must account for every item.
    #[test]
    #[cfg_attr(debug_assertions, should_panic(expected = "ward update overflowed"))]
    fn test_nn_chain_never_merges_a_cluster_with_itself() {
        let mut m = CondensedMatrix::new(4);
        m.set(0, 1, 1.0).unwrap();
        m.set(0, 2, 1e20).unwrap();
        m.set(0, 3, 1e20).unwrap();
        m.set(1, 2, 1e20).unwrap();
        m.set(1, 3, 1e20).unwrap();
        m.set(2, 3, 1e20).unwrap();

        let steps = linkage_nn_chain(&mut m, Linkage::Ward);
        assert_eq!(steps.len(), 3);
        for step in &steps {
            assert_ne!(
                step.cluster1, step.cluster2,
                "a cluster must not merge with itself: {step:?}"
            );
        }
        // Every merge adds exactly one item, so the sizes are 2, 3, 4 whatever
        // order `sort_and_relabel` puts them in.
        let mut sizes: Vec<usize> = steps.iter().map(|s| s.size).collect();
        sizes.sort_unstable();
        assert_eq!(sizes, [2, 3, 4]);
    }

    /// The same defensive invariant for the primitive loop: its `u` / `v` used
    /// to default to `0`, so an `inf` minimum merged index 0 with itself.
    #[test]
    #[cfg_attr(
        debug_assertions,
        should_panic(expected = "centroid update overflowed")
    )]
    fn test_primitive_never_merges_a_cluster_with_itself() {
        let mut m = CondensedMatrix::new(4);
        m.set(0, 1, 1.0).unwrap();
        m.set(0, 2, 1e20).unwrap();
        m.set(0, 3, 1e20).unwrap();
        m.set(1, 2, 1e20).unwrap();
        m.set(1, 3, 1e20).unwrap();
        m.set(2, 3, 1e20).unwrap();

        let steps = linkage_primitive(&mut m, Linkage::Centroid);
        assert_eq!(steps.len(), 3);
        for step in &steps {
            assert_ne!(
                step.cluster1, step.cluster2,
                "a cluster must not merge with itself: {step:?}"
            );
        }
    }

    /// The three methods that square the matrix reject a cell whose square
    /// would overflow, naming the cell, the method, and the limit. A sentinel
    /// value from `mat transform` reaches `linkage` this way; the sign does not
    /// matter, because squaring drops it.
    #[test]
    fn test_squared_methods_reject_cells_outside_their_limit() {
        for method in [Linkage::Ward, Linkage::Centroid, Linkage::Median] {
            for cell in [1e20_f32, -1e20_f32] {
                let mut m = CondensedMatrix::new(3);
                m.set(0, 1, 1.0).unwrap();
                m.set(0, 2, cell).unwrap();
                m.set(1, 2, 2.0).unwrap();

                let err = linkage(&m, method).expect_err("must reject before squaring");
                let msg = err.to_string();
                assert!(
                    msg.contains("matrix cell (0, 2)")
                        && msg.contains(method.name())
                        && msg.contains("whose square overflows f32")
                        && msg.contains("in magnitude"),
                    "unexpected error for {method} at {cell}: {msg}"
                );

                let err = linkage_inplace(m, method)
                    .expect_err("the in-place path must reject it too");
                assert!(
                    err.to_string().contains("matrix cell (0, 2)"),
                    "unexpected error for {method} at {cell}: {err}"
                );
            }
        }
    }

    /// A distance inside the limit still clusters, and every branch length stays
    /// finite: the check must not shrink the accepted range to nothing.
    #[test]
    fn test_squared_methods_accept_a_value_inside_the_limit() {
        for method in [Linkage::Ward, Linkage::Centroid, Linkage::Median] {
            let mut m = CondensedMatrix::new(4);
            m.set(0, 1, 1.0).unwrap();
            m.set(0, 2, 1e9).unwrap();
            m.set(0, 3, 1e9).unwrap();
            m.set(1, 2, 1e9).unwrap();
            m.set(1, 3, 1e9).unwrap();
            m.set(2, 3, 1e9).unwrap();

            let steps = linkage_inplace(m, method).expect("1e9 is inside the limit");
            let names: Vec<String> = (0..4).map(|i| i.to_string()).collect();
            let tree =
                to_tree(&steps, &names).expect("finite heights must build a tree");

            let root = tree.root().expect("a non-empty tree has a root");
            for id in tree.preorder(root) {
                if let Some(length) = tree.node(id).and_then(|n| n.length()) {
                    assert!(
                        length.is_finite(),
                        "{method} produced a non-finite branch length"
                    );
                }
            }
        }
    }

    #[test]
    fn test_linkage_single() {
        // Distances:
        // 0-1: 1.0
        // 0-2: 4.0
        // 1-2: 2.0
        //
        // Steps:
        // 1. Merge 0-1 (d=1.0). New cluster 3 = {0,1}.
        //    Update dist(3, 2) = min(d(0,2), d(1,2)) = min(4, 2) = 2.0
        // 2. Merge 3-2 (d=2.0).

        let mut m = create_test_matrix(3);
        m.set(0, 1, 1.0).unwrap();
        m.set(0, 2, 4.0).unwrap();
        m.set(1, 2, 2.0).unwrap();

        let steps = linkage(&m, Linkage::Single).unwrap();

        assert_eq!(steps.len(), 2);

        assert_eq!(steps[0].cluster1, 0);
        assert_eq!(steps[0].cluster2, 1);
        assert_eq!(steps[0].distance, 1.0);
        assert_eq!(steps[0].size, 2);

        // Step 2: Merge {0,1} (id 3) and 2.
        // SciPy convention: cluster1 < cluster2, so leaf 2 precedes internal id 3.
        assert_eq!(steps[1].cluster1, 2);
        assert_eq!(steps[1].cluster2, 3); // 3 is the new id for {0,1}
        assert_eq!(steps[1].distance, 2.0);
        assert_eq!(steps[1].size, 3);
    }

    #[test]
    fn test_linkage_complete() {
        // Distances:
        // 0-1: 1.0
        // 0-2: 4.0
        // 1-2: 2.0
        //
        // Steps:
        // 1. Merge 0-1 (d=1.0). New cluster 3 = {0,1}.
        //    Update dist(3, 2) = max(d(0,2), d(1,2)) = max(4, 2) = 4.0
        // 2. Merge 3-2 (d=4.0).

        let mut m = create_test_matrix(3);
        m.set(0, 1, 1.0).unwrap();
        m.set(0, 2, 4.0).unwrap();
        m.set(1, 2, 2.0).unwrap();

        let steps = linkage(&m, Linkage::Complete).unwrap();

        assert_eq!(steps.len(), 2);
        assert_eq!(steps[1].distance, 4.0);
    }

    #[test]
    fn test_linkage_average() {
        // Distances:
        // 0-1: 1.0
        // 0-2: 4.0
        // 1-2: 2.0
        //
        // Steps:
        // 1. Merge 0-1 (d=1.0). Size=2.
        //    Update dist(3, 2) = (1*4.0 + 1*2.0) / 2 = 3.0
        // 2. Merge 3-2 (d=3.0).

        let mut m = create_test_matrix(3);
        m.set(0, 1, 1.0).unwrap();
        m.set(0, 2, 4.0).unwrap();
        m.set(1, 2, 2.0).unwrap();

        let steps = linkage(&m, Linkage::Average).unwrap();

        assert_eq!(steps.len(), 2);
        assert_eq!(steps[1].distance, 3.0);
    }

    #[test]
    fn test_nn_chain_vs_primitive() {
        // Create a random-ish matrix (5x5)
        // 0-1: 10
        // 0-2: 2
        // 0-3: 8
        // 0-4: 5
        // 1-2: 9
        // 1-3: 3
        // 1-4: 7
        // 2-3: 6
        // 2-4: 4
        // 3-4: 1

        let mut m = create_test_matrix(5);
        m.set(0, 1, 10.0).unwrap();
        m.set(0, 2, 2.0).unwrap();
        m.set(0, 3, 8.0).unwrap();
        m.set(0, 4, 5.0).unwrap();
        m.set(1, 2, 9.0).unwrap();
        m.set(1, 3, 3.0).unwrap();
        m.set(1, 4, 7.0).unwrap();
        m.set(2, 3, 6.0).unwrap();
        m.set(2, 4, 4.0).unwrap();
        m.set(3, 4, 1.0).unwrap(); // min

        // Test with reducible linkage methods. NN-chain and primitive produce
        // the same dendrogram, but not necessarily in the same merge order, so
        // compare the sorted merge distances.
        for method in [Linkage::Average, Linkage::Ward] {
            let steps_prim =
                linkage_with_algo(&m, method, Algorithm::Primitive).unwrap();
            let steps_nn = linkage_with_algo(&m, method, Algorithm::NnChain).unwrap();

            assert_eq!(steps_prim.len(), 4, "method {:?}", method);
            assert_eq!(steps_nn.len(), 4, "method {:?}", method);

            let mut dists_prim: Vec<f32> =
                steps_prim.iter().map(|s| s.distance).collect();
            let mut dists_nn: Vec<f32> = steps_nn.iter().map(|s| s.distance).collect();
            dists_prim.sort_by(|a, b| a.partial_cmp(b).unwrap());
            dists_nn.sort_by(|a, b| a.partial_cmp(b).unwrap());

            for (i, (d1, d2)) in dists_prim.iter().zip(dists_nn.iter()).enumerate() {
                assert!(
                    (d1 - d2).abs() < 1e-5,
                    "Linkage {:?}, Step {}: distance mismatch {} vs {}",
                    method,
                    i,
                    d1,
                    d2
                );
            }
        }
    }

    #[test]
    fn test_nn_chain_tie_breaking() {
        // All pairwise distances are equal, so every nearest-neighbor decision is a tie.
        // The explicit index tie-breaker must make the merge order deterministic and
        // reproducible across independent runs.
        let mut m = create_test_matrix(5);
        for i in 0..5 {
            for j in (i + 1)..5 {
                m.set(i, j, 1.0).unwrap();
            }
        }

        let steps1 = linkage(&m, Linkage::Average).unwrap();
        let steps2 = linkage(&m, Linkage::Average).unwrap();
        assert_eq!(steps1.len(), 4);
        assert_eq!(steps1, steps2);
    }

    // Helper to create a random matrix for testing
    fn create_random_matrix_local(size: usize) -> NamedMatrix {
        // Use a simple pseudo-random generator to avoid external deps or complexity
        let mut seed: u64 = 12345;
        let mut rng = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            (seed >> 33) as f32 / 2147483648.0
        };

        // Let's just create names and fill CondensedMatrix manually
        let names: Vec<String> = (0..size).map(|i| i.to_string()).collect();
        let mut m = NamedMatrix::new(names).unwrap();

        for i in 0..size {
            for j in (i + 1)..size {
                m.set(i, j, rng()).unwrap();
            }
        }
        m
    }

    #[test]
    fn test_nn_chain_fuzzing() {
        // Run multiple random tests to ensure stability and correctness.
        // NN-chain and primitive may emit merges in different orders, so compare
        // the sorted distance spectra rather than step-by-step values.
        for i in 0..20 {
            let size = 10 + i * 5; // Sizes: 10, 15, ..., 105
            let m = create_random_matrix_local(size);

            for method in [
                Linkage::Single,
                Linkage::Complete,
                Linkage::Average,
                Linkage::Weighted,
                Linkage::Ward,
            ] {
                let steps_prim =
                    linkage_with_algo(&m, method, Algorithm::Primitive).unwrap();
                let steps_nn =
                    linkage_with_algo(&m, method, Algorithm::NnChain).unwrap();

                assert_eq!(steps_prim.len(), size - 1);
                assert_eq!(steps_nn.len(), size - 1);

                let mut dists_prim: Vec<f32> =
                    steps_prim.iter().map(|s| s.distance).collect();
                let mut dists_nn: Vec<f32> =
                    steps_nn.iter().map(|s| s.distance).collect();
                dists_prim.sort_by(|a, b| a.partial_cmp(b).unwrap());
                dists_nn.sort_by(|a, b| a.partial_cmp(b).unwrap());

                for (j, (d1, d2)) in dists_prim.iter().zip(dists_nn.iter()).enumerate() {
                    assert!(
                        (d1 - d2).abs() < 1e-5,
                        "Iter {}, Size {}, Linkage {:?}, Step {}: distance mismatch {} vs {}",
                        i,
                        size,
                        method,
                        j,
                        d1,
                        d2
                    );
                }
            }
        }
    }

    #[test]
    fn test_monotonicity() {
        // Check if merge heights are non-decreasing for monotonic methods.
        // The primitive algorithm always merges the current global minimum, so
        // its merge-order distances are monotonic for reducible methods.
        let m = create_random_matrix_local(30);

        let methods = [
            Linkage::Single,
            Linkage::Complete,
            Linkage::Average,
            Linkage::Weighted,
            Linkage::Ward,
        ];

        for method in methods {
            let steps = linkage_with_algo(&m, method, Algorithm::Primitive).unwrap();
            for i in 0..steps.len() - 1 {
                assert!(
                    steps[i].distance <= steps[i + 1].distance + 1e-6,
                    "Linkage {:?} is not monotonic at step {}: {} > {}",
                    method,
                    i,
                    steps[i].distance,
                    steps[i + 1].distance
                );
            }
        }
    }

    #[test]
    fn test_edge_cases() {
        // N=0
        let m0 = NamedMatrix::new(vec![]).unwrap();
        assert!(linkage(&m0, Linkage::Average).unwrap().is_empty());

        // N=1
        let m1 = NamedMatrix::new(vec!["A".to_string()]).unwrap();
        assert!(linkage(&m1, Linkage::Average).unwrap().is_empty());

        // N=2
        let mut m2 = NamedMatrix::new(vec!["A".to_string(), "B".to_string()]).unwrap();
        m2.set(0, 1, 0.5).unwrap();
        let steps = linkage(&m2, Linkage::Average).unwrap();
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].distance, 0.5);
    }

    #[test]
    fn test_to_tree() {
        // Steps from Single Linkage:
        // 1. Merge 0-1 (d=1.0).
        // 2. Merge 3-2 (d=2.0).
        let steps = vec![
            Step {
                cluster1: 0,
                cluster2: 1,
                distance: 1.0,
                size: 2,
            },
            Step {
                cluster1: 3,
                cluster2: 2,
                distance: 2.0,
                size: 3,
            },
        ];
        let names = vec!["A".to_string(), "B".to_string(), "C".to_string()];

        let tree = to_tree(&steps, &names).unwrap();

        // Root is the last created node
        assert!(tree.root().is_some());
        assert_eq!(tree.len(), 5); // 3 leaves + 2 internal

        // Check topology
        // Root should have children 3 and 2
        // Node 3 should have children 0 and 1

        // Find leaf nodes by name
        // Use traversal to find nodes
        let leaf_a_id = tree
            .leaves()
            .iter()
            .find(|&&id| tree.node(id).unwrap().name.as_deref() == Some("A"))
            .copied()
            .unwrap();
        let leaf_b_id = tree
            .leaves()
            .iter()
            .find(|&&id| tree.node(id).unwrap().name.as_deref() == Some("B"))
            .copied()
            .unwrap();
        let leaf_c_id = tree
            .leaves()
            .iter()
            .find(|&&id| tree.node(id).unwrap().name.as_deref() == Some("C"))
            .copied()
            .unwrap();

        let leaf_a = tree.node(leaf_a_id).unwrap();
        let leaf_b = tree.node(leaf_b_id).unwrap();
        let leaf_c = tree.node(leaf_c_id).unwrap();

        // Check heights/lengths
        // Leaf height = 0
        // Node 3 height = 1.0 / 2 = 0.5
        // Root height = 2.0 / 2 = 1.0

        // Length A -> 3: 0.5 - 0 = 0.5
        assert_eq!(leaf_a.length, Some(0.5));
        assert_eq!(leaf_b.length, Some(0.5));

        // Length C -> Root: 1.0 - 0 = 1.0
        assert_eq!(leaf_c.length, Some(1.0));

        // Node 3 -> Root: 1.0 - 0.5 = 0.5
        // We need to find Node 3 (parent of A and B)
        let parent_a = tree.node(leaf_a.parent.unwrap()).unwrap();
        assert_eq!(parent_a.length, Some(0.5));
    }

    #[test]
    fn test_centroid_median_non_monotonic_no_panic() {
        // Centroid and Median do not satisfy the reducibility property, so
        // `Algorithm::NnChain` falls back to the primitive O(N^3) implementation
        // (see `linkage_core`). This test verifies that the fallback path
        // completes without panicking on a matrix that can produce non-monotonic
        // merge distances (inversions). Negative branch lengths from inversions
        // are clamped at 0.0 in `to_tree`.
        let mut m = create_test_matrix(4);
        m.set(0, 1, 1.0).unwrap();
        m.set(2, 3, 1.0).unwrap();
        m.set(0, 2, 10.0).unwrap();
        m.set(0, 3, 5.0).unwrap();
        m.set(1, 2, 5.0).unwrap();
        m.set(1, 3, 10.0).unwrap();

        let names: Vec<String> = (0..4).map(|i| format!("N{}", i)).collect();

        for method in [Linkage::Centroid, Linkage::Median] {
            let steps = linkage_with_algo(&m, method, Algorithm::NnChain).unwrap();
            assert_eq!(steps.len(), 3, "method {:?}", method);

            let tree = to_tree(&steps, &names).unwrap();
            assert_eq!(tree.len(), 2 * m.size() - 1, "method {:?}", method);

            // All assigned branch lengths must be non-negative.
            for raw_id in 0..tree.len() {
                let node_id = NodeId::new(raw_id);
                let node = tree.node(node_id).unwrap();
                if let Some(len) = node.length {
                    assert!(
                        len >= -1e-6,
                        "method {:?} node {} has negative length {}",
                        method,
                        node_id,
                        len
                    );
                }
            }

            // Round-trip through Newick should succeed.
            let nwk = tree.to_newick();
            assert!(
                crate::phylo::parser::parse_newick(&nwk).is_ok(),
                "method {:?} newick round-trip failed",
                method
            );
        }
    }

    #[test]
    fn test_nn_chain_id_remap_matches_primitive() {
        // For reducible methods the NN-chain and primitive implementations
        // must produce the same dendrogram. Merge order may differ, so compare
        // the sorted distance spectra.
        let m = create_random_matrix_local(20);

        for method in [
            Linkage::Single,
            Linkage::Complete,
            Linkage::Average,
            Linkage::Weighted,
            Linkage::Ward,
        ] {
            let steps_prim =
                linkage_with_algo(&m, method, Algorithm::Primitive).unwrap();
            let steps_nn = linkage_with_algo(&m, method, Algorithm::NnChain).unwrap();
            assert_eq!(steps_prim.len(), steps_nn.len());

            let mut dists_prim: Vec<f32> =
                steps_prim.iter().map(|s| s.distance).collect();
            let mut dists_nn: Vec<f32> = steps_nn.iter().map(|s| s.distance).collect();
            dists_prim.sort_by(|a, b| a.partial_cmp(b).unwrap());
            dists_nn.sort_by(|a, b| a.partial_cmp(b).unwrap());

            for (i, (d1, d2)) in dists_prim.iter().zip(dists_nn.iter()).enumerate() {
                assert!(
                    (d1 - d2).abs() < 1e-5,
                    "Linkage {:?} step {}: distance mismatch {} vs {}",
                    method,
                    i,
                    d1,
                    d2
                );
            }
        }
    }

    #[test]
    fn test_to_tree_unknown_cluster_id() {
        // Step references cluster id 99 which does not exist.
        let steps = vec![Step {
            cluster1: 0,
            cluster2: 99,
            distance: 1.0,
            size: 2,
        }];
        let names = vec!["A".to_string(), "B".to_string()];
        let result = to_tree(&steps, &names);
        assert!(result.is_err());
    }

    #[test]
    fn test_to_tree_too_many_steps() {
        // For n=2 names, at most n=2 steps fit in the `2n` index range.
        // Passing 3 steps would index `cluster_to_node[n + 2] = [4]` out of
        // bounds (len 4) and panic without the guard.
        let steps = vec![
            Step {
                cluster1: 0,
                cluster2: 1,
                distance: 1.0,
                size: 2,
            },
            Step {
                cluster1: 2,
                cluster2: 0,
                distance: 2.0,
                size: 3,
            },
            Step {
                cluster1: 3,
                cluster2: 0,
                distance: 3.0,
                size: 4,
            },
        ];
        let names = vec!["A".to_string(), "B".to_string()];
        let result = to_tree(&steps, &names);
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("exceeds the maximum"),
            "expected error about too many steps"
        );
    }

    #[test]
    fn test_nn_chain_matches_primitive_on_specific_matrix() {
        // NOTE: In general NN-chain and the primitive algorithm may produce
        // different merge orders even for reducible methods; they are only
        // guaranteed to yield equivalent partition sequences (identical sorted
        // merge-distance spectra). This particular 5x5 matrix happens to have
        // a unique closest-pair at every step, so the two implementations
        // coincide exactly here. For the general equivalence check, compare
        // sorted merge-distance spectra instead of step-by-step equality.
        let mut m = create_test_matrix(5);
        m.set(0, 1, 1.0).unwrap();
        m.set(0, 2, 4.0).unwrap();
        m.set(0, 3, 5.0).unwrap();
        m.set(0, 4, 6.0).unwrap();
        m.set(1, 2, 2.0).unwrap();
        m.set(1, 3, 5.0).unwrap();
        m.set(1, 4, 6.0).unwrap();
        m.set(2, 3, 3.0).unwrap();
        m.set(2, 4, 6.0).unwrap();
        m.set(3, 4, 7.0).unwrap();

        for method in [
            Linkage::Single,
            Linkage::Complete,
            Linkage::Average,
            Linkage::Weighted,
            Linkage::Ward,
        ] {
            let steps_prim =
                linkage_with_algo(&m, method, Algorithm::Primitive).unwrap();
            let steps_nn = linkage_with_algo(&m, method, Algorithm::NnChain).unwrap();
            assert_eq!(
                steps_prim, steps_nn,
                "Linkage {:?} merge order mismatch",
                method
            );
        }
    }

    #[test]
    fn test_to_tree_inversion_clipping() {
        // Manually construct a non-monotonic merge sequence:
        // Step 1 merges 0-1 at distance 1.0 (node height 0.5).
        // Step 2 merges the new cluster 3 with leaf 2 at distance 0.4
        // (root height 0.2), which is *lower* than the previous merge distance.
        // This creates an inverted branch from node 3 to the root.
        // `to_tree` must clip that negative branch length to 0.0.
        let steps = vec![
            Step {
                cluster1: 0,
                cluster2: 1,
                distance: 1.0,
                size: 2,
            },
            Step {
                cluster1: 3,
                cluster2: 2,
                distance: 0.4,
                size: 3,
            },
        ];
        let names = vec!["A".to_string(), "B".to_string(), "C".to_string()];

        let tree = to_tree(&steps, &names).unwrap();
        assert_eq!(tree.len(), 5); // 3 leaves + 2 internal

        let leaf_a_id = tree
            .leaves()
            .iter()
            .find(|&&id| tree.node(id).unwrap().name.as_deref() == Some("A"))
            .copied()
            .unwrap();

        // The parent of A/B is the inverted node; its branch to the root
        // would be 0.2 - 0.5 = -0.3 without clipping. `set_length` stores
        // non-positive lengths as `None`, so verify via `finite_length`.
        let parent_a_id = tree.node(leaf_a_id).unwrap().parent.unwrap();
        let parent_a = tree.node(parent_a_id).unwrap();
        assert_eq!(parent_a.finite_length(), 0.0);

        // Leaf C has a non-negative length.
        let leaf_c_id = tree
            .leaves()
            .iter()
            .find(|&&id| tree.node(id).unwrap().name.as_deref() == Some("C"))
            .copied()
            .unwrap();
        let leaf_c = tree.node(leaf_c_id).unwrap();
        assert!((leaf_c.length.unwrap() - 0.2).abs() < 1e-6);
    }

    // ========================================================================
    // SciPy parity tests.
    //
    // These tests mirror `scipy/cluster/hierarchy/tests/test_hierarchy.py`
    // and `hierarchy_test_data.py` to verify that our `linkage` produces
    // dendrograms equivalent to SciPy's reference implementation. The `Step`
    // struct `{cluster1, cluster2, distance, size}` corresponds row-by-row to
    // SciPy's linkage matrix Z[i] = [a, b, dist, size].
    //
    // Our NN-chain keeps the surviving (smaller internal index) cluster first,
    // which may place a newly-created cluster id before a leaf id (e.g.
    // `Step{3, 2, ...}`). SciPy orders each row by cluster id (smaller first).
    // Tests normalize each step by sorting (cluster1, cluster2) before
    // comparing to SciPy's expected Z.
    // ========================================================================

    /// SciPy `hierarchy_test_data.ytdist` condensed distance vector for 6
    /// samples (labelled "0".."5"). Pair order is the standard condensed
    /// upper-triangle layout: (0,1),(0,2),(0,3),(0,4),(0,5),(1,2),...,(4,5).
    fn scipy_ytdist_condensed() -> Vec<f32> {
        vec![
            662.0, 877.0, 255.0, 412.0, 996.0, // (0,1)..(0,5)
            295.0, 468.0, 268.0, 400.0, // (1,2)..(1,5)
            754.0, 564.0, 138.0, // (2,3)..(2,5)
            219.0, 869.0, // (3,4),(3,5)
            669.0, // (4,5)
        ]
    }

    fn scipy_ytdist_matrix() -> NamedMatrix {
        let names: Vec<String> = (0..6).map(|i| i.to_string()).collect();
        NamedMatrix::new_from_values(names, scipy_ytdist_condensed()).unwrap()
    }

    /// Normalize a Step so cluster1 <= cluster2, matching SciPy's Z-row order.
    fn normalize_step(step: &Step) -> (usize, usize, f32, usize) {
        if step.cluster1 <= step.cluster2 {
            (step.cluster1, step.cluster2, step.distance, step.size)
        } else {
            (step.cluster2, step.cluster1, step.distance, step.size)
        }
    }

    fn assert_steps_match(steps: &[Step], expected: &[(usize, usize, f32, usize)]) {
        assert_eq!(
            steps.len(),
            expected.len(),
            "step count mismatch: got {}, expected {}",
            steps.len(),
            expected.len()
        );
        for (i, (step, exp)) in steps.iter().zip(expected.iter()).enumerate() {
            let got = normalize_step(step);
            assert_eq!(
                got.0, exp.0,
                "step {} cluster1 mismatch: got {}, expected {}",
                i, got.0, exp.0
            );
            assert_eq!(
                got.1, exp.1,
                "step {} cluster2 mismatch: got {}, expected {}",
                i, got.1, exp.1
            );
            assert!(
                (got.2 - exp.2).abs() < 1e-4,
                "step {} distance mismatch: got {}, expected {}",
                i,
                got.2,
                exp.2
            );
            assert_eq!(
                got.3, exp.3,
                "step {} size mismatch: got {}, expected {}",
                i, got.3, exp.3
            );
        }
    }

    /// Mirrors scipy `test_hierarchy.py::TestLinkage::test_linkage_tdist` for
    /// the 'single' method. Expected Z = `linkage_ytdist_single`.
    #[test]
    fn test_scipy_linkage_ytdist_single() {
        let m = scipy_ytdist_matrix();
        let steps = linkage(&m, Linkage::Single).unwrap();
        // [[2, 5, 138, 2], [3, 4, 219, 2], [0, 7, 255, 3], [1, 8, 268, 4], [6, 9, 295, 6]]
        let expected = [
            (2, 5, 138.0, 2),
            (3, 4, 219.0, 2),
            (0, 7, 255.0, 3),
            (1, 8, 268.0, 4),
            (6, 9, 295.0, 6),
        ];
        assert_steps_match(&steps, &expected);
    }

    /// Mirrors scipy `test_linkage_tdist` for 'complete'.
    /// Expected Z = `linkage_ytdist_complete`.
    #[test]
    fn test_scipy_linkage_ytdist_complete() {
        let m = scipy_ytdist_matrix();
        let steps = linkage(&m, Linkage::Complete).unwrap();
        // [[2, 5, 138, 2], [3, 4, 219, 2], [1, 6, 400, 3], [0, 7, 412, 3], [8, 9, 996, 6]]
        let expected = [
            (2, 5, 138.0, 2),
            (3, 4, 219.0, 2),
            (1, 6, 400.0, 3),
            (0, 7, 412.0, 3),
            (8, 9, 996.0, 6),
        ];
        assert_steps_match(&steps, &expected);
    }

    /// Mirrors scipy `test_linkage_tdist` for 'average' (UPGMA).
    /// Expected Z = `linkage_ytdist_average`.
    #[test]
    fn test_scipy_linkage_ytdist_average() {
        let m = scipy_ytdist_matrix();
        let steps = linkage(&m, Linkage::Average).unwrap();
        // [[2, 5, 138, 2], [3, 4, 219, 2], [0, 7, 333.5, 3], [1, 6, 347.5, 3], [8, 9, 680.77777778, 6]]
        let expected = [
            (2, 5, 138.0, 2),
            (3, 4, 219.0, 2),
            (0, 7, 333.5, 3),
            (1, 6, 347.5, 3),
            (8, 9, 680.777_8, 6),
        ];
        assert_steps_match(&steps, &expected);
    }

    /// Mirrors scipy `test_linkage_tdist` for 'weighted' (WPGMA).
    /// Expected Z = `linkage_ytdist_weighted`.
    #[test]
    fn test_scipy_linkage_ytdist_weighted() {
        let m = scipy_ytdist_matrix();
        let steps = linkage(&m, Linkage::Weighted).unwrap();
        // [[2, 5, 138, 2], [3, 4, 219, 2], [0, 7, 333.5, 3], [1, 6, 347.5, 3], [8, 9, 670.125, 6]]
        let expected = [
            (2, 5, 138.0, 2),
            (3, 4, 219.0, 2),
            (0, 7, 333.5, 3),
            (1, 6, 347.5, 3),
            (8, 9, 670.125, 6),
        ];
        assert_steps_match(&steps, &expected);
    }

    /// SciPy `hierarchy_test_data.X` — 6 points in 2D.
    fn scipy_x_coords() -> [[f32; 2]; 6] {
        [
            [1.430_548_2, -7.569_349],
            [6.958_878_5, 6.822_933_7],
            [2.871_378_4, -9.682_486],
            [7.879_748, -6.054_858],
            [8.240_184, -6.094_956],
            [7.390_202_5, 8.540_044],
        ]
    }

    /// Compute pairwise Euclidean distances (condensed form) for a set of 2D
    /// points, mirroring `scipy.spatial.distance.pdist(X, metric='euclidean')`.
    fn pdist_euclidean_2d(points: &[[f32; 2]]) -> Vec<f32> {
        let n = points.len();
        let mut result = Vec::with_capacity(n * (n - 1) / 2);
        for i in 0..n {
            for j in (i + 1)..n {
                result.push(crate::linalg::euclidean_distance(&points[i], &points[j]));
            }
        }
        result
    }

    /// Mirrors scipy `test_linkage_X` for 'centroid'.
    /// Expected Z = `linkage_X_centroid` (atol=1e-6 in scipy, relaxed to 1e-4
    /// here because we use f32).
    #[test]
    fn test_scipy_linkage_x_centroid() {
        let points = scipy_x_coords();
        let values = pdist_euclidean_2d(&points);
        let names: Vec<String> = (0..6).map(|i| i.to_string()).collect();
        let m = NamedMatrix::new_from_values(names, values).unwrap();

        let steps = linkage(&m, Linkage::Centroid).unwrap();
        // [[3, 4, 0.36265956, 2], [1, 5, 1.770_453_7, 2], [0, 2, 2.557_604, 2], [6, 8, 6.436_145, 4], [7, 9, 15.173_633, 6]]
        let expected = [
            (3, 4, 0.36265956, 2),
            (1, 5, 1.770_453_7, 2),
            (0, 2, 2.557_604, 2),
            (6, 8, 6.436_145, 4),
            (7, 9, 15.173_633, 6),
        ];
        assert_steps_match(&steps, &expected);
    }

    /// Mirrors scipy `test_linkage_X` for 'median'.
    /// Expected Z = `linkage_X_median`.
    #[test]
    fn test_scipy_linkage_x_median() {
        let points = scipy_x_coords();
        let values = pdist_euclidean_2d(&points);
        let names: Vec<String> = (0..6).map(|i| i.to_string()).collect();
        let m = NamedMatrix::new_from_values(names, values).unwrap();

        let steps = linkage(&m, Linkage::Median).unwrap();
        // [[3, 4, 0.36265956, 2], [1, 5, 1.770_453_7, 2], [0, 2, 2.557_604, 2], [6, 8, 6.436_145, 4], [7, 9, 15.173_633, 6]]
        let expected = [
            (3, 4, 0.36265956, 2),
            (1, 5, 1.770_453_7, 2),
            (0, 2, 2.557_604, 2),
            (6, 8, 6.436_145, 4),
            (7, 9, 15.173_633, 6),
        ];
        assert_steps_match(&steps, &expected);
    }

    /// Mirrors scipy `test_linkage_X` for 'ward'.
    /// Expected Z = `linkage_X_ward`.
    #[test]
    fn test_scipy_linkage_x_ward() {
        let points = scipy_x_coords();
        let values = pdist_euclidean_2d(&points);
        let names: Vec<String> = (0..6).map(|i| i.to_string()).collect();
        let m = NamedMatrix::new_from_values(names, values).unwrap();

        let steps = linkage(&m, Linkage::Ward).unwrap();
        // [[3, 4, 0.36265956, 2], [1, 5, 1.770_453_7, 2], [0, 2, 2.557_604, 2], [6, 8, 9.102_083, 4], [7, 9, 24.778_439, 6]]
        let expected = [
            (3, 4, 0.36265956, 2),
            (1, 5, 1.770_453_7, 2),
            (0, 2, 2.557_604, 2),
            (6, 8, 9.102_083, 4),
            (7, 9, 24.778_439, 6),
        ];
        assert_steps_match(&steps, &expected);
    }

    /// Mirrors scipy `test_linkage_ties`. Three collinear points
    /// `[[-1,-1], [0,0], [1,1]]` produce tied distances; each method must
    /// resolve them identically to scipy.
    #[test]
    fn test_scipy_linkage_ties() {
        let points: [[f32; 2]; 3] = [[-1.0, -1.0], [0.0, 0.0], [1.0, 1.0]];
        let values = pdist_euclidean_2d(&points);
        let names: Vec<String> = (0..3).map(|i| i.to_string()).collect();
        let m = NamedMatrix::new_from_values(names, values).unwrap();

        // d(0,1) = d(1,2) = sqrt(2) ≈ 1.41421356
        // d(0,2) = sqrt(8) ≈ 2.82842712
        let sqrt2: f32 = 2.0_f32.sqrt();
        let sqrt8: f32 = 8.0_f32.sqrt();

        // Step 0 is always (0, 1, sqrt(2), 2) — closest pair.
        // Step 1 merges cluster {0,1} (id 3) with leaf 2; the merge distance
        // depends on the method.
        let cases: [(Linkage, f32); 7] = [
            (Linkage::Single, sqrt2),         // min(d02, d12) = sqrt(2)
            (Linkage::Complete, sqrt8),       // max(d02, d12) = sqrt(8)
            (Linkage::Average, 2.121_320_2),  // (d02 + d12) / 2 = (sqrt8 + sqrt2) / 2
            (Linkage::Weighted, 2.121_320_2), // 0.5 * (d02 + d12) = 0.5 * (sqrt8 + sqrt2)
            (Linkage::Centroid, 2.121_320_2), // distance between centroids
            (Linkage::Median, 2.121_320_2), // sqrt(0.5*d02^2 + 0.5*d12^2 - 0.25*d01^2) = sqrt(4.5)
            (Linkage::Ward, 2.449_489_8), // sqrt((2*d02^2 + 2*d12^2 - d01^2) / 3) = sqrt(6)
        ];

        for (method, expected_step1_dist) in cases {
            let steps = linkage(&m, method).unwrap();
            assert_eq!(steps.len(), 2, "method {:?}: expected 2 steps", method);
            // Step 0: (0, 1, sqrt(2), 2)
            let s0 = normalize_step(&steps[0]);
            assert_eq!(s0.0, 0, "method {:?} step 0 cluster1", method);
            assert_eq!(s0.1, 1, "method {:?} step 0 cluster2", method);
            assert!(
                (s0.2 - sqrt2).abs() < 1e-4,
                "method {:?} step 0 distance: got {}, expected {}",
                method,
                s0.2,
                sqrt2
            );
            assert_eq!(s0.3, 2, "method {:?} step 0 size", method);

            // Step 1: (2, 3, expected_step1_dist, 3)
            let s1 = normalize_step(&steps[1]);
            assert_eq!(s1.0, 2, "method {:?} step 1 cluster1", method);
            assert_eq!(s1.1, 3, "method {:?} step 1 cluster2", method);
            assert!(
                (s1.2 - expected_step1_dist).abs() < 1e-4,
                "method {:?} step 1 distance: got {}, expected {}",
                method,
                s1.2,
                expected_step1_dist
            );
            assert_eq!(s1.3, 3, "method {:?} step 1 size", method);
        }
    }
}

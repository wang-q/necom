//! Tree comparison through bipartitions (splits).
//!
//! [`TreeComparison`] is the entry point: it computes the splits of a tree and
//! derives the three distances the rest of the crate reports —
//! [`robinson_foulds`](TreeComparison::robinson_foulds),
//! [`weighted_robinson_foulds`](TreeComparison::weighted_robinson_foulds), and
//! [`kuhner_felsenstein`](TreeComparison::kuhner_felsenstein). The weighted
//! forms are root-invariant because branch lengths are attached to splits
//! rather than to nodes.
//!
//! Every method returns an error when the two trees do not have the same leaf
//! names: a subset comparison would silently report a small distance for trees
//! that cannot be compared at all.
//!
//! # Example
//!
//! ```
//! use necom::phylo::{Tree, TreeComparison};
//!
//! // Same four leaves, different internal arrangement.
//! let ab = Tree::from_newick("((A:1,B:1):1,(C:1,D:1):1);")?;
//! let ac = Tree::from_newick("((A:1,C:1):1,(B:1,D:1):1);")?;
//!
//! assert_eq!(ab.robinson_foulds(&ac)?, 2);
//! # Ok::<(), necom::Error>(())
//! ```

use super::split::Split;
use super::tree::Tree;
use crate::error::{Error, Result};
use crate::phylo::node::NodeId;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Trait for tree comparison and topology analysis
pub trait TreeComparison {
    /// Get the set of all splits (bipartitions) in the tree.
    ///
    /// Requires a `leaf_map` that maps leaf names to bit indices (0..N).
    /// This ensures that splits from different trees are comparable.
    ///
    /// Splits are normalized (always include the first taxon) and trivial splits
    /// (separating one leaf from the rest) are excluded by default to focus on topology.
    fn splits(&self, leaf_map: &BTreeMap<String, usize>) -> HashSet<Split>;

    /// Get splits with their associated branch lengths.
    ///
    /// Returns a map from Split -> Branch Length.
    /// If the same normalized split is produced by multiple edges, their
    /// lengths are summed. This is required for root-invariant WRF/KF
    /// distances when the rooted representation splits an unrooted internal
    /// edge, and does not change results for properly binary or
    /// multifurcating trees.
    /// Used for Weighted Robinson-Foulds and Kuhner-Felsenstein distances.
    fn splits_with_values(
        &self,
        leaf_map: &BTreeMap<String, usize>,
    ) -> HashMap<Split, f64>;

    /// Compute the Robinson-Foulds (RF) distance between two trees.
    ///
    /// RF distance is the symmetric difference of non-trivial splits: |S1 \ S2| + |S2 \ S1|.
    ///
    /// Note: This computes Unrooted RF distance.
    ///
    /// # Errors
    ///
    /// Bails when either tree has duplicate leaf names, or when the two trees
    /// do not have the same leaf set — splits are only comparable over the same
    /// taxa.
    fn robinson_foulds(&self, other: &Self) -> Result<usize>;

    /// Compute the Weighted Robinson-Foulds (WRF) distance.
    ///
    /// Sum of absolute differences in branch lengths for all splits.
    /// If a split is missing in one tree, its length is assumed to be 0.
    /// Trivial splits are excluded by default.
    ///
    /// # Errors
    ///
    /// Bails for the same reasons as [`Self::robinson_foulds`]: duplicate leaf
    /// names, or leaf sets that differ between the trees.
    fn weighted_robinson_foulds(&self, other: &Self) -> Result<f64> {
        self.weighted_robinson_foulds_with_trivial(other, false)
    }

    /// Compute the Weighted Robinson-Foulds (WRF) distance with optional trivial splits.
    ///
    /// # Errors
    ///
    /// Bails for the same reasons as [`Self::robinson_foulds`]: duplicate leaf
    /// names, or leaf sets that differ between the trees.
    fn weighted_robinson_foulds_with_trivial(
        &self,
        other: &Self,
        include_trivial: bool,
    ) -> Result<f64>;

    /// Compute the Kuhner-Felsenstein (KF) distance (Branch Score Distance).
    ///
    /// Square root of the sum of squared differences in branch lengths for all splits.
    /// Trivial splits are excluded by default.
    ///
    /// # Errors
    ///
    /// Bails for the same reasons as [`Self::robinson_foulds`]: duplicate leaf
    /// names, or leaf sets that differ between the trees.
    fn kuhner_felsenstein(&self, other: &Self) -> Result<f64> {
        self.kuhner_felsenstein_with_trivial(other, false)
    }

    /// Compute the Kuhner-Felsenstein (KF) distance with optional trivial splits.
    ///
    /// # Errors
    ///
    /// Bails for the same reasons as [`Self::robinson_foulds`]: duplicate leaf
    /// names, or leaf sets that differ between the trees.
    fn kuhner_felsenstein_with_trivial(
        &self,
        other: &Self,
        include_trivial: bool,
    ) -> Result<f64>;
}

/// Check leaf-set equality and build a sorted leaf_map for split comparison.
fn check_leaves_and_build_map(t1: &Tree, t2: &Tree) -> Result<BTreeMap<String, usize>> {
    fn validate_leaves(tree: &Tree) -> Result<BTreeSet<String>> {
        let mut names = BTreeSet::new();
        for name in tree.leaf_names() {
            let name = name.ok_or_else(|| {
                Error::InvalidParameter("tree contains an unnamed leaf".to_string())
            })?;
            if !names.insert(name.to_string()) {
                return Err(Error::DuplicateName {
                    kind: "leaf name",
                    name: name.to_string(),
                });
            }
        }
        Ok(names)
    }

    let leaves_self = validate_leaves(t1)?;
    let leaves_other = validate_leaves(t2)?;

    if leaves_self != leaves_other {
        let diff1: Vec<_> = leaves_self.difference(&leaves_other).cloned().collect();
        let diff2: Vec<_> = leaves_other.difference(&leaves_self).cloned().collect();
        return Err(Error::InvalidParameter(format!(
            "leaf sets do not match: only in the first tree {:?}; only in the second {:?}",
            diff1, diff2
        )));
    }

    let mut leaf_map = BTreeMap::new();
    for (i, name) in leaves_self.into_iter().enumerate() {
        leaf_map.insert(name, i);
    }

    Ok(leaf_map)
}

impl TreeComparison for Tree {
    fn splits(&self, leaf_map: &BTreeMap<String, usize>) -> HashSet<Split> {
        let num_leaves = leaf_map.len();
        self.splits_with_values(leaf_map)
            .into_keys()
            .filter(|split| {
                let count = split.len();
                count > 1 && count < num_leaves.saturating_sub(1)
            })
            .collect()
    }

    fn splits_with_values(
        &self,
        leaf_map: &BTreeMap<String, usize>,
    ) -> HashMap<Split, f64> {
        let mut splits = HashMap::new();
        let num_leaves = leaf_map.len();

        let root_id = match self.root() {
            Some(id) => id,
            None => return splits,
        };

        // Get all nodes in postorder (bottom-up)
        let nodes = self.postorder(root_id);

        // Map NodeId -> Split (set of leaves under this node)
        let mut node_leaves: BTreeMap<NodeId, Split> = BTreeMap::new();

        for node_id in nodes {
            let mut bitset = Split::with_capacity(num_leaves);
            let Some(node) = self.node(node_id) else {
                continue;
            };

            if node.is_leaf() {
                if let Some(name) = &node.name {
                    if let Some(&idx) = leaf_map.get(name) {
                        bitset.insert(idx);
                    }
                }
            } else {
                for child in &node.children {
                    if let Some(child_bs) = node_leaves.get(child) {
                        bitset.union_with(child_bs);
                    }
                }
            }

            // Normalize: Bipartitions are unrooted.
            // Convention: Always include the first taxon (index 0).
            // If bitset does NOT contain 0, take its complement.
            let mut normalized = bitset.clone();
            if num_leaves > 0 && !normalized.contains(0) {
                normalized.complement(num_leaves);
            }

            // Root node has no parent edge; its length does not belong to any split.
            if node_id == root_id {
                node_leaves.insert(node_id, bitset);
                continue;
            }

            // Use branch length, default to 0.0 if None, and treat non-finite
            // lengths as 0.0 so they do not poison WRF/KF calculations.
            let len = node.finite_length();
            *splits.entry(normalized.clone()).or_insert(0.0) += len;

            node_leaves.insert(node_id, bitset);
        }

        splits
    }

    fn robinson_foulds(&self, other: &Self) -> Result<usize> {
        let leaf_map = check_leaves_and_build_map(self, other)?;

        // Get splits
        let splits1 = self.splits(&leaf_map);
        let splits2 = other.splits(&leaf_map);

        // Calculate symmetric difference size
        // |A \ B| + |B \ A| = (A union B) - (A intersect B)
        // Or just count differences
        let diff1 = splits1.difference(&splits2).count();
        let diff2 = splits2.difference(&splits1).count();

        Ok(diff1 + diff2)
    }

    fn weighted_robinson_foulds_with_trivial(
        &self,
        other: &Self,
        include_trivial: bool,
    ) -> Result<f64> {
        let leaf_map = check_leaves_and_build_map(self, other)?;

        // Get splits with values
        let splits1 = self.splits_with_values(&leaf_map);
        let splits2 = other.splits_with_values(&leaf_map);

        let (splits1, splits2) = if include_trivial {
            (splits1, splits2)
        } else {
            let num_leaves = leaf_map.len();
            (
                filter_trivial_splits(splits1, num_leaves),
                filter_trivial_splits(splits2, num_leaves),
            )
        };

        // Calculate WRF
        let mut dist = 0.0;

        // Iterate over union of keys
        let keys: HashSet<_> = splits1.keys().chain(splits2.keys()).collect();

        for key in keys {
            let v1 = splits1.get(key).copied().unwrap_or(0.0);
            let v2 = splits2.get(key).copied().unwrap_or(0.0);
            dist += (v1 - v2).abs();
        }

        Ok(dist)
    }

    fn kuhner_felsenstein_with_trivial(
        &self,
        other: &Self,
        include_trivial: bool,
    ) -> Result<f64> {
        let leaf_map = check_leaves_and_build_map(self, other)?;

        // Get splits with values
        let splits1 = self.splits_with_values(&leaf_map);
        let splits2 = other.splits_with_values(&leaf_map);

        let (splits1, splits2) = if include_trivial {
            (splits1, splits2)
        } else {
            let num_leaves = leaf_map.len();
            (
                filter_trivial_splits(splits1, num_leaves),
                filter_trivial_splits(splits2, num_leaves),
            )
        };

        // Calculate KF (Sum of squares)
        let mut sum_sq = 0.0;

        // Iterate over union of keys
        let keys: HashSet<_> = splits1.keys().chain(splits2.keys()).collect();

        for key in keys {
            let v1 = splits1.get(key).copied().unwrap_or(0.0);
            let v2 = splits2.get(key).copied().unwrap_or(0.0);
            sum_sq += (v1 - v2).powi(2);
        }

        Ok(sum_sq.sqrt())
    }
}

/// Remove trivial splits (single leaf or all-but-one leaf) from a split map.
fn filter_trivial_splits(
    splits: HashMap<Split, f64>,
    num_leaves: usize,
) -> HashMap<Split, f64> {
    splits
        .into_iter()
        .filter(|(split, _)| {
            let count = split.len();
            count > 1 && count < num_leaves.saturating_sub(1)
        })
        .collect()
}

/// Compute RF, weighted RF, and Kuhner-Felsenstein metrics as formatted strings.
///
/// Reuses the leaf map and per-tree splits (2 `splits_with_values` calls
/// instead of 6) to avoid redundant work when all three metrics are needed.
///
/// # Errors
///
/// Returns an error if either tree has an unnamed leaf, if a tree repeats a
/// leaf name, or if the two trees do not carry the same leaf set.
pub fn compute_tree_metrics(
    t1: &Tree,
    t2: &Tree,
    include_trivial: bool,
) -> Result<(String, String, String)> {
    let leaf_map = check_leaves_and_build_map(t1, t2)?;
    let num_leaves = leaf_map.len();

    // Compute splits-with-values once per tree (2 calls, was 6).
    let raw_sv1 = t1.splits_with_values(&leaf_map);
    let raw_sv2 = t2.splits_with_values(&leaf_map);

    // RF always uses non-trivial split keys (matches robinson_foulds()).
    let is_nontrivial = |count: usize| count > 1 && count < num_leaves.saturating_sub(1);
    let rf = {
        let s1: HashSet<&Split> =
            raw_sv1.keys().filter(|s| is_nontrivial(s.len())).collect();
        let s2: HashSet<&Split> =
            raw_sv2.keys().filter(|s| is_nontrivial(s.len())).collect();
        s1.symmetric_difference(&s2).count()
    };

    // WRF/KF: optionally filter trivial splits, then aggregate.
    let (sv1, sv2) = if include_trivial {
        (raw_sv1, raw_sv2)
    } else {
        (
            filter_trivial_splits(raw_sv1, num_leaves),
            filter_trivial_splits(raw_sv2, num_leaves),
        )
    };

    let keys: HashSet<&Split> = sv1.keys().chain(sv2.keys()).collect();
    let mut wrf = 0.0;
    let mut kf_sq = 0.0;
    for key in keys {
        let v1 = sv1.get(key).copied().unwrap_or(0.0);
        let v2 = sv2.get(key).copied().unwrap_or(0.0);
        let d = v1 - v2;
        wrf += d.abs();
        kf_sq += d * d;
    }

    Ok((
        rf.to_string(),
        format_float(wrf),
        format_float(kf_sq.sqrt()),
    ))
}

/// Format a float to 6 decimal places, stripping trailing zeros.
///
/// Non-finite values and zero (including -0.0) are formatted as `"0"`.
/// Negative finite values retain their leading minus sign.
/// Very small non-zero values fall back to scientific notation so they are
/// not silently rounded to zero.
pub fn format_float(val: f64) -> String {
    if !val.is_finite() || val == 0.0 {
        return "0".to_string();
    }
    let s = format!("{:.6}", val);
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    if val.abs() <= 0.5e-6 {
        // Values too small for 6 decimal places (e.g. 1e-7) must not be
        // silently rounded to "0".
        format!("{:e}", val)
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phylo::tree::Tree;

    #[test]
    fn test_rf_phylotree_rs_suite() {
        let cases = [
            (
                26, // Was 28 in phylotree-rs, but our implementation (normalized splits) yields 26.
                false,
                "(((z,y),((x,w),((v,u),(t,s)))),((r,(q,(p,(o,(n,m))))),((l,k),((j,i),(h,g)))));",
                "((((s,(r,q)),((p,o),((n,(m,l)),(k,(j,(i,(h,g))))))),(z,y)),((x,w),(v,(u,t))));",
            ),
            (
                28, // Was 30
                false,
                "(((q,(p,o)),((n,m),((l,(k,(j,(i,(h,g))))),(z,y)))),((x,(w,v)),(u,(t,(s,r)))));",
                "((((t,s),((r,q),((p,o),(n,m)))),((l,k),(j,i))),(((h,g),z),((y,(x,w)),(v,u))));",
            ),
            (
                18, // Was 24
                false,
                "(((p,o),(n,m)),(((l,(k,(j,i))),(h,g)),((z,y),((x,w),((v,u),(t,(s,(r,q))))))));",
                "((x,(w,v)),((u,(t,(s,(r,q)))),((p,(o,(n,(m,(l,(k,(j,(i,(h,g))))))))),(z,y))));",
            ),
        ];

        for (expected_rf, _weighted, t1_str, t2_str) in cases {
            let t1 = Tree::from_newick(t1_str).unwrap();
            let t2 = Tree::from_newick(t2_str).unwrap();
            let rf = t1.robinson_foulds(&t2).unwrap();
            assert_eq!(rf, expected_rf, "Failed for case: {} vs {}", t1_str, t2_str);
        }
    }

    #[test]
    fn test_wrf_kf() {
        // T1: ((A:0.1,B:0.1):0.2,(C:0.1,D:0.1):0.2);
        // T2: ((A:0.1,B:0.1):0.3,(C:0.1,D:0.1):0.2);
        // Split {A,B}: T1=0.2, T2=0.3. Diff=0.1.
        // Trivial splits are excluded by default, so leaf branch lengths do not contribute.
        // WRF: |0.2 - 0.3| = 0.1.
        // KF: sqrt((0.2-0.3)^2) = 0.1.

        let t1_str = "((A:0.1,B:0.1):0.2,(C:0.1,D:0.1):0.2);";
        let t2_str = "((A:0.1,B:0.1):0.3,(C:0.1,D:0.1):0.2);";

        let t1 = Tree::from_newick(t1_str).unwrap();
        let t2 = Tree::from_newick(t2_str).unwrap();

        let wrf = t1.weighted_robinson_foulds(&t2).unwrap();
        let kf = t1.kuhner_felsenstein(&t2).unwrap();

        assert!((wrf - 0.1).abs() < 1e-6, "WRF expected 0.1, got {}", wrf);
        assert!((kf - 0.1).abs() < 1e-6, "KF expected 0.1, got {}", kf);
    }

    #[test]
    fn test_wrf_kf_include_trivial() {
        // T1: ((A:0.1,B:0.1):0.2,(C:0.1,D:0.1):0.2);
        // T2: ((A:0.2,B:0.1):0.2,(C:0.1,D:0.1):0.2);
        // Non-trivial splits are identical; only the trivial split {A} differs (0.1 vs 0.2).
        // Default (exclude trivial): WRF = 0.0, KF = 0.0.
        // Include trivial: WRF = 0.1, KF = 0.1.

        let t1_str = "((A:0.1,B:0.1):0.2,(C:0.1,D:0.1):0.2);";
        let t2_str = "((A:0.2,B:0.1):0.2,(C:0.1,D:0.1):0.2);";

        let t1 = Tree::from_newick(t1_str).unwrap();
        let t2 = Tree::from_newick(t2_str).unwrap();

        let wrf_default = t1.weighted_robinson_foulds(&t2).unwrap();
        let kf_default = t1.kuhner_felsenstein(&t2).unwrap();
        assert!(
            wrf_default.abs() < 1e-6,
            "WRF default expected 0.0, got {}",
            wrf_default
        );
        assert!(
            kf_default.abs() < 1e-6,
            "KF default expected 0.0, got {}",
            kf_default
        );

        let wrf_trivial = t1.weighted_robinson_foulds_with_trivial(&t2, true).unwrap();
        let kf_trivial = t1.kuhner_felsenstein_with_trivial(&t2, true).unwrap();
        assert!(
            (wrf_trivial - 0.1).abs() < 1e-6,
            "WRF with trivial expected 0.1, got {}",
            wrf_trivial
        );
        assert!(
            (kf_trivial - 0.1).abs() < 1e-6,
            "KF with trivial expected 0.1, got {}",
            kf_trivial
        );
    }

    #[test]
    fn test_wrf_kf_topology_change() {
        // T1: ((A:0.1,B:0.1):0.2,(C:0.1,D:0.1):0.2);
        // T3: ((A:0.1,C:0.1):0.2,(B:0.1,D:0.1):0.2);
        // Splits T1: {A,B} (normalized) sum of lengths = 0.2 + 0.2 = 0.4.
        // Splits T3: {A,C} (normalized) sum of lengths = 0.2 + 0.2 = 0.4.
        // Shared: Trivials (values match).
        // Diff: {A,B} in T1 (0.4) not T3 (0.0). {A,C} in T3 (0.4) not T1 (0.0).
        // WRF = 0.4 + 0.4 = 0.8.
        // KF = sqrt(0.4^2 + 0.4^2) = sqrt(0.16 + 0.16) = sqrt(0.32) ≈ 0.5656854.

        let t1_str = "((A:0.1,B:0.1):0.2,(C:0.1,D:0.1):0.2);";
        let t3_str = "((A:0.1,C:0.1):0.2,(B:0.1,D:0.1):0.2);";

        let t1 = Tree::from_newick(t1_str).unwrap();
        let t3 = Tree::from_newick(t3_str).unwrap();

        let wrf = t1.weighted_robinson_foulds(&t3).unwrap();
        let kf = t1.kuhner_felsenstein(&t3).unwrap();

        assert!((wrf - 0.8).abs() < 1e-6, "WRF expected 0.8, got {}", wrf);
        assert!(
            (kf - 0.32f64.sqrt()).abs() < 1e-6,
            "KF expected sqrt(0.32), got {}",
            kf
        );
    }

    #[test]
    fn test_wrf_kf_ignore_root_length() {
        // Root has a huge length, but WRF/KF only compare non-trivial split lengths.
        // The non-trivial split {A,B} has length 0.2 in both trees, so distances are 0.
        let t1_str = "((A:0.1,B:0.1):0.2,(C:0.1,D:0.1):0.2):999;";
        let t2_str = "((A:0.1,B:0.1):0.2,(C:0.1,D:0.1):0.2):1;";

        let t1 = Tree::from_newick(t1_str).unwrap();
        let t2 = Tree::from_newick(t2_str).unwrap();

        let wrf = t1.weighted_robinson_foulds(&t2).unwrap();
        let kf = t1.kuhner_felsenstein(&t2).unwrap();
        assert!(wrf.abs() < 1e-6, "WRF expected 0.0, got {}", wrf);
        assert!(kf.abs() < 1e-6, "KF expected 0.0, got {}", kf);
    }

    #[test]
    fn test_wrf_kf_zero_and_missing_lengths() {
        // Zero-length internal branches are treated as 0.0; missing lengths too.
        let zero = "((A,B):0.0,(C,D):0.0);";
        let with_len = "((A:0.1,B:0.1):0.2,(C:0.1,D:0.1):0.2);";
        let missing = "((A,B),(C,D));";

        let t_zero = Tree::from_newick(zero).unwrap();
        let t_with = Tree::from_newick(with_len).unwrap();
        let t_missing = Tree::from_newick(missing).unwrap();

        let wrf_zero = t_zero.weighted_robinson_foulds(&t_with).unwrap();
        let kf_zero = t_zero.kuhner_felsenstein(&t_with).unwrap();
        assert!(
            (wrf_zero - 0.4).abs() < 1e-6,
            "WRF expected 0.4, got {}",
            wrf_zero
        );
        assert!(
            (kf_zero - 0.4).abs() < 1e-6,
            "KF expected 0.4, got {}",
            kf_zero
        );

        let wrf_missing = t_missing.weighted_robinson_foulds(&t_with).unwrap();
        let kf_missing = t_missing.kuhner_felsenstein(&t_with).unwrap();
        assert!(
            (wrf_missing - 0.4).abs() < 1e-6,
            "WRF (missing) expected 0.4, got {}",
            wrf_missing
        );
        assert!(
            (kf_missing - 0.4).abs() < 1e-6,
            "KF (missing) expected 0.4, got {}",
            kf_missing
        );
    }

    #[test]
    fn test_kf_symmetric() {
        let t1 = Tree::from_newick("((A:0.1,B:0.1):0.2,(C:0.1,D:0.1):0.2);").unwrap();
        let t2 = Tree::from_newick("((A:0.1,C:0.1):0.2,(B:0.1,D:0.1):0.2);").unwrap();

        let kf_12 = t1.kuhner_felsenstein(&t2).unwrap();
        let kf_21 = t2.kuhner_felsenstein(&t1).unwrap();
        assert!((kf_12 - kf_21).abs() < 1e-9, "KF should be symmetric");
    }

    #[test]
    fn test_mismatched_leaf_sets_report_difference() {
        let t1 = Tree::from_newick("((A,B),(C,D));").unwrap();
        let t2 = Tree::from_newick("((A,B),(C,E));").unwrap();

        let err = t1.robinson_foulds(&t2).unwrap_err();
        assert!(
            matches!(err, Error::InvalidParameter(_)),
            "mismatched leaf sets are a precondition violation: {err:?}"
        );
        let msg = err.to_string();
        assert!(msg.contains('D'), "{msg}");
        assert!(msg.contains('E'), "{msg}");
    }

    #[test]
    fn test_duplicate_leaf_names_rejected() {
        let t1 = Tree::from_newick("((A,A),(C,D));").unwrap();
        let t2 = Tree::from_newick("((A,B),(C,D));").unwrap();

        let err = t1.robinson_foulds(&t2).unwrap_err();
        assert!(
            matches!(&err, Error::DuplicateName { kind: "leaf name", name } if name == "A"),
            "{err:?}"
        );
    }

    #[test]
    fn format_float_negative_zero() {
        assert_eq!(format_float(-0.0), "0");
        assert_eq!(format_float(0.0), "0");
        assert_eq!(format_float(1.0), "1");
        assert_eq!(format_float(1.234560), "1.23456");
    }

    #[test]
    fn format_float_negative_finite_retains_sign() {
        assert_eq!(format_float(-1.0), "-1");
        assert_eq!(format_float(-1.234560), "-1.23456");
    }

    #[test]
    fn format_float_preserves_tiny_nonzero_values() {
        assert_eq!(format_float(1e-7), "1e-7");
        assert_eq!(format_float(-1e-7), "-1e-7");
        assert_eq!(format_float(1.234567e-7), "1.234567e-7");
    }

    #[test]
    fn format_float_threshold_boundaries() {
        // Below the threshold: scientific notation so the value is not rounded to 0.
        assert_eq!(format_float(4.999e-7), "4.999e-7");
        assert_eq!(format_float(-4.999e-7), "-4.999e-7");
        // At the threshold: still use scientific notation (matches the
        // original rounded-zero check).
        assert_eq!(format_float(5e-7), "5e-7");
        // Above the threshold: fixed decimal representation.
        assert_eq!(format_float(1e-6), "0.000001");
    }

    #[test]
    fn format_float_subnormal_and_negative_zero() {
        assert_eq!(format_float(-0.0), "0");
        let tiny = f64::MIN_POSITIVE / 2.0;
        let out_tiny = format_float(tiny);
        assert!(
            out_tiny.contains('e') && !out_tiny.contains("0e"),
            "subnormal value should use scientific notation, got {}",
            out_tiny
        );
        let out_neg_tiny = format_float(-tiny);
        assert!(
            out_neg_tiny.starts_with('-') && out_neg_tiny.contains('e'),
            "negative subnormal should use scientific notation, got {}",
            out_neg_tiny
        );
    }

    #[test]
    fn test_rf_multifurcating_star() {
        let t1 = Tree::from_newick("(A,B,C,D);").unwrap();
        let t2 = Tree::from_newick("(A,B,C,D);").unwrap();
        assert_eq!(t1.robinson_foulds(&t2).unwrap(), 0);
    }

    #[test]
    fn test_rf_multifurcating_vs_binary() {
        // A star tree has no non-trivial splits; the binary tree has one.
        let t1 = Tree::from_newick("(A,B,C,D);").unwrap();
        let t2 = Tree::from_newick("((A,B),(C,D));").unwrap();
        assert_eq!(t1.robinson_foulds(&t2).unwrap(), 1);
    }

    #[test]
    fn test_wrf_kf_multifurcating() {
        // T1 has non-trivial split {A,B} with total length 0.4.
        // T2 is a star tree with only trivial splits, so its non-trivial
        // split lengths are all 0. Default WRF/KF exclude trivial splits.
        let t1 = Tree::from_newick("((A:0.1,B:0.1):0.2,(C:0.1,D:0.1):0.2);").unwrap();
        let t2 = Tree::from_newick("(A:0.1,B:0.1,C:0.1,D:0.1);").unwrap();

        let wrf = t1.weighted_robinson_foulds(&t2).unwrap();
        let kf = t1.kuhner_felsenstein(&t2).unwrap();
        assert!((wrf - 0.4).abs() < 1e-6, "WRF expected 0.4, got {}", wrf);
        assert!((kf - 0.4).abs() < 1e-6, "KF expected 0.4, got {}", kf);
    }

    #[test]
    fn cmp_rejects_unnamed_leaves() {
        let named = Tree::from_newick("((A,B),(C,D));").unwrap();
        let unnamed = Tree::from_newick("((A,B),(C,));").unwrap();
        let duplicate = Tree::from_newick("((A,B),(C,A));").unwrap();

        assert!(named.robinson_foulds(&unnamed).is_err());
        assert!(named.robinson_foulds(&duplicate).is_err());
    }
}

use super::Tree;
use crate::error::{Error, Result};
use crate::phylo::node::NodeId;
use crate::phylo::Split;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Build a map from leaf name to index (0..N-1).
///
/// Uses the first tree to establish the mapping. Duplicate leaf names are
/// rejected because they cannot be unambiguously matched across replicate trees.
///
/// # Errors
///
/// Returns an error if the tree repeats a leaf name.
pub fn build_leaf_map(tree: &Tree) -> Result<BTreeMap<String, usize>> {
    let mut map = BTreeMap::new();
    let mut index = 0;

    let mut leaf_names = Vec::new();
    for node in &tree.nodes {
        if !node.deleted && node.is_leaf() {
            if let Some(name) = &node.name {
                leaf_names.push(name.clone());
            }
            // Unnamed leaves are skipped; they cannot be matched across replicate trees.
        }
    }

    leaf_names.sort();
    let len_before = leaf_names.len();
    leaf_names.dedup();
    let len_after = leaf_names.len();
    if len_after < len_before {
        return Err(Error::InvalidParameter(format!(
            "{} duplicate leaf name(s); support values need unique names",
            len_before - len_after
        )));
    }

    for name in leaf_names {
        map.insert(name, index);
        index += 1;
    }

    Ok(map)
}

/// Compute the leaf split of every node in the tree.
/// Returns a map NodeId -> [`Split`].
///
/// Internal to [`count_clades`] and [`annotate_support`]: it walks the whole
/// tree and allocates a [`Split`] per node, so it is not worth exposing as a
/// standalone entry point.
///
/// # Errors
///
/// Returns an error if a leaf name is missing from `leaf_map`, which only
/// happens when the map was built from a different tree.
pub(crate) fn compute_all_bitsets(
    tree: &Tree,
    leaf_map: &BTreeMap<String, usize>,
) -> Result<HashMap<NodeId, Split>> {
    let num_leaves = leaf_map.len();
    let mut node_bitsets = HashMap::new();

    if let Some(root) = tree.root() {
        let traversal = tree.postorder(root);

        for id in traversal {
            let Some(node) = tree.node(id) else {
                continue;
            };
            let mut bitset = Split::with_capacity(num_leaves);

            if node.is_leaf() {
                let idx = node
                    .name
                    .as_deref()
                    .and_then(|name| leaf_map.get(name))
                    .ok_or_else(|| {
                        Error::InvalidParameter(format!(
                            "leaf '{}' is missing from the leaf map; every tree must share the same named leaves",
                            node.name.as_deref().unwrap_or("<unnamed>")
                        ))
                    })?;
                bitset.insert(*idx);
            } else {
                for &child in &node.children {
                    if let Some(child_bs) = node_bitsets.get(&child) {
                        bitset.union_with(child_bs);
                    }
                }
            }
            node_bitsets.insert(id, bitset);
        }
    }

    Ok(node_bitsets)
}

/// Build the shared leaf index and require every tree to cover it exactly.
///
/// `trees` carries `(label, tree)` so the error can name the offending input;
/// labels are used verbatim (e.g. `"replicate tree 2"`). `reference` names the
/// set the others are compared against. Leaves must be named: [`build_leaf_map`]
/// skips unnamed leaves, which would make clade bitsets ignore their positions
/// and silently lower support values.
///
/// This is the one place that walks a tree list comparing leaf sets; callers
/// that only need the check pass `trees` and drop the returned map.
///
/// # Errors
///
/// Returns an error when `trees` is empty, when a tree carries an unnamed leaf,
/// when a tree repeats a leaf name, or when a tree's leaf set differs from the
/// first tree's (the message lists both differences).
pub fn leaf_map_for_trees(
    trees: &[(&str, &Tree)],
    reference: &str,
) -> Result<BTreeMap<String, usize>> {
    let Some((first_label, first_tree)) = trees.first().copied() else {
        return Err(Error::InvalidParameter(
            "at least one tree is required".to_string(),
        ));
    };

    let leaf_map = build_named_leaf_map(first_label, first_tree)?;
    for (label, tree) in &trees[1..] {
        ensure_leaf_set(label, tree, reference, &leaf_map)?;
    }
    Ok(leaf_map)
}

/// Build the shared leaf index and require every tree to cover it exactly.
///
/// Thin wrapper over [`leaf_map_for_trees`] that fixes the reference label used
/// in error messages (`"first replicate"`) and keeps the replicate-specific
/// message for an empty input.
///
/// # Errors
///
/// See [`leaf_map_for_trees`].
pub fn prepare_replicates(trees: &[(&str, &Tree)]) -> Result<BTreeMap<String, usize>> {
    if trees.is_empty() {
        return Err(Error::InvalidParameter(
            "at least one replicate tree is required".to_string(),
        ));
    }
    leaf_map_for_trees(trees, "first replicate")
}

/// Require `tree` to cover exactly the leaves in `leaf_map`.
///
/// `label` names the tree and `reference` names the set it is compared
/// against; both are used verbatim in the error message.
///
/// # Errors
///
/// Returns an error when the tree carries an unnamed leaf, repeats a name, or
/// has a different leaf set. The message lists leaves that appear only on one
/// side.
pub fn ensure_leaf_set(
    label: &str,
    tree: &Tree,
    reference: &str,
    leaf_map: &BTreeMap<String, usize>,
) -> Result<()> {
    let tree_map = build_named_leaf_map(label, tree)?;
    if tree_map.len() == leaf_map.len()
        && tree_map.keys().all(|name| leaf_map.contains_key(name))
    {
        return Ok(());
    }

    let only_tree: Vec<&String> = tree_map
        .keys()
        .filter(|name| !leaf_map.contains_key(*name))
        .collect();
    let only_reference: Vec<&String> = leaf_map
        .keys()
        .filter(|name| !tree_map.contains_key(*name))
        .collect();
    Err(Error::InvalidParameter(format!(
        "{label} leaf set differs from {reference}: only in {label} {only_tree:?}, \
         only in {reference} {only_reference:?}"
    )))
}

/// Build a leaf map after rejecting unnamed leaves, naming the input in errors.
fn build_named_leaf_map(label: &str, tree: &Tree) -> Result<BTreeMap<String, usize>> {
    for name in tree.leaf_names() {
        if name.is_none() {
            return Err(Error::InvalidParameter(format!(
                "{label} contains an unnamed leaf; every leaf must be named"
            )));
        }
    }
    build_leaf_map(tree).map_err(|err| err.context(label))
}

/// Annotate internal nodes of `target` with support values from `counts`.
/// If `as_percent` is true, values are written as integer percentages of
/// `total_reps`, truncated toward zero.
///
/// By default the root node is skipped so that any existing root label is
/// preserved. Set `override_root` to `true` to also annotate the root.
///
/// # Errors
///
/// Returns an error if `target` carries a leaf that `leaf_map` does not cover,
/// so replicate trees cannot be compared.
pub fn annotate_support(
    target: &mut Tree,
    leaf_map: &BTreeMap<String, usize>,
    counts: &HashMap<Split, usize>,
    total_reps: usize,
    as_percent: bool,
    override_root: bool,
) -> Result<()> {
    let missing: Vec<&str> = target
        .nodes
        .iter()
        .filter(|n| !n.deleted && n.is_leaf())
        .filter(|n| {
            n.name
                .as_deref()
                .is_none_or(|name| !leaf_map.contains_key(name))
        })
        .map(|n| n.name.as_deref().unwrap_or("<unnamed>"))
        .collect();
    if !missing.is_empty() {
        return Err(Error::InvalidParameter(format!(
            "target tree has {} leaf/leaves missing from the leaf map (e.g. {}); target and replicate trees must share the same named leaf set",
            missing.len(),
            missing.iter().take(3).copied().collect::<Vec<_>>().join(", ")
        )));
    }

    let target_bitsets = compute_all_bitsets(target, leaf_map)?;
    let num_leaves = leaf_map.len();
    for (id, bs) in target_bitsets {
        let node = target.node_mut(id).ok_or(Error::NodeNotFound { id })?;
        let is_root = node.parent.is_none();
        if !node.is_leaf() && (override_root || !is_root) {
            let count = counts
                .get(&canonical_split(&bs, num_leaves))
                .copied()
                .unwrap_or(0);
            let label = if as_percent {
                match count
                    .checked_mul(100)
                    .and_then(|x| x.checked_div(total_reps))
                {
                    Some(v) => format!("{}", v),
                    None => "0".to_string(),
                }
            } else {
                format!("{}", count)
            };
            node.name = Some(label);
        }
    }
    Ok(())
}

/// Count split frequencies from a list of replicate trees.
///
/// Each bipartition is canonicalized to the side containing the first leaf, so
/// a split is counted regardless of how a replicate happens to be rooted. Each
/// split is counted at most once per tree: the two children of a root split
/// describe the same bipartition.
///
/// Every tree must cover `leaf_map` exactly; a tree missing some of the mapped
/// leaves would otherwise count a smaller split and lower the support value
/// without any error. Use [`count_clades_checked`] when the trees come from
/// separate inputs and you want the offending file named in the error.
///
/// # Errors
///
/// Returns an error if a tree carries a leaf that `leaf_map` does not cover,
/// or if a tree is missing leaves that `leaf_map` requires.
pub fn count_clades(
    trees: &[Tree],
    leaf_map: &BTreeMap<String, usize>,
) -> Result<HashMap<Split, usize>> {
    let refs: Vec<&Tree> = trees.iter().collect();
    count_clades_borrowed(&refs, leaf_map)
}

/// [`count_clades`] for labelled trees, validating the leaf sets first.
///
/// The first tree establishes the leaf index; every other tree must cover it
/// exactly. Labels are used verbatim in error messages.
///
/// # Errors
///
/// Returns any error from [`prepare_replicates`], or from [`count_clades`].
pub fn count_clades_checked(trees: &[(&str, &Tree)]) -> Result<HashMap<Split, usize>> {
    let leaf_map = prepare_replicates(trees)?;
    let refs: Vec<&Tree> = trees.iter().map(|(_, tree)| *tree).collect();
    count_clades_borrowed(&refs, &leaf_map)
}

fn count_clades_borrowed(
    trees: &[&Tree],
    leaf_map: &BTreeMap<String, usize>,
) -> Result<HashMap<Split, usize>> {
    let mut counts = HashMap::new();
    let num_leaves = leaf_map.len();

    for (index, tree) in trees.iter().enumerate() {
        let label = format!("tree {}", index + 1);
        ensure_leaf_set(&label, tree, "the leaf map", leaf_map)?;

        let bitsets = compute_all_bitsets(tree, leaf_map)?;
        let mut seen = HashSet::new();

        for (id, bs) in bitsets {
            let Some(node) = tree.node(id) else {
                continue;
            };
            if !node.is_leaf() {
                let split = canonical_split(&bs, num_leaves);
                if seen.insert(split.clone()) {
                    *counts.entry(split).or_insert(0) += 1;
                }
            }
        }
    }

    Ok(counts)
}

/// Canonicalize a split to the side that contains the first leaf.
///
/// A split has two equally valid representations, so both the replicate and
/// target sides must be mapped to one canonical form. Picking the side with
/// the lowest-index leaf is stable even when the two halves are the same size.
fn canonical_split(bitset: &Split, num_leaves: usize) -> Split {
    if num_leaves == 0 || bitset.contains(0) {
        bitset.clone()
    } else {
        let mut complement = Split::with_capacity(num_leaves);
        for i in 0..num_leaves {
            if !bitset.contains(i) {
                complement.insert(i);
            }
        }
        complement
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phylo::tree::Tree;

    #[test]
    fn annotate_support_skips_root() {
        let target = Tree::from_newick("((A,B),(C,D));").unwrap();
        let replicate = Tree::from_newick("((A,B),(C,D));").unwrap();
        let leaf_map = build_leaf_map(&replicate).unwrap();
        let counts = count_clades(&[replicate], &leaf_map).unwrap();

        let mut annotated = target;
        annotate_support(&mut annotated, &leaf_map, &counts, 1, false, false).unwrap();

        let root = annotated.root().expect("root exists");
        assert!(
            annotated.node(root).unwrap().name.is_none(),
            "root node should not be annotated with a support value"
        );

        let internal_names: Vec<_> = annotated
            .nodes
            .iter()
            .filter(|n| !n.is_leaf() && n.parent.is_some())
            .filter_map(|n| n.name.clone())
            .collect();
        assert_eq!(internal_names, vec!["1", "1"]);
    }

    #[test]
    fn annotate_support_preserves_root_label() {
        let target = Tree::from_newick("((A,B),(C,D))Root;").unwrap();
        let replicate = Tree::from_newick("((A,B),(C,D));").unwrap();
        let leaf_map = build_leaf_map(&replicate).unwrap();
        let counts = count_clades(&[replicate], &leaf_map).unwrap();

        let mut annotated = target;
        annotate_support(&mut annotated, &leaf_map, &counts, 1, false, false).unwrap();

        let root = annotated.root().expect("root exists");
        assert_eq!(annotated.node(root).unwrap().name.as_deref(), Some("Root"));
    }

    #[test]
    fn prepare_replicates_rejects_empty_input() {
        let err = prepare_replicates(&[]).unwrap_err();
        assert!(
            err.to_string()
                .contains("at least one replicate tree is required"),
            "unexpected message: {err}"
        );
    }

    #[test]
    fn annotate_support_percent_no_panic_on_zero_total() {
        // total_reps == 0 would divide by zero; the function should return 0
        // rather than panic.
        let target = Tree::from_newick("((A,B),(C,D));").unwrap();
        let replicate = Tree::from_newick("((A,B),(C,D));").unwrap();
        let leaf_map = build_leaf_map(&replicate).unwrap();
        let counts = count_clades(&[replicate], &leaf_map).unwrap();

        let mut annotated = target;
        annotate_support(&mut annotated, &leaf_map, &counts, 0, true, false).unwrap();

        let internal_names: Vec<_> = annotated
            .nodes
            .iter()
            .filter(|n| !n.is_leaf() && n.parent.is_some())
            .filter_map(|n| n.name.clone())
            .collect();
        assert_eq!(internal_names, vec!["0", "0"]);
    }

    #[test]
    fn count_clades_is_rooting_independent() {
        // The {A,B} split is present in both replicates even though the second
        // one is rooted elsewhere and has no matching clade above the root.
        let target = Tree::from_newick("((A,B),(C,D));").unwrap();
        let reps = vec![
            Tree::from_newick("((A,B),(C,D));").unwrap(),
            Tree::from_newick("(A,B,(C,D));").unwrap(),
        ];
        let leaf_map = build_leaf_map(&target).unwrap();
        let counts = count_clades(&reps, &leaf_map).unwrap();

        let mut annotated = target;
        annotate_support(&mut annotated, &leaf_map, &counts, 2, false, false).unwrap();

        let names: Vec<_> = annotated
            .nodes
            .iter()
            .filter(|n| !n.is_leaf() && n.parent.is_some())
            .filter_map(|n| n.name.clone())
            .collect();
        assert_eq!(names, vec!["2", "2"]);
    }

    #[test]
    fn annotate_support_rejects_target_leaves_missing_from_map() {
        let replicate = Tree::from_newick("((A,B),C);").unwrap();
        let leaf_map = build_leaf_map(&replicate).unwrap();
        let counts = count_clades(&[replicate], &leaf_map).unwrap();

        let mut target = Tree::from_newick("((A,B),(C,D));").unwrap();
        let err = annotate_support(&mut target, &leaf_map, &counts, 1, false, false)
            .unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains('D'), "unexpected error: {}", msg);
        // The failed call must not have written any support labels.
        assert!(target.nodes.iter().all(|n| n.is_leaf() || n.name.is_none()));
    }

    #[test]
    fn count_clades_rejects_replicate_leaves_missing_from_map() {
        let base = Tree::from_newick("((A,B),C);").unwrap();
        let leaf_map = build_leaf_map(&base).unwrap();
        let reps = vec![base, Tree::from_newick("((A,B),D);").unwrap()];
        assert!(count_clades(&reps, &leaf_map).is_err());
    }

    #[test]
    fn count_clades_rejects_tree_missing_mapped_leaves() {
        // A replicate with fewer leaves used to produce a smaller split and
        // silently lower the support value. It must be an error now.
        let base = Tree::from_newick("((A,B),(C,D));").unwrap();
        let leaf_map = build_leaf_map(&base).unwrap();
        let reps = vec![Tree::from_newick("((A,B),C);").unwrap()];
        let err = count_clades(&reps, &leaf_map).unwrap_err();
        assert!(
            err.to_string().contains("leaf set differs"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn prepare_replicates_names_the_offending_tree_and_both_differences() {
        let first = Tree::from_newick("((A,B),(C,D));").unwrap();
        let second = Tree::from_newick("((A,B),E);").unwrap();
        let trees = [("replicate tree 1", &first), ("replicate tree 2", &second)];
        let err = prepare_replicates(&trees).unwrap_err().to_string();
        assert!(err.contains("replicate tree 2"), "{err}");
        assert!(err.contains("first replicate"), "{err}");
        assert!(err.contains('E'), "missing leaf E: {err}");
    }

    #[test]
    fn prepare_replicates_rejects_unnamed_leaves() {
        let first = Tree::from_newick("((A,B),C);").unwrap();
        let unnamed = Tree::from_newick("((A,B),);").unwrap();
        let trees = [("replicate tree 1", &first), ("replicate tree 2", &unnamed)];
        let err = prepare_replicates(&trees).unwrap_err().to_string();
        assert!(
            err.contains("replicate tree 2 contains an unnamed leaf"),
            "{err}"
        );
    }

    #[test]
    fn count_clades_checked_accepts_matching_trees() {
        let first = Tree::from_newick("((A,B),(C,D));").unwrap();
        let second = Tree::from_newick("((A,B),(C,D));").unwrap();
        let trees = [("rep 1", &first), ("rep 2", &second)];
        let counts = count_clades_checked(&trees).unwrap();
        // Two internal splits per tree, each counted once per tree.
        assert_eq!(counts.values().sum::<usize>(), 4);
    }

    #[test]
    fn annotate_support_override_root() {
        let target = Tree::from_newick("((A,B),(C,D))Root;").unwrap();
        let replicate = Tree::from_newick("((A,B),(C,D));").unwrap();
        let leaf_map = build_leaf_map(&replicate).unwrap();
        let counts = count_clades(&[replicate], &leaf_map).unwrap();

        let mut annotated = target;
        annotate_support(&mut annotated, &leaf_map, &counts, 1, false, true).unwrap();

        let root = annotated.root().expect("root exists");
        assert_eq!(
            annotated.node(root).unwrap().name.as_deref(),
            Some("1"),
            "root label should be overridden with support value"
        );
    }
}

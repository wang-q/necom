//! Distance calculations between tree nodes.
use super::{Tree, Weighting};
use crate::error::{Error, Result};
use crate::phylo::cmp::format_float;
use crate::phylo::node::NodeId;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::Write;

/// Format a distance value for Phylip output.
///
/// Normal values are printed with 6 fixed decimal places to match the relaxed
/// Phylip convention. Values too small for 6 decimals are printed in
/// scientific notation so they are not silently rounded to zero.
fn format_phylip_distance(dist: f64) -> String {
    if dist == 0.0 {
        "0.000000".to_string()
    } else if dist.abs() < 0.5e-6 {
        format!("{:e}", dist)
    } else {
        format!("{:.6}", dist)
    }
}

/// Write distance from each node (in `id_of`) to the root.
///
/// # Errors
///
/// Returns an error if the tree has no root, if a node id no longer resolves,
/// or if `writer` fails.
pub fn dist_root<W: Write>(
    tree: &Tree,
    id_of: &BTreeMap<String, NodeId>,
    writer: &mut W,
) -> Result<()> {
    let root = tree.root().ok_or(Error::NoRoot)?;
    let weighting = Weighting::for_tree(tree);
    for (k, v) in id_of.iter() {
        let dist = tree.node_distance_in(root, *v, weighting)?;
        writer.write_fmt(format_args!("{}\t{}\n", k, format_float(dist)))?;
    }
    Ok(())
}

/// Write distance from each node to its parent.
///
/// A root node prints `0`, since it has no parent edge.
///
/// # Errors
///
/// Returns an error if a node id no longer resolves, or if `writer` fails.
pub fn dist_parent<W: Write>(
    tree: &Tree,
    id_of: &BTreeMap<String, NodeId>,
    writer: &mut W,
) -> Result<()> {
    let weighting = Weighting::for_tree(tree);
    for (k, v) in id_of.iter() {
        let node = tree.node(*v).ok_or(Error::NodeNotFound { id: *v })?;
        let parent = match node.parent {
            Some(p) => p,
            None => {
                writer.write_fmt(format_args!("{}\t0\n", k))?;
                continue;
            }
        };
        let dist = tree.node_distance_in(parent, *v, weighting)?;
        writer.write_fmt(format_args!("{}\t{}\n", k, format_float(dist)))?;
    }
    Ok(())
}

/// Write pairwise distances between all nodes in `id_of`.
///
/// # Errors
///
/// Returns an error if a node id no longer resolves, if a pair distance cannot
/// be computed, or if `writer` fails.
pub fn dist_pairwise<W: Write>(
    tree: &Tree,
    id_of: &BTreeMap<String, NodeId>,
    writer: &mut W,
) -> Result<()> {
    let weighting = Weighting::for_tree(tree);
    for (k1, v1) in id_of.iter() {
        for (k2, v2) in id_of.iter() {
            let dist = tree.node_distance_in(*v1, *v2, weighting)?;
            writer.write_fmt(format_args!(
                "{}\t{}\t{}\n",
                k1,
                k2,
                format_float(dist)
            ))?;
        }
    }
    Ok(())
}

/// Write distance from each node in a pair to their Lowest Common Ancestor (LCA).
///
/// # Errors
///
/// Returns an error if a node id no longer resolves, if a pair has no common
/// ancestor, or if `writer` fails.
pub fn dist_lca<W: Write>(
    tree: &Tree,
    id_of: &BTreeMap<String, NodeId>,
    writer: &mut W,
) -> Result<()> {
    let weighting = Weighting::for_tree(tree);
    for (k1, v1) in id_of.iter() {
        for (k2, v2) in id_of.iter() {
            let lca = tree.common_ancestor(*v1, *v2)?;
            let dist1 = tree.node_distance_in(lca, *v1, weighting)?;
            let dist2 = tree.node_distance_in(lca, *v2, weighting)?;
            writer.write_fmt(format_args!(
                "{}\t{}\t{}\t{}\n",
                k1,
                k2,
                format_float(dist1),
                format_float(dist2)
            ))?;
        }
    }
    Ok(())
}

/// Map every selected node to a Phylip-safe name.
///
/// Named nodes keep their name; an empty name or a name containing whitespace
/// is rejected because Phylip separates fields by whitespace. Unnamed nodes get
/// a synthetic `#<id>` label, suffixed `_1`, `_2`, ... when that label is
/// already a node name in `tree`, so the matrix stays readable and unique.
///
/// # Errors
///
/// Returns [`Error::InvalidParameter`] when a selected node is named with an
/// empty string or with whitespace, or [`Error::NodeNotFound`] when an id no
/// longer resolves.
pub fn phylip_id_map(
    tree: &Tree,
    ids: &BTreeSet<NodeId>,
) -> Result<BTreeMap<String, NodeId>> {
    let existing: HashSet<&str> = tree
        .nodes
        .iter()
        .filter(|node| !node.deleted)
        .filter_map(|node| node.name.as_deref())
        .collect();

    let mut map = BTreeMap::new();
    for &id in ids {
        let node = tree.node(id).ok_or(Error::NodeNotFound { id })?;
        let label = match node.name() {
            Some(name) => {
                if name.is_empty() || name.contains(char::is_whitespace) {
                    return Err(Error::InvalidParameter(format!(
                        "Phylip matrix requires node names without whitespace: '{name}'"
                    )));
                }
                name.to_string()
            }
            None => {
                let mut label = format!("#{id}");
                let mut suffix = 1usize;
                while existing.contains(label.as_str()) || map.contains_key(&label) {
                    label = format!("#{id}_{suffix}");
                    suffix += 1;
                }
                label
            }
        };
        map.insert(label, id);
    }
    Ok(map)
}

/// Write a Phylip-formatted distance matrix.
///
/// # Errors
///
/// Returns an error if a name in `id_of` is empty or contains whitespace, if a
/// name has no entry, if a pair distance cannot be computed, or if `writer`
/// fails.
pub fn dist_phylip<W: Write>(
    tree: &Tree,
    id_of: &BTreeMap<String, NodeId>,
    writer: &mut W,
) -> Result<()> {
    for name in id_of.keys() {
        if name.is_empty() || name.contains(char::is_whitespace) {
            return Err(Error::InvalidParameter(format!(
                "Phylip matrix requires node names without whitespace: '{name}'"
            )));
        }
    }

    let names: Vec<&String> = id_of.keys().collect();
    let n = names.len();

    // Decide matrix units once for the whole tree, using the same rule as
    // `nwk stat` and the other distance writers: branch lengths if the tree has
    // any positive non-root edge, otherwise edge counts. The root's own length
    // has no parent edge and must not count.
    let weighting = Weighting::for_tree(tree);

    // Phylip header
    writer.write_fmt(format_args!("    {}\n", n))?;

    for (i, name) in names.iter().enumerate() {
        let v1 = id_of.get(*name).ok_or_else(|| {
            Error::TreeInvariant(format!("leaf {name} missing from the id map"))
        })?;

        // Relaxed Phylip format: name followed by space, then distances.
        writer.write_fmt(format_args!("{} ", name))?;

        for (j, other_name) in names.iter().enumerate() {
            let v2 = id_of.get(*other_name).ok_or_else(|| {
                Error::TreeInvariant(format!(
                    "leaf {other_name} missing from the id map"
                ))
            })?;
            let dist = if i == j {
                0.0
            } else {
                tree.node_distance_in(*v1, *v2, weighting)?
            };
            // Normalize -0.0 to 0.0 so Phylip matrices never print "-0.000000".
            let dist = if dist == 0.0 { 0.0 } else { dist };

            writer.write_fmt(format_args!(" {}", format_phylip_distance(dist)))?;
        }
        writer.write_all(b"\n")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id_of(tree: &Tree, names: &[&str]) -> BTreeMap<String, NodeId> {
        names
            .iter()
            .map(|n| (n.to_string(), tree.node_by_name(n).unwrap()))
            .collect()
    }

    #[test]
    fn phylip_ignores_root_length() {
        // A length on the root alone must not switch the matrix to weighted
        // units; otherwise every pair distance becomes 0 instead of the two
        // edges that separate A and B.
        let tree = Tree::from_newick("(A,B)Root:100;").unwrap();
        let ids = id_of(&tree, &["A", "B"]);
        let mut out = Vec::new();
        dist_phylip(&tree, &ids, &mut out).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "    2\nA  0.000000 2.000000\nB  2.000000 0.000000\n"
        );
    }

    #[test]
    fn pairwise_and_phylip_agree_on_units() {
        // One positive non-root edge makes the whole tree weighted, so B-C is 0
        // in both writers. The per-pair heuristic used to report 3 in pairwise.
        let tree = Tree::from_newick("((A:1,B:0)X:0,C:0)Root;").unwrap();
        let ids = id_of(&tree, &["A", "B", "C", "Root", "X"]);

        let mut pairwise = Vec::new();
        dist_pairwise(&tree, &ids, &mut pairwise).unwrap();
        let pairwise = String::from_utf8(pairwise).unwrap();
        assert!(
            pairwise.contains("B\tC\t0\n"),
            "pairwise output: {}",
            pairwise
        );

        let mut phylip = Vec::new();
        dist_phylip(&tree, &ids, &mut phylip).unwrap();
        let phylip = String::from_utf8(phylip).unwrap();
        // BTreeMap order is A, B, C, Root, X: column 3 is C.
        let b_row = phylip
            .lines()
            .find(|line| line.starts_with("B "))
            .expect("row B");
        let fields: Vec<&str> = b_row.split_whitespace().collect();
        assert_eq!(fields[3], "0.000000", "phylip row: {}", b_row);
    }
}

#[cfg(test)]
mod phylip_id_map_tests {
    use super::*;

    #[test]
    fn named_nodes_keep_their_names() {
        let tree = Tree::from_newick("((A,B)AB,C)Root;").unwrap();
        let ids: BTreeSet<NodeId> = ["A", "B", "C"]
            .iter()
            .map(|name| tree.node_by_name(name).unwrap())
            .collect();

        let map = phylip_id_map(&tree, &ids).unwrap();
        assert_eq!(map.len(), 3);
        assert!(map.contains_key("A"));
        assert!(map.contains_key("B"));
        assert!(map.contains_key("C"));
    }

    #[test]
    fn unnamed_nodes_get_unique_synthetic_labels() {
        let tree = Tree::from_newick("((A,B),C);").unwrap();
        let ids: BTreeSet<NodeId> = tree.nodes.iter().map(|node| node.id()).collect();

        let map = phylip_id_map(&tree, &ids).unwrap();
        assert_eq!(map.len(), ids.len(), "every selected node gets a label");
        assert!(
            map.keys().any(|name| name.starts_with('#')),
            "unnamed nodes should get #id labels: {:?}",
            map.keys().collect::<Vec<_>>()
        );
        // Labels are unique across the map.
        assert_eq!(
            map.len(),
            map.keys().collect::<std::collections::BTreeSet<_>>().len()
        );
    }

    #[test]
    fn whitespace_names_are_rejected() {
        let tree = Tree::from_newick("('A B',C);").unwrap();
        let ids: BTreeSet<NodeId> =
            [tree.node_by_name("A B").unwrap()].into_iter().collect();
        let err = phylip_id_map(&tree, &ids).unwrap_err();
        assert!(
            err.to_string().contains("without whitespace"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn dist_phylip_rejects_whitespace_in_caller_supplied_map() {
        let tree = Tree::from_newick("(A,B);").unwrap();
        let a = tree.node_by_name("A").unwrap();
        let b = tree.node_by_name("B").unwrap();
        let mut map = BTreeMap::new();
        map.insert("A B".to_string(), a);
        map.insert("B".to_string(), b);

        let mut out = Vec::new();
        assert!(dist_phylip(&tree, &map, &mut out).is_err());
    }
}

//! Condense monophyletic taxonomy groups into single nodes.
//!
//! This is the library half of `necom pl condense`: the CLI only parses
//! arguments and serializes the result, while the grouping rules (`>= 2`
//! members, rank order, `term||count` naming, earlier ranks absorbing leaves
//! from later ones) live here and are therefore reusable by non-CLI callers.
//!
//! The function is defined **per tree**. A multi-tree input is the caller's
//! loop; this module never decides to drop a tree.
//!
//! # Example
//!
//! ```
//! use std::collections::BTreeSet;
//! use std::io::Cursor;
//!
//! use necom::phylo::condense::condense_by_taxonomy;
//! use necom::phylo::{read_taxonomy, Tree};
//!
//! let mut tree = Tree::from_newick("((A:1,B:1):0.5,C:2);")?;
//! let leaves: BTreeSet<String> = ["A", "B", "C"].map(String::from).into();
//! let table = read_taxonomy(Cursor::new("A\ts1\nB\ts1\nC\ts2\n"), &[2], &leaves)?;
//!
//! let groups = condense_by_taxonomy(&mut tree, &table)?;
//! assert_eq!(groups.len(), 1);
//! assert_eq!(groups[0].label, "s1||2");
//! assert_eq!(groups[0].members, ["A", "B"]);
//! // The condensed node stays where `{A,B}` was, so `C` remains second.
//! assert_eq!(
//!     tree.to_newick(),
//!     "(s1||2:0.5[&&NHX:member=2:tri=white],C:2);"
//! );
//! # Ok::<(), necom::Error>(())
//! ```

use std::collections::{BTreeMap, BTreeSet};

use super::taxonomy::TaxonomyTable;
use super::tree::Tree;
use super::NodeId;
use crate::error::Result;

/// A taxonomy group that was condensed into a single node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CondensedGroup {
    /// 1-based taxonomy column the group came from (`table.ranks[rank_idx]`).
    pub rank: usize,
    /// Taxonomy term shared by the members.
    pub term: String,
    /// Every leaf the taxonomy table assigns to this group, in tree order —
    /// including leaves an earlier rank already absorbed.
    pub members: Vec<String>,
    /// Node name written to the tree, `"{term}||{count}"`, where `count` is
    /// `members.len()` (the whole group, not just the nodes still matched).
    pub label: String,
}

/// Condense monophyletic taxonomy groups into single nodes.
///
/// Ranks are processed in the order of `table.ranks` (the user's `--rank`
/// order); groups within a rank follow `table.all_groups`, which
/// [`read_taxonomy`](super::read_taxonomy) has already sorted and deduplicated.
/// Earlier groups absorb their leaves, so a later group that shares a leaf sees
/// a smaller set of still-matching nodes — the result is order-sensitive by
/// design.
///
/// A group is skipped (and does not appear in the returned vector) when it has
/// fewer than two members, when fewer than two of its members are still leaves
/// of `tree`, or when the matching nodes do not form a clade. Callers that need
/// to report skipped groups can diff `table.all_groups` against the result.
///
/// Each condensed node keeps the edge length of the subtree root and carries
/// `member` (the number of nodes actually condensed) and `tri=white`
/// properties, matching the historical `nwk subtree --condense` output.
///
/// # Errors
///
/// Returns an error if an internal tree operation fails (for example when a
/// matched node id no longer resolves).
pub fn condense_by_taxonomy(
    tree: &mut Tree,
    table: &TaxonomyTable,
) -> Result<Vec<CondensedGroup>> {
    // Leaf order in the original tree, so `members` is deterministic instead
    // of inheriting BTreeMap (alphabetical) order.
    let leaf_order: BTreeMap<String, usize> = tree
        .leaf_names()
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(idx, name)| (name.to_string(), idx))
        .collect();

    // Reverse index: (rank index, term) -> member names.
    let mut members_by_group: BTreeMap<(usize, String), Vec<String>> = BTreeMap::new();
    for (name, terms) in &table.taxon_map {
        for (rank_idx, term) in terms.iter().enumerate() {
            if let Some(term) = term {
                members_by_group
                    .entry((rank_idx, term.clone()))
                    .or_default()
                    .push(name.clone());
            }
        }
    }
    for members in members_by_group.values_mut() {
        members.sort_by_key(|name| leaf_order.get(name).copied().unwrap_or(usize::MAX));
    }

    // Names of nodes still present in the tree. Condensing removes the
    // absorbed leaves, so drop their names as we go; the new `term||count`
    // label is never looked up by a later rank.
    let mut name_to_id = tree.name_id();
    let mut result = Vec::new();

    for (rank_idx, groups) in table.all_groups.iter().enumerate() {
        let rank = table.ranks.get(rank_idx).copied().unwrap_or(rank_idx + 1);

        for term in groups {
            let Some(members) = members_by_group.get(&(rank_idx, term.clone())) else {
                continue;
            };
            if members.len() < 2 {
                continue;
            }

            let ids: Vec<NodeId> = members
                .iter()
                .filter_map(|name| name_to_id.get(name).copied())
                .filter(|id| tree.node(*id).map(|node| node.is_leaf()).unwrap_or(false))
                .collect();
            // `clade_root` also returns the root a single node forms, which is
            // not a group worth condensing, so the size check stays separate.
            if ids.len() < 2 {
                continue;
            }
            let Some(sub_root) = tree.clade_root(&ids) else {
                continue;
            };

            let label = format!("{}||{}", term, members.len());
            tree.condense_subtree(sub_root, &label, ids.len())?;

            for name in members {
                name_to_id.remove(name);
            }
            result.push(CondensedGroup {
                rank,
                term: term.clone(),
                members: members.clone(),
                label,
            });
        }
    }

    Ok(result)
}

/// Render the `--map` table for a sequence of condensed groups.
///
/// Rows are `"{member}\t{label}\n"`, in first-occurrence order, deduplicated on
/// `(member, label)`. A leaf absorbed by an earlier rank and matched again by a
/// later one therefore appears once per group — the map is a list of
/// memberships, not a function.
///
/// Pass **every** group of **every** tree in one call: the deduplication is
/// what keeps a repeated tree from writing the same pair twice, so formatting
/// tree by tree would emit those rows again.
///
/// # Example
///
/// ```
/// use necom::phylo::condense::{format_map_rows, CondensedGroup};
///
/// let groups = vec![
///     CondensedGroup {
///         rank: 2,
///         term: "s1".to_string(),
///         members: vec!["A".to_string(), "B".to_string()],
///         label: "s1||2".to_string(),
///     },
///     CondensedGroup {
///         rank: 3,
///         term: "F".to_string(),
///         members: vec!["A".to_string(), "B".to_string()],
///         label: "F||2".to_string(),
///     },
/// ];
/// assert_eq!(format_map_rows(&groups), "A\ts1||2\nB\ts1||2\nA\tF||2\nB\tF||2\n");
/// ```
pub fn format_map_rows(groups: &[CondensedGroup]) -> String {
    let mut out = String::new();
    let mut seen: BTreeSet<(&str, &str)> = BTreeSet::new();
    for group in groups {
        for member in &group.members {
            if seen.insert((member.as_str(), group.label.as_str())) {
                out.push_str(member);
                out.push('\t');
                out.push_str(&group.label);
                out.push('\n');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::io::Cursor;

    use crate::phylo::read_taxonomy;

    fn leaves(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn condenses_a_clade_and_skips_non_monophyletic_groups() {
        let mut tree = Tree::from_newick("((A:1,B:1):0.5,(C:1,D:1):0.5);").unwrap();
        let table = read_taxonomy(
            Cursor::new("A\tg1\nB\tg1\nC\tg2\nD\tg3\n"),
            &[2],
            &leaves(&["A", "B", "C", "D"]),
        )
        .unwrap();

        let groups = condense_by_taxonomy(&mut tree, &table).unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].members, ["A", "B"]);
        // The condensed clade stays first, where its members were.
        assert_eq!(tree.leaf_names(), vec![Some("g1||2"), Some("C"), Some("D")]);
    }

    #[test]
    fn nested_ranks_label_the_whole_group() {
        // Family F contains both species groups; after rank 2 condenses A+B,
        // only C and D remain, so the family node carries member=2 while its
        // label still counts all four members.
        let mut tree =
            Tree::from_newick("(((A:1,B:1):0.5,(C:1,D:1):0.5):0.5,E:1);").unwrap();
        let table = read_taxonomy(
            Cursor::new("A\ts1\tF\nB\ts1\tF\nC\ts2\tF\nD\ts3\tF\n"),
            &[2, 3],
            &leaves(&["A", "B", "C", "D", "E"]),
        )
        .unwrap();

        let groups = condense_by_taxonomy(&mut tree, &table).unwrap();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].label, "s1||2");
        assert_eq!(groups[1].label, "F||4");
        assert_eq!(groups[1].members.len(), 4);
        assert!(tree
            .to_newick()
            .contains("F||4:0.5[&&NHX:member=2:tri=white]"));
    }

    #[test]
    fn rank_order_is_observable() {
        // Condensing rank 3 first absorbs all four leaves into one family
        // node, leaving nothing for the species rank; the reverse order
        // condenses the species group first. Both are valid, they just differ.
        let tsv = "A\ts1\tF\nB\ts1\tF\nC\ts2\tF\nD\ts3\tF\n";
        let names = leaves(&["A", "B", "C", "D"]);

        let mut family_first =
            Tree::from_newick("(((A:1,B:1):0.5,(C:1,D:1):0.5):0.5,E:1);").unwrap();
        let table = read_taxonomy(Cursor::new(tsv), &[3, 2], &names).unwrap();
        let groups = condense_by_taxonomy(&mut family_first, &table).unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].label, "F||4");

        let mut species_first =
            Tree::from_newick("(((A:1,B:1):0.5,(C:1,D:1):0.5):0.5,E:1);").unwrap();
        let table = read_taxonomy(Cursor::new(tsv), &[2, 3], &names).unwrap();
        let groups = condense_by_taxonomy(&mut species_first, &table).unwrap();
        assert_eq!(groups.len(), 2);
    }

    #[test]
    fn single_member_groups_are_not_condensed() {
        let mut tree = Tree::from_newick("(A:1,B:1);").unwrap();
        let table =
            read_taxonomy(Cursor::new("A\tg1\nB\tg2\n"), &[2], &leaves(&["A", "B"]))
                .unwrap();

        let groups = condense_by_taxonomy(&mut tree, &table).unwrap();
        assert!(groups.is_empty());
        // The tree is untouched.
        assert_eq!(tree.leaf_names(), vec![Some("A"), Some("B")]);
    }

    fn group(rank: usize, term: &str, members: &[&str]) -> CondensedGroup {
        CondensedGroup {
            rank,
            term: term.to_string(),
            members: members.iter().map(|name| name.to_string()).collect(),
            label: format!("{}||{}", term, members.len()),
        }
    }

    #[test]
    fn format_map_rows_keeps_first_occurrence_order() {
        let groups = [
            group(2, "s1", &["A", "B"]),
            group(3, "F", &["A", "B", "C", "D"]),
        ];
        assert_eq!(
            format_map_rows(&groups),
            "A\ts1||2\nB\ts1||2\nA\tF||4\nB\tF||4\nC\tF||4\nD\tF||4\n"
        );
    }

    #[test]
    fn format_map_rows_deduplicates_identical_pairs() {
        // The same group reached twice, as it would be when two identical input
        // trees are condensed in one run.
        let groups = [group(2, "s1", &["A", "B"]), group(2, "s1", &["A", "B"])];
        assert_eq!(format_map_rows(&groups), "A\ts1||2\nB\ts1||2\n");
    }

    #[test]
    fn format_map_rows_keeps_same_leaf_under_different_labels() {
        // Deduplication is on the pair, not the member: a leaf absorbed at two
        // ranks is legitimately listed twice.
        let groups = [group(2, "s1", &["A"]), group(2, "s2", &["A"])];
        assert_eq!(format_map_rows(&groups), "A\ts1||1\nA\ts2||1\n");
    }

    #[test]
    fn format_map_rows_of_no_groups_is_empty() {
        assert_eq!(format_map_rows(&[]), "");
    }
}

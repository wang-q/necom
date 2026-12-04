//! Shared helpers for `necom nwk` subcommands.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use anyhow::bail;
use clap::ArgMatches;
use necom::phylo::node::{Node, NodeId};
use necom::phylo::tree::format_nhx;
use necom::phylo::tree::stat::duplicate_names;
use necom::phylo::tree::{Tree, Weighting};
use regex::RegexBuilder;
use std::fmt::Write as _;

/// Parse a `--lca` argument value as two or more comma-separated names.
/// Returns a `Vec<&str>`; bails if the input contains fewer than two names
/// or any empty name.
pub(crate) fn parse_lca_names(lca: &str) -> anyhow::Result<Vec<&str>> {
    let names: Vec<&str> = lca.split(',').collect();
    if names.len() < 2 || names.iter().any(|n| n.is_empty()) {
        anyhow::bail!(
            "--lca requires at least two comma-separated names, got: {}",
            lca
        );
    }
    Ok(names)
}

/// Format a node's label with extra columns (`dup`, `taxid`, `species`, `full`).
pub(crate) fn format_label_columns(
    node: &Node,
    name: &str,
    columns: &[String],
) -> anyhow::Result<String> {
    let mut out = String::from(name);
    if columns.is_empty() {
        return Ok(out);
    }
    for column in columns {
        match column.as_str() {
            "dup" => {
                let _ = write!(out, "\t{}", name);
            }
            "taxid" => {
                let _ = write!(
                    out,
                    "\t{}",
                    node.property("T").map(|s| s.as_str()).unwrap_or("")
                );
            }
            "species" => {
                let _ = write!(
                    out,
                    "\t{}",
                    node.property("S").map(|s| s.as_str()).unwrap_or("")
                );
            }
            "full" => {
                let _ = write!(out, "\t");
                if let Some(props) = node.properties() {
                    out.push_str(&format_nhx(props));
                }
            }
            _ => bail!("unknown extra column: {}", column),
        }
    }
    Ok(out)
}

/// Whether the user supplied any name-based selector.
///
/// `--node`, `-l/--name-list`, and `-x/--regex` are the three ways a `nwk`
/// command can name nodes; "no selector at all" is distinct from "selector
/// matched nothing" and the commands warn differently for each.
pub(crate) fn has_name_selector(args: &ArgMatches) -> bool {
    args.try_contains_id("node").unwrap_or(false)
        || args.try_contains_id("name_list").unwrap_or(false)
        || args.try_contains_id("regex").unwrap_or(false)
}

/// Return the value of a flag argument, defaulting to `false` when absent
/// or when the argument is not defined for the current command.
fn flag(args: &ArgMatches, id: &str) -> bool {
    args.try_contains_id(id).unwrap_or(false) && args.get_flag(id)
}

/// Warn when a duplicate name is being matched by name.
pub(crate) fn warn_duplicate_name(duplicates: &HashSet<String>, name: &str) {
    if duplicates.contains(name) {
        log::warn!(
            "duplicate node name '{}' matched multiple nodes; using one match",
            name
        );
    }
}

/// Collect IDs matched by `--node`, `--name-list`, and `--regex` using the
/// provided argument keys.
///
/// `id_of` and `duplicates` are passed in because the callers that also resolve
/// `--lca` need the same two indexes; building them twice per command was pure
/// overhead and left room for the two copies to drift apart.
fn collect_name_selection(
    id_of: &BTreeMap<String, NodeId>,
    duplicates: &HashSet<String>,
    args: &ArgMatches,
    node_key: &str,
    name_list_key: &str,
    regex_key: &str,
) -> anyhow::Result<BTreeSet<NodeId>> {
    let mut ids = BTreeSet::new();

    if args.try_contains_id(node_key).unwrap_or(false) {
        if let Some(names) = args.get_many::<String>(node_key) {
            for name in names {
                if let Some(id) = id_of.get(name) {
                    warn_duplicate_name(duplicates, name);
                    ids.insert(*id);
                } else {
                    log::warn!("node not found: {}", name);
                }
            }
        }
    }

    if args.try_contains_id(name_list_key).unwrap_or(false) {
        if let Some(file) = args.get_one::<String>(name_list_key) {
            for name in crate::libs::io::read_names::<Vec<String>>(file)?.iter() {
                if let Some(id) = id_of.get(name) {
                    warn_duplicate_name(duplicates, name);
                    ids.insert(*id);
                } else {
                    log::warn!("name-list node not found: {}", name);
                }
            }
        }
    }

    if args.try_contains_id(regex_key).unwrap_or(false) {
        if let Some(regexes) = args.get_many::<String>(regex_key) {
            for regex in regexes {
                let re = RegexBuilder::new(regex).case_insensitive(true).build()?;
                for (name, id) in id_of.iter() {
                    if re.is_match(name) {
                        warn_duplicate_name(duplicates, name);
                        ids.insert(*id);
                    }
                }
            }
        }
    }

    Ok(ids)
}

/// Returns IDs of named nodes matching the name selection rules from CLI args.
///
/// When `default_to_all` is `true` and no name-based selector is provided,
/// all named nodes are returned. When `false`, an empty set is returned,
/// leaving the caller to decide what to do when nothing is selected.
pub(crate) fn match_names(
    tree: &Tree,
    args: &ArgMatches,
    default_to_all: bool,
) -> anyhow::Result<BTreeSet<NodeId>> {
    let id_of = tree.name_id();
    let duplicates = duplicate_names(tree);
    let mut ids =
        collect_name_selection(&id_of, &duplicates, args, "node", "name_list", "regex")?;

    let has_selector = has_name_selector(args);

    if !has_selector && default_to_all {
        ids = id_of.values().cloned().collect();
    }

    // Include all descendants of internal nodes
    let is_descendants = flag(args, "descendants");

    if is_descendants {
        let internal_ids: Vec<NodeId> = ids
            .iter()
            .filter(|&&id| tree.node(id).map(|n| !n.is_leaf()).unwrap_or(false))
            .copied()
            .collect();
        for id in &internal_ids {
            for sid in tree.subtree(*id) {
                ids.insert(sid);
            }
        }
    }

    Ok(ids)
}

/// Returns IDs of nodes matching the position selection rules from CLI args.
pub(crate) fn match_positions(
    tree: &Tree,
    args: &ArgMatches,
) -> anyhow::Result<BTreeSet<NodeId>> {
    let skip_internal = flag(args, "no_internal");
    let skip_leaf = flag(args, "no_leaf");

    // all matched IDs
    let mut ids = BTreeSet::new();

    let Some(root_id) = tree.root() else {
        anyhow::bail!("tree has no root; cannot select nodes");
    };
    let preorder_ids = tree.preorder(root_id);

    preorder_ids.iter().for_each(|id| {
        if let Some(node) = tree.node(*id) {
            if node.is_leaf() && !skip_leaf {
                ids.insert(*id);
            }
            if !node.is_leaf() && !skip_internal {
                ids.insert(*id);
            }
        }
    });

    Ok(ids)
}

/// Select nodes from `--node` / `--name-list` / `--regex` plus `--lca` pairs.
///
/// Unlike `match_names`, this never defaults to "all named nodes"; it only
/// returns nodes explicitly selected by the caller. This is important for
/// commands like `comment` and `rename`, where no selection means "do nothing".
pub(crate) fn match_nodes_and_lca(
    tree: &Tree,
    args: &ArgMatches,
    node_key: &str,
    lca_key: &str,
) -> anyhow::Result<BTreeSet<NodeId>> {
    let id_of = tree.name_id();
    let duplicates = duplicate_names(tree);
    let mut ids = collect_name_selection(
        &id_of,
        &duplicates,
        args,
        node_key,
        "name_list",
        "regex",
    )?;

    // --lca name lists
    if args.try_contains_id(lca_key).unwrap_or(false) {
        for lca in args
            .get_many::<String>(lca_key)
            .ok_or_else(|| anyhow::anyhow!("missing --{} values", lca_key))?
        {
            let lca_names = parse_lca_names(lca)?;
            for name in &lca_names {
                warn_duplicate_name(&duplicates, name);
            }
            let lca_ids: Vec<NodeId> = lca_names
                .iter()
                .filter_map(|name| id_of.get(*name).copied())
                .collect();
            if lca_ids.len() != lca_names.len() {
                log::warn!(
                    "one or more lca names not found in tree: {}",
                    lca_names.join(",")
                );
                continue;
            }
            let ancestor = tree.lca(&lca_ids)?;
            ids.insert(ancestor);
        }
    }

    Ok(ids)
}

/// Compute tree height for display, returning 0.0 when branch lengths are not used.
pub(crate) fn display_height(tree: &Tree, use_branch_length: bool) -> f64 {
    if use_branch_length {
        tree.root()
            .and_then(|r| tree.height(r, Weighting::Weighted))
            .unwrap_or(0.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_lca_names_valid() {
        assert_eq!(parse_lca_names("a,b").unwrap(), vec!["a", "b"]);
        assert_eq!(parse_lca_names("a,b,c").unwrap(), vec!["a", "b", "c"]);
        assert_eq!(
            parse_lca_names("foo,bar,baz").unwrap(),
            vec!["foo", "bar", "baz"]
        );
    }

    #[test]
    fn parse_lca_names_invalid() {
        assert!(parse_lca_names("a").is_err());
        assert!(parse_lca_names(",b").is_err());
        assert!(parse_lca_names("a,").is_err());
        assert!(parse_lca_names("a,b,").is_err());
        assert!(parse_lca_names("").is_err());
    }

    #[test]
    fn duplicate_names_finds_duplicates() {
        let tree = Tree::from_newick("((A,A),(B,C));").unwrap();
        let dups = duplicate_names(&tree);
        assert!(dups.contains("A"));
        assert!(!dups.contains("B"));
        assert!(!dups.contains("C"));
    }

    #[test]
    fn duplicate_names_empty_for_unique() {
        let tree = Tree::from_newick("((A,B),(C,D));").unwrap();
        let dups = duplicate_names(&tree);
        assert!(dups.is_empty());
    }

    /// Resolve a leaf by name; the label formatter takes a borrowed node.
    fn leaf_named<'a>(tree: &'a Tree, name: &str) -> &'a Node {
        let id = tree.node_by_name(name).expect("leaf exists");
        tree.node(id).expect("leaf id resolves")
    }

    #[test]
    fn format_label_columns_known_columns() {
        let tree = Tree::from_newick("(A[&&NHX:T=9606:S=Homo sapiens],B);").unwrap();
        let node = leaf_named(&tree, "A");
        let cols = vec![
            "dup".to_string(),
            "taxid".to_string(),
            "species".to_string(),
        ];
        assert_eq!(
            format_label_columns(node, "Human", &cols).unwrap(),
            "Human\tHuman\t9606\tHomo sapiens"
        );
    }

    #[test]
    fn format_label_columns_unknown_column_errors() {
        let tree = Tree::from_newick("(A,B);").unwrap();
        let node = leaf_named(&tree, "A");
        let cols = vec!["unknown".to_string()];
        assert!(format_label_columns(node, "A", &cols).is_err());
    }

    #[test]
    fn format_label_columns_full_escapes_nhx_values() {
        let tree = Tree::from_newick("(A[&&NHX:comment=a\\]b\\\\c\\:d\\=e\\;f\\,g],B);")
            .unwrap();
        let node = leaf_named(&tree, "A");
        let cols = vec!["full".to_string()];
        let out = format_label_columns(node, "A", &cols).unwrap();
        assert_eq!(out, "A\t[&&NHX:comment=a\\]b\\\\c\\:d\\=e\\;f\\,g]");
    }

    #[test]
    fn format_label_columns_full_round_trips_through_parser() {
        let tree = Tree::from_newick("(A[&&NHX:comment=a\\]b\\\\c\\:d\\=e\\;f\\,g],B);")
            .unwrap();
        let node = leaf_named(&tree, "A");
        let cols = vec!["full".to_string()];
        let out = format_label_columns(node, "A", &cols).unwrap();
        let newick = format!("{};", out.replace('\t', ""));
        let tree = Tree::from_newick(&newick).unwrap();
        let root = tree.root().unwrap();
        let parsed = tree.node(root).unwrap();
        assert_eq!(
            parsed.property("comment").map(|s| s.as_str()),
            Some("a]b\\c:d=e;f,g")
        );
    }
}

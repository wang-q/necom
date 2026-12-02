use anyhow::Context;
use clap::{value_parser, Arg, ArgMatches, Command};
use necom::phylo::tree::Tree;
use std::io::Write;

/// Build the clap subcommand for subtree.
pub fn make_subcommand() -> Command {
    Command::new("subtree")
        .about("Extracts a subtree")
        .after_help(include_str!("../../../help/nwk/subtree.md"))
        .arg(crate::libs::args::infile_arg_required())
        .arg(crate::libs::args::node_arg())
        .arg(crate::libs::args::name_list_arg())
        .arg(crate::libs::args::regex_arg())
        .arg(crate::libs::args::descendants_arg())
        .arg(crate::libs::args::monophyly_arg(
            "Only print the subtree when it's a clade",
        ))
        .arg(
            Arg::new("condense")
                .long("condense")
                .short('C')
                .num_args(1)
                .help("Condense the subtree into a single node with this name"),
        )
        .arg(
            Arg::new("context")
                .long("context")
                .short('c')
                .num_args(1)
                .value_parser(value_parser!(usize))
                .default_value("0")
                .help("Extend the subtree by N levels above the LCA"),
        )
        .arg(crate::libs::args::outfile_arg())
}

/// Execute the subtree command.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    let is_monophyly = args.get_flag("monophyly");
    let condense_name = args.get_one::<String>("condense");
    let is_condense = condense_name.is_some();

    // Validate --condense early so an empty name does not truncate the output
    // file before the error is reported.
    if is_condense {
        let name = condense_name.map_or("", |s| s.as_str());
        if name.is_empty() {
            anyhow::bail!("--condense requires a non-empty name argument");
        }
    }

    let infile = args
        .get_one::<String>("infile")
        .ok_or_else(|| anyhow::anyhow!("missing required argument: infile"))?;
    let mut trees = Tree::from_reader(crate::libs::io::reader(infile)?)?;

    if trees.is_empty() {
        return Ok(());
    }

    let mut output = String::new();

    // Whether any name-based selector was supplied. Distinguishes "no selector
    // at all" from "selector matched nothing" in the warnings below.
    let has_selector = args.get_one::<String>("name_list").is_some()
        || args.get_one::<String>("regex").is_some()
        || args.get_many::<String>("node").is_some();

    for tree in &mut trees {
        // IDs matching names
        let ids = super::common::match_names(tree, args, false)?;

        if ids.is_empty() {
            // No name-based selector was provided; per the help docs, generate
            // no output rather than defaulting to all named nodes. Warn so an
            // empty result is not mistaken for a successful extraction.
            if has_selector {
                log::warn!(
                    "no nodes matched the selection; no subtree is written for this tree"
                );
            } else {
                log::warn!(
                    "no --node/--name-list/--regex provided; no subtree is written"
                );
            }
            continue;
        }

        // Find LCA
        let ids_vec: Vec<usize> = ids.iter().cloned().collect();
        let mut sub_root_id = tree.get_lca(&ids_vec)?;

        // Monophyly check: selected nodes must form a clade with at least two
        // terminal (leaf) nodes, matching the documented behavior.
        if is_monophyly {
            if !tree.is_clade(&ids_vec) {
                log::warn!(
                    "selected nodes do not form a clade with at least two nodes; no subtree is written for this tree"
                );
                continue;
            }
            let leaf_count = ids_vec
                .iter()
                .filter(|&&id| tree.get_node(id).map(|n| n.is_leaf()).unwrap_or(false))
                .count();
            if leaf_count < 2 {
                log::warn!(
                    "selection contains fewer than two leaves; no subtree is written for this tree"
                );
                continue;
            }
        }

        // Apply context
        let context_levels = *args
            .get_one::<usize>("context")
            .ok_or_else(|| anyhow::anyhow!("missing required argument: context"))?;
        for _ in 0..context_levels {
            if let Some(node) = tree.get_node(sub_root_id) {
                if let Some(parent) = node.parent() {
                    sub_root_id = parent;
                } else {
                    break;
                }
            }
        }

        if is_condense {
            // condense_name was validated non-empty above; safe to unwrap.
            let name = condense_name.map_or("", |s| s.as_str());

            // Count named nodes in the selected set, matching the documented semantics.
            let member_count = ids
                .iter()
                .filter(|&&id| {
                    tree.get_node(id)
                        .map(|n| n.name().is_some())
                        .unwrap_or(false)
                })
                .count();
            tree.condense_subtree(sub_root_id, name, member_count)?;

            let out_string = tree.to_newick();
            output.push_str(&out_string);
            output.push('\n');
        } else {
            // Extract subtree
            let out_string = tree.to_newick_subtree(sub_root_id);
            output.push_str(&out_string);
            output.push('\n');
        }
    }

    let outfile = crate::libs::args::get_outfile(args);
    let mut writer = crate::libs::io::writer(outfile)
        .with_context(|| format!("Failed to open writer for {}", outfile))?;
    writer.write_all(output.as_bytes())?;
    writer.flush()?;
    Ok(())
}

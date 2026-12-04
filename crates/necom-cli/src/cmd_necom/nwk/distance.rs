use clap::{Arg, ArgAction, ArgMatches, Command};
use necom::phylo::tree::distance;
use necom::phylo::NodeId;
use std::collections::BTreeSet;
use std::io::Write;

/// Build the clap subcommand for distance.
pub fn make_subcommand() -> Command {
    Command::new("distance")
        .about("Calculates distances between nodes")
        .after_help(include_str!("../../../help/nwk/distance.md"))
        .arg(crate::libs::args::infile_arg_required())
        .arg(crate::libs::args::method_arg(
            "root",
            &["root", "parent", "pairwise", "lca"],
            "Which distance to report: root, parent, pairwise, or lca (see Notes)",
        ))
        .arg(
            Arg::new("phylip")
                .long("phylip")
                .action(ArgAction::SetTrue)
                .help(
                    "Write a PHYLIP distance matrix instead of a distance table \
                     (ignores --method)",
                ),
        )
        .arg(crate::libs::args::no_internal_arg())
        .arg(crate::libs::args::no_leaf_arg())
        .arg(crate::libs::args::node_arg())
        .arg(crate::libs::args::name_list_arg())
        .arg(crate::libs::args::regex_arg())
        .arg(crate::libs::args::outfile_arg())
}

/// Execute the distance command.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    let infile = args
        .get_one::<String>("infile")
        .ok_or_else(|| anyhow::anyhow!("missing required argument: infile"))?;
    crate::libs::io::ensure_single_stdin(&[
        Some(infile.as_str()),
        args.get_one::<String>("name_list").map(String::as_str),
    ])?;
    let tree = crate::libs::io::read_first_tree(infile)?;

    let method = args
        .get_one::<String>("method")
        .ok_or_else(|| anyhow::anyhow!("missing required argument: method"))?;
    let is_phylip = args.get_flag("phylip");

    if is_phylip
        && args.value_source("method") == Some(clap::parser::ValueSource::CommandLine)
    {
        log::warn!(
            "--method {} is ignored with --phylip; a matrix has no distance mode",
            method
        );
    }

    // Select nodes, applying -I/-L filters consistently with other commands.
    // PHYLIP matrices can only hold named taxa, so every selected node must
    // have a name; use -L to restrict the matrix to leaves when internal nodes
    // are unnamed.
    let ids_pos = super::common::match_positions(&tree, args)?;
    let ids_name = super::common::match_names(&tree, args, true)?;
    let has_name_filter = super::common::has_name_selector(args);

    let ids: BTreeSet<NodeId> = if has_name_filter {
        ids_pos.intersection(&ids_name).cloned().collect()
    } else {
        ids_pos
    };

    if ids.is_empty() {
        // `-I -L` (or a selector that matches nothing) leaves nothing to
        // report. A PHYLIP header with zero taxa is not a valid matrix, so that
        // mode fails instead of writing `0`; a table with no rows is merely
        // unhelpful, so the rest warn and write nothing.
        if is_phylip {
            anyhow::bail!("no nodes selected; cannot write an empty PHYLIP matrix");
        }
        log::warn!("no nodes selected; nothing to write");
    }

    if is_phylip {
        // Naming rules (no whitespace, unique synthetic labels for unnamed
        // nodes) live in the library so direct callers of `dist_phylip` get
        // the same guarantees.
        let id_of = distance::phylip_id_map(&tree, &ids)?;
        let outfile = crate::libs::args::get_outfile(args);
        let mut writer = crate::libs::io::writer(outfile)?;
        distance::dist_phylip(&tree, &id_of, &mut writer)?;
        writer.flush()?;
        return Ok(());
    }

    // Same labelling as the Phylip branch, minus the whitespace rule: a
    // tab-separated table does not split on spaces, and `#<id>` synthesis plus
    // collision avoidance is not a CLI concern.
    let id_of = distance::label_id_map(&tree, &ids)?;

    let outfile = crate::libs::args::get_outfile(args);
    let mut writer = crate::libs::io::writer(outfile)?;

    match method.as_str() {
        "root" => distance::dist_root(&tree, &id_of, &mut writer)?,
        "parent" => distance::dist_parent(&tree, &id_of, &mut writer)?,
        "pairwise" => distance::dist_pairwise(&tree, &id_of, &mut writer)?,
        "lca" => distance::dist_lca(&tree, &id_of, &mut writer)?,
        _ => anyhow::bail!("unknown distance method: {}", method),
    }

    writer.flush()?;
    Ok(())
}

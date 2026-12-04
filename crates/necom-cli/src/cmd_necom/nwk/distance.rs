use clap::{ArgMatches, Command};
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
        .arg(
            crate::libs::args::mode_arg(
                "root",
                &["root", "parent", "pairwise", "lca", "phylip"],
                "Set the mode for calculating distances",
            )
            .short('m'),
        )
        .arg(crate::libs::args::internal_arg())
        .arg(crate::libs::args::leaf_arg())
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

    let mode = args
        .get_one::<String>("mode")
        .ok_or_else(|| anyhow::anyhow!("missing required argument: mode"))?;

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

    if mode == "phylip" {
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

    match mode.as_str() {
        "root" => distance::dist_root(&tree, &id_of, &mut writer)?,
        "parent" => distance::dist_parent(&tree, &id_of, &mut writer)?,
        "pairwise" => distance::dist_pairwise(&tree, &id_of, &mut writer)?,
        "lca" => distance::dist_lca(&tree, &id_of, &mut writer)?,
        _ => anyhow::bail!("unknown distance mode: {}", mode),
    }

    writer.flush()?;
    Ok(())
}

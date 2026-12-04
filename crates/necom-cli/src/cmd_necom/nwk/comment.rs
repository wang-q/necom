use clap::{Arg, ArgMatches, Command};
use necom::phylo::node::NodeId;
use std::io::Write;

/// Build the clap subcommand for comment.
pub fn make_subcommand() -> Command {
    Command::new("comment")
        .about("Adds comments to node(s) in a Newick file")
        .after_help(include_str!("../../../help/nwk/comment.md"))
        .arg(crate::libs::args::infile_arg_required())
        .arg(crate::libs::args::node_arg())
        .arg(crate::libs::args::lca_arg())
        .arg(
            Arg::new("string")
                .long("string")
                .short('s')
                .num_args(1)
                .help("Free-form string stored as a separate property"),
        )
        .arg(crate::libs::args::color_arg(None, "Color of names"))
        .arg(
            Arg::new("label")
                .long("label")
                .num_args(1)
                .help("Add this label to the south west of the node"),
        )
        .arg(
            Arg::new("comment_text")
                .long("comment-text")
                .num_args(1)
                .help("Comment text after names"),
        )
        .arg(
            Arg::new("dot")
                .long("dot")
                .num_args(0..=1)
                .default_missing_value("black")
                .help("Place a dot in the node; value as color"),
        )
        .arg(
            Arg::new("bar")
                .long("bar")
                .num_args(0..=1)
                .default_missing_value("black")
                .help("Place a bar in the middle of the parent edge; value as color"),
        )
        .arg(
            Arg::new("rec")
                .long("rec")
                .num_args(0..=1)
                .default_missing_value("LemonChiffon")
                .help(
                    "Place a rectangle in the background of the subtree; value as color",
                ),
        )
        .arg(
            Arg::new("tri")
                .long("tri")
                .num_args(0..=1)
                .default_missing_value("white")
                .help("Place a triangle at the end of the branch; value as color"),
        )
        .arg(
            Arg::new("remove")
                .long("remove")
                .short('R')
                .num_args(1)
                .help("Scan all nodes and remove parts of comments matching the regex"),
        )
        .arg(crate::libs::args::outfile_arg())
}

/// Execute the comment command.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    let opt_string = args.get_one::<String>("string");

    let opt_label = args.get_one::<String>("label");
    let opt_color = args.get_one::<String>("color");
    let opt_comment = args.get_one::<String>("comment_text");

    let opt_dot = args.get_one::<String>("dot");
    let opt_bar = args.get_one::<String>("bar");
    let opt_rec = args.get_one::<String>("rec");
    let opt_tri = args.get_one::<String>("tri");

    let infile = args
        .get_one::<String>("infile")
        .ok_or_else(|| anyhow::anyhow!("missing required argument: infile"))?;
    let mut trees = crate::libs::io::read_trees(infile)?;

    let has_selection = args.contains_id("node") || args.contains_id("lca");
    let has_remove = args.contains_id("remove");
    if !has_selection && !has_remove {
        log::warn!("no --node/--lca provided; leaving tree unchanged");
    }
    if has_remove && has_selection {
        log::warn!("--remove applies to all nodes; the node selection is ignored");
    }

    let mut output = String::new();

    for tree in &mut trees {
        let ids: Vec<NodeId> =
            super::common::match_nodes_and_lca(tree, args, "node", "lca")?
                .into_iter()
                .collect();

        let properties = [
            ("string", opt_string),
            ("label", opt_label),
            ("color", opt_color),
            ("comment", opt_comment),
            ("dot", opt_dot),
            ("bar", opt_bar),
            ("rec", opt_rec),
            ("tri", opt_tri),
        ];
        for id in &ids {
            for (key, value) in properties {
                if let Some(x) = value {
                    tree.set_node_property(*id, key, x)?;
                }
            }
        }

        // Remove parts of comments
        if args.contains_id("remove") {
            let pattern = args
                .get_one::<String>("remove")
                .ok_or_else(|| anyhow::anyhow!("missing required argument: remove"))?;
            necom::phylo::tree::ops::remove_properties_matching(tree, pattern)?;
        }

        let out_string = tree.to_newick();
        output.push_str(&out_string);
        output.push('\n');
    }

    let outfile = crate::libs::args::get_outfile(args);
    let mut writer = crate::libs::io::writer(outfile)?;
    writer.write_all(output.as_bytes())?;
    writer.flush()?;
    Ok(())
}

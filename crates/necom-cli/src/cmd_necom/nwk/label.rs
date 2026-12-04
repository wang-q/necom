use anyhow::Context;
use clap::{
    builder::PossibleValue, parser::ValueSource, Arg, ArgAction, ArgMatches, Command,
};
use necom::phylo::NodeId;
use std::collections::BTreeSet;
use std::io::Write;

/// Build the clap subcommand for label.
pub fn make_subcommand() -> Command {
    Command::new("label")
        .about("Extracts labels from a Newick file")
        .after_help(include_str!("../../../help/nwk/label.md"))
        .arg(crate::libs::args::infile_arg_required())
        .arg(crate::libs::args::no_internal_arg())
        .arg(crate::libs::args::no_leaf_arg())
        .arg(crate::libs::args::node_arg())
        .arg(crate::libs::args::name_list_arg())
        .arg(crate::libs::args::regex_arg())
        .arg(crate::libs::args::descendants_arg())
        .arg(
            Arg::new("root")
                .long("root")
                .action(ArgAction::SetTrue)
                .help("Only print the root label"),
        )
        .arg(
            Arg::new("tab")
                .long("tab")
                .short('t')
                .action(ArgAction::SetTrue)
                .help("Print labels on a single line, separated by tab stops"),
        )
        .arg(crate::libs::args::monophyly_arg(
            "Only print the labels when they form a clade",
        ))
        .arg(
            Arg::new("extra_column")
                .long("extra-column")
                .short('e')
                .visible_alias("column")
                .action(ArgAction::Append)
                .value_parser([
                    PossibleValue::new("dup"),
                    PossibleValue::new("taxid"),
                    PossibleValue::new("species"),
                    PossibleValue::new("full"),
                ])
                .help("Add extra columns to output"),
        )
        .arg(crate::libs::args::outfile_arg())
}

/// Execute the label command.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    let infile = args
        .get_one::<String>("infile")
        .ok_or_else(|| anyhow::anyhow!("missing required argument: infile"))?;
    crate::libs::io::ensure_single_stdin(&[
        Some(infile.as_str()),
        args.get_one::<String>("name_list").map(String::as_str),
    ])?;
    // `read_trees` rejects an empty input, so the batch loop below always
    // runs at least once; there is no "processed nothing" success path.
    let trees = crate::libs::io::read_trees(infile)?;
    let mut columns = vec![];
    if args.contains_id("extra_column") {
        for column in args
            .get_many::<String>("extra_column")
            .ok_or_else(|| anyhow::anyhow!("missing required argument: extra_column"))?
        {
            columns.push(column.to_string());
        }
    }

    let tab_sep = args.get_flag("tab");

    // `--root` prints one label and skips the rest of the per-tree work, so
    // every selector in the same invocation is dead. Say so instead of
    // silently producing a one-line output.
    if args.get_flag("root") {
        let mut ignored = Vec::new();
        for id in [
            "node",
            "name_list",
            "regex",
            "descendants",
            "no_internal",
            "no_leaf",
            "monophyly",
        ] {
            if args.value_source(id) == Some(ValueSource::CommandLine) {
                ignored.push(format!("--{}", id.replace('_', "-")));
            }
        }
        if !ignored.is_empty() {
            log::warn!(
                "--root prints only the root label; ignoring {}",
                ignored.join(", ")
            );
        }
    }

    let mut output = String::new();

    for tree in &trees {
        let mut collected_labels = Vec::new();

        // Handle --root option
        if args.get_flag("root") {
            let root_id = tree.root().context("tree has no root")?;
            let root = tree.node(root_id).context("root node not found")?;
            if let Some(name) = root.name() {
                if !name.is_empty() {
                    let out_string =
                        super::common::format_label_columns(root, name, &columns)?;
                    if tab_sep {
                        collected_labels.push(out_string);
                    } else {
                        output.push_str(&out_string);
                        output.push('\n');
                    }
                }
            }
            if tab_sep && !collected_labels.is_empty() {
                output.push_str(&collected_labels.join("\t"));
                output.push('\n');
            }
            continue;
        }

        let is_monophyly = args.get_flag("monophyly");

        // Operating
        // All IDs matching positions
        let ids_pos = super::common::match_positions(tree, args)?;

        // All IDs matching names
        let ids_name = super::common::match_names(tree, args, true)?;

        let ids: BTreeSet<NodeId> = ids_pos.intersection(&ids_name).cloned().collect();

        // Print nothing if the selected nodes do not form a clade.
        let ids_vec: Vec<NodeId> = ids.iter().cloned().collect();
        if is_monophyly && !tree.is_clade(&ids_vec) {
            log::warn!(
                "selected nodes do not form a clade (a clade requires at least two nodes); \
                 no labels written for this tree"
            );
            continue;
        }

        for id in ids.iter() {
            let node = tree.node(*id).context("node not found")?;
            if let Some(x) = node.name().map(str::to_string) {
                if !x.is_empty() {
                    let out_string =
                        super::common::format_label_columns(node, &x, &columns)?;

                    if tab_sep {
                        collected_labels.push(out_string);
                    } else {
                        output.push_str(&out_string);
                        output.push('\n');
                    }
                }
            }
        }

        if tab_sep && !collected_labels.is_empty() {
            output.push_str(&collected_labels.join("\t"));
            output.push('\n');
        }
    }

    let outfile = crate::libs::args::get_outfile(args);
    let mut writer = crate::libs::io::writer(outfile)?;
    writer.write_all(output.as_bytes())?;
    writer.flush()?;
    Ok(())
}

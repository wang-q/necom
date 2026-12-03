use clap::{value_parser, Arg, ArgAction, ArgMatches, Command};
use necom::phylo::tree::Tree;
use necom::phylo::{condense_by_taxonomy, read_taxonomy};
use std::collections::BTreeSet;
use std::io::Write;

use crate::libs::absolute_path;

/// Build the clap subcommand for condense.
pub fn make_subcommand() -> Command {
    Command::new("condense")
        .about("Condenses subtrees based on taxonomy")
        .after_help(include_str!("../../../help/pl/condense.md"))
        .arg(
            crate::libs::args::infile_arg_required_with_help(
                "Input Newick filename. [stdin] for standard input",
            ),
        )
        .arg(
            Arg::new("taxon")
                .long("taxon")
                .num_args(1)
                .required(true)
                .help("Path to taxonomy TSV file"),
        )
        .arg(
            Arg::new("rank")
                .long("rank")
                .num_args(1)
                .action(ArgAction::Append)
                .value_parser(value_parser!(usize))
                .help("Column index(es) to use for grouping (1-based, can be specified multiple times, default: 2)"),
        )
        .arg(
            Arg::new("map")
                .long("map")
                .action(ArgAction::SetTrue)
                .help("Write a map file `condensed.tsv`"),
        )
        .arg(crate::libs::args::outfile_arg())
}

/// Execute the condense command.
///
/// The grouping rules live in [`necom::phylo::condense_by_taxonomy`]; this
/// function only parses arguments, applies them to every input tree, and
/// serializes the result. Every tree is written back, so a multi-tree input
/// never loses a tree just because one of them could not be condensed.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    let outfile = crate::libs::args::get_outfile(args);
    let map_requested = args.get_flag("map");
    if map_requested && outfile != "stdout" {
        let map_path = absolute_path("condensed.tsv")?;
        let out_path = absolute_path(outfile)?;
        anyhow::ensure!(
            map_path != out_path,
            "--map writes condensed.tsv, which conflicts with the --outfile '{}'; \
             choose a different --outfile or drop --map",
            outfile
        );
    }
    let taxon_file = args.get_one::<String>("taxon").unwrap();

    let ranks: Vec<usize> = if args.contains_id("rank") {
        args.get_many::<usize>("rank").unwrap().copied().collect()
    } else {
        vec![2] // default to column 2
    };
    for rank_col in &ranks {
        anyhow::ensure!(*rank_col >= 1, "--rank must be >= 1, got {}", rank_col);
    }

    let infile = args.get_one::<String>("infile").unwrap();
    let mut trees = Tree::from_reader(crate::libs::io::reader(infile)?)?;
    if trees.is_empty() {
        return Ok(());
    }

    // The taxonomy table is scoped to the leaves of the first tree, matching
    // the pre-refactor behaviour. Leaves that only appear in later trees are
    // left untouched rather than silently treated as unclassified.
    let leaf_names: BTreeSet<String> = trees
        .first()
        .map(|tree| {
            tree.leaf_names()
                .into_iter()
                .flatten()
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    let table =
        read_taxonomy(crate::libs::io::reader(taxon_file)?, &ranks, &leaf_names)?;

    let mut output = String::new();
    let mut map_rows: Vec<(String, String)> = Vec::new();
    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();

    for tree in &mut trees {
        for group in condense_by_taxonomy(tree, &table)? {
            // `--map` is a (leaf, label) list, not a function: a leaf absorbed
            // by an earlier rank and again by a later one appears once per
            // group. Identical pairs from repeated trees are written once.
            for member in &group.members {
                let row = (member.clone(), group.label.clone());
                if seen.insert(row.clone()) {
                    map_rows.push(row);
                }
            }
        }
        output.push_str(&tree.to_newick());
        output.push('\n');
    }

    let mut writer = crate::libs::io::writer(outfile)?;
    writer.write_all(output.as_bytes())?;
    writer.flush()?;

    if map_requested {
        let mut map = String::new();
        for (member, label) in &map_rows {
            map.push_str(member);
            map.push('\t');
            map.push_str(label);
            map.push('\n');
        }
        std::fs::write("condensed.tsv", map)
            .map_err(|err| anyhow::anyhow!("cannot write condensed.tsv: {err}"))?;
    }

    Ok(())
}

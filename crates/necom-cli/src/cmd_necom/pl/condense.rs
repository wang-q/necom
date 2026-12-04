use clap::{value_parser, Arg, ArgAction, ArgMatches, Command};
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
                .help("Write a map file `condensed.tsv` (or `--map-out`)"),
        )
        // No `default_value` here: clap materializes defaults into the matches,
        // which would make `contains_id("map_out")` always true and `--map`
        // alone would look like the user named a path. The legacy default —
        // the current working directory — is applied in `execute`.
        .arg(
            Arg::new("map_out")
                .long("map-out")
                .num_args(1)
                .help("Write the map file to this path (implies --map)"),
        )
        .arg(crate::libs::args::outfile_arg())
}

/// Execute the condense command.
///
/// The grouping rules live in [`necom::phylo::condense_by_taxonomy`] and the
/// map table in [`necom::phylo::format_map_rows`]; this function only parses
/// arguments, applies them to every input tree, and serializes the result.
/// Every tree is written back, so a multi-tree input never loses a tree just
/// because one of them could not be condensed.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    let outfile = crate::libs::args::get_outfile(args);
    // `--map-out` implies `--map`: asking where to write the map is asking for
    // the map.
    let write_map = args.get_flag("map") || args.contains_id("map_out");
    let map_out = args
        .get_one::<String>("map_out")
        .map(String::as_str)
        .unwrap_or("condensed.tsv");
    // `stdout` is a sentinel on both sides, not a path: when either output goes
    // to the stream the two are appended in order, which every other command
    // with a second output already does. Only two real paths can clobber.
    if write_map
        && !crate::libs::io::is_stdout_arg(outfile)
        && !crate::libs::io::is_stdout_arg(map_out)
    {
        anyhow::ensure!(
            absolute_path(map_out)? != absolute_path(outfile)?,
            "--map writes '{}', which conflicts with the --outfile '{}'; \
             choose a different --outfile, a different --map-out, or drop --map",
            map_out,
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
    crate::libs::io::ensure_single_stdin(&[
        Some(infile.as_str()),
        Some(taxon_file.as_str()),
    ])?;
    // Strict: an empty input is an error. It used to be accepted here by a
    // shortcut that could never run, because `from_reader` already rejects an
    // empty stream with `no trees found: the input is empty`.
    let mut trees = crate::libs::io::read_trees(infile)?;

    // The taxonomy table is scoped to the leaves of the first tree, matching
    // the pre-refactor behaviour. That is an input range, not table assembly:
    // leaves that only appear in later trees are left untouched rather than
    // silently treated as unclassified.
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
    // Groups from every tree in one vector: `format_map_rows` deduplicates
    // across the whole run, so two identical trees contribute one pair each,
    // not two.
    let mut groups = Vec::new();
    for tree in &mut trees {
        groups.extend(condense_by_taxonomy(tree, &table)?);
        output.push_str(&tree.to_newick());
        output.push('\n');
    }

    let mut writer = crate::libs::io::writer(outfile)?;
    writer.write_all(output.as_bytes())?;
    writer.flush()?;

    if write_map {
        let mut map_writer = crate::libs::io::writer(map_out)?;
        map_writer.write_all(necom::phylo::format_map_rows(&groups).as_bytes())?;
        map_writer.flush()?;
    }

    Ok(())
}

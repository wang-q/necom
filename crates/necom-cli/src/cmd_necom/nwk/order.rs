use anyhow::Context;
use clap::{
    builder, parser::ValueSource, Arg, ArgAction, ArgGroup, ArgMatches, Command, Id,
};
use necom::phylo::tree::{algo, SortOrder};
use std::collections::HashSet;
use std::io::Write;

/// Build the clap subcommand for order.
pub fn make_subcommand() -> Command {
    Command::new("order")
        .about("Orders nodes in a Newick file")
        .after_help(include_str!("../../../help/nwk/order.md"))
        .arg(crate::libs::args::infile_arg_required())
        .arg(
            Arg::new("num_descendants")
                .long("num-descendants")
                .visible_alias("nd")
                .action(ArgAction::SetTrue)
                .help("By number of descendants"),
        )
        .arg(
            Arg::new("num_descendants_rev")
                .long("num-descendants-rev")
                .visible_alias("ndr")
                .action(ArgAction::SetTrue)
                .help("By number of descendants, in reverse order"),
        )
        .group(
            ArgGroup::new("number-of-descendants")
                .args(["num_descendants", "num_descendants_rev"]),
        )
        .arg(
            Arg::new("alphanumeric")
                .long("alphanumeric")
                .visible_alias("an")
                .action(ArgAction::SetTrue)
                .help("By alphanumeric order of labels"),
        )
        .arg(
            Arg::new("alphanumeric_rev")
                .long("alphanumeric-rev")
                .visible_alias("anr")
                .action(ArgAction::SetTrue)
                .help("By alphanumeric order of labels, in reverse order"),
        )
        .group(
            ArgGroup::new("alphanumeric-order")
                .args(["alphanumeric", "alphanumeric_rev"]),
        )
        .arg(
            Arg::new("deladderize")
                .long("deladderize")
                .visible_alias("dl")
                .action(ArgAction::SetTrue)
                .help("De-ladderize (alternate) the tree"),
        )
        .arg(
            Arg::new("olo")
                .long("olo")
                .num_args(1)
                .conflicts_with("number-of-descendants")
                .conflicts_with("alphanumeric-order")
                .conflicts_with("name_list")
                .conflicts_with("deladderize")
                .help("Optimal leaf ordering using a distance matrix"),
        )
        .arg(
            Arg::new("olo_format")
                .long("olo-format")
                .default_value("phylip")
                .value_parser([
                    builder::PossibleValue::new("phylip"),
                    builder::PossibleValue::new("pair"),
                ])
                .help("Format of the --olo distance matrix"),
        )
        .arg(crate::libs::args::same_arg("0.0"))
        .arg(crate::libs::args::missing_arg("1.0"))
        .arg(crate::libs::args::name_list_arg())
        .arg(crate::libs::args::outfile_arg())
}

/// Execute the order command.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    let opt_nd = match args.get_one::<Id>("number-of-descendants") {
        None => "",
        Some(x) => x.as_str(),
    };
    let opt_an = match args.get_one::<Id>("alphanumeric-order") {
        None => "",
        Some(x) => x.as_str(),
    };

    let infile = args
        .get_one::<String>("infile")
        .ok_or_else(|| anyhow::anyhow!("missing required argument: infile"))?;
    crate::libs::io::ensure_single_stdin(&[
        Some(infile.as_str()),
        args.get_one::<String>("name_list").map(String::as_str),
        args.get_one::<String>("olo").map(String::as_str),
    ])?;
    let mut trees = crate::libs::io::read_trees(infile)?;

    let mut names = vec![];
    if args.contains_id("name_list") {
        let list_file = args
            .get_one::<String>("name_list")
            .ok_or_else(|| anyhow::anyhow!("missing required argument: name_list"))?;
        names = crate::libs::io::read_names::<Vec<String>>(list_file)?;
    }

    let is_deladderize = args.get_flag("deladderize");
    let olo_file = args.get_one::<String>("olo");
    let olo_format = args
        .get_one::<String>("olo_format")
        .map(String::as_str)
        .unwrap_or("phylip");

    // These three only feed the `--olo` branch, and `--same` / `--missing` only
    // its `pair` reader; elsewhere they are accepted and do nothing. All have
    // defaults, so ask clap who supplied the value.
    match olo_file {
        None => {
            for id in ["same", "missing", "olo_format"] {
                if args.value_source(id) == Some(ValueSource::CommandLine) {
                    log::warn!(
                        "--{} only applies to --olo; ignoring it",
                        id.replace('_', "-")
                    );
                }
            }
        }
        Some(_) if olo_format != "pair" => {
            for id in ["same", "missing"] {
                if args.value_source(id) == Some(ValueSource::CommandLine) {
                    log::warn!(
                        "--{} only applies to --olo with --olo-format pair; ignoring it",
                        id
                    );
                }
            }
        }
        Some(_) => {}
    }

    // The sort passes run in a fixed order (name list, alphanumeric,
    // num-descendants, deladderize), so a later pass silently replaces what an
    // earlier one produced. Name the flag the user actually typed: `--anr` is a
    // different flag from `--an`, and so on for `--ndr`.
    let nd_flag =
        (!opt_nd.is_empty()).then(|| format!("--{}", opt_nd.replace('_', "-")));
    let an_flag =
        (!opt_an.is_empty()).then(|| format!("--{}", opt_an.replace('_', "-")));
    if let (Some(nd), Some(an)) = (&nd_flag, &an_flag) {
        log::warn!("{an} is overridden by {nd}");
    }
    if !names.is_empty() {
        if let Some(nd) = &nd_flag {
            log::warn!("{nd} overrides the order given by --name-list");
        } else if let Some(an) = &an_flag {
            log::warn!("{an} overrides the order given by --name-list");
        }
    }
    if is_deladderize {
        let overridden =
            nd_flag
                .as_deref()
                .or(an_flag.as_deref())
                .or(if names.is_empty() {
                    None
                } else {
                    Some("--name-list")
                });
        if let Some(flag) = overridden {
            log::warn!(
                "--deladderize reorders the tree after {flag}; that order is not preserved"
            );
        }
    }

    // Default behavior: if no specific sort order is requested, use alphanumeric
    let default_an = names.is_empty()
        && opt_an.is_empty()
        && opt_nd.is_empty()
        && !is_deladderize
        && olo_file.is_none();

    let olo_matrix = if let Some(path) = olo_file {
        if olo_format == "pair" {
            let same = *args
                .get_one::<f32>("same")
                .context("missing required argument: same")?;
            let missing = *args
                .get_one::<f32>("missing")
                .context("missing required argument: missing")?;
            Some(necom::pairmat::NamedMatrix::from_pair_scores_reader(
                crate::libs::io::reader(path)?,
                same,
                missing,
            )?)
        } else {
            Some(necom::pairmat::NamedMatrix::from_relaxed_phylip_reader(
                crate::libs::io::reader(path)?,
            )?)
        }
    } else {
        None
    };

    let mut output = String::new();

    for tree in &mut trees {
        if let Some(ref matrix) = olo_matrix {
            algo::optimal_leaf_order(tree, matrix)?;
        } else {
            if !names.is_empty() {
                let leaf_name_vec = tree.leaf_names();
                let leaf_names: HashSet<&str> =
                    leaf_name_vec.iter().filter_map(|n| *n).collect();
                let missing: Vec<&str> = names
                    .iter()
                    .map(|s| s.as_str())
                    .filter(|n| !leaf_names.contains(n))
                    .collect();
                if !missing.is_empty() {
                    anyhow::bail!(
                        "name-list entries not found in tree: {}",
                        missing.join(", ")
                    );
                }
                algo::sort_by_list(tree, &names);
            }
            if default_an || !opt_an.is_empty() {
                algo::sort_by_name(
                    tree,
                    if opt_an == "alphanumeric_rev" {
                        SortOrder::Descending
                    } else {
                        SortOrder::Ascending
                    },
                );
            }
            if !opt_nd.is_empty() {
                algo::ladderize(
                    tree,
                    if opt_nd == "num_descendants_rev" {
                        SortOrder::Descending
                    } else {
                        SortOrder::Ascending
                    },
                );
            }
            if is_deladderize {
                algo::deladderize(tree);
            }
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

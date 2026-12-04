use anyhow::Result;
use clap::{parser::ValueSource, ArgGroup, ArgMatches, Command};
use necom::cut;

use crate::cmd_necom::cut::{
    load_tree, resolve_method, write_clusters, DispatchBuilder, OutputOptions,
    METHOD_FLAGS,
};
use crate::libs::args;

/// Build the `cut simple` subcommand.
pub fn make_subcommand() -> Command {
    let mut cmd = Command::new("simple")
        .about("Cuts a tree using a static threshold method")
        .after_help(include_str!("../../../help/cut/simple.md"))
        .arg(args::infile_arg_required_with_help("Input Newick file"))
        .arg(args::k_arg());

    for method in METHOD_FLAGS {
        cmd = cmd.arg(args::cut_threshold_arg(
            method.key,
            method.flag,
            method.alias,
            method.help,
        ));
    }

    cmd = cmd
        .arg(args::deep_arg())
        .arg(args::output_format_arg())
        .arg(args::rep_arg())
        .arg(args::outfile_arg())
        .arg(args::support_arg());

    cmd = cmd.group(
        ArgGroup::new("method")
            .args(["k"])
            .args(METHOD_FLAGS.iter().map(|m| m.key))
            .required(true),
    );
    cmd
}

/// Execute the `cut simple` subcommand.
pub fn execute(args: &ArgMatches) -> Result<()> {
    let tree = load_tree(args)?;

    let (name, val) = detect_method_and_threshold(args)?;
    // `--deep` has a default value, so `contains_id` is always true; only an
    // explicit flag is worth reporting.
    if name != "inconsistent"
        && args.value_source("deep") == Some(ValueSource::CommandLine)
    {
        log::warn!(
            "--deep only applies to --inconsistent; ignoring it for --{}",
            name.replace('_', "-")
        );
    }
    // `cut_k` silently degrades to one cluster per leaf when k exceeds the leaf
    // count; warn here (not in the library) so `cut scan-simple` does not spam
    // one warning per scanned value.
    if name == "k" {
        let n_leaves = tree.leaves().len();
        if val as usize > n_leaves {
            log::warn!(
                "k ({}) exceeds the number of leaves ({}); output will contain one cluster per leaf",
                val as usize,
                n_leaves
            );
        }
    }
    let deep = *args.get_one::<usize>("deep").unwrap();

    let method = resolve_method(name, val, deep)?;
    let spec = DispatchBuilder::standard(method).build()?;
    let partition = cut::dispatch_cut(&tree, spec)?;

    let opts = OutputOptions::from_args(args)?;
    let clusters = cut::partition_to_clusters(&partition, &tree, opts.rep_mode);
    write_clusters(&clusters, &opts)?;

    Ok(())
}

/// Detect which static cut method was requested and return its normalized name
/// and threshold value.
fn detect_method_and_threshold(args: &ArgMatches) -> Result<(&'static str, f64)> {
    if let Some(&k) = args.get_one::<usize>("k") {
        return Ok(("k", k as f64));
    }

    for method in METHOD_FLAGS {
        if let Some(&val) = args.get_one::<f64>(method.key) {
            return Ok((method.key, val));
        }
    }

    anyhow::bail!("no cut method specified")
}

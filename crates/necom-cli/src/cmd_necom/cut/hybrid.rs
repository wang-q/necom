use anyhow::Result;
use clap::{ArgMatches, Command};
use necom::cut;

use crate::cmd_necom::cut::{load_tree, write_clusters, DispatchBuilder, OutputOptions};
use crate::libs::args;

/// Build the `cut hybrid` subcommand.
pub fn make_subcommand() -> Command {
    Command::new("hybrid")
        .about("Cuts a tree using dynamic hybrid cut")
        .after_help(include_str!("../../../help/cut/hybrid.md"))
        .arg(args::infile_arg_required_with_help("Input Newick file"))
        .arg(args::matrix_arg().required(true).help(
            "Distance matrix: PHYLIP (default) or pairwise TSV with --input-format pair",
        ))
        .arg(args::matrix_input_format_arg())
        .arg(args::same_arg("0.0"))
        .arg(args::missing_arg("1.0"))
        .arg(args::min_size_arg().required(true))
        .arg(args::max_pam_dist_arg())
        .arg(args::no_pam_dendro_arg())
        .arg(args::deep_split_arg())
        .arg(args::max_tree_height_arg())
        .arg(args::output_format_arg())
        .arg(args::rep_arg())
        .arg(args::outfile_arg())
        .arg(args::support_arg())
}

/// Execute the `cut hybrid` subcommand.
pub fn execute(args: &ArgMatches) -> Result<()> {
    let infile = args
        .get_one::<String>("infile")
        .ok_or_else(|| anyhow::anyhow!("missing required argument: infile"))?;
    let matrix_file = args.get_one::<String>("matrix").unwrap();
    crate::libs::io::ensure_single_stdin(&[
        Some(infile.as_str()),
        Some(matrix_file.as_str()),
    ])?;

    let tree = load_tree(args)?;

    let min_size = *args.get_one::<usize>("min_size").unwrap();

    let matrix = crate::libs::matrix::read_named_matrix(args, matrix_file)?;

    let max_pam_dist = args.get_one::<f64>("max_pam_dist").copied();
    let no_pam_dendro = args.get_flag("no_pam_dendro");
    let deep_split = args.get_flag("deep_split");
    let max_tree_height = args.get_one::<f64>("max_tree_height").copied();

    let spec = DispatchBuilder::hybrid(min_size, matrix)
        .max_pam_dist(max_pam_dist)
        .no_pam_dendro(no_pam_dendro)
        .deep_split(deep_split)
        .max_tree_height(max_tree_height)
        .build()?;
    let partition = cut::dispatch_cut(&tree, spec)?;

    let opts = OutputOptions::from_args(args)?;
    let clusters = cut::partition_to_clusters(&partition, &tree, opts.rep_mode);
    write_clusters(&clusters, &opts)?;

    Ok(())
}

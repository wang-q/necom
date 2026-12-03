use clap::{ArgMatches, Command};
use std::io::Write;

/// Build the clap subcommand for mcl.
pub fn make_subcommand() -> Command {
    Command::new("mcl")
        .about("Clusters entries via Markov Clustering (MCL)")
        .after_help(include_str!("../../../help/clust/mcl.md"))
        .arg(crate::libs::args::infile_arg_required_with_help(
            "Input file containing pairwise similarities (edge weights) in .tsv format. [stdin] for standard input",
        ))
        .arg(crate::libs::args::output_format_arg())
        .arg(crate::libs::args::flat_rep_arg())
        .arg(crate::libs::args::same_arg("1.0"))
        .arg(crate::libs::args::missing_arg("0.0"))
        .arg(crate::libs::args::mcl_inflation_arg())
        .arg(crate::libs::args::mcl_prune_arg())
        .arg(crate::libs::args::max_iter_arg())
        .arg(crate::libs::args::outfile_arg())
}
/// Execute the mcl command.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    // 1. Args
    let infile = args
        .get_one::<String>("infile")
        .ok_or_else(|| anyhow::anyhow!("missing required argument: infile"))?;
    // Remaining arguments have clap default values, so unwrap is safe.
    let opt_format = crate::libs::args::cluster_format(args)?;
    let opt_rep = args.get_one::<String>("flat_rep").unwrap().as_str();
    let opt_same = *args.get_one::<f32>("same").unwrap();
    let opt_missing = *args.get_one::<f32>("missing").unwrap();
    let inflation = *args.get_one::<f64>("inflation").unwrap();
    let prune = *args.get_one::<f64>("prune").unwrap();
    let max_iter = *args.get_one::<usize>("max_iter").unwrap();
    if max_iter == 0 {
        anyhow::bail!("--max-iter must be greater than 0");
    }
    if !opt_same.is_finite() {
        anyhow::bail!("--same must be a finite number, got {}", opt_same);
    }
    if !opt_missing.is_finite() {
        anyhow::bail!("--missing must be a finite number, got {}", opt_missing);
    }
    let outfile = crate::libs::args::get_outfile(args);

    // 2. Load Matrix (before opening writer so input failures do not
    //    truncate the output file).
    let matrix = necom::pairmat::NamedMatrix::from_pair_scores_reader(
        crate::libs::io::reader(infile)?,
        opt_same,
        opt_missing,
    )?;
    let names: Vec<String> = matrix.names().iter().map(|s| s.to_string()).collect();

    // 3. Clustering
    // Mcl::new validates inflation > 1.0 (returns Err otherwise).
    let mut mcl = necom::clust::Mcl::new(inflation)?;
    mcl.set_prune_limit(prune)?;
    mcl.set_max_iter(max_iter)?;
    let outcome = mcl.perform_clustering(&matrix);
    let mut clusters = outcome.clusters;

    // A truncated run still prints its last iterate; say so instead of letting
    // the output pass for a converged result.
    if !outcome.converged {
        eprintln!(
            "warning: mcl did not converge within {} iterations; clusters are the last \
             iterate, raise --max-iter for a stable partition",
            outcome.iterations
        );
    }

    // 4. Output
    let out = necom::clust::format_flat_clusters_with_rep(
        &mut clusters,
        &names,
        &matrix,
        opt_rep,
        true,
        opt_format,
    );

    let mut writer = crate::libs::io::writer(outfile)?;
    writer.write_all(out.as_bytes())?;

    writer.flush()?;
    Ok(())
}

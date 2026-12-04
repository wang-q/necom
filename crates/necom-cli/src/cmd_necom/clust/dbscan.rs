use clap::parser::ValueSource;
use clap::{ArgMatches, Command};
use std::io::Write;

/// Build the clap subcommand for dbscan.
pub fn make_subcommand() -> Command {
    Command::new("dbscan")
        .about("Clusters entries via DBSCAN")
        .after_help(include_str!("../../../help/clust/dbscan.md"))
        .arg(crate::libs::args::infile_arg_required_with_help(
            "Input file containing pairwise distances in .tsv format. [stdin] for standard input",
        ))
        .arg(crate::libs::args::output_format_arg())
        .arg(crate::libs::args::flat_rep_arg())
        .arg(crate::libs::args::same_arg("0.0"))
        .arg(crate::libs::args::missing_arg("1.0"))
        .arg(crate::libs::args::eps_arg())
        .arg(crate::libs::args::min_points_arg())
        .arg(crate::libs::args::min_pct_arg())
        .arg(crate::libs::args::outfile_arg())
}

/// Resolve the effective `min_points` value from `--min-points` and `--min-pct`.
///
/// The two options are mutually exclusive. If `--min-pct` is provided, it is
/// converted to an absolute count via `ceil(pct * n_samples)`.
pub fn resolve_min_points(args: &ArgMatches, n_samples: usize) -> anyhow::Result<usize> {
    let min_points_user =
        args.value_source("min_points") == Some(ValueSource::CommandLine);
    let min_pct_user = args.value_source("min_pct") == Some(ValueSource::CommandLine);

    if min_points_user && min_pct_user {
        anyhow::bail!("--min-points and --min-pct are mutually exclusive");
    }

    if let Some(&pct) = args.get_one::<f64>("min_pct") {
        if !pct.is_finite() || pct <= 0.0 || pct > 1.0 {
            anyhow::bail!("--min-pct must be in (0, 1], got {}", pct);
        }
        let computed = (pct * n_samples as f64).ceil() as usize;
        if computed < 1 {
            anyhow::bail!("--min-pct {} is too small for {} samples", pct, n_samples);
        }
        return Ok(computed);
    }

    // A bare `--min-points 0` is `Dbscan::new`'s to reject: the count reaches
    // it unchanged, so a second bound here would only duplicate the message.
    Ok(*args.get_one::<usize>("min_points").unwrap())
}

/// Execute the dbscan command.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    // 1. Args
    let infile = args
        .get_one::<String>("infile")
        .ok_or_else(|| anyhow::anyhow!("missing required argument: infile"))?;

    // Remaining arguments have clap default values, so unwrap is safe.
    let opt_format = crate::libs::args::cluster_format(args)?;
    let opt_rep = args
        .get_one::<String>("flat_rep")
        .unwrap()
        .parse::<necom::clust::FlatRepMode>()?;
    let opt_same = *args.get_one::<f32>("same").unwrap();
    let opt_missing = *args.get_one::<f32>("missing").unwrap();
    let opt_eps = *args.get_one::<f32>("eps").unwrap();

    // Not a duplicate of `Dbscan::new`: its bound is `T: PartialOrd`, which can
    // compare against zero but cannot express "finite", so `--eps inf` passes
    // there and would then match everything. This check is the stricter one,
    // and it is the CLI's because the library's signature cannot carry it.
    if !opt_eps.is_finite() || opt_eps <= 0.0 {
        anyhow::bail!("--eps must be a positive finite number, got {}", opt_eps);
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
    let opt_min_points = resolve_min_points(args, names.len())?;

    // 3. Clustering
    let mut dbscan = necom::clust::Dbscan::new(opt_eps, opt_min_points)?;
    dbscan.perform_clustering(&matrix);
    let mut clusters = dbscan.results_cluster();

    // 4. Output
    let out = necom::clust::format_flat_clusters_with_rep(
        &mut clusters,
        &names,
        &matrix,
        opt_rep,
        false,
        opt_format,
    );

    let mut writer = crate::libs::io::writer(outfile)?;
    writer.write_all(out.as_bytes())?;

    writer.flush()?;
    Ok(())
}

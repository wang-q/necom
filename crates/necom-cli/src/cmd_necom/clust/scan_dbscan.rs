use anyhow::Context;
use clap::{builder, Arg, ArgMatches, Command};
use std::io::Write;

use crate::cmd_necom::clust::dbscan::resolve_min_points;
use necom::libs::clust::scan_dbscan::{
    best_eps, cluster_at, eps_values, scan, EpsCriterion,
};

/// Build the `clust scan-dbscan` subcommand.
pub fn make_subcommand() -> Command {
    Command::new("scan-dbscan")
        .about("Scans DBSCAN epsilon and reports internal metrics")
        .after_help(include_str!("../../../../../docs/help/clust/scan-dbscan.md"))
        .arg(crate::cmd_necom::args::infile_arg_required_with_help(
            "Input file containing pairwise distances in .tsv format. [stdin] for standard input",
        ))
        .arg(crate::cmd_necom::args::format_arg())
        .arg(crate::cmd_necom::args::flat_rep_arg())
        .arg(crate::cmd_necom::args::same_arg("0.0"))
        .arg(crate::cmd_necom::args::missing_arg("1.0"))
        .arg(crate::cmd_necom::args::min_points_arg())
        .arg(crate::cmd_necom::args::min_pct_arg())
        .arg(crate::cmd_necom::args::outfile_arg())
        .arg(
            Arg::new("scan")
                .long("scan")
                .num_args(1)
                .required(true)
                .help("Scan range for eps (format: start,end,step)"),
        )
        .arg(
            Arg::new("opt_eps")
                .long("opt-eps")
                .num_args(1)
                .value_parser([
                    builder::PossibleValue::new("silhouette"),
                    builder::PossibleValue::new("max-clusters"),
                    builder::PossibleValue::new("min-noise"),
                ])
                .help("Select the best eps and output that partition instead of the summary"),
        )
}

/// Execute the `clust scan-dbscan` command.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    // 1. Args
    let infile = args
        .get_one::<String>("infile")
        .ok_or_else(|| anyhow::anyhow!("missing required argument: infile"))?;

    let opt_format = args.get_one::<String>("clust_format").unwrap();
    let opt_rep = args.get_one::<String>("flat_rep").unwrap().as_str();
    let opt_same = *args.get_one::<f32>("same").unwrap();
    let opt_missing = *args.get_one::<f32>("missing").unwrap();
    let opt_eps = args.get_one::<String>("opt_eps").map(|s| s.as_str());

    if !opt_same.is_finite() {
        anyhow::bail!("--same must be a finite number, got {}", opt_same);
    }
    if !opt_missing.is_finite() {
        anyhow::bail!("--missing must be a finite number, got {}", opt_missing);
    }

    let scan_range = args.get_one::<String>("scan").unwrap();
    let (start, end, step) =
        necom::libs::cut::scan::parse_scan_range_named(scan_range, "--scan")?;
    if start <= 0.0 {
        anyhow::bail!("--scan start must be a positive number, got {}", start);
    }

    let outfile = crate::cmd_necom::args::get_outfile(args);

    // 2. Load matrix and resolve min_points
    let matrix = necom::libs::pairmat::NamedMatrix::from_pair_scores(
        infile,
        opt_same,
        opt_missing,
    )?;
    let names: Vec<String> = matrix.get_names().into_iter().cloned().collect();
    let opt_min_points = resolve_min_points(args, names.len())?;

    // 3. Scan
    let values = eps_values(start, end, step)?;
    let rows = scan(&matrix, &values, opt_min_points)?;

    let mut writer = necom::writer(outfile)
        .with_context(|| format!("Failed to open writer for {}", outfile))?;

    // 4. Output
    if let Some(criterion) = opt_eps {
        let criterion = EpsCriterion::parse(criterion)?;
        let eps = best_eps(&rows, criterion)
            .ok_or_else(|| anyhow::anyhow!("no epsilon value was scanned"))?;

        let mut clusters = cluster_at(&matrix, eps, opt_min_points)?;
        let out = necom::libs::clust::format::format_flat_clusters_with_rep(
            &mut clusters,
            &names,
            &matrix,
            opt_rep,
            false,
            opt_format,
        )?;

        writer.write_all(out.as_bytes())?;
    } else {
        writer.write_all(b"Epsilon\tClusters\tNoise\tSilhouette\tDBIndex\n")?;
        for row in &rows {
            writer.write_all(
                format!(
                    "{}\t{}\t{}\t{}\t{}\n",
                    format_eps(row.eps),
                    row.clusters,
                    row.noise,
                    format_metric(row.silhouette),
                    format_metric(row.db_index)
                )
                .as_bytes(),
            )?;
        }
    }

    writer.flush()?;
    Ok(())
}

/// Format a metric value, emitting `NA` for non-finite values.
fn format_metric(value: f64) -> String {
    if value.is_finite() {
        format!("{}", value)
    } else {
        "NA".to_string()
    }
}

/// Format an eps value for output using the shortest round-trip form, so that
/// f32 drift does not leak into the table and tiny positive values never print
/// as `0`.
fn format_eps(value: f32) -> String {
    format!("{}", value)
}

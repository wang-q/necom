use anyhow::Context;
use clap::{Arg, ArgAction, ArgMatches, Command};
use std::fmt::Write;
use std::sync::{Arc, Mutex};

use necom::libs::linalg;

/// Build the clap subcommand for from-vector.
pub fn make_subcommand() -> Command {
    Command::new("from-vector")
        .about("Calculates similarity/distance between vectors")
        .after_help(include_str!("../../../../../docs/help/mat/from-vector.md"))
        .arg(crate::cmd_necom::args::pair_infiles_arg())
        .arg(crate::cmd_necom::args::mode_arg(
            "euclid",
            &["euclid", "cosine", "jaccard"],
            "Mode of calculation",
        ))
        .arg(
            Arg::new("binary")
                .long("binary")
                .action(ArgAction::SetTrue)
                .help("Treat values in list as binary (0 or 1)"),
        )
        .arg(crate::cmd_necom::args::sim_arg())
        .arg(
            Arg::new("dis")
                .long("dis")
                .action(ArgAction::SetTrue)
                .help("Convert to dissimilarity"),
        )
        .arg(crate::cmd_necom::args::parallel_arg())
        .arg(crate::cmd_necom::args::outfile_arg())
}

/// Execute the from-vector command.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    let opt_mode = args
        .get_one::<String>("mode")
        .context("missing required argument: mode")?;

    let is_bin = args.get_flag("binary");
    let is_sim = args.get_flag("sim");
    let is_dis = args.get_flag("dis");

    let opt_parallel = *args
        .get_one::<usize>("parallel")
        .context("missing required argument: parallel")?;
    if opt_parallel == 0 {
        anyhow::bail!("--parallel must be >= 1");
    }

    let infiles = crate::cmd_necom::args::collect_infiles(args);
    let outfile = crate::cmd_necom::args::get_outfile(args);

    // Load feature vectors before spawning the writer thread + rayon pool so
    // input-loading failures do not truncate an existing outfile.
    let (entries1, entries2) =
        necom::libs::par::load_two_sets(&infiles, false, |paths| {
            // is_list=false guarantees paths has exactly one element
            necom::libs::feature::load_feature_vectors(&paths[0], is_bin)
        })?;

    // Validate vector lengths before opening the writer so length-mismatch
    // failures do not truncate an existing outfile. All vectors across both
    // sets must share the same dimensionality for `vector_score` to succeed.
    necom::libs::feature::validate_uniform_length(&entries1, &entries2)?;

    let (sender, writer_thread, pool) =
        necom::libs::par::spawn_writer_and_pool(outfile, opt_parallel)?;

    let errors: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let errors_clone = errors.clone();

    necom::libs::par::par_run_pairs(
        &entries1,
        &entries2,
        &sender,
        &pool,
        |e1, e2, buf| match linalg::vector_score(
            e1.list(),
            e2.list(),
            opt_mode,
            is_sim,
            is_dis,
        ) {
            Ok(score) => {
                let _ = writeln!(buf, "{}\t{}\t{:.6}", e1.name(), e2.name(), score);
            }
            Err(e) => {
                let msg = format!("{} vs {}: {}", e1.name(), e2.name(), e);
                let mut guard = errors_clone
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                guard.push(msg);
            }
        },
    );

    // Drop the sender to signal the writer thread to exit.
    drop(sender);
    // Wait for the writer thread and propagate any I/O error it encountered.
    writer_thread
        .join()
        .map_err(|_| anyhow::anyhow!("writer thread panicked"))??;

    let errors = errors
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if !errors.is_empty() {
        for e in errors.iter() {
            log::error!("{}", e);
        }
        anyhow::bail!(
            "vector scoring failed for {} pair(s); see log for details. First error: {}",
            errors.len(),
            errors[0]
        );
    }

    Ok(())
}

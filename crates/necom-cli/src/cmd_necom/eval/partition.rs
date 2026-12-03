use anyhow::Context;
use clap::{Arg, ArgMatches, Command};
use necom::eval::{
    load_batch_partitions_from_reader, load_partition_from_reader, remove_singletons,
    run_batch, run_single, Coordinates, EvalTarget, LabelMap, PartitionFormat,
    TreeDistance,
};
use necom::pairmat::NamedMatrix;
use necom::phylo::tree::Tree;
use std::collections::HashSet;
use std::io::Write;

/// Verify that every item in `partition` has a coordinate vector.
///
/// Prevents silent dropping of samples in coordinate-based metrics; if any
/// partition item is missing from the coordinate file, the command bails with
/// a clear message instead of producing misleading scores.
fn ensure_coords_cover_partition(
    partition: &LabelMap,
    coords: &Coordinates,
) -> anyhow::Result<()> {
    let missing: Vec<&str> = partition
        .keys()
        .filter(|k| !coords.contains(k))
        .map(|k| k.as_str())
        .collect();
    if !missing.is_empty() {
        anyhow::bail!(
            "{} sample(s) from the partition are missing in --coords (showing up to 5): {:?}",
            missing.len(),
            missing.iter().take(5).copied().collect::<Vec<_>>()
        );
    }
    Ok(())
}

/// Verify that every item in `partition` is present in `names`.
///
/// A partition sample missing from the distance source (matrix or tree) leaves
/// every distance metric undefined, so the command bails instead of writing a
/// row of `NA` that looks like a computed result.
fn ensure_names_cover_partition(
    partition: &LabelMap,
    names: &HashSet<String>,
    source: &str,
) -> anyhow::Result<()> {
    let missing: Vec<&str> = partition
        .keys()
        .filter(|k| !names.contains(*k))
        .map(|k| k.as_str())
        .collect();
    if !missing.is_empty() {
        anyhow::bail!(
            "{} sample(s) from the partition are missing in {} (showing up to 5): {:?}",
            missing.len(),
            source,
            missing.iter().take(5).copied().collect::<Vec<_>>()
        );
    }
    Ok(())
}

/// Verify that `partition` is not empty.
fn ensure_non_empty(partition: &LabelMap, context: &str) -> anyhow::Result<()> {
    if partition.is_empty() {
        anyhow::bail!("{} is empty (no samples found)", context);
    }
    Ok(())
}

/// Verify that two partitions cover exactly the same sample set.
///
/// External metrics require the two partitions to be comparable; silently
/// intersecting keys can hide mismatched inputs and produce misleading scores.
/// `p1_context` is used in error messages (e.g. "p1" or a batch group id).
fn ensure_partitions_align(
    p1: &LabelMap,
    p2: &LabelMap,
    p1_context: &str,
) -> anyhow::Result<()> {
    let only_in_p1: Vec<&str> = p1
        .keys()
        .filter(|k| !p2.contains_key(*k))
        .map(|k| k.as_str())
        .collect();
    let only_in_p2: Vec<&str> = p2
        .keys()
        .filter(|k| !p1.contains_key(*k))
        .map(|k| k.as_str())
        .collect();
    if !only_in_p1.is_empty() || !only_in_p2.is_empty() {
        anyhow::bail!(
            "partition sample sets do not match: {} only in {} {:?}, {} only in the other partition {:?}",
            only_in_p1.len(),
            p1_context,
            only_in_p1.iter().take(5).copied().collect::<Vec<_>>(),
            only_in_p2.len(),
            only_in_p2.iter().take(5).copied().collect::<Vec<_>>()
        );
    }
    Ok(())
}

/// Evaluation targets loaded from `--other`, `--matrix`, `--tree`, `--coords`.
///
/// Shared by single and batch mode so that loading and validation rules are
/// written once. At most one field is `Some`; mutual exclusion is enforced
/// before this struct is built.
struct Targets {
    other: Option<LabelMap>,
    matrix: Option<NamedMatrix>,
    tree: Option<TreeDistance>,
    coords: Option<Coordinates>,
}

impl Targets {
    fn is_empty(&self) -> bool {
        self.other.is_none()
            && self.matrix.is_none()
            && self.tree.is_none()
            && self.coords.is_none()
    }

    fn eval_targets(&self) -> Vec<EvalTarget<'_>> {
        let mut targets = Vec::new();
        if let Some(ref other) = self.other {
            targets.push(EvalTarget::External(other));
        }
        if let Some(ref matrix) = self.matrix {
            targets.push(EvalTarget::Matrix(matrix));
        }
        if let Some(ref tree) = self.tree {
            targets.push(EvalTarget::Matrix(tree));
        }
        if let Some(ref coords) = self.coords {
            targets.push(EvalTarget::Coords(coords));
        }
        targets
    }

    /// Borrow the single target used by single mode.
    fn single_eval_target(&self) -> anyhow::Result<EvalTarget<'_>> {
        self.eval_targets()
            .pop()
            .ok_or_else(|| anyhow::anyhow!("no evaluation target specified"))
    }
}

/// Resolve the format used to read `--other`/`--truth`.
///
/// `--other-format` overrides; otherwise `default` applies (the p1 format in
/// single mode, and `cluster` in batch mode where p1 is a Long file).
fn resolve_other_format(
    args: &ArgMatches,
    default: PartitionFormat,
) -> anyhow::Result<PartitionFormat> {
    match args.get_one::<String>("other_format") {
        Some(s) => s
            .parse::<PartitionFormat>()
            .map_err(|e| anyhow::anyhow!("Invalid --other-format: {}", e)),
        None => Ok(default),
    }
}

/// Load a tree file that must contain exactly one tree.
fn load_single_tree(path: &str) -> anyhow::Result<Tree> {
    let mut trees = Tree::from_reader(crate::libs::io::reader(path)?)?;
    if trees.len() != 1 {
        anyhow::bail!("Tree file must contain exactly one tree.");
    }
    Ok(trees.remove(0))
}

/// Load every evaluation target and check that each partition in `partitions`
/// is covered by the distance source.
fn load_targets(
    args: &ArgMatches,
    other_format: PartitionFormat,
    remove_singletons_flag: bool,
    partitions: &[&LabelMap],
) -> anyhow::Result<Targets> {
    let other = if let Some(path) = args.get_one::<String>("other") {
        let mut truth =
            load_partition_from_reader(crate::libs::io::reader(path)?, other_format)?;
        if remove_singletons_flag {
            remove_singletons(&mut truth);
        }
        // Catches both "empty --other file" and "--no-singletons removed every
        // cluster" cases. Without this, comparisons would run on empty sets and
        // emit misleading all-zero rows.
        ensure_non_empty(&truth, "partition --other")?;
        Some(truth)
    } else {
        None
    };

    let matrix = if let Some(path) = args.get_one::<String>("matrix") {
        let matrix =
            NamedMatrix::from_relaxed_phylip_reader(crate::libs::io::reader(path)?)?;
        let matrix_names: HashSet<String> =
            matrix.names().into_iter().map(str::to_string).collect();
        for partition in partitions {
            ensure_names_cover_partition(partition, &matrix_names, "--matrix")?;
        }
        Some(matrix)
    } else {
        None
    };

    let tree = if let Some(path) = args.get_one::<String>("tree") {
        let tree = load_single_tree(path)?;
        let tree_names: HashSet<String> = tree
            .leaf_names()
            .into_iter()
            .flatten()
            .map(str::to_string)
            .collect();
        for partition in partitions {
            ensure_names_cover_partition(partition, &tree_names, "--tree")?;
        }
        Some(TreeDistance::new(tree)?)
    } else {
        None
    };

    let coords = if let Some(path) = args.get_one::<String>("coords") {
        let coords = Coordinates::from_reader(crate::libs::io::reader(path)?)?;
        for partition in partitions {
            ensure_coords_cover_partition(partition, &coords)?;
        }
        Some(coords)
    } else {
        None
    };

    Ok(Targets {
        other,
        matrix,
        tree,
        coords,
    })
}

/// Build the clap subcommand for partition.
pub fn make_subcommand() -> Command {
    Command::new("partition")
        .about("Evaluates clustering quality")
        .after_help(include_str!("../../../help/eval/partition.md"))
        .arg(
            Arg::new("p1")
                .required(true)
                .index(1)
                .help("Partition file"),
        )
        .arg(crate::libs::args::other_partition_arg())
        .arg(crate::libs::args::matrix_arg())
        .arg(crate::libs::args::tree_arg())
        .arg(crate::libs::args::coords_arg())
        .arg(crate::libs::args::partition_input_format_arg())
        .arg(crate::libs::args::other_format_arg())
        .arg(crate::libs::args::outfile_arg())
        .arg(crate::libs::args::no_singletons_arg())
}
/// Execute the partition command.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    let p1_path = args
        .get_one::<String>("p1")
        .ok_or_else(|| anyhow::anyhow!("missing required argument: p1"))?;
    let outfile = crate::libs::args::get_outfile(args);

    // clust_input_format has a clap default value, so unwrap is safe.
    let format_str = args.get_one::<String>("clust_input_format").unwrap();
    let format: PartitionFormat = match format_str.parse() {
        Ok(f) => f,
        Err(e) => anyhow::bail!("Invalid format: {}", e),
    };

    let remove_singletons_flag = args.get_flag("no_singletons");

    // `--no-singletons` only affects the reference partition (`--other`).
    // Reject it in other contexts so users are not misled into thinking it
    // filters the input partition or distance-source samples.
    if remove_singletons_flag && args.get_one::<String>("other").is_none() {
        anyhow::bail!("--no-singletons requires --other/--truth");
    }

    super::ensure_single_stdin(&[
        Some(p1_path.as_str()),
        args.get_one::<String>("other").map(|s| s.as_str()),
        args.get_one::<String>("matrix").map(|s| s.as_str()),
        args.get_one::<String>("tree").map(|s| s.as_str()),
        args.get_one::<String>("coords").map(|s| s.as_str()),
    ])?;

    // Enforce mutual exclusion of evaluation targets. This applies uniformly
    // to both single and batch modes, so that users get an explicit error
    // instead of silently dropped targets (single mode previously used an
    // `else if` chain with priority `other > matrix > tree > coords`, while
    // batch mode collected all targets — the two modes disagreed).
    let provided: [&str; 4] = ["other", "matrix", "tree", "coords"];
    let count = provided
        .iter()
        .filter(|k| args.get_one::<String>(k).is_some())
        .count();
    if count > 1 {
        anyhow::bail!(
            "only one of --other/--truth, --matrix, --tree, --coords may be provided; got {}",
            count
        );
    }

    // The output writer is opened only after all input loading and validation
    // has succeeded (see `run_batch` / `run_single` call sites below). Opening
    // it earlier would truncate an existing outfile when a later step fails.

    if format == PartitionFormat::Long {
        // Batch Mode
        let batches =
            load_batch_partitions_from_reader(crate::libs::io::reader(p1_path)?)?;
        if batches.is_empty() {
            anyhow::bail!("no batch groups found in partition file");
        }

        // In batch mode p1 is Long (multi-partition), so the truth file cannot
        // also be Long: `--other-format` overrides, otherwise `cluster`.
        let other_format = resolve_other_format(args, PartitionFormat::Cluster)?;

        // Prepare resources (I/O stays in cmd layer) and validate that every
        // batch group is covered by the distance source.
        let partitions: Vec<&LabelMap> = batches.iter().map(|(_, p1)| p1).collect();
        let targets =
            load_targets(args, other_format, remove_singletons_flag, &partitions)?;

        if targets.is_empty() {
            anyhow::bail!(
                "Batch mode requires at least one evaluation target: --other/--truth, --matrix, --tree, or --coords (for internal eval)."
            );
        }

        // Validate groups and align external partitions before running.
        let mut processed_batches: Vec<(String, LabelMap)> =
            Vec::with_capacity(batches.len());
        for (group, mut p1) in batches {
            ensure_non_empty(&p1, &format!("group {}", group))?;
            if let Some(truth) = targets.other.as_ref() {
                if remove_singletons_flag {
                    // Samples removed from the reference by --no-singletons
                    // are excluded from evaluation rather than treated as a
                    // mismatch.
                    p1.retain(|k, _| truth.contains_key(k));
                    // After filtering, the group may have become empty. Catch
                    // this explicitly so the user gets a clear message instead
                    // of a generic "sample sets do not match" error.
                    ensure_non_empty(
                        &p1,
                        &format!("group {} after --no-singletons filtering", group),
                    )?;
                }
                ensure_partitions_align(&p1, truth, &group)?;
            }
            processed_batches.push((group, p1));
        }

        let eval_targets = targets.eval_targets();

        // Open the writer only after all inputs have been loaded and validated.
        let mut writer = crate::libs::io::writer(outfile)
            .with_context(|| format!("Failed to open writer for {}", outfile))?;
        run_batch(processed_batches, &eval_targets, &mut writer)?;
        writer.flush()?;
        return Ok(());
    }

    // Single Mode
    let mut p1 = load_partition_from_reader(crate::libs::io::reader(p1_path)?, format)?;
    ensure_non_empty(&p1, "partition p1")?;

    // `--other-format` overrides the p1 format for the `--other` file.
    let other_format = resolve_other_format(args, format)?;
    let targets = load_targets(args, other_format, remove_singletons_flag, &[&p1])?;
    if targets.is_empty() {
        anyhow::bail!(
            "Single mode requires at least one evaluation target: --other/--truth, --matrix, --tree, or --coords (for internal eval)."
        );
    }

    // Filter p1 before comparing so that samples dropped from the reference by
    // `--no-singletons` are excluded rather than reported as a mismatch;
    // otherwise require an exact sample-set match so users are not misled by
    // silent intersection.
    if let Some(truth) = targets.other.as_ref() {
        if remove_singletons_flag {
            p1.retain(|k, _| truth.contains_key(k));
        }
        ensure_partitions_align(&p1, truth, "p1")?;
    }

    // Open the writer only after all inputs have been loaded and validated.
    let mut writer = crate::libs::io::writer(outfile)
        .with_context(|| format!("Failed to open writer for {}", outfile))?;
    run_single(&p1, targets.single_eval_target()?, &mut writer)?;
    writer.flush()?;
    Ok(())
}

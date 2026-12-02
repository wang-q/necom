use anyhow::Context;
use clap::{Arg, ArgMatches, Command};
use std::io::Write;

/// Signature of a comparison-method implementation.
type MethodFn = fn(&[f32], &[f32]) -> f32;

/// All supported comparison methods in canonical order, paired with their
/// implementations. Single source for `--method` validation, dispatch, and the
/// help text.
const METHODS: &[(&str, MethodFn)] = &[
    ("pearson", necom::linalg::pearson_correlation),
    ("spearman", necom::linalg::spearman_correlation),
    ("mae", necom::linalg::mean_absolute_error),
    ("cosine", necom::linalg::cosine_similarity),
    ("jaccard", necom::linalg::weighted_jaccard_similarity),
    ("euclid", necom::linalg::euclidean_distance),
];

/// Build the clap subcommand for compare.
pub fn make_subcommand() -> Command {
    let names: Vec<&str> = METHODS.iter().map(|(name, _)| *name).collect();
    let method_help = format!(
        "Comparison method(s), comma-separated (all|{})",
        names.join("|")
    );
    Command::new("compare")
        .about("Compares two distance matrices")
        .after_help(include_str!("../../../help/mat/compare.md"))
        .arg(
            Arg::new("matrix1")
                .required(true)
                .index(1)
                .help("First PHYLIP matrix file"),
        )
        .arg(
            Arg::new("matrix2")
                .required(true)
                .index(2)
                .help("Second PHYLIP matrix file"),
        )
        .arg(crate::libs::args::mat_method_arg(method_help))
        .arg(crate::libs::args::outfile_arg())
}
/// Execute the compare command.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    let matrix1_file = args
        .get_one::<String>("matrix1")
        .context("missing required argument: matrix1")?;
    let matrix2_file = args
        .get_one::<String>("matrix2")
        .context("missing required argument: matrix2")?;
    let method = args
        .get_one::<String>("mat_method")
        .context("missing required argument: mat_method")?;

    // Tokenize the comma-separated list, tolerating surrounding whitespace
    // and empty tokens (e.g. "pearson,,cosine").
    let tokens: Vec<&str> = method
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();

    // Validate each token; "all" expands to every supported method in
    // canonical order, regardless of where it appears in the list. Other
    // tokens must be present in METHODS.
    let mut requested_methods: Vec<&str> = Vec::new();
    let mut expand_all = false;
    for m in &tokens {
        if *m == "all" {
            expand_all = true;
            continue;
        }
        if !METHODS.iter().any(|(name, _)| name == m) {
            anyhow::bail!("unknown method: {}", m);
        }
        if !requested_methods.contains(m) {
            requested_methods.push(m);
        }
    }
    if expand_all {
        // "all" expands to every supported method in canonical order, replacing
        // any explicitly-listed methods to avoid duplicates.
        requested_methods = METHODS.iter().map(|(name, _)| *name).collect();
    }
    if requested_methods.is_empty() {
        anyhow::bail!("at least one comparison method required");
    }

    // Load matrices first so input-loading failures do not truncate an
    // existing outfile when `-o` points to a real file.
    let matrix1 = necom::pairmat::NamedMatrix::from_relaxed_phylip_reader(
        crate::libs::io::reader(matrix1_file)?,
    )?;
    let matrix2 = necom::pairmat::NamedMatrix::from_relaxed_phylip_reader(
        crate::libs::io::reader(matrix2_file)?,
    )?;

    // Report sequence counts
    log::info!(
        "Sequences in matrices: {} and {}",
        matrix1.size(),
        matrix2.size()
    );

    // Extract paired values from common lower triangle
    let (common_names, values1, values2) =
        necom::pairmat::extract_common_lower_triangle(&matrix1, &matrix2)?;

    log::info!("Common sequences: {}", common_names.len());

    let outfile = crate::libs::args::get_outfile(args);
    let mut writer = crate::libs::io::writer(outfile)
        .with_context(|| format!("Failed to open writer for {}", outfile))?;

    // Write header
    writer.write_all(b"Method\tScore\n")?;

    // Calculate and output metrics
    for method in &requested_methods {
        let Some((_, score_fn)) = METHODS.iter().find(|(name, _)| name == method) else {
            anyhow::bail!("unknown method: {}", method);
        };
        let score = score_fn(&values1, &values2);
        // Emit "NA" for non-finite scores (NaN/Inf) to keep TSV output parseable,
        // matching the eval module's format_metrics_row convention.
        if score.is_finite() {
            writeln!(writer, "{}\t{:.6}", method, score)?;
        } else {
            writeln!(writer, "{}\tNA", method)?;
        }
    }

    writer.flush()?;
    Ok(())
}

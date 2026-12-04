//! Matrix input dispatch shared by the `mat` commands.
//!
//! `mat transform`, `compare`, `format`, and `subset` all accept either a
//! PHYLIP matrix or a pairwise TSV (`--input-format pair`). The two readers
//! need different arguments: the pair reader takes `--same` / `--missing` fill
//! values, the PHYLIP reader takes none. Keeping the dispatch here means the
//! format check and the "these flags do nothing for PHYLIP" warning are written
//! once.

use anyhow::Context;
use clap::{parser::ValueSource, ArgMatches};
use necom::pairmat::NamedMatrix;

/// Read `infile` as a `NamedMatrix` according to `--input-format`.
///
/// For `pair`, `--same` and `--missing` fill the diagonal and missing pairs.
/// For `phylip` both are ignored; when they were typed explicitly the user is
/// warned rather than left wondering why the value had no effect.
pub fn read_named_matrix(
    args: &ArgMatches,
    infile: &str,
) -> anyhow::Result<NamedMatrix> {
    read_named_matrix_impl(args, infile, true)
}

/// Read several matrices with the same dispatch, warning at most once.
///
/// `mat compare` reads two files with one set of flags; the ignored-flag
/// warning must not repeat for the second file.
pub fn read_named_matrices(
    args: &ArgMatches,
    infiles: &[String],
) -> anyhow::Result<Vec<NamedMatrix>> {
    infiles
        .iter()
        .enumerate()
        .map(|(index, infile)| read_named_matrix_impl(args, infile, index == 0))
        .collect()
}

fn read_named_matrix_impl(
    args: &ArgMatches,
    infile: &str,
    warn: bool,
) -> anyhow::Result<NamedMatrix> {
    let format = args
        .get_one::<String>("mat_input_format")
        .context("missing required argument: mat_input_format")?;
    let same = *args
        .get_one::<f32>("same")
        .context("missing required argument: same")?;
    let missing = *args
        .get_one::<f32>("missing")
        .context("missing required argument: missing")?;

    // Only the parse is wrapped: `io::reader` already names the file on an open
    // failure, and the parse does not — `mat compare` reads two files, so
    // "matrix cell ('A', 'B') is not finite" has to say which one.
    if format == "pair" {
        return NamedMatrix::from_pair_scores_reader(
            crate::libs::io::reader(infile)?,
            same,
            missing,
        )
        .with_context(|| format!("failed to read '{infile}'"));
    }

    let explicit = |name: &str| {
        args.value_source(name)
            .map(|source| source == ValueSource::CommandLine)
            .unwrap_or(false)
    };
    if warn {
        if explicit("same") {
            log::warn!(
                "--same is ignored with --input-format phylip (diagonals are read from the input)"
            );
        }
        if explicit("missing") {
            log::warn!(
                "--missing is ignored with --input-format phylip (all pairs are read from the input)"
            );
        }
    }

    NamedMatrix::from_relaxed_phylip_reader(crate::libs::io::reader(infile)?)
        .with_context(|| format!("failed to read '{infile}'"))
}

//! Reader and writer helpers for CLI paths.
//!
//! These own the `"stdin"` / `"stdout"` sentinels: the library accepts only
//! real paths or explicit readers, so the translation from a user-supplied
//! argument to a stream lives in the CLI. `-` is accepted as an alias for the
//! same stream, because that is what the rest of the Unix toolchain writes.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;

use anyhow::Context;
use necom::phylo::tree::Tree;

/// Is this path the standard input?
///
/// `stdin` is the documented sentinel and `-` the conventional one; both are
/// exact matches, so `STDIN` and `./-` still name real files.
fn is_stdin(path: &OsStr) -> bool {
    path == "stdin" || path == "-"
}

/// Is this path the standard output?
fn is_stdout(path: &OsStr) -> bool {
    path == "stdout" || path == "-"
}

/// Does this argument name the standard input (`stdin` / `-`)?
///
/// For call sites that compare flag values rather than open streams, e.g. when
/// two outputs would clobber each other.
pub fn is_stdin_arg(path: &str) -> bool {
    is_stdin(OsStr::new(path))
}

/// Does this argument name the standard output (`stdout` / `-`)?
pub fn is_stdout_arg(path: &str) -> bool {
    is_stdout(OsStr::new(path))
}

/// Read every tree from a file or stdin; empty input is an error.
///
/// This is the strict default. Batch commands that loop over the input use it
/// so a typo in the path or an empty file cannot look like a successful run
/// that processed nothing. Commands that legitimately accept zero trees
/// (`eval compare`, `eval replicate`) call [`read_trees_allow_empty`] instead,
/// and the difference is visible at the call site.
pub fn read_trees(infile: &str) -> anyhow::Result<Vec<Tree>> {
    Tree::from_reader(reader(infile)?)
        .with_context(|| format!("failed to parse '{}'", infile))
}

/// Read every tree from a file or stdin; empty input yields an empty vector.
///
/// Wraps [`Tree::from_reader_allow_empty`] with a message naming the input, so
/// a batch command that legitimately receives zero trees does not have to
/// re-read the text and trim it.
pub fn read_trees_allow_empty(infile: &str) -> anyhow::Result<Vec<Tree>> {
    Tree::from_reader_allow_empty(reader(infile)?)
        .with_context(|| format!("failed to parse '{}'", infile))
}

/// Read the first tree, warning when the input holds more than one.
///
/// This is the `nwk` convention: a multi-tree file is accepted, the first tree
/// is processed, and the user is told the rest were ignored. An empty input is
/// an error naming the file.
pub fn read_first_tree(infile: &str) -> anyhow::Result<Tree> {
    let mut trees = read_trees(infile)?;
    if trees.len() > 1 {
        log::warn!(
            "file contains {} trees, only the first will be processed",
            trees.len()
        );
    }
    Ok(trees.remove(0))
}

/// Read exactly one tree, rejecting zero or several.
///
/// `cut` and `eval partition --tree` operate on a single tree; accepting a
/// multi-tree file and silently using the first would hide a wrong input.
pub fn read_single_tree(infile: &str) -> anyhow::Result<Tree> {
    Tree::from_reader_single(reader(infile)?)
        .with_context(|| format!("failed to parse '{}'", infile))
}

/// Ensure that at most one of the given input paths is the standard input.
///
/// Two stdin inputs would make the second read see EOF and produce a
/// misleading "empty file" error, so this is rejected up front. `stdin` and
/// `-` are both counted; the comparison is exact, matching [`reader`], so
/// `STDIN` is a file name, not the sentinel.
pub fn ensure_single_stdin(paths: &[Option<&str>]) -> anyhow::Result<()> {
    let stdin_count = paths.iter().filter(|p| p.is_some_and(is_stdin_arg)).count();
    if stdin_count > 1 {
        anyhow::bail!(
            "only one input file may be the standard input (\"stdin\" or \"-\") per invocation"
        );
    }
    Ok(())
}

/// Open a buffered reader for a file, or stdin when `infile` is `"stdin"` / `"-"`.
///
/// The error names the path. Forty-odd call sites used to add their own
/// "Failed to open reader for ..." context and the rest added none, so a
/// missing file reached the user as a bare "No such file or directory" as
/// often as not. One message, generated here, is the only one.
pub fn reader<P: AsRef<Path>>(infile: P) -> anyhow::Result<Box<dyn BufRead>> {
    let infile = infile.as_ref();
    if is_stdin(infile.as_os_str()) {
        Ok(Box::new(BufReader::new(io::stdin())))
    } else {
        let file = File::open(infile)
            .with_context(|| format!("cannot open {} for reading", infile.display()))?;
        Ok(Box::new(BufReader::new(file)))
    }
}

/// Open a writer for a file, or stdout when `outfile` is `"stdout"` / `"-"`.
///
/// Reports the path on failure, for the same reason as [`reader`].
pub fn writer<P: AsRef<Path>>(outfile: P) -> anyhow::Result<Box<dyn Write>> {
    let outfile = outfile.as_ref();
    if is_stdout(outfile.as_os_str()) {
        Ok(Box::new(io::stdout()))
    } else {
        let file = File::create(outfile)
            .with_context(|| format!("cannot open {} for writing", outfile.display()))?;
        Ok(Box::new(file))
    }
}

/// Read whitespace-delimited names from a file or stdin.
///
/// Empty lines and lines whose first non-whitespace character is `#` are ignored.
/// IO errors (e.g. invalid UTF-8 bytes) are propagated rather than silently
/// truncating the stream.
pub fn read_names<C: FromIterator<String>>(file: &str) -> anyhow::Result<C> {
    let reader = reader(file)?;
    let lines: Vec<String> = reader
        .lines()
        .collect::<Result<_, _>>()
        .map_err(|e| anyhow::anyhow!("failed to read line from {}: {}", file, e))?;
    let names: C = lines
        .iter()
        .filter(|line| {
            let trimmed = line.trim();
            !trimmed.is_empty() && !trimmed.starts_with('#')
        })
        .flat_map(|line| {
            line.split_whitespace()
                .map(|s| s.to_string())
                .collect::<Vec<_>>()
        })
        .collect();
    Ok(names)
}

/// Read a replacement TSV file where the first column is the key and remaining
/// columns are replacement values.
///
/// Thin wrapper over [`necom::phylo::read_replacement_table`]: the parsing and
/// duplicate/malformed-row rules live in the library, next to
/// `replace_annotations` which consumes the result.
pub fn read_replace_tsv(file: &str) -> anyhow::Result<BTreeMap<String, Vec<String>>> {
    let reader = reader(file)?;
    Ok(necom::phylo::read_replacement_table(reader)?)
}

#[cfg(test)]
mod tests {
    use super::{read_names, read_replace_tsv};
    use std::io::Write;

    #[test]
    fn test_read_names_skips_empty_and_comments() {
        let mut tmp = tempfile::NamedTempFile::new().unwrap();
        writeln!(tmp, "A").unwrap();
        writeln!(tmp).unwrap();
        writeln!(tmp, "# comment").unwrap();
        writeln!(tmp, "  # indented comment").unwrap();
        writeln!(tmp, "B C").unwrap();

        let names: Vec<String> = read_names(tmp.path().to_str().unwrap()).unwrap();
        assert_eq!(names, vec!["A", "B", "C"]);
    }

    #[test]
    fn test_read_replace_tsv_basic() {
        let mut tmp = tempfile::NamedTempFile::new().unwrap();
        writeln!(tmp, "A\tX").unwrap();
        writeln!(tmp, "B\tY\tZ").unwrap();
        tmp.flush().unwrap();

        let map = read_replace_tsv(tmp.path().to_str().unwrap()).unwrap();
        assert_eq!(map.get("A").unwrap(), &vec!["X".to_string()]);
        assert_eq!(
            map.get("B").unwrap(),
            &vec!["Y".to_string(), "Z".to_string()]
        );
    }

    #[test]
    fn test_read_replace_tsv_duplicate_key_keeps_first() {
        let mut tmp = tempfile::NamedTempFile::new().unwrap();
        writeln!(tmp, "A\tfirst").unwrap();
        writeln!(tmp, "A\tsecond").unwrap();
        tmp.flush().unwrap();

        let map = read_replace_tsv(tmp.path().to_str().unwrap()).unwrap();
        // First occurrence wins; "second" is discarded with a warning.
        assert_eq!(map.get("A").unwrap(), &vec!["first".to_string()]);
        assert_eq!(map.len(), 1);
    }

    #[test]
    fn test_read_replace_tsv_skips_short_lines() {
        let mut tmp = tempfile::NamedTempFile::new().unwrap();
        writeln!(tmp, "A\tX").unwrap();
        writeln!(tmp, "lonely").unwrap();
        writeln!(tmp, "B\tY").unwrap();
        tmp.flush().unwrap();

        let map = read_replace_tsv(tmp.path().to_str().unwrap()).unwrap();
        // Line with <2 columns is skipped.
        assert!(!map.contains_key("lonely"));
        assert_eq!(map.len(), 2);
    }
}

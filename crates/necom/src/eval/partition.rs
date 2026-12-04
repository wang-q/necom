use super::LabelMap;
use crate::error::{Error, Result};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::Path;

/// Supported partition file formats for clustering evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PartitionFormat {
    /// One cluster per line, first member is the representative.
    Cluster,
    /// `representative<TAB>member` pairs.
    Pair,
    /// `group<TAB>cluster_id<TAB>member` rows.
    Long,
}

impl PartitionFormat {
    /// Every format, in the order the command line lists them.
    pub const ALL: [PartitionFormat; 3] = [
        PartitionFormat::Cluster,
        PartitionFormat::Pair,
        PartitionFormat::Long,
    ];

    /// Returns the canonical name of the partition format.
    pub fn name(&self) -> &'static str {
        match self {
            PartitionFormat::Cluster => "cluster",
            PartitionFormat::Pair => "pair",
            PartitionFormat::Long => "long",
        }
    }
}

impl std::str::FromStr for PartitionFormat {
    type Err = Error;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "cluster" => Ok(PartitionFormat::Cluster),
            "pair" => Ok(PartitionFormat::Pair),
            "long" => Ok(PartitionFormat::Long),
            _ => Err(Error::UnknownVariant {
                kind: "partition format",
                value: s.to_string(),
            }),
        }
    }
}

impl std::fmt::Display for PartitionFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// Load a partition from a reader.
///
/// Supported formats:
/// 1. Cluster-based: Each line is a cluster, items separated by whitespace.
///    All items on a line are inserted as members of that cluster (by
///    `necom clust` convention, the first item is the cluster representative,
///    but it is treated as a regular member).
/// 2. Pair-based: Two or more whitespace-separated columns.
///    - First column: Cluster label (string).
///    - Second column: Item name.
///
///    Additional columns are ignored with a warning: a cluster-format line read
///    as pair keeps only its first two members.
/// 3. Long: Returns an error — Long format contains multiple partitions and
///    must be loaded via [`load_batch_partitions_from_reader`] instead.
///
/// # Errors
///
/// Returns an error if the reader fails, if a pair-format line has fewer than
/// two columns, if a sample appears twice, or if `format` is
/// [`PartitionFormat::Long`]. An input with no data line yields an empty map.
pub fn load_partition_from_reader<R: BufRead>(
    reader: R,
    format: PartitionFormat,
) -> Result<LabelMap> {
    let mut lines = Vec::new();
    for line in reader.lines() {
        let line = line?;
        if !line.trim().is_empty() && !line.starts_with('#') {
            lines.push(line);
        }
    }

    if lines.is_empty() {
        return Ok(HashMap::new());
    }

    match format {
        PartitionFormat::Cluster => parse_cluster_format(&lines),
        PartitionFormat::Pair => parse_pair_format(&lines),
        PartitionFormat::Long => Err(Error::InvalidParameter(
            "long format is for batch processing; use load_batch_partitions instead"
                .to_string(),
        )),
    }
}

/// Load a partition from a file.
///
/// # Examples
///
/// ```
/// use necom::eval::{load_partition, PartitionFormat};
///
/// let dir = tempfile::tempdir()?;
/// let path = dir.path().join("clusters.txt");
/// std::fs::write(&path, "c1\tA\tB\nc2\tC\n")?;
///
/// // Cluster format: one cluster per line, whitespace-separated members.
/// let labels = load_partition(&path, PartitionFormat::Cluster)?;
/// assert_eq!(labels["A"], labels["B"]);
/// assert_ne!(labels["A"], labels["C"]);
/// # Ok::<(), necom::Error>(())
/// ```
///
/// # Errors
///
/// Returns an error if the file cannot be opened or read, or for any reason
/// listed on [`load_partition_from_reader`].
pub fn load_partition<P: AsRef<Path>>(
    path: P,
    format: PartitionFormat,
) -> Result<LabelMap> {
    let path = path.as_ref();
    let file = crate::error::open(path)?;
    load_partition_from_reader(BufReader::new(file), format)
}

fn parse_pair_format(lines: &[String]) -> Result<LabelMap> {
    let mut partition = HashMap::new();
    // We need to map string labels to u32 IDs
    let mut label_map: HashMap<String, u32> = HashMap::new();
    let mut next_id = 0;
    let mut warned_extra_columns = false;

    for line in lines {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 2 {
            return Err(Error::Malformed {
                kind: "pair format line",
                message: format!("expected 2 columns: {line}"),
            });
        }
        // `clust`/`cut --format cluster` writes `rep<TAB>member<TAB>member…`.
        // Read as pair, the tail is dropped without a trace, so the resulting
        // partition looks valid but keeps only the first two members per
        // cluster. Warn once per file rather than once per line.
        if parts.len() > 2 && !warned_extra_columns {
            log::warn!(
                "pair format takes 2 columns (representative, member), but a line has {}; \
                 extra columns are ignored -- a cluster-format line read as pair keeps only \
                 its first two members. If this file is `clust` / `cut --format cluster` \
                 output, pass --partition-format cluster",
                parts.len()
            );
            warned_extra_columns = true;
        }
        let label_str = parts[0];
        let item = parts[1];

        let label_id = *label_map.entry(label_str.to_string()).or_insert_with(|| {
            next_id += 1;
            next_id
        });

        if partition.insert(item.to_string(), label_id).is_some() {
            // A matrix pair file (`name1<TAB>name2<TAB>score`) read as
            // partition pairs repeats column 2 for every pair, so the second
            // pair about the same member lands here. That is a format
            // mistake, not duplicated data, and the extra-column warning above
            // already saw the evidence.
            if warned_extra_columns {
                return Err(Error::InputMismatch(format!(
                    "duplicate sample: {item} -- this file has more than two columns per \
                     line, so it is probably a matrix pair file (name1<TAB>name2<TAB>score) \
                     read as a partition; --partition-format pair expects \
                     representative<TAB>member, and `clust` / `cut --format cluster` output \
                     needs --partition-format cluster"
                )));
            }
            return Err(Error::DuplicateName {
                kind: "sample",
                name: item.to_string(),
            });
        }
    }
    Ok(partition)
}

fn parse_cluster_format(lines: &[String]) -> Result<LabelMap> {
    let mut partition = HashMap::new();
    let mut cluster_id = 0;

    for line in lines {
        let parts: Vec<&str> = line.split_whitespace().collect();
        cluster_id += 1;
        for item in parts {
            if partition.insert(item.to_string(), cluster_id).is_some() {
                return Err(Error::DuplicateName {
                    kind: "sample",
                    name: item.to_string(),
                });
            }
        }
    }
    Ok(partition)
}

/// Load batch partitions from a reader in Long format.
/// Format: GroupID `tab` ClusterID `tab` SampleID
/// Returns a list of (GroupID, LabelMap).
///
/// # Errors
///
/// Returns an error if the reader fails, if a line has fewer than three
/// tab-separated columns, or if a sample repeats within the same group.
pub fn load_batch_partitions_from_reader<R: BufRead>(
    reader: R,
) -> Result<Vec<(String, LabelMap)>> {
    let mut groups: Vec<String> = Vec::new();
    let mut group_indices: HashMap<String, usize> = HashMap::new();
    let mut partitions: Vec<LabelMap> = Vec::new();

    // Per-group label mapping to handle non-numeric cluster IDs consistently
    let mut group_label_maps: Vec<HashMap<String, u32>> = Vec::new();
    let mut group_next_ids: Vec<u32> = Vec::new();

    for line in reader.lines() {
        let line = line?;
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        // Skip the exact header line emitted by `necom cut scan-simple`. Do NOT
        // use prefix matching — user group IDs may legitimately start with
        // "Group" (e.g., "Group1") and would be silently dropped.
        if line == "Group\tClusterID\tSampleID" {
            continue;
        }

        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 3 {
            return Err(Error::Malformed {
                kind: "long format line",
                message: format!("expected 3 tab-separated columns: {line}"),
            });
        }

        let group_id = parts[0].to_string();
        let cluster_id_str = parts[1];
        let sample_id = parts[2].to_string();

        let idx = if let Some(&idx) = group_indices.get(&group_id) {
            idx
        } else {
            let idx = groups.len();
            groups.push(group_id.clone());
            group_indices.insert(group_id, idx);
            partitions.push(HashMap::new());
            group_label_maps.push(HashMap::new());
            group_next_ids.push(0);
            idx
        };

        // Map cluster ID string to unique u32 for this group
        let cluster_id = *group_label_maps[idx]
            .entry(cluster_id_str.to_string())
            .or_insert_with(|| {
                group_next_ids[idx] += 1;
                group_next_ids[idx]
            });

        if partitions[idx].insert(sample_id, cluster_id).is_some() {
            return Err(Error::Malformed {
                kind: "long format",
                message: format!(
                    "duplicate sample '{}' in group '{}'",
                    parts[2], parts[0]
                ),
            });
        }
    }

    let result = groups.into_iter().zip(partitions).collect();
    Ok(result)
}

/// Load batch partitions from a file in Long format.
///
/// # Errors
///
/// Returns an error if the file cannot be opened or read, or for any reason
/// listed on [`load_batch_partitions_from_reader`].
pub fn load_batch_partitions<P: AsRef<Path>>(
    path: P,
) -> Result<Vec<(String, LabelMap)>> {
    let path = path.as_ref();
    let reader = BufReader::new(crate::error::open(path)?);
    load_batch_partitions_from_reader(reader)
}

/// Remove singleton clusters (clusters with only one member) from a partition.
pub fn remove_singletons(partition: &mut LabelMap) {
    let mut counts = HashMap::new();
    for cid in partition.values() {
        *counts.entry(*cid).or_insert(0) += 1;
    }
    partition.retain(|_, cid| counts[cid] > 1);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn test_partition_format_parse() {
        assert_eq!(
            "cluster".parse::<PartitionFormat>().unwrap(),
            PartitionFormat::Cluster
        );
        assert_eq!(
            "pair".parse::<PartitionFormat>().unwrap(),
            PartitionFormat::Pair
        );
        assert_eq!(
            "long".parse::<PartitionFormat>().unwrap(),
            PartitionFormat::Long
        );
        assert!("unknown".parse::<PartitionFormat>().is_err());
    }

    #[test]
    fn test_load_partition_cluster() -> Result<()> {
        let mut file = tempfile::NamedTempFile::new()?;
        writeln!(file, "A B")?;
        writeln!(file, "C")?;
        writeln!(file, "# comment")?;

        let partition = load_partition(file.path(), PartitionFormat::Cluster)?;
        assert_eq!(partition.get("A"), Some(&1));
        assert_eq!(partition.get("B"), Some(&1));
        assert_eq!(partition.get("C"), Some(&2));
        assert_eq!(partition.len(), 3);
        Ok(())
    }

    #[test]
    fn test_load_partition_pair() -> Result<()> {
        let mut file = tempfile::NamedTempFile::new()?;
        writeln!(file, "1\tA")?;
        writeln!(file, "1\tB")?;
        writeln!(file, "2\tC")?;

        let partition = load_partition(file.path(), PartitionFormat::Pair)?;
        assert_eq!(partition.get("A"), Some(&1));
        assert_eq!(partition.get("B"), Some(&1));
        assert_eq!(partition.get("C"), Some(&2));
        assert_eq!(partition.len(), 3);
        Ok(())
    }

    #[test]
    fn test_load_partition_pair_truncates_extra_columns() -> Result<()> {
        // A cluster-format line is a legal pair line after its first two
        // columns; the parser keeps them (and warns) rather than failing.
        //
        // This pins current behavior, not a contract: if `> 2` columns ever
        // become an error, replace this test and the `parse_pair_format` doc
        // note together.
        let mut file = tempfile::NamedTempFile::new()?;
        writeln!(file, "A\tB\tC")?;
        writeln!(file, "D\tE")?;

        let partition = load_partition(file.path(), PartitionFormat::Pair)?;
        assert_eq!(partition.get("B"), Some(&1));
        assert_eq!(partition.get("E"), Some(&2));
        assert_eq!(partition.get("C"), None);
        assert_eq!(partition.get("A"), None);
        Ok(())
    }

    #[test]
    fn test_load_partition_pair_malformed() -> Result<()> {
        let mut file = tempfile::NamedTempFile::new()?;
        writeln!(file, "A")?;
        writeln!(file, "B")?;

        let result = load_partition(file.path(), PartitionFormat::Pair);
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(err.contains("pair format"), "unexpected error: {}", err);
        Ok(())
    }

    #[test]
    fn test_load_partition_long_rejected() -> Result<()> {
        let mut file = tempfile::NamedTempFile::new()?;
        writeln!(file, "g\t1\tA")?;

        let result = load_partition(file.path(), PartitionFormat::Long);
        assert!(result.is_err());
        Ok(())
    }

    #[test]
    fn test_load_batch_partitions() -> Result<()> {
        let mut file = tempfile::NamedTempFile::new()?;
        writeln!(file, "Group\tClusterID\tSampleID")?;
        writeln!(file, "g1\t1\tA")?;
        writeln!(file, "g1\t1\tB")?;
        writeln!(file, "g2\t1\tC")?;

        let batches = load_batch_partitions(file.path())?;
        assert_eq!(batches.len(), 2);

        let (g1, p1) = &batches[0];
        assert_eq!(g1, "g1");
        assert_eq!(p1.get("A"), Some(&1));
        assert_eq!(p1.get("B"), Some(&1));

        let (g2, p2) = &batches[1];
        assert_eq!(g2, "g2");
        assert_eq!(p2.get("C"), Some(&1));
        Ok(())
    }

    #[test]
    fn test_load_batch_partitions_malformed() -> Result<()> {
        let mut file = tempfile::NamedTempFile::new()?;
        writeln!(file, "g1\t1\tA")?;
        writeln!(file, "g1\tA")?;

        let result = load_batch_partitions(file.path());
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(err.contains("long format"), "unexpected error: {}", err);
        Ok(())
    }

    #[test]
    fn test_load_batch_partitions_group_prefixed_id() -> Result<()> {
        // Regression test: previously the parser skipped any line starting
        // with "Group" or "Threshold", which silently dropped user group IDs
        // like "Group1" or "ThresholdHigh". Only the exact header line
        // "Group\tClusterID\tSampleID" should be skipped.
        let mut file = tempfile::NamedTempFile::new()?;
        writeln!(file, "Group\tClusterID\tSampleID")?; // exact header, skipped
        writeln!(file, "Group1\t1\tA")?; // group ID starting with "Group"
        writeln!(file, "Group1\t1\tB")?;
        writeln!(file, "Group1\t2\tC")?;
        writeln!(file, "ThresholdHigh\t1\tD")?; // group ID starting with "Threshold"
        writeln!(file, "ThresholdHigh\t1\tE")?;

        let batches = load_batch_partitions(file.path())?;
        assert_eq!(
            batches.len(),
            2,
            "both groups must be parsed, got {}",
            batches.len()
        );

        let (g1, p1) = &batches[0];
        assert_eq!(g1, "Group1");
        assert_eq!(p1.len(), 3);
        assert_eq!(p1.get("A"), Some(&1));
        assert_eq!(p1.get("B"), Some(&1));
        assert_eq!(p1.get("C"), Some(&2));

        let (g2, p2) = &batches[1];
        assert_eq!(g2, "ThresholdHigh");
        assert_eq!(p2.len(), 2);
        assert_eq!(p2.get("D"), Some(&1));
        assert_eq!(p2.get("E"), Some(&1));
        Ok(())
    }

    #[test]
    fn test_remove_singletons() {
        let mut partition = HashMap::new();
        partition.insert("A".to_string(), 1);
        partition.insert("B".to_string(), 1);
        partition.insert("C".to_string(), 2);

        remove_singletons(&mut partition);
        assert!(!partition.contains_key("C"));
        assert_eq!(partition.get("A"), Some(&1));
        assert_eq!(partition.get("B"), Some(&1));
    }

    #[test]
    fn test_load_partition_cluster_duplicate_rejected() -> Result<()> {
        let mut file = tempfile::NamedTempFile::new()?;
        writeln!(file, "A B")?;
        writeln!(file, "B C")?;

        let result = load_partition(file.path(), PartitionFormat::Cluster);
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(
            err.contains("duplicate sample"),
            "unexpected error: {}",
            err
        );
        Ok(())
    }

    #[test]
    fn test_load_partition_pair_duplicate_rejected() -> Result<()> {
        let mut file = tempfile::NamedTempFile::new()?;
        writeln!(file, "1\tA")?;
        writeln!(file, "2\tA")?;

        let result = load_partition(file.path(), PartitionFormat::Pair);
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(
            err.contains("duplicate sample"),
            "unexpected error: {}",
            err
        );
        Ok(())
    }

    #[test]
    fn test_load_partition_pair_duplicate_from_extra_columns_names_the_format(
    ) -> Result<()> {
        // A matrix pair file (`A<TAB>B<TAB>0.1`) read as partition pairs keeps
        // columns 1 and 2, so column 2 repeats and looks like duplicated data.
        // The message has to point at the format instead.
        let mut file = tempfile::NamedTempFile::new()?;
        writeln!(file, "A\tB\t0.1")?;
        writeln!(file, "A\tC\t0.2")?;
        writeln!(file, "B\tC\t0.3")?;

        let err = load_partition(file.path(), PartitionFormat::Pair)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("duplicate sample: C"),
            "unexpected error: {err}"
        );
        assert!(err.contains("matrix pair file"), "unexpected error: {err}");
        Ok(())
    }

    #[test]
    fn test_load_batch_partitions_duplicate_rejected() -> Result<()> {
        let mut file = tempfile::NamedTempFile::new()?;
        writeln!(file, "g\t1\tA")?;
        writeln!(file, "g\t2\tA")?;

        let result = load_batch_partitions(file.path());
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(
            err.contains("duplicate sample"),
            "unexpected error: {}",
            err
        );
        Ok(())
    }
}

#[cfg(test)]
mod path_loader_tests {
    use super::*;

    #[test]
    fn load_partition_reports_the_path_on_open_failure() {
        let missing = std::env::temp_dir().join("necom-missing-partition-8a1d.tsv");
        let err = load_partition(&missing, PartitionFormat::Cluster).unwrap_err();
        match err {
            Error::Io { path, .. } => {
                assert_eq!(path.as_deref(), Some(missing.as_path()));
            }
            other => panic!("expected Error::Io, got {other:?}"),
        }
    }

    /// `load_batch_partitions` used to open the file with a bare `?`, so the
    /// error carried no path and read as a bare OS message.
    #[test]
    fn load_batch_partitions_reports_the_path_on_open_failure() {
        let missing = std::env::temp_dir().join("necom-missing-batch-2c47.tsv");
        let err = load_batch_partitions(&missing).unwrap_err();
        match err {
            Error::Io { path, .. } => {
                assert_eq!(path.as_deref(), Some(missing.as_path()));
            }
            other => panic!("expected Error::Io, got {other:?}"),
        }
    }
}

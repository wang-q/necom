//! Flat clustering output formatting.
//!
//! Shared formatting logic for clustering algorithms that produce
//! `Vec<Vec<usize>>` results (DBSCAN, K-Medoids, MCL, Connected Components).
//!
//! The text produced here is a stable output contract: changing column order,
//! column names, or separators is a breaking change.

use crate::error::Error;
use crate::pairmat::MatrixView;

/// Output layout for a clustering result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ClusterFormat {
    /// One line per cluster, members separated by tabs. The representative, when
    /// one is selected, is moved to the first column.
    Cluster,
    /// One `representative<TAB>member` line per member.
    Pair,
}

impl ClusterFormat {
    /// Every format, in the order the command line lists them.
    pub const ALL: [ClusterFormat; 2] = [ClusterFormat::Cluster, ClusterFormat::Pair];

    /// Canonical name, as accepted on the command line.
    pub fn name(self) -> &'static str {
        match self {
            ClusterFormat::Cluster => "cluster",
            ClusterFormat::Pair => "pair",
        }
    }
}

impl std::str::FromStr for ClusterFormat {
    type Err = crate::Error;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "cluster" => Ok(ClusterFormat::Cluster),
            "pair" => Ok(ClusterFormat::Pair),
            _ => Err(crate::Error::UnknownVariant {
                kind: "clustering output format",
                value: s.to_string(),
            }),
        }
    }
}

impl std::fmt::Display for ClusterFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// Sort and format flat clustering results (indices into `names`).
///
/// Members within each cluster are sorted alphabetically by name; clusters
/// are sorted by size (descending) then by first member name. Empty clusters
/// are silently dropped. `rep_fn` selects the representative index for each
/// cluster. For [`ClusterFormat::Pair`], returning `None` skips that cluster.
/// For [`ClusterFormat::Cluster`], the representative is placed in the first
/// column if one is returned.
///
/// Returns the formatted text.
pub fn format_flat_clusters<F>(
    clusters: &mut Vec<Vec<usize>>,
    names: &[String],
    format: ClusterFormat,
    rep_fn: F,
) -> String
where
    F: Fn(&[usize]) -> Option<usize>,
{
    // Sort members within each cluster alphabetically by name.
    for c in clusters.iter_mut() {
        c.sort_by_key(|&idx| &names[idx]);
    }
    // Drop empty clusters so the size/name tie-breaker below never indexes
    // into an empty slice.
    clusters.retain(|c| !c.is_empty());
    // Sort clusters: size desc, then first member name.
    clusters.sort_by(|a, b| match b.len().cmp(&a.len()) {
        std::cmp::Ordering::Equal => names[a[0]].cmp(&names[b[0]]),
        other => other,
    });

    // Rough capacity estimate: one byte per character is a lower bound; the
    // multiplier accounts for tabs/newlines and typical name lengths.
    let total_members: usize = clusters.iter().map(|c| c.len()).sum();
    let mut out = String::with_capacity(total_members * 16);

    match format {
        ClusterFormat::Cluster => {
            for c in clusters {
                let rep_idx = rep_fn(c);
                let mut members: Vec<&str> =
                    c.iter().map(|&idx| names[idx].as_str()).collect();
                if let Some(rep) = rep_idx {
                    // Move the representative to the first column.
                    if let Some(pos) = c.iter().position(|&idx| idx == rep) {
                        if pos > 0 {
                            let rep_name = members.remove(pos);
                            members.insert(0, rep_name);
                        }
                    }
                }
                for (i, name) in members.iter().enumerate() {
                    if i > 0 {
                        out.push('\t');
                    }
                    out.push_str(name);
                }
                out.push('\n');
            }
        }
        ClusterFormat::Pair => {
            for c in clusters.iter() {
                if let Some(rep_idx) = rep_fn(c) {
                    let rep_name = &names[rep_idx];
                    for &member_idx in c {
                        out.push_str(rep_name);
                        out.push('\t');
                        out.push_str(&names[member_idx]);
                        out.push('\n');
                    }
                }
            }
        }
    }
    out
}

/// Representative selection for [`format_flat_clusters_with_rep`].
///
/// A closed set on purpose: this used to be a `&str` where anything other than
/// `"first"` silently meant [`FlatRepMode::Medoid`], so a typo produced valid
/// looking output that answered a different question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum FlatRepMode {
    /// The first member after sorting (alphabetically first by name).
    First,
    /// The member closest to the others by average distance.
    Medoid,
}

impl FlatRepMode {
    /// Every representative mode, in the order the command line lists them.
    ///
    /// `clust` and `cut` build their `--rep` values from this, so a new mode
    /// reaches the CLI without a second edit; a hand-written list used to omit
    /// the third one silently.
    pub const ALL: [FlatRepMode; 2] = [FlatRepMode::First, FlatRepMode::Medoid];

    /// Name as accepted on the command line.
    pub fn name(self) -> &'static str {
        match self {
            FlatRepMode::First => "first",
            FlatRepMode::Medoid => "medoid",
        }
    }
}

impl std::str::FromStr for FlatRepMode {
    type Err = Error;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "first" => Ok(FlatRepMode::First),
            "medoid" => Ok(FlatRepMode::Medoid),
            _ => Err(Error::UnknownVariant {
                kind: "representative mode",
                value: s.to_string(),
            }),
        }
    }
}

impl std::fmt::Display for FlatRepMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// Format flat clusters with representative selection.
///
/// Wrapper around [`format_flat_clusters`] that picks the representative
/// strategy from `rep`. `find_max` is forwarded to
/// [`find_medoid`](crate::clust::find_medoid) (`true` for similarity matrices,
/// `false` for distance matrices).
pub fn format_flat_clusters_with_rep<M>(
    clusters: &mut Vec<Vec<usize>>,
    names: &[String],
    matrix: &M,
    rep: FlatRepMode,
    find_max: bool,
    format: ClusterFormat,
) -> String
where
    M: MatrixView,
{
    match rep {
        FlatRepMode::First => {
            format_flat_clusters(clusters, names, format, |c| c.first().copied())
        }
        FlatRepMode::Medoid => format_flat_clusters(clusters, names, format, |c| {
            crate::clust::find_medoid(matrix, c, find_max)
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pairmat::NamedMatrix;

    #[test]
    fn test_format_flat_clusters_rep_at_last_position() {
        // Members are sorted alphabetically by name: A(0), B(1), C(2).
        // Choose C as representative so it starts at the last position.
        let mut clusters = vec![vec![2, 1, 0]];
        let names = vec!["A".to_string(), "B".to_string(), "C".to_string()];

        let out =
            format_flat_clusters(&mut clusters, &names, ClusterFormat::Cluster, |c| {
                c.iter().find(|&&idx| idx == 2).copied()
            });

        assert_eq!(out, "C\tA\tB\n");
    }

    #[test]
    fn test_flat_rep_mode_from_str_and_display() {
        // Iterating `ALL` (not a hand-written list) is what makes a forgotten
        // `ALL` entry show up: `--rep` is built from it, so a mode missing there
        // is unreachable from the command line.
        for mode in FlatRepMode::ALL {
            assert_eq!(mode.name().parse::<FlatRepMode>().unwrap(), mode);
            assert_eq!(mode.to_string(), mode.name());
        }
        let mut names: Vec<&str> = FlatRepMode::ALL.iter().map(|m| m.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), FlatRepMode::ALL.len(), "duplicate in ALL");
        assert_eq!(
            "FIRST".parse::<FlatRepMode>().unwrap(),
            FlatRepMode::First,
            "parsing is case-insensitive, like the other mode enums"
        );
        let err = "firstt".parse::<FlatRepMode>().unwrap_err().to_string();
        assert!(
            err.contains("unknown representative mode"),
            "a typo must not fall back to medoid, got: {err}"
        );
    }

    #[test]
    fn test_format_flat_clusters_with_rep_uses_each_mode() {
        // 0=A, 1=B, 2=C. A is far from both, so the medoid is B while the
        // first member is A: the two modes must disagree here.
        let names = vec!["A".to_string(), "B".to_string(), "C".to_string()];
        let mut matrix = NamedMatrix::new(names.clone()).unwrap();
        matrix.set_by_name("A", "B", 5.0).unwrap();
        matrix.set_by_name("A", "C", 6.0).unwrap();
        matrix.set_by_name("B", "C", 0.1).unwrap();

        let mut clusters = vec![vec![0, 1, 2]];
        let first = format_flat_clusters_with_rep(
            &mut clusters,
            &names,
            &matrix,
            FlatRepMode::First,
            false,
            ClusterFormat::Pair,
        );
        let medoid = format_flat_clusters_with_rep(
            &mut clusters,
            &names,
            &matrix,
            FlatRepMode::Medoid,
            false,
            ClusterFormat::Pair,
        );

        assert!(first.starts_with("A\t"), "first: {first}");
        assert!(medoid.starts_with("B\t"), "medoid: {medoid}");
    }

    #[test]
    fn test_format_flat_clusters_pair() {
        let mut clusters = vec![vec![0, 1]];
        let names = vec!["A".to_string(), "B".to_string()];

        let out =
            format_flat_clusters(&mut clusters, &names, ClusterFormat::Pair, |c| {
                c.first().copied()
            });

        assert_eq!(out, "A\tA\nA\tB\n");
    }

    #[test]
    fn test_cluster_format_from_str_and_display() {
        // The format is a closed set now, so an unknown name fails at parse
        // time instead of halfway through writing output.
        assert_eq!(
            "cluster".parse::<ClusterFormat>().unwrap(),
            ClusterFormat::Cluster
        );
        assert_eq!(
            "PAIR".parse::<ClusterFormat>().unwrap(),
            ClusterFormat::Pair
        );
        assert!("unknown".parse::<ClusterFormat>().is_err());

        assert_eq!(ClusterFormat::Cluster.to_string(), "cluster");
        assert_eq!(ClusterFormat::Pair.to_string(), "pair");
        assert_eq!(ClusterFormat::ALL.len(), 2);
    }

    #[test]
    fn test_format_flat_clusters_multiple_ordering() {
        // Two clusters of different sizes: larger cluster must come first.
        let mut clusters = vec![vec![0, 1], vec![2, 3, 4]];
        let names = vec![
            "A".to_string(),
            "B".to_string(),
            "C".to_string(),
            "D".to_string(),
            "E".to_string(),
        ];

        let out =
            format_flat_clusters(&mut clusters, &names, ClusterFormat::Cluster, |_| {
                None
            });
        // Larger cluster (C,D,E) first, then smaller (A,B).
        assert_eq!(out, "C\tD\tE\nA\tB\n");

        // Two clusters of equal size: order by first member name ascending.
        let mut clusters = vec![vec![2, 3], vec![0, 1]];
        let out =
            format_flat_clusters(&mut clusters, &names, ClusterFormat::Cluster, |_| {
                None
            });
        // After member sort: cluster [2,3] -> [C,D], cluster [0,1] -> [A,B].
        // Equal size, so order by first member name: A < C, so [A,B] comes first.
        assert_eq!(out, "A\tB\nC\tD\n");
    }

    #[test]
    fn test_format_flat_clusters_no_rep_cluster() {
        // rep_fn returns None: members stay in alphabetical order, no rep moved to front.
        let mut clusters = vec![vec![2, 0, 1]];
        let names = vec!["A".to_string(), "B".to_string(), "C".to_string()];

        let out =
            format_flat_clusters(&mut clusters, &names, ClusterFormat::Cluster, |_| {
                None
            });
        // Members sorted alphabetically: A, B, C (no representative promoted).
        assert_eq!(out, "A\tB\tC\n");
    }

    #[test]
    fn test_format_flat_clusters_no_rep_pair() {
        // rep_fn returns None: cluster is skipped entirely in pair format.
        let mut clusters = vec![vec![0, 1], vec![2, 3]];
        let names = vec![
            "A".to_string(),
            "B".to_string(),
            "C".to_string(),
            "D".to_string(),
        ];

        // Return Some only for the second cluster ([2,3] -> C,D after sort).
        let out =
            format_flat_clusters(&mut clusters, &names, ClusterFormat::Pair, |c| {
                if c.contains(&2) {
                    Some(c[0])
                } else {
                    None
                }
            });
        // Only the second cluster is emitted; first is skipped.
        assert_eq!(out, "C\tC\nC\tD\n");
    }

    #[test]
    fn test_format_flat_clusters_ignores_empty_clusters() {
        // Empty clusters must be dropped rather than causing a panic when the
        // size/name tie-breaker indexes into an empty slice.
        let mut clusters = vec![vec![], vec![2, 0], vec![], vec![1, 3]];
        let names = vec![
            "A".to_string(),
            "B".to_string(),
            "C".to_string(),
            "D".to_string(),
        ];

        let out =
            format_flat_clusters(&mut clusters, &names, ClusterFormat::Cluster, |_| {
                None
            });

        // After dropping empties and sorting: [A,C] (A first) then [B,D] (B first).
        assert_eq!(out, "A\tC\nB\tD\n");
        // The input vector should have been modified in place.
        assert_eq!(clusters.len(), 2);
    }
}

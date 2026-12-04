use super::LabelMap;
use crate::error::{Error, Result};
use crate::feature::FeatureVector;
use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader};
use std::path::Path;

/// Penalty applied in Wemmert-Gancarski when a point coincides with another
/// centroid (inter-cluster distance collapses to zero).
const WG_COINCIDENT_PENALTY: f64 = 10.0;

/// Represents a set of coordinates for items: Item -> Vector
#[derive(Debug, Clone)]
pub struct Coordinates {
    data: BTreeMap<String, Vec<f64>>,
    dim: usize,
}

impl Coordinates {
    /// Construct a `Coordinates` from a name-to-vector map.
    ///
    /// Validates that every vector has the same dimension so that downstream
    /// Euclidean-distance calculations cannot silently truncate mismatched
    /// lengths.
    ///
    /// # Errors
    ///
    /// Returns an error if two vectors differ in length.
    pub fn new(data: HashMap<String, Vec<f64>>) -> Result<Self> {
        let dim = data.values().next().map(|v| v.len()).unwrap_or(0);
        for (name, vec) in &data {
            if vec.len() != dim {
                log::debug!("sample {name} has {} values, expected {dim}", vec.len());
                return Err(Error::DimensionMismatch {
                    expected: dim,
                    actual: vec.len(),
                });
            }
        }
        Ok(Self {
            data: data.into_iter().collect(),
            dim,
        })
    }

    /// Borrow the underlying name-to-vector map.
    ///
    /// The map is a `BTreeMap`, so iteration is ordered by sample name.
    pub fn data(&self) -> &BTreeMap<String, Vec<f64>> {
        &self.data
    }

    /// Coordinate dimensionality (number of features per sample).
    pub fn dim(&self) -> usize {
        self.dim
    }

    /// Returns true if the named sample is present.
    pub fn contains(&self, item: &str) -> bool {
        self.data.contains_key(item)
    }

    /// Load coordinates from a reader.
    /// Format: Name `tab` Val1 `tab` Val2 `tab` Val3 ... (pure TSV)
    ///
    /// Blank lines and lines starting with `#` are skipped.
    ///
    /// # Errors
    ///
    /// Returns an error if the reader fails, if a row does not match
    /// `Name<tab>Val1<tab>Val2...`, if a value is not a finite number, if a
    /// sample name repeats, if the input holds no data row, or if the rows
    /// disagree on dimension.
    pub fn from_reader<R: BufRead>(reader: R) -> Result<Self> {
        let mut data = HashMap::new();
        let mut dim = 0;
        // 1-based row number for user-facing error messages, counting only
        // successfully parsed data rows (leading comments/blanks are skipped).
        let mut data_line_no = 1;

        for line in reader.lines() {
            let line = line?;
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }

            // Only support FeatureVector format: name \t v1 \t v2 \t v3 (pure TSV)
            let fv = FeatureVector::parse(&line)
                .map_err(|e| e.context(format!("coordinate data row {data_line_no}")))?;
            if !fv.name().is_empty() {
                let vec: Vec<f64> = fv.list().iter().map(|&v| v as f64).collect();
                if vec.iter().any(|v| !v.is_finite()) {
                    return Err(Error::Malformed {
                        kind: "coordinate row",
                        message: format!(
                            "row {} ({}) holds a non-finite value (NaN/Inf)",
                            data_line_no,
                            fv.name()
                        ),
                    });
                }
                // Initialize dim on the first data row (not line index), so that
                // leading comment/blank lines do not cause false "inconsistent
                // dimensions" errors.
                if dim == 0 {
                    dim = vec.len();
                } else if vec.len() != dim {
                    return Err(Error::Malformed {
                        kind: "coordinate row",
                        message: format!(
                            "row {} ({}) has {} values, expected {dim}",
                            data_line_no,
                            fv.name(),
                            vec.len()
                        ),
                    });
                }
                if data.contains_key(fv.name()) {
                    return Err(Error::DuplicateName {
                        kind: "sample",
                        name: fv.name().to_string(),
                    });
                }
                data.insert(fv.name().to_string(), vec);
                data_line_no += 1;
            } else {
                return Err(Error::Malformed {
                    kind: "coordinate row",
                    message: format!(
                        "row {data_line_no} has no sample name: expected 'Name<tab>Val1<tab>Val2...'"
                    ),
                });
            }
        }

        if data.is_empty() {
            return Err(Error::Malformed {
                kind: "coordinate data",
                message: "no rows found".to_string(),
            });
        }

        Coordinates::new(data)
    }

    /// Load coordinates from a FeatureVector file.
    ///
    /// # Errors
    ///
    /// Returns an error if the file cannot be opened or read, or for any reason
    /// listed on [`Coordinates::from_reader`].
    pub fn from_path<P: AsRef<Path>>(path: P) -> Result<Self> {
        let file = crate::error::open(path.as_ref())?;
        Self::from_reader(BufReader::new(file))
    }
}

/// One cluster's centroid and its members.
///
/// Every centroid-based index below starts from this pair; [`cluster_stats`]
/// builds it once so the grouping and averaging code is written once rather
/// than six times.
struct ClusterStat<'a> {
    members: Vec<&'a String>,
    centroid: Vec<f64>,
}

impl ClusterStat<'_> {
    /// Sum of distances from the members to their own centroid.
    fn sum_distance(&self, coords: &Coordinates) -> Option<f64> {
        self.members
            .iter()
            .map(|item| {
                coords
                    .data
                    .get(*item)
                    .map(|vec| euclidean_dist(vec, &self.centroid))
            })
            .sum()
    }

    /// Sum of squared distances from the members to their own centroid.
    fn sum_sq_distance(&self, coords: &Coordinates) -> Option<f64> {
        self.members
            .iter()
            .map(|item| {
                coords
                    .data
                    .get(*item)
                    .map(|vec| euclidean_dist(vec, &self.centroid).powi(2))
            })
            .sum()
    }

    /// Mean distance from the members to their own centroid (the scatter).
    fn mean_intra_distance(&self, coords: &Coordinates) -> Option<f64> {
        if self.members.is_empty() {
            return None;
        }
        Some(self.sum_distance(coords)? / self.members.len() as f64)
    }
}

/// Mean of `members`.
fn centroid_of(members: &[&String], coords: &Coordinates) -> Option<Vec<f64>> {
    if members.is_empty() {
        return None;
    }
    let mut centroid = vec![0.0; coords.dim];
    for item in members {
        let vec = coords.data.get(*item)?;
        for (d, val) in vec.iter().enumerate() {
            centroid[d] += val;
        }
    }
    let n = members.len() as f64;
    for val in centroid.iter_mut() {
        *val /= n;
    }
    Some(centroid)
}

/// Group `partition` by cluster and compute every cluster's centroid.
///
/// `None` when a partition sample is missing from `coords`: each index treats
/// that as "not reportable" rather than scoring a partial partition.
fn cluster_stats<'a>(
    partition: &'a LabelMap,
    coords: &Coordinates,
) -> Option<Vec<ClusterStat<'a>>> {
    let mut groups: HashMap<u32, Vec<&String>> = HashMap::new();
    for (item, &cluster_id) in partition {
        if !coords.data.contains_key(item) {
            return None;
        }
        groups.entry(cluster_id).or_default().push(item);
    }
    groups
        .into_values()
        .map(|members| {
            let centroid = centroid_of(&members, coords)?;
            Some(ClusterStat { members, centroid })
        })
        .collect()
}

/// Centroid of every item in `partition`, in the partition's own iteration
/// order so the sum matches a single pass over the partition.
fn global_centroid(partition: &LabelMap, coords: &Coordinates) -> Option<Vec<f64>> {
    let n = partition.len();
    if n == 0 {
        return None;
    }
    let mut sum = vec![0.0; coords.dim];
    for item in partition.keys() {
        let vec = coords.data.get(item)?;
        for (d, val) in vec.iter().enumerate() {
            sum[d] += val;
        }
    }
    let n = n as f64;
    for val in sum.iter_mut() {
        *val /= n;
    }
    Some(sum)
}

/// Calculate Davies-Bouldin Index
///
/// The score is defined as the average similarity measure of each cluster with its most similar cluster,
/// where similarity is the ratio of within-cluster distances to between-cluster distances.
///
/// The minimum score is zero, with lower values indicating better clustering.
///
/// Returns `None` when the score cannot be reported: when a partition sample is
/// missing from `coords`, when there are fewer than two clusters (the index is
/// undefined), or when two cluster centroids coincide while their scatter is
/// non-zero (the ratio diverges).
pub fn davies_bouldin_score(partition: &LabelMap, coords: &Coordinates) -> Option<f64> {
    let stats = cluster_stats(partition, coords)?;
    if stats.len() < 2 {
        // The index is undefined for fewer than two clusters.
        return None;
    }

    // Scatter is used by every (i, j) pair, so compute it once per cluster
    // rather than once per comparison.
    let scatters: Vec<f64> = stats
        .iter()
        .map(|stat| stat.mean_intra_distance(coords))
        .collect::<Option<Vec<_>>>()?;

    // DB = 1/k * sum_{i} max_{j!=i} ( (s_i + s_j) / d(c_i, c_j) )
    let mut total_db = 0.0;

    for (i, stat_i) in stats.iter().enumerate() {
        let mut max_r = 0.0; // R_ij is always >= 0

        for (j, stat_j) in stats.iter().enumerate() {
            if i == j {
                continue;
            }

            let dist_centroids = euclidean_dist(&stat_i.centroid, &stat_j.centroid);

            // If centroids overlap perfectly, R_ij diverges unless both
            // clusters are also perfectly compact (scatter zero), in which case
            // the ratio is a well-defined 0.
            let r_ij = if dist_centroids == 0.0 {
                if scatters[i] + scatters[j] == 0.0 {
                    0.0
                } else {
                    return None;
                }
            } else {
                (scatters[i] + scatters[j]) / dist_centroids
            };

            if r_ij > max_r {
                max_r = r_ij;
            }
        }
        total_db += max_r;
    }

    Some(total_db / stats.len() as f64)
}

/// Calculate Calinski-Harabasz Index
///
/// The score is defined as ratio between the within-cluster dispersion and
/// the between-cluster dispersion.
///
/// CH = (BGSS / (K - 1)) / (WGSS / (N - K))
///
/// Where:
/// - BGSS: Between-Group Sum of Squares (dispersion of cluster centroids from global centroid)
/// - WGSS: Within-Group Sum of Squares (dispersion of points from their cluster centroids)
///
/// Higher values indicate better clustering.
///
/// Returns `None` when the score cannot be reported: when a partition sample is
/// missing from `coords`, when there are fewer than two clusters or not enough
/// samples, or when the within-group scatter is zero (all points coincide with
/// their centroid), which makes the ratio divergent or undefined.
pub fn calinski_harabasz_score(
    partition: &LabelMap,
    coords: &Coordinates,
) -> Option<f64> {
    let stats = cluster_stats(partition, coords)?;
    let n_clusters = stats.len();
    let n_samples = partition.len();

    if n_clusters < 2 || n_samples <= n_clusters {
        return None;
    }

    let global = global_centroid(partition, coords)?;

    // BGSS = sum_k n_k * ||C_k - C||^2, WGSS = sum_k sum_{x in C_k} ||x - C_k||^2
    let mut bgss = 0.0;
    let mut wgss = 0.0;

    for stat in &stats {
        let n_members = stat.members.len() as f64;
        bgss += n_members * euclidean_dist(&stat.centroid, &global).powi(2);
        wgss += stat.sum_sq_distance(coords)?;
    }

    if wgss == 0.0 {
        // Zero within-group scatter makes the ratio divergent (separated
        // clusters) or undefined (all points identical). Neither is reportable.
        None
    } else {
        Some(
            (bgss / (n_clusters as f64 - 1.0))
                / (wgss / (n_samples as f64 - n_clusters as f64)),
        )
    }
}

/// Calculate PBM Index (Pakhira, Bandyopadhyay, Maulik, 2004)
///
/// PBM = ( 1/K * E_T / E_W * D_B )^2
///
/// Where:
/// - K: Number of clusters
/// - E_T: Sum of distances of all points to the global centroid (Total Scatter)
/// - E_W: Sum of within-cluster distances to centroids (Within-Group Scatter)
/// - D_B: Max distance between cluster centroids
///
/// Higher values indicate better clustering.
///
/// Returns `None` when the score cannot be reported: when a partition sample is
/// missing from `coords`, when there are fewer than two clusters or not enough
/// samples, or when the within-cluster scatter is zero (the ratio diverges).
pub fn pbm_score(partition: &LabelMap, coords: &Coordinates) -> Option<f64> {
    let stats = cluster_stats(partition, coords)?;
    let k = stats.len();
    let n_samples = partition.len();

    if k < 2 || n_samples <= k {
        return None;
    }

    let global = global_centroid(partition, coords)?;

    // E_T: sum of distances from every point to the global centroid.
    let mut e_t = 0.0;
    for item in partition.keys() {
        let vec = coords.data.get(item)?;
        e_t += euclidean_dist(vec, &global);
    }

    // E_W: sum of distances from every point to its own centroid.
    let mut e_w = 0.0;
    for stat in &stats {
        e_w += stat.sum_distance(coords)?;
    }

    if e_w == 0.0 {
        // Zero within-cluster scatter makes the ratio divergent.
        return None;
    }

    // D_B: max distance between cluster centroids.
    let mut d_b = 0.0;
    for i in 0..stats.len() {
        for j in (i + 1)..stats.len() {
            let d = euclidean_dist(&stats[i].centroid, &stats[j].centroid);
            if d > d_b {
                d_b = d;
            }
        }
    }

    // PBM = ( 1/K * E_T / E_W * D_B )^2
    let term = (1.0 / k as f64) * (e_t / e_w) * d_b;
    Some(term * term)
}

/// Calculate Ball-Hall Index
///
/// BH = 1/K * sum_{k} (1/n_k * sum_{i in C_k} ||M_i - G_k||^2)
///
/// This is the mean of the mean dispersion of each cluster.
/// Lower values indicate more compact clusters.
/// Often used with Elbow method (looking for large difference).
///
/// Returns `None` when a partition sample is missing from `coords` or when the
/// partition is empty (there is no mean to take).
pub fn ball_hall_score(partition: &LabelMap, coords: &Coordinates) -> Option<f64> {
    let stats = cluster_stats(partition, coords)?;
    let k = stats.len();
    if k == 0 {
        return None;
    }

    // Mean of the mean squared dispersion of each cluster.
    let mut sum_mean_dispersion = 0.0;
    for stat in &stats {
        let n_members = stat.members.len() as f64;
        sum_mean_dispersion += stat.sum_sq_distance(coords)? / n_members;
    }

    Some(sum_mean_dispersion / k as f64)
}

fn euclidean_dist(v1: &[f64], v2: &[f64]) -> f64 {
    v1.iter()
        .zip(v2.iter())
        .map(|(a, b)| (a - b).powi(2))
        .sum::<f64>()
        .sqrt()
}

/// Calculate Xie-Beni Index (Xie & Beni, 1991)
///
/// XB = WGSS / (N * min_dist_centroids^2)
///
/// Where:
/// - WGSS: Within-group sum of squares (Compactness)
/// - min_dist_centroids^2: Minimum squared Euclidean distance between cluster centers (Separation)
/// - N: Total number of points
///
/// Lower values indicate better clustering.
///
/// Returns `None` when the score cannot be reported: when a partition sample is
/// missing from `coords`, when there are fewer than two clusters or not enough
/// samples, or when two centroids coincide (the denominator is zero).
pub fn xie_beni_score(partition: &LabelMap, coords: &Coordinates) -> Option<f64> {
    let stats = cluster_stats(partition, coords)?;
    let k = stats.len();
    let n_samples = partition.len();

    if k < 2 || n_samples <= k {
        return None;
    }

    let mut wgss = 0.0;
    for stat in &stats {
        wgss += stat.sum_sq_distance(coords)?;
    }

    // Minimum squared distance between two centroids (the separation term).
    let mut min_sq_dist = f64::INFINITY;
    for i in 0..stats.len() {
        for j in (i + 1)..stats.len() {
            let d2 = euclidean_dist(&stats[i].centroid, &stats[j].centroid).powi(2);
            if d2 < min_sq_dist {
                min_sq_dist = d2;
            }
        }
    }

    if min_sq_dist == 0.0 {
        return None;
    }

    // XB = WGSS / (N * min_sq_dist)
    Some(wgss / (n_samples as f64 * min_sq_dist))
}

/// Calculate Wemmert-Gancarski Index (Wemmert & Gancarski, 2002)
///
/// J = sum_{k=1}^K (n_k / N) * J_k
/// J_k = max(0, 1 - mean(R_k))
/// R_k(x) = ||x - G_k|| / min_{j!=k} ||x - G_j||
///
/// Measures compactness relative to separation for each point.
/// Higher values indicate better clustering (range [0, 1]).
///
/// Returns `None` when a partition sample is missing from `coords`, or when
/// there are fewer than two clusters or not enough samples.
pub fn wemmert_gancarski_score(
    partition: &LabelMap,
    coords: &Coordinates,
) -> Option<f64> {
    let stats = cluster_stats(partition, coords)?;
    let k = stats.len();
    let n_samples = partition.len();

    if k < 2 || n_samples <= k {
        return None;
    }

    let mut weighted_j_sum = 0.0;

    for (idx, stat) in stats.iter().enumerate() {
        let n_members = stat.members.len();
        let mut sum_r = 0.0;

        for item in &stat.members {
            let vec = coords.data.get(*item)?;
            let dist_intra = euclidean_dist(vec, &stat.centroid);

            let mut min_dist_inter = f64::INFINITY;
            for (other_idx, other) in stats.iter().enumerate() {
                if idx == other_idx {
                    continue;
                }
                let d = euclidean_dist(vec, &other.centroid);
                if d < min_dist_inter {
                    min_dist_inter = d;
                }
            }

            if min_dist_inter > 0.0 {
                sum_r += dist_intra / min_dist_inter;
            } else {
                // Point coincides with another centroid (bad separation).
                sum_r += WG_COINCIDENT_PENALTY;
            }
        }

        let mean_r = sum_r / n_members as f64;
        let j_k = (1.0 - mean_r).max(0.0);

        weighted_j_sum += (n_members as f64 / n_samples as f64) * j_k;
    }

    Some(weighted_j_sum)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_path_reports_the_path_on_open_failure() {
        let missing = std::env::temp_dir().join("necom-missing-coords-4f7c.tsv");
        let err = Coordinates::from_path(&missing).unwrap_err();
        match err {
            Error::Io { path, .. } => {
                assert_eq!(path.as_deref(), Some(missing.as_path()));
            }
            other => panic!("expected Error::Io, got {other:?}"),
        }
    }
}

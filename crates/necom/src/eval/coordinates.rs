use super::LabelMap;
use crate::error::{Error, Result};
use crate::feature::FeatureVector;
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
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
        let path = path.as_ref();
        let file = File::open(path).map_err(|source| Error::Io {
            path: Some(path.to_path_buf()),
            source,
        })?;
        Self::from_reader(BufReader::new(file))
    }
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
    // 1. Group items by cluster
    let mut clusters: HashMap<u32, Vec<&String>> = HashMap::new();
    for (item, &cluster_id) in partition {
        if !coords.data.contains_key(item) {
            return None;
        }
        clusters.entry(cluster_id).or_default().push(item);
    }

    let n_clusters = clusters.len();
    if n_clusters < 2 {
        // The index is undefined for fewer than two clusters.
        return None;
    }

    // 2. Calculate Centroids and Scatter (Average Intra-cluster Distance)
    struct ClusterStat {
        centroid: Vec<f64>,
        scatter: f64,
    }

    let mut stats: Vec<ClusterStat> = Vec::with_capacity(n_clusters);

    for members in clusters.values() {
        let n_members = members.len();
        if n_members == 0 {
            continue;
        }

        // Calculate Centroid
        let mut centroid = vec![0.0; coords.dim];
        for item in members {
            let vec = coords.data.get(*item)?;
            for (d, val) in vec.iter().enumerate() {
                centroid[d] += val;
            }
        }
        for val in centroid.iter_mut() {
            *val /= n_members as f64;
        }

        // Calculate Scatter (Average distance to centroid)
        let mut sum_dist = 0.0;
        for item in members {
            let vec = coords.data.get(*item)?;
            sum_dist += euclidean_dist(vec, &centroid);
        }
        let scatter = sum_dist / n_members as f64;

        stats.push(ClusterStat { centroid, scatter });
    }

    // 3. Calculate DB Index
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
                if stat_i.scatter + stat_j.scatter == 0.0 {
                    0.0
                } else {
                    return None;
                }
            } else {
                (stat_i.scatter + stat_j.scatter) / dist_centroids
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
    // 1. Group items by cluster
    let mut clusters: HashMap<u32, Vec<&String>> = HashMap::new();
    let mut all_items = Vec::new();
    for (item, &cluster_id) in partition {
        if !coords.data.contains_key(item) {
            return None;
        }
        clusters.entry(cluster_id).or_default().push(item);
        all_items.push(item);
    }

    let n_clusters = clusters.len();
    let n_samples = all_items.len();

    if n_clusters < 2 || n_samples <= n_clusters {
        return None;
    }

    // 2. Calculate Global Centroid
    let mut global_centroid = vec![0.0; coords.dim];
    for item in &all_items {
        let vec = coords.data.get(*item)?;
        for (d, val) in vec.iter().enumerate() {
            global_centroid[d] += val;
        }
    }
    for val in global_centroid.iter_mut() {
        *val /= n_samples as f64;
    }

    // 3. Calculate BGSS and WGSS
    let mut bgss = 0.0;
    let mut wgss = 0.0;

    for members in clusters.values() {
        let n_members = members.len();
        if n_members == 0 {
            continue;
        }

        // Cluster Centroid
        let mut cluster_centroid = vec![0.0; coords.dim];
        for item in members {
            let vec = coords.data.get(*item)?;
            for (d, val) in vec.iter().enumerate() {
                cluster_centroid[d] += val;
            }
        }
        for val in cluster_centroid.iter_mut() {
            *val /= n_members as f64;
        }

        // BGSS contribution: n_k * ||C_k - C||^2
        let dist_to_global = euclidean_dist(&cluster_centroid, &global_centroid);
        bgss += n_members as f64 * dist_to_global.powi(2);

        // WGSS contribution: sum ||x - C_k||^2
        for item in members {
            let vec = coords.data.get(*item)?;
            wgss += euclidean_dist(vec, &cluster_centroid).powi(2);
        }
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
    // 1. Group items by cluster
    let mut clusters: HashMap<u32, Vec<&String>> = HashMap::new();
    let mut all_items = Vec::new();
    for (item, &cluster_id) in partition {
        if !coords.data.contains_key(item) {
            return None;
        }
        clusters.entry(cluster_id).or_default().push(item);
        all_items.push(item);
    }

    let k = clusters.len();
    let n_samples = all_items.len();

    if k < 2 || n_samples <= k {
        return None;
    }

    // 2. Calculate Global Centroid
    let mut global_centroid = vec![0.0; coords.dim];
    for item in &all_items {
        let vec = coords.data.get(*item)?;
        for (d, val) in vec.iter().enumerate() {
            global_centroid[d] += val;
        }
    }
    for val in global_centroid.iter_mut() {
        *val /= n_samples as f64;
    }

    // 3. Calculate E_T (Total Scatter)
    let mut e_t = 0.0;
    for item in &all_items {
        let vec = coords.data.get(*item)?;
        e_t += euclidean_dist(vec, &global_centroid);
    }

    // 4. Calculate E_W and Centroids
    let mut e_w = 0.0;
    let mut centroids: Vec<Vec<f64>> = Vec::with_capacity(k);

    for members in clusters.values() {
        let n_members = members.len();
        if n_members == 0 {
            continue;
        }

        // Cluster Centroid
        let mut cluster_centroid = vec![0.0; coords.dim];
        for item in members {
            let vec = coords.data.get(*item)?;
            for (d, val) in vec.iter().enumerate() {
                cluster_centroid[d] += val;
            }
        }
        for val in cluster_centroid.iter_mut() {
            *val /= n_members as f64;
        }

        // E_W contribution
        for item in members {
            let vec = coords.data.get(*item)?;
            e_w += euclidean_dist(vec, &cluster_centroid);
        }

        centroids.push(cluster_centroid);
    }

    if e_w == 0.0 {
        // Zero within-cluster scatter makes the ratio divergent.
        return None;
    }

    // 5. Calculate D_B (Max distance between centroids)
    let mut d_b = 0.0;
    for i in 0..centroids.len() {
        for j in i + 1..centroids.len() {
            let d = euclidean_dist(&centroids[i], &centroids[j]);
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
    // 1. Group items by cluster
    let mut clusters: HashMap<u32, Vec<&String>> = HashMap::new();
    for (item, &cluster_id) in partition {
        if !coords.data.contains_key(item) {
            return None;
        }
        clusters.entry(cluster_id).or_default().push(item);
    }

    let k = clusters.len();
    if k == 0 {
        return None;
    }

    let mut sum_mean_dispersion = 0.0;

    for members in clusters.values() {
        let n_members = members.len();
        if n_members == 0 {
            continue;
        }

        // Cluster Centroid
        let mut cluster_centroid = vec![0.0; coords.dim];
        for item in members {
            let vec = coords.data.get(*item)?;
            for (d, val) in vec.iter().enumerate() {
                cluster_centroid[d] += val;
            }
        }
        for val in cluster_centroid.iter_mut() {
            *val /= n_members as f64;
        }

        // Sum of squared distances
        let mut sum_sq_dist = 0.0;
        for item in members {
            let vec = coords.data.get(*item)?;
            sum_sq_dist += euclidean_dist(vec, &cluster_centroid).powi(2);
        }

        sum_mean_dispersion += sum_sq_dist / n_members as f64;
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
    // 1. Group items by cluster
    let mut clusters: HashMap<u32, Vec<&String>> = HashMap::new();
    let mut all_items = Vec::new();
    for (item, &cluster_id) in partition {
        if !coords.data.contains_key(item) {
            return None;
        }
        clusters.entry(cluster_id).or_default().push(item);
        all_items.push(item);
    }

    let k = clusters.len();
    let n_samples = all_items.len();

    if k < 2 || n_samples <= k {
        return None;
    }

    // 2. Calculate WGSS and Centroids
    let mut wgss = 0.0;
    let mut centroids: Vec<Vec<f64>> = Vec::with_capacity(k);

    for members in clusters.values() {
        let n_members = members.len();
        if n_members == 0 {
            continue;
        }

        // Cluster Centroid
        let mut cluster_centroid = vec![0.0; coords.dim];
        for item in members {
            let vec = coords.data.get(*item)?;
            for (d, val) in vec.iter().enumerate() {
                cluster_centroid[d] += val;
            }
        }
        for val in cluster_centroid.iter_mut() {
            *val /= n_members as f64;
        }

        // WGSS contribution
        for item in members {
            let vec = coords.data.get(*item)?;
            wgss += euclidean_dist(vec, &cluster_centroid).powi(2);
        }

        centroids.push(cluster_centroid);
    }

    // 3. Calculate Min Squared Distance between Centroids
    let mut min_sq_dist = f64::INFINITY;
    for i in 0..centroids.len() {
        for j in i + 1..centroids.len() {
            let d2 = euclidean_dist(&centroids[i], &centroids[j]).powi(2);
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
    // 1. Group items by cluster
    let mut clusters: HashMap<u32, Vec<&String>> = HashMap::new();
    let mut all_items = Vec::new();
    for (item, &cluster_id) in partition {
        if !coords.data.contains_key(item) {
            return None;
        }
        clusters.entry(cluster_id).or_default().push(item);
        all_items.push(item);
    }

    let k = clusters.len();
    let n_samples = all_items.len();

    if k < 2 || n_samples <= k {
        return None;
    }

    // 2. Calculate Centroids
    // Each entry pairs the centroid with the member list it was built from, so
    // step 3 never has to look a cluster up again by id.
    let mut centroids: Vec<(Vec<f64>, &Vec<&String>)> = Vec::with_capacity(k);

    for members in clusters.values() {
        let n_members = members.len();
        if n_members == 0 {
            continue;
        }
        let mut cluster_centroid = vec![0.0; coords.dim];
        for item in members {
            let vec = coords.data.get(*item)?;
            for (d, val) in vec.iter().enumerate() {
                cluster_centroid[d] += val;
            }
        }
        for val in cluster_centroid.iter_mut() {
            *val /= n_members as f64;
        }
        centroids.push((cluster_centroid, members));
    }

    // 3. Calculate J
    let mut weighted_j_sum = 0.0;

    for (idx, (current_centroid, members)) in centroids.iter().enumerate() {
        let n_members = members.len();
        let mut sum_r = 0.0;

        for item in members.iter() {
            let vec = coords.data.get(*item)?;
            let dist_intra = euclidean_dist(vec, current_centroid);

            // Find min dist to other centroids
            let mut min_dist_inter = f64::INFINITY;
            for (other_idx, (other_centroid, _)) in centroids.iter().enumerate() {
                if idx == other_idx {
                    continue;
                }
                let d = euclidean_dist(vec, other_centroid);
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

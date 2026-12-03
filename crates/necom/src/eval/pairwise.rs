use super::LabelMap;
use crate::error::{Error, Result};
use std::collections::HashMap;

/// Pairwise clustering evaluation metrics.
///
/// The struct is `#[non_exhaustive]` so that a new metric can be added without
/// breaking downstream code. Build one with [`Metrics::default`] and assign the
/// fields you need; struct literals are not available to other crates.
///
/// A metric that was not computed is `None`; the text output renders those as
/// `NA`. Because `Option<f64>` compares structurally, two results computed from
/// the same input are equal under the derived `PartialEq` — which `NaN` fields
/// could never be.
#[derive(Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct Metrics {
    /// Adjusted Rand Index
    pub ari: Option<f64>,
    /// Adjusted Mutual Information
    pub ami: Option<f64>,
    /// Homogeneity (each cluster contains only members of a single class)
    pub homogeneity: Option<f64>,
    /// Completeness (all members of a given class are assigned to the same cluster)
    pub completeness: Option<f64>,
    /// V-Measure (harmonic mean of homogeneity and completeness)
    pub v_measure: Option<f64>,
    /// Fowlkes-Mallows Index (geometric mean of precision and recall)
    pub fmi: Option<f64>,
    /// Normalized Mutual Information
    pub nmi: Option<f64>,
    /// Mutual Information
    pub mi: Option<f64>,
    /// Rand Index
    pub ri: Option<f64>,
    /// Jaccard Index
    pub jaccard: Option<f64>,
    /// Precision (Pair-wise)
    pub precision: Option<f64>,
    /// Recall (Pair-wise)
    pub recall: Option<f64>,
}

/// Evaluates two partitions that must label exactly the same samples.
///
/// `p1` is treated as the candidate/predicted clustering and `p2` as the
/// reference/true clustering. This matters for asymmetric metrics such as
/// homogeneity and completeness.
///
/// # Examples
///
/// ```
/// use necom::eval::{evaluate, LabelMap};
///
/// // {A, B} | {C, D} on both sides, but the second side splits C from D.
/// let pred: LabelMap = [("A", 0), ("B", 0), ("C", 0), ("D", 1)]
///     .into_iter()
///     .map(|(name, id)| (name.to_string(), id))
///     .collect();
/// let truth: LabelMap = [("A", 0), ("B", 0), ("C", 1), ("D", 1)]
///     .into_iter()
///     .map(|(name, id)| (name.to_string(), id))
///     .collect();
///
/// let metrics = evaluate(&pred, &truth)?;
/// assert_eq!(metrics.ari, Some(0.0)); // one pair moved, no net agreement
/// assert_eq!(metrics.jaccard, Some(0.25)); // 1 shared pair out of 4
/// # Ok::<(), necom::Error>(())
/// ```
///
/// # Errors
///
/// Returns an error when the two partitions do not label exactly the same
/// sample set: that is an input mismatch, not a metric that cannot be computed.
/// Use [`evaluate_overlap`] to evaluate over the samples both partitions share.
pub fn evaluate(p1: &LabelMap, p2: &LabelMap) -> Result<Metrics> {
    let mut only1: Vec<&str> = p1
        .keys()
        .filter(|k| !p2.contains_key(*k))
        .map(String::as_str)
        .collect();
    let mut only2: Vec<&str> = p2
        .keys()
        .filter(|k| !p1.contains_key(*k))
        .map(String::as_str)
        .collect();

    if !only1.is_empty() || !only2.is_empty() {
        // HashMap iteration order is unspecified; sort so the message is stable.
        only1.sort_unstable();
        only2.sort_unstable();
        let mut parts = Vec::new();
        if !only1.is_empty() {
            parts.push(format!(
                "{} only in p1 ({})",
                only1.len(),
                sample_list(&only1)
            ));
        }
        if !only2.is_empty() {
            parts.push(format!(
                "{} only in p2 ({})",
                only2.len(),
                sample_list(&only2)
            ));
        }
        return Err(Error::InputMismatch(format!(
            "sample sets differ: {}",
            parts.join("; ")
        )));
    }

    let keys: Vec<&String> = p1.keys().collect();
    evaluate_on(p1, p2, &keys)
}

/// Evaluates two partitions over the samples they share.
///
/// # Errors
///
/// Returns an error when the two partitions share no sample at all: "no common
/// samples" is an input problem, not a metric that cannot be computed.
pub fn evaluate_overlap(p1: &LabelMap, p2: &LabelMap) -> Result<Metrics> {
    let keys: Vec<&String> = p1.keys().filter(|k| p2.contains_key(*k)).collect();
    if keys.is_empty() {
        return Err(Error::InputMismatch(
            "partitions share no samples: nothing to evaluate".to_string(),
        ));
    }
    evaluate_on(p1, p2, &keys)
}

/// Formats up to three sample names for an error message.
fn sample_list(names: &[&str]) -> String {
    const MAX: usize = 3;
    let mut out = names
        .iter()
        .take(MAX)
        .map(|n| format!("'{n}'"))
        .collect::<Vec<_>>()
        .join(", ");
    if names.len() > MAX {
        out.push_str(&format!(", and {} more", names.len() - MAX));
    }
    out
}

/// Computes every metric over `common_keys`, which must be present in both
/// partitions.
fn evaluate_on(
    p1: &LabelMap,
    p2: &LabelMap,
    common_keys: &[&String],
) -> Result<Metrics> {
    let n = common_keys.len();
    if n == 0 {
        return Err(Error::InputMismatch("no samples to evaluate".to_string()));
    }

    // 1. Map labels to 0..A and 0..B
    // We need contiguous integers for the contingency table
    let (labels1, n_clusters_1) = normalize_labels(p1, common_keys)?;
    let (labels2, n_clusters_2) = normalize_labels(p2, common_keys)?;

    // 2. Build Contingency Table
    // Map (u32, u32) -> count
    let mut table: HashMap<(u32, u32), usize> = HashMap::new();
    let mut a_counts: Vec<usize> = vec![0; n_clusters_1];
    let mut b_counts: Vec<usize> = vec![0; n_clusters_2];

    for i in 0..n {
        let u = labels1[i];
        let v = labels2[i];
        *table.entry((u, v)).or_insert(0) += 1;
        a_counts[u as usize] += 1;
        b_counts[v as usize] += 1;
    }

    // 3. Calculate Concordance Matrix
    let concordance = ConcordanceMatrix::calculate(&table, &a_counts, &b_counts, n);

    // 4. Calculate Metrics
    let ari = calculate_ari_from_concordance(&concordance);
    let (homogeneity, completeness, v_measure, mi, nmi) =
        calculate_v_measure_and_mi(&table, &a_counts, &b_counts, n);
    let ami = calculate_ami(&table, &a_counts, &b_counts, n);

    // Set matching metrics
    let ri = concordance.rand_index();
    let jaccard = concordance.jaccard_index();
    let precision = concordance.precision();
    let recall = concordance.recall();
    let fmi = concordance.fowlkes_mallows_index();

    Ok(Metrics {
        ari: Some(ari),
        ami: Some(ami),
        homogeneity: Some(homogeneity),
        completeness: Some(completeness),
        v_measure: Some(v_measure),
        fmi: Some(fmi),
        nmi: Some(nmi),
        mi: Some(mi),
        ri: Some(ri),
        jaccard: Some(jaccard),
        precision: Some(precision),
        recall: Some(recall),
    })
}

struct ConcordanceMatrix {
    tp: f64,  // N_yy (Same cluster in both)
    fn_: f64, // N_yn (Same in P1, Different in P2)
    fp: f64,  // N_ny (Different in P1, Same in P2)
    tn: f64,  // N_nn (Different in both)
    total_pairs: f64,
}

impl ConcordanceMatrix {
    fn calculate(
        table: &HashMap<(u32, u32), usize>,
        a_counts: &[usize],
        b_counts: &[usize],
        n: usize,
    ) -> Self {
        fn binom2(x: usize) -> f64 {
            if x < 2 {
                0.0
            } else {
                (x as f64 * (x as f64 - 1.0)) / 2.0
            }
        }

        let tp: f64 = table.values().map(|&count| binom2(count)).sum();
        let sum_a_2: f64 = a_counts.iter().map(|&count| binom2(count)).sum();
        let sum_b_2: f64 = b_counts.iter().map(|&count| binom2(count)).sum();
        let total_pairs = binom2(n);

        let fp = sum_a_2 - tp;
        let fn_ = sum_b_2 - tp;
        let tn = total_pairs - (tp + fp + fn_);

        ConcordanceMatrix {
            tp,
            fn_,
            fp,
            tn,
            total_pairs,
        }
    }

    fn rand_index(&self) -> f64 {
        if self.total_pairs == 0.0 {
            0.0
        } else {
            (self.tp + self.tn) / self.total_pairs
        }
    }

    fn jaccard_index(&self) -> f64 {
        let denom = self.tp + self.fp + self.fn_;
        if denom == 0.0 {
            // Both partitions are all-singletons (or n < 2): the set of
            // same-cluster pairs is empty in both, so similarity is 1.0.
            1.0
        } else {
            self.tp / denom
        }
    }

    fn precision(&self) -> f64 {
        let denom = self.tp + self.fp;
        if denom == 0.0 {
            // No same-cluster pairs in the predicted partition: perfect
            // precision for all-singletons (or n < 2).
            1.0
        } else {
            self.tp / denom
        }
    }

    fn recall(&self) -> f64 {
        let denom = self.tp + self.fn_;
        if denom == 0.0 {
            // No same-cluster pairs in the reference partition: perfect
            // recall for all-singletons (or n < 2).
            1.0
        } else {
            self.tp / denom
        }
    }

    fn fowlkes_mallows_index(&self) -> f64 {
        let prec = self.precision();
        let rec = self.recall();
        if prec * rec == 0.0 {
            // Only possible when precision and recall are both 0.0, which
            // cannot happen after the all-singletons fix above. Keep the
            // guard for numeric safety.
            0.0
        } else {
            (prec * rec).sqrt()
        }
    }
}

fn calculate_ari_from_concordance(c: &ConcordanceMatrix) -> f64 {
    // ARI = (RI - Expected_RI) / (Max_RI - Expected_RI)
    // Numerator is also: TP - Expected_TP
    // Expected_TP = (sum_a_2 * sum_b_2) / total_pairs
    //             = (TP+FP) * (TP+FN) / total_pairs

    if c.total_pairs == 0.0 {
        return 1.0; // Trivial case (0 or 1 item)
    }

    if c.fp == 0.0 && c.fn_ == 0.0 {
        return 1.0; // Perfect match
    }

    let index = c.tp;
    let sum_a_2 = c.tp + c.fp;
    let sum_b_2 = c.tp + c.fn_;

    let expected_index = (sum_a_2 * sum_b_2) / c.total_pairs;
    let max_index = (sum_a_2 + sum_b_2) / 2.0;

    if max_index - expected_index == 0.0 {
        return 0.0;
    }

    (index - expected_index) / (max_index - expected_index)
}

fn normalize_labels(p: &LabelMap, keys: &[&String]) -> Result<(Vec<u32>, usize)> {
    let mut label_map = HashMap::new();
    let mut new_labels = Vec::with_capacity(keys.len());
    let mut next_id = 0;

    for key in keys {
        let Some(original_label) = p.get(*key) else {
            return Err(Error::InputMismatch(format!(
                "sample '{key}' is missing from this partition"
            )));
        };
        let id = *label_map.entry(original_label).or_insert_with(|| {
            let id = next_id;
            next_id += 1;
            id
        });
        new_labels.push(id);
    }
    Ok((new_labels, next_id as usize))
}

fn calculate_v_measure_and_mi(
    table: &HashMap<(u32, u32), usize>,
    a_counts: &[usize],
    b_counts: &[usize],
    n: usize,
) -> (f64, f64, f64, f64, f64) {
    if n == 0 {
        return (0.0, 0.0, 0.0, 0.0, 0.0);
    }
    let n_f = n as f64;

    // Entropy H(U) = - sum (a_i/N) log (a_i/N)
    let h_a = entropy(a_counts, n_f);
    let h_b = entropy(b_counts, n_f);

    // Mutual Information MI(U, V)
    let mi = compute_mi(table, a_counts, b_counts, n_f);

    // Normalized Mutual Information (NMI)
    // NMI = MI / sqrt(H(U) * H(V))
    // When both partitions have zero entropy (single-cluster perfect match),
    // MI is also zero; following sklearn convention, NMI = 1.0.
    let nmi = if h_a == 0.0 && h_b == 0.0 {
        1.0
    } else if h_a * h_b == 0.0 {
        0.0
    } else {
        mi / (h_a * h_b).sqrt()
    };

    // With p1 as the candidate clustering (K) and p2 as the reference classes
    // (C):
    //   Homogeneity   = 1 - H(C|K) / H(C) = MI(K,C) / H(C)
    //   Completeness  = 1 - H(K|C) / H(K) = MI(K,C) / H(K)

    let homogeneity = if h_b == 0.0 { 1.0 } else { mi / h_b };
    let completeness = if h_a == 0.0 { 1.0 } else { mi / h_a };

    let v_measure = if homogeneity + completeness == 0.0 {
        0.0
    } else {
        2.0 * homogeneity * completeness / (homogeneity + completeness)
    };

    (homogeneity, completeness, v_measure, mi, nmi)
}

fn entropy(counts: &[usize], n: f64) -> f64 {
    let mut h = 0.0;
    for &count in counts {
        if count == 0 {
            continue;
        }
        let p = count as f64 / n;
        h -= p * p.ln();
    }
    h
}

/// Mutual Information MI(U, V) = sum_ij (n_ij/N) log ( (n_ij * N) / (a_i * b_j) ).
///
/// Shared by `calculate_v_measure_and_mi` (for homogeneity/completeness/NMI)
/// and `calculate_ami` (as the raw MI to be adjusted by E[MI]).
fn compute_mi(
    table: &HashMap<(u32, u32), usize>,
    a_counts: &[usize],
    b_counts: &[usize],
    n_f: f64,
) -> f64 {
    let mut mi = 0.0;
    for (&(u, v), &nij) in table {
        if nij == 0 {
            continue;
        }
        let nij_f = nij as f64;
        let ai = a_counts[u as usize] as f64;
        let bj = b_counts[v as usize] as f64;
        let term = (nij_f / n_f) * ((nij_f * n_f) / (ai * bj)).ln();
        mi += term;
    }
    mi
}

/// Calculate Adjusted Mutual Information (AMI)
/// AMI = (MI - E[MI]) / (mean(H(U), H(V)) - E[MI])
fn calculate_ami(
    table: &HashMap<(u32, u32), usize>,
    a_counts: &[usize],
    b_counts: &[usize],
    n: usize,
) -> f64 {
    // AMI = (MI - E[MI]) / (mean(H(U), H(V)) - E[MI])

    let n_f = n as f64;
    let h_a = entropy(a_counts, n_f);
    let h_b = entropy(b_counts, n_f);

    let mi = compute_mi(table, a_counts, b_counts, n_f);

    let expected_mi = expected_mutual_info(a_counts, b_counts, n);

    let mean_h = (h_a + h_b) / 2.0;

    if h_a == 0.0 && h_b == 0.0 {
        return 1.0;
    }

    if mean_h - expected_mi == 0.0 {
        // Perfect agreement (e.g., identical all-singletons partitions).
        // MI equals its expected value and the score is 1.0.
        return 1.0;
    }

    (mi - expected_mi) / (mean_h - expected_mi)
}

/// Calculate Expected Mutual Information (EMI)
/// Based on Vinh et al. (2010)
/// E[MI] = sum_ij ...
/// Using the optimized summation formula.
fn expected_mutual_info(a_counts: &[usize], b_counts: &[usize], n: usize) -> f64 {
    let n_f = n as f64;
    let mut emi = 0.0;

    for &ai in a_counts {
        for &bj in b_counts {
            if ai == 0 || bj == 0 {
                continue;
            }

            // Range of nij: max(1, ai+bj-N) .. min(ai, bj)
            let start = if ai + bj > n { ai + bj - n } else { 1 };
            let end = std::cmp::min(ai, bj);

            if start > end {
                continue;
            }

            for nij in start..=end {
                // Probability of this contingency table entry under hypergeometric model
                // P(nij) = C(ai, nij) * C(N-ai, bj-nij) / C(N, bj)
                // This is probability of overlap size `nij` given margins `ai` and `bj`.

                // We sum: (nij / N) * log( (N*nij) / (ai*bj) ) * P(nij)

                let p_nij = log_hypergeometric_prob(nij, ai, bj, n).exp();
                if p_nij == 0.0 {
                    continue;
                }

                let nij_f = nij as f64;
                let ai_f = ai as f64;
                let bj_f = bj as f64;

                let term = (nij_f / n_f) * ((n_f * nij_f) / (ai_f * bj_f)).ln() * p_nij;
                emi += term;
            }
        }
    }
    emi
}

fn log_combination(n: usize, k: usize) -> f64 {
    if k > n {
        return f64::NEG_INFINITY;
    }
    if k == 0 || k == n {
        return 0.0;
    }
    lgamma(n as f64 + 1.0) - lgamma(k as f64 + 1.0) - lgamma((n - k) as f64 + 1.0)
}

fn log_hypergeometric_prob(nij: usize, ai: usize, bj: usize, n: usize) -> f64 {
    // P = C(ai, nij) * C(N-ai, bj-nij) / C(N, bj)
    // logP = logC(ai, nij) + logC(N-ai, bj-nij) - logC(N, bj)

    log_combination(ai, nij) + log_combination(n - ai, bj - nij) - log_combination(n, bj)
}

/// Lanczos approximation for log(gamma(z))
fn lgamma(x: f64) -> f64 {
    let p = [
        676.5203681218851,
        -1259.1392167224028,
        771.323_428_777_653,
        -176.615_029_162_140_6,
        12.507343278686905,
        -0.13857109526572012,
        9.984369578019572e-6,
        1.5056327351493116e-7,
    ];
    if x < 0.5 {
        std::f64::consts::PI.ln()
            - (std::f64::consts::PI * x).sin().ln()
            - lgamma(1.0 - x)
    } else {
        let x = x - 1.0;
        let mut sum = 0.999_999_999_999_809_9;
        let t = x + 7.5;
        for (i, v) in p.iter().enumerate() {
            sum += v / (x + (i as f64) + 1.0);
        }
        0.5 * (2.0 * std::f64::consts::PI).ln() + (x + 0.5) * t.ln() - t + sum.ln()
    }
}

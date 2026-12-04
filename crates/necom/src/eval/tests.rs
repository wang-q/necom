use super::*;
use crate::pairmat::NamedMatrix;
use crate::phylo::tree::Tree;
use std::io::Write;
use std::path::PathBuf;

/// Write content to a unique temporary file and return its path.
/// The caller is responsible for cleanup (best-effort, temp_dir is OS-managed).
fn write_temp_file(content: &str, suffix: &str) -> PathBuf {
    let mut path = std::env::temp_dir();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    path.push(format!("necom_eval_test_{}{}", nanos, suffix));
    let mut f = std::fs::File::create(&path).unwrap();
    f.write_all(content.as_bytes()).unwrap();
    path
}

/// Unwrap a metric value the test expects to exist.
fn val(v: Option<f64>) -> f64 {
    v.expect("expected a metric value")
}

#[test]
fn test_ensure_aligned_reports_an_input_mismatch() {
    // The two partitions are each well-formed; it is their disagreement that
    // fails, so the error is `InputMismatch` and renders without the
    // `invalid parameter: ` prefix that `InvalidParameter` adds.
    let a: LabelMap = [("A".to_string(), 0)].into_iter().collect();
    let b: LabelMap = [("B".to_string(), 0)].into_iter().collect();

    let err = ensure_aligned(&a, &b).expect_err("disjoint sample sets must fail");
    assert!(
        matches!(err, crate::error::Error::InputMismatch(_)),
        "expected InputMismatch, got: {err:?}"
    );
    let text = err.to_string();
    assert!(
        text.starts_with("partition sample sets do not match"),
        "unexpected message: {text}"
    );
    assert!(
        !text.contains("invalid parameter"),
        "unexpected prefix: {text}"
    );
}

#[test]
fn test_ensure_aligned_accepts_identical_sample_sets() {
    let a: LabelMap = [("A".to_string(), 0), ("B".to_string(), 1)]
        .into_iter()
        .collect();
    let b: LabelMap = [("A".to_string(), 1), ("B".to_string(), 0)]
        .into_iter()
        .collect();
    ensure_aligned(&a, &b).expect("same samples with different labels are aligned");
}

#[test]
fn test_tree_distance() {
    // Manually constructed tree:
    //   root
    //   └── g (length 2.0)
    //       ├── A (length 2.0)
    //       └── B (length 4.0)
    let mut tree = Tree::new();
    let root = tree.add_node();
    tree.set_root(root).unwrap();

    let g = tree.add_node();
    tree.add_child(root, g).unwrap();

    let a = tree.add_node();
    let b = tree.add_node();
    tree.node_mut(a).unwrap().name = Some("A".to_string());
    tree.node_mut(b).unwrap().name = Some("B".to_string());
    tree.add_child(g, a).unwrap();
    tree.add_child(g, b).unwrap();

    tree.node_mut(a).unwrap().length = Some(2.0);
    tree.node_mut(b).unwrap().length = Some(4.0);
    tree.node_mut(g).unwrap().length = Some(2.0);

    let td = TreeDistance::new(tree).unwrap();

    // Patristic distance A-B = 2 + 4 = 6.
    assert_eq!(td.distance("A", "B"), Some(6.0));

    // Same-name query returns 0 (path of length zero from a node to itself).
    assert_eq!(td.distance("A", "A"), Some(0.0));

    // Missing names report "no value" rather than a stand-in number.
    assert_eq!(td.distance("A", "X"), None);
    assert_eq!(td.distance("X", "A"), None);
    assert_eq!(td.distance("X", "Y"), None);
}

#[test]
fn test_tree_distance_cladogram() {
    // Cladogram with all-zero branch lengths. `Tree::node_distance` falls
    // back to the edge count when the absolute patristic sum is <= 1e-9, so
    // distances remain meaningful instead of collapsing to zero.
    //
    // Topology: ((A:0.0,B:0.0):0.0,C:0.0);
    //   root
    //   ├── AB (0.0)
    //   │   ├── A (0.0)
    //   │   └── B (0.0)
    //   └── C (0.0)
    //
    // Path A -> AB -> root -> C crosses 3 edges, so distance is 3.0.
    let tree = Tree::from_newick("((A:0.0,B:0.0):0.0,C:0.0);").unwrap();
    let td = TreeDistance::new(tree).unwrap();

    assert_eq!(td.distance("A", "C"), Some(3.0));
    assert_eq!(td.distance("A", "B"), Some(2.0));
    assert_eq!(td.distance("A", "A"), Some(0.0));
}

#[test]
fn test_silhouette_score_simple() {
    // Data:
    // 0: 0.0 (C0)
    // 1: 1.0 (C1)
    // 2: 1.0 (C1)
    // 3: 2.0 (C1)
    // 4: 3.0 (C2)
    // 5: 3.0 (C2)

    let mut p = LabelMap::new();
    p.insert("0".to_string(), 0);
    p.insert("1".to_string(), 1);
    p.insert("2".to_string(), 1);
    p.insert("3".to_string(), 1);
    p.insert("4".to_string(), 2);
    p.insert("5".to_string(), 2);

    let names: Vec<String> = (0..6).map(|i| i.to_string()).collect();
    let mut dist_mat = NamedMatrix::new(names).unwrap();
    let points: Vec<f32> = vec![0.0, 1.0, 1.0, 2.0, 3.0, 3.0];

    for i in 0..6 {
        for j in i + 1..6 {
            let d = (points[i] - points[j]).abs();
            let n1 = i.to_string();
            let n2 = j.to_string();
            dist_mat.set_by_name(&n1, &n2, d).unwrap();
        }
    }

    let score = val(silhouette_score(&p, &dist_mat));
    assert!((score - 0.5).abs() < 1e-6, "Score was {score}");
}

#[test]
fn test_silhouette_score_single_cluster() {
    // With one cluster there is no "nearest other cluster", so b(i) — and
    // therefore the coefficient — does not exist.
    let mut p = LabelMap::new();
    p.insert("0".to_string(), 0);
    p.insert("1".to_string(), 0);

    let names = vec!["0".to_string(), "1".to_string()];
    let mut dist_mat = NamedMatrix::new(names).unwrap();
    dist_mat.set_by_name("0", "1", 1.0).unwrap();

    assert_eq!(silhouette_score(&p, &dist_mat), None);
}

#[test]
fn test_silhouette_score_all_singletons() {
    // Every sample is its own cluster, so every s(i) is 0 by the singleton
    // convention and the mean is a genuine 0.0 (not a stand-in).
    let mut p = LabelMap::new();
    p.insert("0".to_string(), 0);
    p.insert("1".to_string(), 1);
    p.insert("2".to_string(), 2);

    let names = vec!["0".to_string(), "1".to_string(), "2".to_string()];
    let mut dist_mat = NamedMatrix::new(names).unwrap();
    dist_mat.set_by_name("0", "1", 1.0).unwrap();
    dist_mat.set_by_name("0", "2", 1.0).unwrap();
    dist_mat.set_by_name("1", "2", 1.0).unwrap();

    assert_eq!(silhouette_score(&p, &dist_mat), Some(0.0));
}

#[test]
fn test_davies_bouldin_score_simple() {
    // Cluster 1: A(0,0), B(0,1) -> Centroid (0, 0.5), Scatter = 0.5
    // Cluster 2: C(5,0), D(5,1) -> Centroid (5, 0.5), Scatter = 0.5
    // M12 = 5.0
    // R12 = (0.5+0.5)/5.0 = 0.2
    // DB = (0.2 + 0.2)/2 = 0.2

    let mut p = LabelMap::new();
    p.insert("A".to_string(), 1);
    p.insert("B".to_string(), 1);
    p.insert("C".to_string(), 2);
    p.insert("D".to_string(), 2);

    let mut data = HashMap::new();
    data.insert("A".to_string(), vec![0.0, 0.0]);
    data.insert("B".to_string(), vec![0.0, 1.0]);
    data.insert("C".to_string(), vec![5.0, 0.0]);
    data.insert("D".to_string(), vec![5.0, 1.0]);

    let coords = Coordinates::new(data).unwrap();

    let score = val(davies_bouldin_score(&p, &coords));
    assert!((score - 0.2).abs() < 1e-6, "Score was {score}");
}

#[test]
fn test_davies_bouldin_distance_score_simple() {
    // Cluster 1: A(0), B(1)
    // Cluster 2: C(5), D(6)
    // Medoids: A and C (both have scatter = 0.5)
    // d(A, C) = 5.0
    // R_12 = (0.5 + 0.5) / 5.0 = 0.2
    // DB = 0.2

    let mut p = LabelMap::new();
    p.insert("A".to_string(), 1);
    p.insert("B".to_string(), 1);
    p.insert("C".to_string(), 2);
    p.insert("D".to_string(), 2);

    let names = vec![
        "A".to_string(),
        "B".to_string(),
        "C".to_string(),
        "D".to_string(),
    ];
    let mut dist_mat = NamedMatrix::new(names).unwrap();
    dist_mat.set_by_name("A", "B", 1.0).unwrap();
    dist_mat.set_by_name("C", "D", 1.0).unwrap();
    dist_mat.set_by_name("A", "C", 5.0).unwrap();
    dist_mat.set_by_name("A", "D", 6.0).unwrap();
    dist_mat.set_by_name("B", "C", 4.0).unwrap();
    dist_mat.set_by_name("B", "D", 5.0).unwrap();

    let score = val(davies_bouldin_distance_score(&p, &dist_mat));
    assert!((score - 0.2).abs() < 1e-6, "Distance DB score was {score}");
}

#[test]
fn test_davies_bouldin_distance_score_single_cluster() {
    // One cluster has no "most similar other cluster", so the index is
    // undefined rather than 0.0 (which would read as a perfect score).
    let mut p = LabelMap::new();
    p.insert("A".to_string(), 0);
    p.insert("B".to_string(), 0);

    let names = vec!["A".to_string(), "B".to_string()];
    let mut dist_mat = NamedMatrix::new(names).unwrap();
    dist_mat.set_by_name("A", "B", 1.0).unwrap();

    assert_eq!(davies_bouldin_distance_score(&p, &dist_mat), None);
}

#[test]
fn test_davies_bouldin_distance_score_missing_sample() {
    let mut p = LabelMap::new();
    p.insert("A".to_string(), 1);
    p.insert("B".to_string(), 1);
    p.insert("C".to_string(), 2);
    p.insert("E".to_string(), 2);

    let names = vec!["A".to_string(), "B".to_string(), "C".to_string()];
    let mut dist_mat = NamedMatrix::new(names).unwrap();
    dist_mat.set_by_name("A", "B", 1.0).unwrap();
    dist_mat.set_by_name("A", "C", 5.0).unwrap();
    dist_mat.set_by_name("B", "C", 4.0).unwrap();

    assert_eq!(davies_bouldin_distance_score(&p, &dist_mat), None);
}

#[test]
fn test_evaluate_perfect() {
    let mut p1 = LabelMap::new();
    p1.insert("A".to_string(), 1);
    p1.insert("B".to_string(), 1);
    p1.insert("C".to_string(), 2);

    let mut p2 = LabelMap::new();
    p2.insert("A".to_string(), 10);
    p2.insert("B".to_string(), 10);
    p2.insert("C".to_string(), 20);

    let m = evaluate(&p1, &p2).unwrap();
    assert_eq!(m.ari, Some(1.0));
    assert_eq!(m.ami, Some(1.0));
    assert_eq!(m.homogeneity, Some(1.0));
    assert_eq!(m.completeness, Some(1.0));
    assert_eq!(m.v_measure, Some(1.0));
    assert_eq!(m.fmi, Some(1.0));
    assert_eq!(m.nmi, Some(1.0));
}

#[test]
fn test_evaluate_single_cluster_perfect() {
    // Both partitions consist of a single cluster: entropy is zero, MI is zero,
    // but all agreement scores should be 1.0.
    let mut p1 = LabelMap::new();
    p1.insert("A".to_string(), 0);
    p1.insert("B".to_string(), 0);
    p1.insert("C".to_string(), 0);

    let mut p2 = LabelMap::new();
    p2.insert("A".to_string(), 1);
    p2.insert("B".to_string(), 1);
    p2.insert("C".to_string(), 1);

    let m = evaluate(&p1, &p2).unwrap();
    assert_eq!(m.ari, Some(1.0));
    assert_eq!(m.ami, Some(1.0));
    assert_eq!(m.homogeneity, Some(1.0));
    assert_eq!(m.completeness, Some(1.0));
    assert_eq!(m.v_measure, Some(1.0));
    assert_eq!(m.fmi, Some(1.0));
    assert_eq!(m.nmi, Some(1.0));
}

#[test]
fn test_evaluate_all_singletons_perfect() {
    // Each sample is its own cluster and the label mapping is one-to-one.
    // MI equals its expected value, so AMI must be 1.0.
    let mut p1 = LabelMap::new();
    p1.insert("A".to_string(), 0);
    p1.insert("B".to_string(), 1);
    p1.insert("C".to_string(), 2);

    let mut p2 = LabelMap::new();
    p2.insert("A".to_string(), 5);
    p2.insert("B".to_string(), 6);
    p2.insert("C".to_string(), 7);

    let m = evaluate(&p1, &p2).unwrap();
    assert_eq!(m.ari, Some(1.0));
    assert_eq!(m.ami, Some(1.0));
    assert_eq!(m.homogeneity, Some(1.0));
    assert_eq!(m.completeness, Some(1.0));
    assert_eq!(m.v_measure, Some(1.0));
    assert_eq!(m.fmi, Some(1.0));
    assert_eq!(m.nmi, Some(1.0));
}

#[test]
fn test_evaluate_disjoint() {
    // P1: {A,B}, {C,D} -> Labels: 1, 1, 2, 2
    // P2: {A,C}, {B,D} -> Labels: 1, 2, 1, 2
    // Contingency table is uniform:
    //      P2_1(AC) P2_2(BD)
    // P1_1(AB)  1(A)     1(B)
    // P1_2(CD)  1(C)     1(D)
    //
    // This is perfectly independent (orthogonal).
    // MI = 0.0
    // NMI = 0.0
    // ARI = -0.5 (Worse than random?) Let's check calculation:
    // sum_nij_2 = 0
    // sum_a_2 = 1 + 1 = 2
    // sum_b_2 = 1 + 1 = 2
    // n_2 = binom(4, 2) = 6
    // E[Index] = (2 * 2) / 6 = 4/6 = 0.666
    // Max[Index] = (2 + 2) / 2 = 2
    // Index = 0
    // ARI = (0 - 0.666) / (2 - 0.666) = -0.666 / 1.333 = -0.5
    // FMI = TP / sqrt(2 * 2) = 0 / 2 = 0.0

    let mut p1 = LabelMap::new();
    p1.insert("A".to_string(), 1);
    p1.insert("B".to_string(), 1);
    p1.insert("C".to_string(), 2);
    p1.insert("D".to_string(), 2);

    let mut p2 = LabelMap::new();
    p2.insert("A".to_string(), 1);
    p2.insert("C".to_string(), 1);
    p2.insert("B".to_string(), 2);
    p2.insert("D".to_string(), 2);

    let m = evaluate(&p1, &p2).unwrap();
    assert!((val(m.ari) + 0.5).abs() < 1e-6);
    assert!(val(m.mi).abs() < 1e-6);
    assert!(val(m.nmi).abs() < 1e-6);
    assert!(val(m.fmi).abs() < 1e-6);
}

#[test]
fn test_internal_indices_simple() {
    // Cluster 1: A(0,0), B(1,0) -> Centroid (0.5, 0)
    // Cluster 2: C(5,0), D(6,0) -> Centroid (5.5, 0)

    let mut p = LabelMap::new();
    p.insert("A".to_string(), 1);
    p.insert("B".to_string(), 1);
    p.insert("C".to_string(), 2);
    p.insert("D".to_string(), 2);

    let mut data = HashMap::new();
    data.insert("A".to_string(), vec![0.0, 0.0]);
    data.insert("B".to_string(), vec![1.0, 0.0]);
    data.insert("C".to_string(), vec![5.0, 0.0]);
    data.insert("D".to_string(), vec![6.0, 0.0]);

    let coords = Coordinates::new(data).unwrap();

    // Construct Distance Matrix for C-index
    let names = vec![
        "A".to_string(),
        "B".to_string(),
        "C".to_string(),
        "D".to_string(),
    ];
    let mut dist_mat = NamedMatrix::new(names).unwrap();
    // Distances:
    // A-B: 1.0 (Intra)
    // C-D: 1.0 (Intra)
    // A-C: 5.0
    // A-D: 6.0
    // B-C: 4.0
    // B-D: 5.0
    // Sorted: 1, 1, 4, 5, 5, 6
    // N_W = 2 (A-B, C-D)
    // S_W = 1.0 + 1.0 = 2.0
    // S_min (sum of smallest 2) = 1.0 + 1.0 = 2.0
    // S_max (sum of largest 2) = 6.0 + 5.0 = 11.0
    // C-index = (2.0 - 2.0) / (11.0 - 2.0) = 0.0
    dist_mat.set_by_name("A", "B", 1.0).unwrap();
    dist_mat.set_by_name("C", "D", 1.0).unwrap();
    dist_mat.set_by_name("A", "C", 5.0).unwrap();
    dist_mat.set_by_name("A", "D", 6.0).unwrap();
    dist_mat.set_by_name("B", "C", 4.0).unwrap();
    dist_mat.set_by_name("B", "D", 5.0).unwrap();

    assert_eq!(c_index_score(&p, &dist_mat), Some(0.0));

    // PBM:
    // Global Centroid: (12/4, 0) = (3, 0)
    // E_T: |0-3| + |1-3| + |5-3| + |6-3| = 3 + 2 + 2 + 3 = 10
    // E_W:
    //   C1: |0-0.5| + |1-0.5| = 0.5 + 0.5 = 1.0
    //   C2: |5-5.5| + |6-5.5| = 0.5 + 0.5 = 1.0
    //   Total E_W = 2.0
    // D_B: |0.5 - 5.5| = 5.0
    // K = 2
    // PBM = ( 1/2 * 10 / 2.0 * 5.0 )^2 = ( 0.5 * 5 * 5 )^2 = (12.5)^2 = 156.25
    let pbm = val(pbm_score(&p, &coords));
    assert!((pbm - 156.25).abs() < 1e-6, "PBM was {pbm}");

    // Ball-Hall:
    // C1 mean dispersion: (|0-0.5|^2 + |1-0.5|^2) / 2 = (0.25+0.25)/2 = 0.25
    // C2 mean dispersion: (|5-5.5|^2 + |6-5.5|^2) / 2 = (0.25+0.25)/2 = 0.25
    // BH = (0.25 + 0.25) / 2 = 0.25
    let bh = val(ball_hall_score(&p, &coords));
    assert!((bh - 0.25).abs() < 1e-6, "Ball-Hall was {bh}");

    // Xie-Beni:
    // WGSS = (0.25+0.25) + (0.25+0.25) = 1.0
    // min_sq_dist = (5.0)^2 = 25.0
    // N = 4
    // XB = 1.0 / (4 * 25.0) = 0.01
    let xb = val(xie_beni_score(&p, &coords));
    assert!((xb - 0.01).abs() < 1e-6, "Xie-Beni was {xb}");

    // Wemmert-Gancarski:
    // C1 centroid G1=(0.5,0), C2 centroid G2=(5.5,0)
    // A(0,0): ||A-G1||=0.5, ||A-G2||=5.5. R(A)=0.5/5.5 = 1/11
    // B(1,0): ||B-G1||=0.5, ||B-G2||=4.5. R(B)=0.5/4.5 = 1/9
    // C(5,0): ||C-G2||=0.5, ||C-G1||=4.5. R(C)=0.5/4.5 = 1/9
    // D(6,0): ||D-G2||=0.5, ||D-G1||=5.5. R(D)=0.5/5.5 = 1/11
    // Mean R(C1) = (1/11 + 1/9)/2 = (9/99 + 11/99)/2 = 20/99/2 = 10/99
    // Mean R(C2) = 10/99
    // J1 = 1 - 10/99 = 89/99
    // J2 = 1 - 10/99 = 89/99
    // J = (2/4)*J1 + (2/4)*J2 = 0.5*J1 + 0.5*J2 = 89/99 = 0.898989...
    let wg = val(wemmert_gancarski_score(&p, &coords));
    let expected_wg = 89.0 / 99.0;
    assert!(
        (wg - expected_wg).abs() < 1e-6,
        "WG was {wg}, expected {expected_wg}"
    );

    // Dunn = min_inter / max_intra_diameter = 4.0 / 1.0 = 4.0
    // (min inter-cluster distance is B-C=4.0; max intra diameter is max(1.0, 1.0)=1.0)
    let dunn = val(dunn_score(&p, &dist_mat));
    assert!((dunn - 4.0).abs() < 1e-6, "Dunn was {dunn}");

    // Gamma (Pearson correlation between distance and binary same/diff).
    // Pairs: (1,0),(1,0),(4,1),(5,1),(5,1),(6,1). Hand-computed ≈ 0.956183.
    // Value differs slightly from 32/sqrt(1120) because the implementation
    // computes sqrt(var_x)*sqrt(var_y) rather than sqrt(var_x*var_y).
    let gamma = val(gamma_score(&p, &dist_mat));
    assert!((gamma - 0.9561828875).abs() < 1e-6, "Gamma was {gamma}");

    // Tau (Kendall tau-b). Ties in distance (1.0 x2, 5.0 x2) and in Y
    // (2 same, 4 diff) reduce tau from 1.0. Hand-computed ≈ 0.784465.
    let tau = val(tau_score(&p, &dist_mat));
    assert!((tau - 0.7844645406).abs() < 1e-6, "Tau was {tau}");
}

#[test]
fn test_gamma_tau_sign() {
    // Perfect separation with NO ties in distance: all intra < all inter.
    // Cluster 1: A, B (intra=1.0); Cluster 2: C, D (intra=2.0).
    // Inter: A-C=3, A-D=4, B-C=5, B-D=6.
    //
    // Gamma (Pearson) is positive but < 1.0 because the binary Y variable
    // (2 same, 4 diff) is not perfectly correlated with distance.
    // Tau-b is positive but < 1.0 because ties in Y reduce the denominator.
    let mut p = LabelMap::new();
    p.insert("A".to_string(), 1);
    p.insert("B".to_string(), 1);
    p.insert("C".to_string(), 2);
    p.insert("D".to_string(), 2);

    let names = vec![
        "A".to_string(),
        "B".to_string(),
        "C".to_string(),
        "D".to_string(),
    ];
    let mut dist_mat = NamedMatrix::new(names).unwrap();
    dist_mat.set_by_name("A", "B", 1.0).unwrap();
    dist_mat.set_by_name("C", "D", 2.0).unwrap();
    dist_mat.set_by_name("A", "C", 3.0).unwrap();
    dist_mat.set_by_name("A", "D", 4.0).unwrap();
    dist_mat.set_by_name("B", "C", 5.0).unwrap();
    dist_mat.set_by_name("B", "D", 6.0).unwrap();

    // Gamma = 24 / sqrt(105 * 8) = 24 / sqrt(840) ≈ 0.828079
    let gamma = val(gamma_score(&p, &dist_mat));
    assert!((gamma - 0.8280786712).abs() < 1e-6, "Gamma was {gamma}");
    assert!(
        gamma > 0.0,
        "Gamma should be positive for well-separated clusters"
    );

    // Tau-b = 8 / sqrt(15 * 8) = 8 / sqrt(120) ≈ 0.730297
    let tau = val(tau_score(&p, &dist_mat));
    assert!((tau - 0.7302967433).abs() < 1e-6, "Tau was {tau}");
    assert!(
        tau > 0.0,
        "Tau should be positive for well-separated clusters"
    );
}

#[test]
fn test_calinski_harabasz_all_points_identical() {
    // Degenerate input: all points coincide at the same coordinate.
    // Both WGSS (within-cluster scatter) and BGSS (between-cluster scatter)
    // collapse to 0.0, so the ratio is 0/0: undefined, not "perfect".
    let mut p = LabelMap::new();
    p.insert("A".to_string(), 1);
    p.insert("B".to_string(), 1);
    p.insert("C".to_string(), 2);

    let mut data = HashMap::new();
    data.insert("A".to_string(), vec![1.0, 1.0]);
    data.insert("B".to_string(), vec![1.0, 1.0]);
    data.insert("C".to_string(), vec![1.0, 1.0]);

    let coords = Coordinates::new(data).unwrap();

    assert_eq!(calinski_harabasz_score(&p, &coords), None);
}

#[test]
fn test_calinski_harabasz_zero_wgss_distinct_clusters() {
    // Two clusters, each with all points identical, but centroids differ.
    // WGSS = 0, BGSS > 0: the score diverges, so there is no number to report.
    let mut p = LabelMap::new();
    p.insert("A1".to_string(), 1);
    p.insert("A2".to_string(), 1);
    p.insert("B1".to_string(), 2);
    p.insert("B2".to_string(), 2);

    let mut data = HashMap::new();
    data.insert("A1".to_string(), vec![0.0, 0.0]);
    data.insert("A2".to_string(), vec![0.0, 0.0]);
    data.insert("B1".to_string(), vec![5.0, 0.0]);
    data.insert("B2".to_string(), vec![5.0, 0.0]);

    let coords = Coordinates::new(data).unwrap();

    assert_eq!(calinski_harabasz_score(&p, &coords), None);
}

#[test]
fn test_coordinates_from_path_normal() {
    let content = "A\t1.0\t2.0\t3.0\nB\t4.0\t5.0\t6.0\nC\t7.0\t8.0\t9.0\n";
    let path = write_temp_file(content, ".tsv");
    let coords = Coordinates::from_path(&path).unwrap();
    assert_eq!(coords.dim(), 3);
    assert_eq!(coords.data().len(), 3);
    assert_eq!(coords.data().get("A").unwrap(), &vec![1.0, 2.0, 3.0]);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn test_coordinates_from_path_leading_comment() {
    // Regression test: previously `if i == 0` initialized dim from the line index,
    // not the first data row. A leading comment caused a false "Inconsistent
    // dimensions" error because dim stayed 0.
    let content = "# this is a comment\nA\t1.0\t2.0\t3.0\nB\t4.0\t5.0\t6.0\n";
    let path = write_temp_file(content, ".tsv");
    let coords = Coordinates::from_path(&path).unwrap();
    assert_eq!(coords.dim(), 3);
    assert_eq!(coords.data().len(), 2);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn test_coordinates_from_path_leading_blank_line() {
    let content = "\n\nA\t1.0\t2.0\nB\t3.0\t4.0\n";
    let path = write_temp_file(content, ".tsv");
    let coords = Coordinates::from_path(&path).unwrap();
    assert_eq!(coords.dim(), 2);
    assert_eq!(coords.data().len(), 2);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn test_coordinates_from_path_inconsistent_dims() {
    let content = "A\t1.0\t2.0\t3.0\nB\t4.0\t5.0\n";
    let path = write_temp_file(content, ".tsv");
    let result = Coordinates::from_path(&path);
    assert!(result.is_err());
    let msg = format!("{}", result.unwrap_err());
    assert!(
        msg.contains("expected 3"),
        "expected dimension error, got: {msg}"
    );
    let _ = std::fs::remove_file(&path);
}

#[test]
fn test_coordinates_from_path_duplicate_name() {
    let content = "A\t1.0\t2.0\nA\t3.0\t4.0\nB\t5.0\t6.0\n";
    let path = write_temp_file(content, ".tsv");
    let result = Coordinates::from_path(&path);
    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(
        matches!(
            &err,
            crate::Error::DuplicateName { kind: "sample", name } if name == "A"
        ),
        "expected duplicate sample error, got: {err}"
    );
    let _ = std::fs::remove_file(&path);
}

#[test]
fn test_coordinates_from_path_empty_file() {
    let content = "# only a comment\n";
    let path = write_temp_file(content, ".tsv");
    let result = Coordinates::from_path(&path);
    assert!(result.is_err());
    let _ = std::fs::remove_file(&path);
}

#[test]
fn test_evaluate_homogeneity_completeness_asymmetry() {
    // p1 (candidate): cluster 0 = {A, B, C}, cluster 1 = {D}
    // p2 (reference): class 0 = {A, B}, class 1 = {C, D}
    //
    // Homogeneity (clusters pure w.r.t. classes): cluster 0 is mixed (A,B in
    // class 0 and C in class 1), so homogeneity < 1.
    // Completeness (classes contained in single clusters): class 1 {C,D} is
    // split across clusters 0 and 1, so completeness < 1.
    //
    // Hand-computed with sklearn conventions:
    //   H(K) = -(3/4 ln(3/4) + 1/4 ln(1/4)) = 0.562335
    //   H(C) = -(1/2 ln(1/2) + 1/2 ln(1/2)) = 0.693147
    //   MI   = 0.215762
    //   homogeneity = MI / H(C) = 0.311278
    //   completeness = MI / H(K) = 0.383670
    let mut p1 = LabelMap::new();
    p1.insert("A".to_string(), 0);
    p1.insert("B".to_string(), 0);
    p1.insert("C".to_string(), 0);
    p1.insert("D".to_string(), 1);

    let mut p2 = LabelMap::new();
    p2.insert("A".to_string(), 0);
    p2.insert("B".to_string(), 0);
    p2.insert("C".to_string(), 1);
    p2.insert("D".to_string(), 1);

    let m = evaluate(&p1, &p2).unwrap();
    let homogeneity = val(m.homogeneity);
    assert!(
        (homogeneity - 0.311_278_124_5).abs() < 1e-6,
        "homogeneity was {homogeneity}"
    );
    let completeness = val(m.completeness);
    assert!(
        (completeness - 0.383_688_546_6).abs() < 1e-6,
        "completeness was {completeness}"
    );
}

#[test]
fn test_evaluate_perfect_homogeneity_incomplete() {
    // p1 (candidate): each reference class is split into its own cluster,
    // so homogeneity = 1 but completeness < 1.
    // p2 (reference): class 0 = {A, B}, class 1 = {C, D}
    // p1: cluster 0 = {A}, cluster 1 = {B}, cluster 2 = {C}, cluster 3 = {D}
    let mut p1 = LabelMap::new();
    p1.insert("A".to_string(), 0);
    p1.insert("B".to_string(), 1);
    p1.insert("C".to_string(), 2);
    p1.insert("D".to_string(), 3);

    let mut p2 = LabelMap::new();
    p2.insert("A".to_string(), 0);
    p2.insert("B".to_string(), 0);
    p2.insert("C".to_string(), 1);
    p2.insert("D".to_string(), 1);

    let m = evaluate(&p1, &p2).unwrap();
    let homogeneity = val(m.homogeneity);
    assert!(
        (homogeneity - 1.0).abs() < 1e-9,
        "homogeneity was {homogeneity}"
    );
    let completeness = val(m.completeness);
    assert!(
        completeness < 1.0,
        "completeness should be < 1, got {completeness}"
    );
}

#[test]
fn test_evaluate_complete_but_impure() {
    // p1 (candidate): one cluster contains both reference classes, so
    // completeness = 1 but homogeneity < 1.
    // p2 (reference): class 0 = {A, B}, class 1 = {C, D}
    // p1: cluster 0 = {A, B, C, D}
    let mut p1 = LabelMap::new();
    p1.insert("A".to_string(), 0);
    p1.insert("B".to_string(), 0);
    p1.insert("C".to_string(), 0);
    p1.insert("D".to_string(), 0);

    let mut p2 = LabelMap::new();
    p2.insert("A".to_string(), 0);
    p2.insert("B".to_string(), 0);
    p2.insert("C".to_string(), 1);
    p2.insert("D".to_string(), 1);

    let m = evaluate(&p1, &p2).unwrap();
    let completeness = val(m.completeness);
    assert!(
        (completeness - 1.0).abs() < 1e-9,
        "completeness was {completeness}"
    );
    let homogeneity = val(m.homogeneity);
    assert!(
        homogeneity < 1.0,
        "homogeneity should be < 1, got {homogeneity}"
    );
}

#[test]
fn test_coord_metrics_missing_sample_return_none() {
    // Partition references sample E, but coordinates omit it. Coordinate-based
    // metrics report "no value" instead of silently dropping the sample.
    let mut p = LabelMap::new();
    p.insert("A".to_string(), 1);
    p.insert("B".to_string(), 1);
    p.insert("C".to_string(), 2);
    p.insert("E".to_string(), 2);

    let mut data = HashMap::new();
    data.insert("A".to_string(), vec![0.0, 0.0]);
    data.insert("B".to_string(), vec![1.0, 0.0]);
    data.insert("C".to_string(), vec![5.0, 0.0]);
    // E is intentionally missing.

    let coords = Coordinates::new(data).unwrap();

    assert_eq!(davies_bouldin_score(&p, &coords), None);
    assert_eq!(calinski_harabasz_score(&p, &coords), None);
    assert_eq!(pbm_score(&p, &coords), None);
    assert_eq!(ball_hall_score(&p, &coords), None);
    assert_eq!(xie_beni_score(&p, &coords), None);
    assert_eq!(wemmert_gancarski_score(&p, &coords), None);
}

#[test]
fn test_silhouette_score_with_singleton_cluster() {
    // Cluster 0 has one member, cluster 1 has three members. The singleton
    // contributes 0 to the average, per scikit-learn convention.
    let mut p = LabelMap::new();
    p.insert("A".to_string(), 0);
    p.insert("B".to_string(), 1);
    p.insert("C".to_string(), 1);
    p.insert("D".to_string(), 1);

    let names = vec![
        "A".to_string(),
        "B".to_string(),
        "C".to_string(),
        "D".to_string(),
    ];
    let mut dist_mat = NamedMatrix::new(names).unwrap();
    // Distances on a line: A=0, B=1, C=2, D=3
    dist_mat.set_by_name("A", "B", 1.0).unwrap();
    dist_mat.set_by_name("A", "C", 2.0).unwrap();
    dist_mat.set_by_name("A", "D", 3.0).unwrap();
    dist_mat.set_by_name("B", "C", 1.0).unwrap();
    dist_mat.set_by_name("B", "D", 2.0).unwrap();
    dist_mat.set_by_name("C", "D", 1.0).unwrap();

    // A (singleton) contributes 0. B: (1 - 1.5) / 1.5 = -1/3. C and D: 0.5.
    // Average = (0 - 1/3 + 0.5 + 0.5) / 4 = 1/6.
    let score = val(silhouette_score(&p, &dist_mat));
    assert!((score - 0.166_666_666_7).abs() < 1e-6, "Score was {score}");
}

#[test]
fn test_tau_score_mixed_distance_ties() {
    // Regression test for a tie-handling bug in tau_score: pairs tied in
    // distance (X) must not be counted as concordant or discordant, even when
    // they differ in cluster membership (Y).
    //
    // Partition: {A, B}, {C}, {D}
    // Pairs (dist, is_diff):
    //   A-B  1  same
    //   A-C  1  diff
    //   A-D  2  diff
    //   B-C  2  diff
    //   B-D  3  diff
    //   C-D  3  diff
    //
    // Only cross-block comparisons with the single SAME pair (A-B) contribute
    // concordant pairs: A-D, B-C, B-D, C-D -> n_c = 4.
    // n_d = 0, n1 = 3 (three distance-tie blocks of size 2),
    // n2 = 10 (1 same pair + 5 diff pairs).
    // tau-b = 4 / sqrt((15 - 3) * (15 - 10)) = 4 / sqrt(60).
    let mut p = LabelMap::new();
    p.insert("A".to_string(), 1);
    p.insert("B".to_string(), 1);
    p.insert("C".to_string(), 2);
    p.insert("D".to_string(), 3);

    let names = vec![
        "A".to_string(),
        "B".to_string(),
        "C".to_string(),
        "D".to_string(),
    ];
    let mut dist_mat = NamedMatrix::new(names).unwrap();
    dist_mat.set_by_name("A", "B", 1.0).unwrap();
    dist_mat.set_by_name("A", "C", 1.0).unwrap();
    dist_mat.set_by_name("B", "C", 2.0).unwrap();
    dist_mat.set_by_name("A", "D", 2.0).unwrap();
    dist_mat.set_by_name("B", "D", 3.0).unwrap();
    dist_mat.set_by_name("C", "D", 3.0).unwrap();

    let tau = val(tau_score(&p, &dist_mat));
    let expected = 4.0 / 60f64.sqrt();
    assert!(
        (tau - expected).abs() < 1e-9,
        "Tau was {tau}, expected {expected}"
    );
}

#[test]
fn test_distance_metrics_none_on_degenerate_inputs() {
    let names = vec!["A".to_string(), "B".to_string(), "C".to_string()];
    let mut dist = NamedMatrix::new(names).unwrap();
    dist.set_by_name("A", "B", 1.0).unwrap();
    dist.set_by_name("A", "C", 2.0).unwrap();
    dist.set_by_name("B", "C", 3.0).unwrap();

    // Fewer than two samples: no pair to correlate.
    let mut single = LabelMap::new();
    single.insert("A".to_string(), 1);
    assert_eq!(c_index_score(&single, &dist), None);
    assert_eq!(gamma_score(&single, &dist), None);
    assert_eq!(tau_score(&single, &dist), None);

    // One cluster: no within-cluster pair for the C-index, no membership
    // variance for gamma, and no usable pair comparison for tau.
    let mut one_cluster = LabelMap::new();
    for name in ["A", "B", "C"] {
        one_cluster.insert(name.to_string(), 1);
    }
    assert_eq!(c_index_score(&one_cluster, &dist), None);
    assert_eq!(gamma_score(&one_cluster, &dist), None);
    assert_eq!(tau_score(&one_cluster, &dist), None);

    // All singletons: same as a single cluster for the C-index.
    let mut singletons = LabelMap::new();
    for (i, name) in ["A", "B", "C"].into_iter().enumerate() {
        singletons.insert(name.to_string(), i as u32 + 1);
    }
    assert_eq!(c_index_score(&singletons, &dist), None);
}

#[test]
fn test_tree_distance_ignores_internal_node_names() {
    // Tree where an internal node shares a name with a leaf. TreeDistance must
    // resolve partition samples against leaves, not internal nodes.
    // Topology: root -> g( named 'X' ) -> A(2.0), B(4.0); plus a separate leaf X(1.0).
    // Newick: ((A:2.0,B:4.0)X:2.0,X:1.0);
    // Leaf X is at distance 1.0 from root; internal node X is at distance 2.0 from root.
    let tree = Tree::from_newick("((A:2.0,B:4.0)X:2.0,X:1.0);").unwrap();
    let td = TreeDistance::new(tree).unwrap();

    // A to leaf X: path A -> g -> root -> X = 2.0 + 2.0 + 1.0 = 5.0.
    assert_eq!(td.distance("A", "X"), Some(5.0));
    // A to B: 2.0 + 4.0 = 6.0.
    assert_eq!(td.distance("A", "B"), Some(6.0));
    // Internal node name alone should not resolve.
    assert_eq!(td.distance("A", "g"), None);
}

#[test]
fn test_evaluate_rejects_mismatched_sample_sets() {
    // Different sample sets used to be silently narrowed to the intersection,
    // which hid a wrong input; now it is an input error.
    let mut p1 = LabelMap::new();
    p1.insert("A".to_string(), 1);
    p1.insert("B".to_string(), 1);

    let mut p2 = LabelMap::new();
    p2.insert("A".to_string(), 1);
    p2.insert("C".to_string(), 2);

    let err = evaluate(&p1, &p2).unwrap_err().to_string();
    assert!(
        err.contains("sample sets differ"),
        "expected a sample-set error, got: {err}"
    );
    // The message names the offending samples so the caller can fix the input.
    assert!(err.contains("'B'"), "expected p1-only sample in: {err}");
    assert!(err.contains("'C'"), "expected p2-only sample in: {err}");
}

#[test]
fn test_evaluate_overlap_uses_shared_samples() {
    // The overlap variant evaluates the shared samples and ignores the rest.
    let mut p1 = LabelMap::new();
    p1.insert("A".to_string(), 1);
    p1.insert("B".to_string(), 1);
    p1.insert("C".to_string(), 2);

    let mut p2 = LabelMap::new();
    p2.insert("A".to_string(), 7);
    p2.insert("B".to_string(), 7);
    p2.insert("C".to_string(), 9);
    p2.insert("D".to_string(), 9);

    let m = evaluate_overlap(&p1, &p2).unwrap();
    // A,B share a cluster in both and C is alone in both: perfect agreement.
    assert_eq!(m.ari, Some(1.0));
    assert_eq!(m.v_measure, Some(1.0));
}

#[test]
fn test_evaluate_overlap_rejects_empty_overlap() {
    // Disjoint key sets: there is nothing to compare. That is an input
    // problem, not a table of "unavailable" metrics.
    let mut p1 = LabelMap::new();
    p1.insert("A".to_string(), 1);
    p1.insert("B".to_string(), 1);

    let mut p2 = LabelMap::new();
    p2.insert("C".to_string(), 1);
    p2.insert("D".to_string(), 2);

    let err = evaluate_overlap(&p1, &p2).unwrap_err().to_string();
    assert!(
        err.contains("share no samples"),
        "expected an empty-overlap error, got: {err}"
    );
}

#[test]
fn test_metrics_equality_is_structural() {
    // `Option<f64>` makes the derived PartialEq meaningful: the same input
    // evaluated twice compares equal, which NaN fields could never do.
    let mut p1 = LabelMap::new();
    p1.insert("A".to_string(), 1);
    p1.insert("B".to_string(), 1);
    p1.insert("C".to_string(), 2);

    let mut p2 = LabelMap::new();
    p2.insert("A".to_string(), 0);
    p2.insert("B".to_string(), 0);
    p2.insert("C".to_string(), 1);

    let first = evaluate(&p1, &p2).unwrap();
    let second = evaluate(&p1, &p2).unwrap();
    assert_eq!(first, second);

    // A default (never computed) Metrics has every field set to `None`.
    let empty = Metrics::default();
    assert_eq!(empty.ari, None);
    assert_eq!(empty.recall, None);
}

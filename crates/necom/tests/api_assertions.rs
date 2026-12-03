//! Compile-time assertions about the public API surface.
//!
//! This file is the executable form of the Rust API Guidelines check
//! `C-SEND-SYNC`: the public types listed below must be shareable across
//! threads, or downstream crates cannot put them in a `static` or hand them to
//! a worker. Adding a type that holds `Rc`, a raw pointer, or a non-`Sync`
//! trait object breaks this test at compile time instead of at the call site.
//!
//! `EvalTarget` is the one public type that cannot be listed: it holds
//! `&dyn DistanceMatrix`, and a bare trait object is not `Sync` unless the
//! trait declares that bound. Widening the variant to
//! `&(dyn DistanceMatrix + Sync)` is a signature change, so it is left for the
//! batch that already reshapes signatures (D7 / D8 window) rather than done
//! here.

use necom::clust::{
    Algorithm, ClusterFormat, Dbscan, EpsCriterion, KMedoids, Linkage, Mcl, ScanRow,
    Step,
};
use necom::cut::scan::ScanParams;
use necom::cut::{
    Cluster, ClusterId, CutSpec, DynamicTreeOptions, HybridOptions, Method, Partition,
    RepMode,
};
use necom::eval::{Coordinates, Metrics, PartitionFormat, TreeDistance};
use necom::feature::FeatureVector;
use necom::linalg::{ScoreConversion, ScoreMode, VectorScoreSpec};
use necom::pairmat::{
    CondensedMatrix, MatrixFormat, NamedMatrix, ScoringMatrix, TransformMethod,
    TransformSpec,
};
use necom::phylo::tree::stat::{TreeSummary, TreeType};
use necom::phylo::tree::{AnnotationMode, StripTopology, SvgOptions};
use necom::phylo::{Node, Split, TaxonomyTable, Tree, TreeError};

fn assert_send_sync<T: Send + Sync>() {}

#[test]
fn public_types_are_send_and_sync() {
    // clust
    assert_send_sync::<Algorithm>();
    assert_send_sync::<ClusterFormat>();
    assert_send_sync::<Dbscan<f32>>();
    assert_send_sync::<EpsCriterion>();
    assert_send_sync::<KMedoids>();
    assert_send_sync::<Linkage>();
    assert_send_sync::<Mcl>();
    assert_send_sync::<ScanRow>();
    assert_send_sync::<Step>();

    // cut
    assert_send_sync::<Cluster>();
    assert_send_sync::<ClusterId>();
    assert_send_sync::<CutSpec>();
    assert_send_sync::<DynamicTreeOptions>();
    assert_send_sync::<HybridOptions>();
    assert_send_sync::<Method>();
    assert_send_sync::<Partition>();
    assert_send_sync::<RepMode>();
    assert_send_sync::<ScanParams>();

    // eval
    assert_send_sync::<Coordinates>();
    assert_send_sync::<Metrics>();
    assert_send_sync::<PartitionFormat>();
    assert_send_sync::<TreeDistance>();

    // feature / linalg
    assert_send_sync::<FeatureVector>();
    assert_send_sync::<ScoreConversion>();
    assert_send_sync::<ScoreMode>();
    assert_send_sync::<VectorScoreSpec>();

    // pairmat
    assert_send_sync::<CondensedMatrix>();
    assert_send_sync::<MatrixFormat>();
    assert_send_sync::<NamedMatrix>();
    assert_send_sync::<ScoringMatrix<f32>>();
    assert_send_sync::<TransformMethod>();
    assert_send_sync::<TransformSpec>();

    // phylo
    assert_send_sync::<AnnotationMode>();
    assert_send_sync::<Node>();
    assert_send_sync::<Split>();
    assert_send_sync::<StripTopology>();
    assert_send_sync::<SvgOptions>();
    assert_send_sync::<TaxonomyTable>();
    assert_send_sync::<Tree>();
    assert_send_sync::<TreeError>();
    assert_send_sync::<TreeSummary>();
    assert_send_sync::<TreeType>();
}

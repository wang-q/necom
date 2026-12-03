//! Compile-time assertions about the public API surface.
//!
//! This file is the executable form of the Rust API Guidelines check
//! `C-SEND-SYNC`: the public types listed below must be shareable across
//! threads, or downstream crates cannot put them in a `static` or hand them to
//! a worker. Adding a type that holds `Rc`, a raw pointer, or a non-`Sync`
//! trait object breaks this test at compile time instead of at the call site.
//!
//! `EvalTarget` holds `&dyn DistanceMatrix`, which is only `Send + Sync`
//! because the trait declares those bounds as supertraits. That is the one
//! place where the assertion depends on a trait definition rather than on the
//! fields of a struct.
//!
//! The error type is checked the same way: `Error` has to be a real
//! `std::error::Error` and it has to be usable from any thread, because that is
//! what lets an `anyhow`-based caller apply `?` to a library call (guideline
//! `C-GOOD-ERR`).

use necom::clust::{
    Algorithm, ClusterFormat, Dbscan, EpsCriterion, KMedoids, Linkage, Mcl, ScanRow,
    Step,
};
use necom::cut::scan::ScanParams;
use necom::cut::{
    Cluster, ClusterId, CutSpec, DynamicTreeOptions, HybridOptions, Method, Partition,
    RepMode,
};
use necom::eval::{Coordinates, EvalTarget, Metrics, PartitionFormat, TreeDistance};
use necom::feature::FeatureVector;
use necom::linalg::{ScoreConversion, ScoreMode, VectorScoreSpec};
use necom::pairmat::{
    CondensedMatrix, MatrixFormat, NamedMatrix, ScoringMatrix, TransformMethod,
    TransformSpec,
};
use necom::phylo::tree::stat::{TreeSummary, TreeType};
use necom::phylo::tree::{AnnotationMode, StripTopology, SvgOptions};
use necom::phylo::{Node, Split, TaxonomyTable, Tree, TreeError};
use necom::Error;

fn assert_send_sync<T: Send + Sync>() {}

fn assert_std_error<T: std::error::Error + Send + Sync + 'static>() {}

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
    assert_send_sync::<EvalTarget<'static>>();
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

    // error
    assert_send_sync::<Error>();
    assert_std_error::<Error>();
}

#[test]
fn error_keeps_the_parse_failure_reachable() {
    // The typed cause is reached by matching the variant, not by walking
    // `source()`: `Display` already carries the whole report, so a chain
    // printer would print it twice.
    let err = Error::from(TreeError::ParseError {
        message: "unexpected end of input".to_string(),
        line: 1,
        column: 5,
        snippet: "(A,B".to_string(),
    });
    match &err {
        Error::Parse(tree_err) => {
            assert_eq!(
                tree_err,
                &TreeError::ParseError {
                    message: "unexpected end of input".to_string(),
                    line: 1,
                    column: 5,
                    snippet: "(A,B".to_string(),
                }
            );
        }
        other => panic!("expected Error::Parse, got {other:?}"),
    }
    assert!(err.to_string().contains("unexpected end of input"));
}

# Using `necom` as a Library

The project is split into two crates:

* `necom` — algorithms only. No `clap`, no command-line parsing, no implicit `stdin`/`stdout`.
* `necom-cli` — the `necom` binary, a thin shell over `necom`.

Depend on `necom` when you want the algorithms inside another Rust program: a pipeline driver, a
web service, a notebook-style analysis tool, or a test harness.

## Add the dependency

```toml
[dependencies]
necom = "0.4"
```

The crate is not published on crates.io yet; point `Cargo.toml` at the repository or a local
checkout instead:

```toml
[dependencies]
necom = { git = "https://github.com/wang-q/necom" }

# or, for a local checkout:
# necom = { path = "../necom/crates/necom" }
```

Everything lives directly under `necom::`. `clust`, `cut`, `eval`, and `pairmat` re-export their
public items at the module root and keep their submodules private, so `necom::clust::linkage` is the
only path to that function. Two exceptions are documented: `cut::scan` keeps its deep path
(`ScanParams`, `run_scan`, `run_count_scan`, `MAX_SCAN_STEPS` — the constant itself is defined in
`necom::scan` and re-exported there), and `phylo::tree` keeps `algo`, `balance`, `distance`,
`ops`, `query`, `stat`, `support`, and `traversal` public while `io` is private. `phylo::Tree` is
the canonical name for the tree type; `phylo::tree::Tree` is the same type.

## Module map

| Module | Contents |
| --- | --- |
| `clust` | `Dbscan`, `KMedoids`, `Mcl`, `linkage` / `linkage_inplace` / `to_tree`, `nj`, `upgma`, `scan`, `connected_components` |
| `cut` | `Method`, `CutSpec`, `cut` / `dispatch_cut`, the `cut_*` strategies, `Partition` / `Cluster` / `ClusterId` |
| `eval` | External metrics (`evaluate`, `evaluate_overlap`, `Metrics`), distance metrics, coordinate metrics |
| `pairmat` | `CondensedMatrix`, `NamedMatrix`, `MatrixView`, `ScoringMatrix`, `write_phylip_matrix` / `write_subset` / `write_pair_scores`, `MatrixFormat`, `NonFiniteToken` |
| `scan` | `ScanRange` / `CountRange`: validated `start,end,step` sweeps shared by `cut scan-*` and `clust scan-dbscan` |
| `phylo` | `Tree`, `Node`, Newick I/O, comparisons, rendering |
| `feature` | `FeatureVector` for `mat from-vector` and coordinate metrics |
| `linalg` | Distance and similarity primitives |

Every fallible function returns `necom::Result<T>`, so a `main` returning `necom::Result<()>` can use
`?` directly. The error type is the `necom::Error` enum, which is `#[non_exhaustive]`: match on the
variants you handle and let a `_` arm cover the rest. The Newick parse entry points
(`Tree::from_newick`, `Tree::from_newick_multi`) keep their own `TreeError`; `Tree::from_file`
wraps it in `Error::Parse`, so a syntax error can be told apart from an I/O error:

```rust
use necom::phylo::Tree;
use necom::Error;

fn parse_or_report(path: &str) {
    if let Err(err) = Tree::from_file(path) {
        match err {
            Error::Parse(tree_err) => eprintln!("bad Newick: {tree_err}"),
            // I/O failure: the file could not be opened or read.
            other => eprintln!("cannot read {path}: {other}"),
        }
    }
}
```

A downstream `match` on `TreeError` needs a `_` arm too: that enum is `#[non_exhaustive]` as well.

Path loaders come in pairs: each `*_from_reader` has a path-based counterpart
(`Tree::from_file`, `read_taxonomy_from_path`, `Coordinates::from_path`,
`load_partition`). The path version opens the file and puts the path into
`Error::Io { path: Some(..) }`, so an open failure names the input:

```rust
use necom::eval::Coordinates;
use necom::Error;

match Coordinates::from_path("coords.tsv") {
    Err(Error::Io { path, .. }) => eprintln!("cannot open {}", path.unwrap().display()),
    other => { /* ... */ }
}
```

The variants group by what a caller can do about them:

| Variant | Means |
| --- | --- |
| `NodeNotFound`, `NoRoot`, `TreeInvariant` | the id or the tree was not usable |
| `DimensionMismatch`, `DuplicateName`, `Malformed`, `InputMismatch` | the data did not fit |
| `InvalidParameter`, `UnknownVariant` | an argument was rejected |
| `Parse`, `Io` | the input could not be read |
| `Context` | wrapper that names the operation that failed |

`Context` is built with `Error::context("group g1")`. `Display` is the whole report — the wrapped
`TreeError` or `io::Error` is part of the text — so `std::error::Error::source` stays `None` and a
report is printed once; match the variant when you need the structured cause.

A CLI that speaks `anyhow` can still call the library: `Error` implements `std::error::Error`, so
`?` converts it into `anyhow::Error` without a shim. The reverse — handing an `anyhow::Error` to a
library callback — is the one direction that needs a conversion at the call site.

## Parse a tree and query it

```rust
use necom::phylo::tree::Tree;

fn main() -> necom::Result<()> {
    let tree = Tree::from_newick("((A:1,B:2)AB:3,C:4)Root;")?;

    println!("{} nodes", tree.len()); // 5

    let root = tree.root().unwrap();
    println!("{:?}", tree.leaf_names()); // [Some("A"), Some("B"), Some("C")]

    let a = tree.node_by_name("A").unwrap();
    let c = tree.node_by_name("C").unwrap();

    // (weighted distance, number of edges)
    println!("{:?}", tree.distance(a, c)?); // (8.0, 3)

    for id in tree.preorder(root) {
        if let Some(node) = tree.node(id) {
            println!("{} {}", id, node.name().unwrap_or("-"));
        }
    }

    Ok(())
}
```

`Tree::from_file()` instead returns `Vec<Tree>`, because a Newick file may hold several trees:

```rust
use necom::phylo::tree::Tree;

let trees = Tree::from_file("trees.nwk")?;
for tree in &trees {
    println!("{} leaves", tree.leaves().len());
}
```

## Cluster a distance matrix

`linkage()` accepts anything implementing `MatrixView<f32>`, including a
`CondensedMatrix`. `linkage_inplace()` takes a `CondensedMatrix` by value and
reuses its buffer instead of copying it, which matters for large matrices.
Both return `Result`: they reject a non-finite distance, since a `NaN` or
infinite cell has no nearest neighbour to merge against. `Ward`, `Centroid`,
and `Median` also reject a distance whose square would leave `f32`, because
they square the whole matrix before merging; the limit depends on the method
and the matrix size, and sits far above any real distance.

The clustering constructors validate their parameters: `Dbscan::new`,
`Mcl::new`, and `KMedoids::new` return `Result` and reject non-positive sizes.
`Mcl::perform_clustering` returns an `MclOutcome` (`clusters`, `iterations`,
`converged`), so a run that stopped at `max_iter` is distinguishable from one
that converged.

```rust
use necom::clust::{linkage, to_tree, Linkage};
use necom::pairmat::CondensedMatrix;

fn main() -> necom::Result<()> {
    // Condensed upper triangle: d(A,B) = 1, d(A,C) = 4, d(B,C) = 4.
    let matrix = CondensedMatrix::from_vec(3, vec![1.0, 4.0, 4.0])?;

    let steps = linkage(&matrix, Linkage::Average)?;
    println!("{} merge steps", steps.len()); // 2

    let names: Vec<String> = ["A", "B", "C"].iter().map(|s| s.to_string()).collect();
    let tree = to_tree(&steps, &names)?;

    println!("{}", tree.to_newick()); // (C:2,(A:0.5,B:0.5):1.5);
    Ok(())
}
```

To start from a file instead of a vector, read a PHYLIP matrix with
`NamedMatrix::from_relaxed_phylip()` and split it with `into_parts()`:

```rust
use necom::clust::{linkage_inplace, to_tree, Linkage};
use necom::pairmat::NamedMatrix;

fn main() -> necom::Result<()> {
    let matrix = NamedMatrix::from_relaxed_phylip("dist.phy")?;
    let (names, condensed, _) = matrix.into_parts();

    let steps = linkage_inplace(condensed, Linkage::Ward)?;
    let tree = to_tree(&steps, &names)?;

    println!("{}", tree.to_newick());
    Ok(())
}
```

### Implementing `MatrixView`

`MatrixView` is open on purpose: a downstream crate can adapt its own storage and hand it to
`linkage`, and `necom` does not seal the trait. Generic algorithms trust the implementation instead
of re-checking every cell, so an implementation must hold these invariants:

* `size()` is the side of a square matrix, and every index passed to `get` / `get_or` is `< size()`;
  neither method may panic on such an index.
* `get` answers only "is there a value here": `Some` for a cell the matrix defines, `None` for an
  out-of-bounds index or a cell left undefined. A cell can be defined without being stored —
  `CondensedMatrix` reports its zero diagonal as `Some(0.0)`.
* `get_or` never panics and falls back to the default the implementation declares (`ScoringMatrix`'s
  `same` / `missing`, `0.0` for the other two), never to fabricated data: a cell where `get`
  returns `None` may only yield that default.
* Symmetry is a property of the data, not of the trait. An algorithm that needs a symmetric matrix
  checks it itself.

`NamedMatrix`, `CondensedMatrix`, and `ScoringMatrix` are the three implementations that ship with
the crate.

## Cut a tree into clusters

`cut::cut()` dispatches to every strategy that `necom cut` exposes and returns a `Partition`.
Cluster IDs are 1-based; unassigned leaves keep ID `0`.

```rust
use necom::cut::{self, Method};
use necom::phylo::tree::Tree;

fn main() -> necom::Result<()> {
    let tree = Tree::from_newick("((A:1,B:1):1,C:4);")?;

    let partition = cut::cut(&tree, Method::K(2))?;
    println!("{} clusters", partition.num_clusters()); // 2

    // `clusters()` returns a `BTreeMap`: keys ascend, members follow node id.
    for (cluster_id, members) in partition.clusters() {
        let names: Vec<String> = members
            .iter()
            .filter_map(|&id| tree.node(id).and_then(|n| n.name().map(str::to_string)))
            .collect();
        println!("{}: {}", cluster_id, names.join(", "));
    }

    Ok(())
}
```

Threshold-based variants take an `f64` instead of a count: `Method::Height(h)`,
`Method::RootDist(d)`, `Method::LeafDistMax(t)`, `Method::LeafDistMin(t)`,
`Method::LeafDistAvg(t)`, `Method::MaxClade(t)`, `Method::AvgClade(t)`,
`Method::MedClade(t)`, `Method::SumBranch(t)`, `Method::SingleLinkage(t)`, and
`Method::Inconsistent(t, depth)`.

`cut::validate_method(&tree, &method)` checks a method's `K`, thresholds, and depth without cutting
the tree; the scan commands use it to reject a bad range before opening an output file.

`cut::partition_to_labels(&partition, &tree)` converts a partition into `eval`'s `LabelMap`:
unnamed leaves become `Leaf_{id}`, unassigned leaves (cluster `0`) are skipped, and duplicate
leaf names are an error because a name-keyed map cannot represent them.

### Partitions and labels

`Partition` maps `NodeId` to `ClusterId`, a newtype over `u32`. `ClusterId::UNASSIGNED` (`0`) marks
leaves that no cluster claimed; every other value is a real label, and the constructors keep labels
dense in `1..=num_clusters()`. `from_u32` wraps a number that is already a `u32`, `from_usize` is
the checked `usize` → `u32` conversion, and `as_u32` returns the number the long-format output
prints.

`eval` deliberately keeps its own `LabelMap` (`HashMap<String, u32>`): there `0` is an ordinary
cluster label with no "unassigned" meaning, so the two concepts never share a type.
`partition_to_labels` is the bridge between them.

## Compare two partitions

`evaluate()` takes two `LabelMap`s (`HashMap<String, u32>`, one label per item) and returns all
twelve external metrics at once.

```rust
use necom::eval::{evaluate, LabelMap};

fn main() -> necom::Result<()> {
    let mut truth = LabelMap::new();
    truth.insert("A".to_string(), 0);
    truth.insert("B".to_string(), 0);
    truth.insert("C".to_string(), 1);

    let mut observed = LabelMap::new();
    observed.insert("A".to_string(), 0);
    observed.insert("B".to_string(), 0);
    observed.insert("C".to_string(), 1);

    let metrics = evaluate(&observed, &truth)?;

    // Every metric is `Option<f64>`: `None` means "undefined for these inputs".
    let show = |v: Option<f64>| match v {
        Some(x) => format!("{x:.3}"),
        None => "NA".to_string(),
    };
    println!(
        "ARI {}  AMI {}  V-measure {}",
        show(metrics.ari),
        show(metrics.ami),
        show(metrics.v_measure),
    );
    Ok(())
}
```

If the two partitions label partly different sample sets, `evaluate` is an `Err` rather than
silently scoring the intersection. Use `evaluate_overlap` to score the shared samples on purpose;
it is an `Err` when the two partitions share nothing at all.

The same pre-flight checks the CLI uses are public, so a library caller can report all problems
before rendering a single row: `ensure_aligned(a, b)` rejects partitions whose sample sets differ,
`ensure_covered(partition, names, source)` reports samples that a distance matrix or coordinate set
does not contain, and `retain_reference(reference, partition)` drops samples the reference does not
have (the `--no-singletons` case). They return `necom::Error`; `evaluate` keeps its strict
sample-set contract and never checks distance or coordinate coverage itself.

`Metrics` derives `PartialEq`, and because every field is `Option`, two results computed from the
same input compare equal — which `NaN` fields could never do.

Distance-based and coordinate-based metrics are separate entry points
(`silhouette_score`, `davies_bouldin_distance_score`, `calinski_harabasz_score`, …); see the `eval` module
docs for the exact input types.

`EvalTarget`, `run_single`, and `run_batch` sit one level above the metrics. They pick the metric
family that fits an input kind and render a fixed table for the CLI; what they print is exactly what
the metric functions return. A program that wants a different layout should call the metrics directly
rather than post-process that text.

## Notes and pitfalls

* **`NodeId` is a newtype, not a `usize`.** There is no `From<usize>`: ids come from the tree
  (`add_node`, `node_by_name`, `leaves`, …) and go back to a raw arena index through
  `NodeId::index()` (or `usize::from`). This keeps a node id from being silently swapped with a
  leaf index or a cluster id.
* **`NodeId` is not stable across `compact()`.** Nodes are removed lazily; `Tree::compact()`
  renumbers every surviving node, invalidating any `NodeId` you already hold.
  `phylo::tree::algo::prune_nodes()` and friends compact internally, so re-query by name
  afterwards.
* **Leaf order is document order.** `leaves()`, `leaf_names()`, `names()`, and
  `named_leaves()` all return nodes left to right as written in the Newick string, so
  `((A,B),C)` gives `A, B, C`.
* **Matrix reads can say "no value".** `get()` returns `Option`: `None` means the index is out of
  bounds or nothing was stored. `get_or()` applies the default the implementation declares
  (`ScoringMatrix`'s `same` / `missing`, `0.0` for the other two) rather than a fallback invented at
  the call site; [Implementing `MatrixView`](#implementing-matrixview) spells out the contract.
  Writes go through `set()`, which returns `Result` instead of dropping an out-of-bounds write.
* **Matrix distances are `f32`, tree branch lengths are `f64`.** `CondensedMatrix` stores `f32`;
  `Node::length` and all tree distance queries use `f64`.
* **The diagonal is synthesized, never validated.** `CondensedMatrix` answers `get(i, i)` with
  `Some(0.0)` and rejects `set(i, i, _)`; `NamedMatrix` stores a diagonal only after `set_diags` and
  then returns exactly what was stored. Neither `set` nor `set_diags` rejects non-finite values,
  because transforms such as `sqrt` and `log` legitimately write `NaN` / `Inf`; a value you stored
  reads back as itself rather than as `None`.
* **The `linalg` kernels trust their callers.** The two-slice functions assume equal lengths: debug
  builds assert on a mismatch, release builds truncate to the shorter slice. `vector_score` is the
  length-checked entry point, and the one to call when the lengths come from user input.
* **`Tree::set_node_length()` normalises bad input.** Zero, negative, `NaN`, and infinite lengths
  are stored as `None`; `Node::finite_length()` reports them as `0.0`.
* **Tree mutators are fallible; tree getters can be empty.** `set_node_name`, `set_node_property`,
  `set_node_length`, `remove_node`, and `detach_node` return `Result`: a missing or deleted id is an
  error, not a silent no-op. `remove_node` always deletes the whole subtree; `detach_node` is how you
  keep one, and the detached subtree stays in the arena, so `len()` still counts it. `height`,
  `diameter` / `diameter_weighted` / `diameter_unweighted`, and `colless` return `Option` — `None`
  means a missing node, an empty tree, or a non-binary tree, never `0.0`.
* **Distance units are an enum, not a `bool`.** `tree.height(id, Weighting::Unweighted)` and
  `tree.node_distance_in(a, b, Weighting::Unweighted)` read at the call site;
  `Weighting::for_tree(&tree)` picks the unit a tree can actually distinguish (branch lengths when
  any non-root length is set, edge count otherwise) and is worth computing once per loop.
  `algo::sort_by_name` and `algo::ladderize` take `SortOrder::Ascending` / `SortOrder::Descending`.
* **`Partition::clusters()` and `Coordinates::data()` are ordered.** Both return `BTreeMap`, so
  iteration is by cluster id / sample name rather than hash order, and two runs over the same input
  produce identical output. `Partition::from_assignment` and `Coordinates::new` still accept a
  `HashMap`.
* **Option structs are `#[non_exhaustive]`.** `StripTopology`, `SvgOptions`, `TransformSpec`, and
  `VectorScoreSpec` cannot be built with a struct literal from outside the crate; start from
  `Default::default()` (or `new()` where it exists) and assign the fields you need.
* **Rendering has two layers.** Convenience methods live on `Tree` (`to_newick`,
  `to_newick_with_format`, `to_newick_subtree`, `to_dot`, `to_svg`, `to_forest`); the same
  functions are exposed as free functions under `phylo::tree`. `to_forest` returns a
  `Result` because a negative `height` is rejected; `0.0` selects cladogram mode.
* **No feature flags, and no thread pool.** Every algorithm runs on the calling thread, so the
  library has no `rayon` dependency. Parallelise across inputs in your own code if you need to; the
  CLI's writer-thread + rayon helper stays in `necom-cli`.
* **The API is pre-1.0 and breaks in windows, not in patches.** A breaking change is collected into
  a release window and listed under *Breaking Changes* in `CHANGELOG.md`, so an upgrade either
  compiles unchanged or breaks in one place you can read. CI compares the public API against the
  previous tag with `cargo-semver-checks`, so a break that never reached the changelog shows up as a
  failed check rather than at a caller's site.
* **Output formatting is not your concern.** `clust` re-exports `format_flat_clusters` /
  `format_flat_clusters_with_rep` and `cut` re-exports `format_clusters`; they produce the exact
  text that the CLI prints, so reuse them if you want identical output.

## Related documentation

* [docs.rs/necom](https://docs.rs/necom) for the generated API reference, or
  `cargo doc --open -p necom` for a local build.
* [Newick Trees](nwk.md), [Matrix Processing](mat.md), [Clustering](clust.md), [Tree Cutting](cut.md),
  [Evaluation](eval.md) for the behaviour behind each function.
* [File Formats](formats.md) for the input formats the loaders accept.

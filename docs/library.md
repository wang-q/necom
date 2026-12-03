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

Everything lives directly under `necom::`.

## Module map

| Module | Contents |
| --- | --- |
| `clust` | `Dbscan`, `KMedoids`, `Mcl`, `linkage` / `linkage_inplace` / `to_tree`, `nj`, `upgma`, `scan`, `connected_components` |
| `cut` | `Method`, `CutSpec`, `cut` / `dispatch_cut`, the `cut_*` strategies, `Partition` / `Cluster` |
| `eval` | External metrics (`evaluate`, `Metrics`), distance metrics, coordinate metrics |
| `pairmat` | `CondensedMatrix`, `NamedMatrix`, `MatrixView`, `ScoringMatrix` |
| `phylo` | `Tree`, `Node`, Newick I/O, comparisons, rendering |
| `feature` | `FeatureVector` for `mat from-vector` and coordinate metrics |
| `linalg` | Distance and similarity primitives |

All fallible functions return `anyhow::Result`, so a `main` returning `anyhow::Result<()>` can use
`?` directly. The Newick parse entry points (`Tree::from_newick`, `Tree::from_newick_multi`) are
the exception: they return `TreeError`.

## Parse a tree and query it

```rust
use necom::phylo::tree::Tree;

fn main() -> anyhow::Result<()> {
    let tree = Tree::from_newick("((A:1,B:2)AB:3,C:4)Root;")?;

    println!("{} nodes", tree.len()); // 5

    let root = tree.get_root().unwrap();
    println!("{:?}", tree.get_leaf_names()); // [Some("A"), Some("B"), Some("C")]

    let a = tree.get_node_by_name("A").unwrap();
    let c = tree.get_node_by_name("C").unwrap();

    // (weighted distance, number of edges)
    println!("{:?}", tree.get_distance(a, c)?); // (8.0, 3)

    for id in tree.preorder(root) {
        if let Some(node) = tree.get_node(id) {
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
    println!("{} leaves", tree.get_leaves().len());
}
```

## Cluster a distance matrix

`linkage()` and `linkage_inplace()` accept anything implementing `MatrixView<f32>`.
`linkage_inplace()` consumes a `CondensedMatrix`, avoiding an extra allocation.

```rust
use necom::clust::{linkage_inplace, to_tree, Linkage};
use necom::pairmat::CondensedMatrix;

fn main() -> anyhow::Result<()> {
    // Condensed upper triangle: d(A,B) = 1, d(A,C) = 4, d(B,C) = 4.
    let matrix = CondensedMatrix::from_vec(3, vec![1.0, 4.0, 4.0])?;

    let steps = linkage_inplace(matrix, Linkage::Average);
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

fn main() -> anyhow::Result<()> {
    let matrix = NamedMatrix::from_relaxed_phylip("dist.phy")?;
    let (names, condensed, _) = matrix.into_parts();

    let steps = linkage_inplace(condensed, Linkage::Ward);
    let tree = to_tree(&steps, &names)?;

    println!("{}", tree.to_newick());
    Ok(())
}
```

## Cut a tree into clusters

`cut::cut()` dispatches to every strategy that `necom cut` exposes and returns a `Partition`.
Cluster IDs are 1-based; unassigned leaves keep ID `0`.

```rust
use necom::cut::{self, Method};
use necom::phylo::tree::Tree;

fn main() -> anyhow::Result<()> {
    let tree = Tree::from_newick("((A:1,B:1):1,C:4);")?;

    let partition = cut::cut(&tree, Method::K(2))?;
    println!("{} clusters", partition.num_clusters()); // 2

    let mut clusters: Vec<_> = partition.clusters().into_iter().collect();
    clusters.sort_by_key(|(cluster_id, _)| *cluster_id);
    for (cluster_id, members) in clusters {
        let names: Vec<String> = members
            .iter()
            .filter_map(|&id| tree.get_node(id).and_then(|n| n.name().map(str::to_string)))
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

## Compare two partitions

`evaluate()` takes two `LabelMap`s (`HashMap<String, u32>`, one label per item) and returns all
twelve external metrics at once.

```rust
use necom::eval::{evaluate, LabelMap};

fn main() -> anyhow::Result<()> {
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

Distance-based and coordinate-based metrics are separate entry points
(`silhouette_score`, `davies_bouldin_distance_score`, `calinski_harabasz_score`, …); see the `eval` module
docs for the exact input types.

## Notes and pitfalls

* **`NodeId` is not stable across `compact()`.** Nodes are removed lazily; `Tree::compact()`
  renumbers every surviving node, invalidating any `NodeId` you already hold.
  `phylo::tree::algo::prune_nodes()` and friends compact internally, so re-query by name
  afterwards.
* **Leaf order is document order.** `get_leaves()`, `get_leaf_names()`, `get_names()`, and
  `get_named_leaves()` all return nodes left to right as written in the Newick string, so
  `((A,B),C)` gives `A, B, C`.
* **Matrix reads can say "no value".** `get()` returns `Option`: `None` means the index is out of
  bounds or nothing was stored. Both implementations of `MatrixView` provide `get_or()`, which
  applies their declared default (`ScoringMatrix`'s `same` / `missing`, or `0.0` for `NamedMatrix`);
  algorithms read that instead of inventing a fallback. `CondensedMatrix` needs no `get_or`:
  every valid triangle index holds a value. Writes go through `set()`, which returns `Result`
  instead of dropping an out-of-bounds write.
* **Matrix distances are `f32`, tree branch lengths are `f64`.** `CondensedMatrix` stores `f32`;
  `Node::length` and all tree distance queries use `f64`.
* **`Tree::set_node_length()` normalises bad input.** Zero, negative, `NaN`, and infinite lengths
  are stored as `None`; `Node::finite_length()` reports them as `0.0`.
* **Rendering has two layers.** Convenience methods live on `Tree` (`to_newick`,
  `to_newick_with_format`, `to_newick_subtree`, `to_dot`, `to_svg`, `to_forest`); the same
  functions are exposed as free functions under `phylo::tree`. `to_forest` returns a
  `Result` because a negative `height` is rejected; `0.0` selects cladogram mode.
* **No feature flags, and no thread pool.** Every algorithm runs on the calling thread, so the
  library has no `rayon` dependency. Parallelise across inputs in your own code if you need to; the
  CLI's writer-thread + rayon helper stays in `necom-cli`.
* **Output formatting is not your concern.** `clust` re-exports `format_flat_clusters` /
  `format_flat_clusters_with_rep` and `cut` re-exports `format_clusters`; they produce the exact
  text that the CLI prints, so reuse them if you want identical output.

## Related documentation

* [docs.rs/necom](https://docs.rs/necom) for the generated API reference, or
  `cargo doc --open -p necom` for a local build.
* [Newick Trees](nwk.md), [Matrix Processing](mat.md), [Clustering](clust.md), [Tree Cutting](cut.md),
  [Evaluation](eval.md) for the behaviour behind each function.
* [File Formats](formats.md) for the input formats the loaders accept.

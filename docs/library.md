# Using `necom` as a Library

The project is split into two crates:

* `necom` — algorithms only. No `clap`, no command-line parsing, no `stdout` writes.
* `necom-cli` — the `necom` binary, a thin shell over `necom`.

Depend on `necom` when you want the algorithms inside another Rust program: a pipeline driver, a
web service, a notebook-style analysis tool, or a test harness.

## Add the dependency

```toml
[dependencies]
necom = "0.4"
```

Until the first crates.io release lands, point `Cargo.toml` at the repository or a local checkout
instead:

```toml
[dependencies]
necom = { git = "https://github.com/wang-q/necom" }

# or, for a local checkout:
# necom = { path = "../necom/crates/necom" }
```

Everything lives below `necom::libs`; the crate root re-exports only the I/O helpers
(`necom::read_lines`, `necom::reader`, `necom::writer`).

## Module map

| Path | Contents |
| --- | --- |
| `libs::clust` | `hier`, `dbscan`, `scan_dbscan`, `k_medoids`, `mcl`, `nj`, `upgma`, `connected_components` |
| `libs::cut` | Tree-to-partition strategies (`k`, `height`, `root_dist`, clade metrics, `single_linkage`) |
| `libs::eval` | External metrics (`evaluate`, `Metrics`), distance metrics, coordinate metrics |
| `libs::pairmat` | `CondensedMatrix`, `NamedMatrix`, `MatrixView`, `ScoringMatrix` |
| `libs::phylo` | `Tree`, `Node`, Newick I/O, comparisons, rendering |
| `libs::feature` | `FeatureVector` for `mat from-vector` and coordinate metrics |
| `libs::linalg` | Distance and similarity primitives |
| `libs::io` | `read_lines`, `reader`, `writer` |
| `libs::par` | Parallel helper utilities (built on `rayon`) |

All fallible functions return `anyhow::Result`, so a `main` returning `anyhow::Result<()>` can use
`?` directly.

## Parse a tree and query it

```rust
use necom::libs::phylo::tree::Tree;

fn main() -> anyhow::Result<()> {
    let tree = Tree::from_newick("((A:1,B:2)AB:3,C:4)Root;")?;

    println!("{} nodes", tree.len()); // 5

    let root = tree.get_root().unwrap();
    println!("{:?}", tree.get_leaf_names()); // [Some("C"), Some("B"), Some("A")]

    let a = tree.get_node_by_name("A").unwrap();
    let c = tree.get_node_by_name("C").unwrap();

    // (weighted distance, number of edges)
    println!("{:?}", tree.get_distance(a, c)?); // (8.0, 3)

    for id in tree.preorder(root) {
        if let Some(node) = tree.get_node(id) {
            println!("{} {}", id, node.name.as_deref().unwrap_or("-"));
        }
    }

    Ok(())
}
```

`Tree::from_file()` instead returns `Vec<Tree>`, because a Newick file may hold several trees:

```rust
use necom::libs::phylo::tree::Tree;

let trees = Tree::from_file("trees.nwk")?;
for tree in &trees {
    println!("{} leaves", tree.get_leaves().len());
}
```

## Cluster a distance matrix

`linkage()` and `linkage_inplace()` accept anything implementing `MatrixView<f32>`.
`linkage_inplace()` consumes a `CondensedMatrix`, avoiding an extra allocation.

```rust
use necom::libs::clust::hier::{linkage_inplace, to_tree, Method};
use necom::libs::pairmat::CondensedMatrix;

fn main() -> anyhow::Result<()> {
    // Condensed upper triangle: d(A,B) = 1, d(A,C) = 4, d(B,C) = 4.
    let matrix = CondensedMatrix::from_vec(3, vec![1.0, 4.0, 4.0])?;

    let steps = linkage_inplace(matrix, Method::Average);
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
use necom::libs::clust::hier::{linkage_inplace, to_tree, Method};
use necom::libs::pairmat::NamedMatrix;

fn main() -> anyhow::Result<()> {
    let matrix = NamedMatrix::from_relaxed_phylip("dist.phy")?;
    let (names, condensed) = matrix.into_parts();

    let steps = linkage_inplace(condensed, Method::Ward);
    let tree = to_tree(&steps, &names)?;

    println!("{}", tree.to_newick());
    Ok(())
}
```

## Cut a tree into clusters

`cut::cut()` dispatches to every strategy that `necom cut` exposes and returns a `Partition`.
Cluster IDs are 1-based; unassigned leaves keep ID `0`.

```rust
use necom::libs::cut::{self, Method};
use necom::libs::phylo::tree::Tree;

fn main() -> anyhow::Result<()> {
    let tree = Tree::from_newick("((A:1,B:1):1,C:4);")?;

    let partition = cut::cut(&tree, Method::K(2))?;
    println!("{} clusters", partition.num_clusters); // 2

    let mut clusters: Vec<_> = partition.get_clusters().into_iter().collect();
    clusters.sort_by_key(|(cluster_id, _)| *cluster_id);
    for (cluster_id, members) in clusters {
        let names: Vec<String> = members
            .iter()
            .filter_map(|&id| tree.get_node(id).and_then(|n| n.name.clone()))
            .collect();
        println!("{}: {}", cluster_id, names.join(", "));
    }

    Ok(())
}
```

Threshold-based variants take an `f64` instead of a count: `Method::Height(h)`,
`Method::RootDist(d)`, `Method::MaxClade(t)`, `Method::AvgClade(t)`, `Method::MedClade(t)`,
`Method::SumBranch(t)`, `Method::SingleLinkage(t)`, and `Method::Inconsistent(t, depth)`.

## Compare two partitions

`evaluate()` takes two `LabelMap`s (`HashMap<String, u32>`, one label per item) and returns all
twelve external metrics at once.

```rust
use necom::libs::eval::{evaluate, LabelMap};

fn main() {
    let mut truth = LabelMap::new();
    truth.insert("A".to_string(), 0);
    truth.insert("B".to_string(), 0);
    truth.insert("C".to_string(), 1);

    let mut observed = LabelMap::new();
    observed.insert("A".to_string(), 0);
    observed.insert("B".to_string(), 0);
    observed.insert("C".to_string(), 1);

    let metrics = evaluate(&observed, &truth);
    println!("ARI {:.3}  AMI {:.3}  V-measure {:.3}", metrics.ari, metrics.ami, metrics.v_measure);
}
```

Distance-based and coordinate-based metrics are separate entry points
(`silhouette_score`, `davies_bouldin_score`, `calinski_harabasz_score`, …); see the `eval` module
docs for the exact input types.

## Notes and pitfalls

* **`NodeId` is not stable across `compact()`.** Nodes are removed lazily; `Tree::compact()`
  renumbers every surviving node, invalidating any `NodeId` you already hold. `algo::prune_nodes()`
  and friends compact internally, so re-query by name afterwards.
* **Leaf order is traversal order, not file order.** `get_leaves()` and `get_leaf_names()` use an
  explicit-stack DFS, so leaves come back depth-first with sibling order reversed — for
  `((A,B),C)` you get `C, B, A`. Sort explicitly if you need a stable order.
* **Matrix distances are `f32`, tree branch lengths are `f64`.** `CondensedMatrix` stores `f32`;
  `Node::length` and all tree distance queries use `f64`.
* **`Node::set_length()` normalises bad input.** Zero, negative, `NaN`, and infinite lengths are
  stored as `None`; `Node::finite_length()` reports them as `0.0`.
* **Rendering has two layers.** Convenience methods live on `Tree` (`to_newick`,
  `to_newick_with_format`, `to_newick_subtree`, `to_dot`, `to_svg`); the same functions are exposed
  as free functions under `libs::phylo::tree::io`, plus `io::to_forest` for LaTeX.
* **No feature flags.** `rayon` parallelism is compiled in unconditionally and used where the
  algorithms document it.
* **Output formatting is not your concern.** The `format` submodules in `clust`, `cut`, and `eval`
  produce the exact text that the CLI prints; reuse them if you want identical output.

## Related documentation

* [docs.rs/necom](https://docs.rs/necom) for the generated API reference, or
  `cargo doc --open -p necom` for a local build.
* [Newick Trees](nwk.md), [Matrix Processing](mat.md), [Clustering](clust.md), [Tree Cutting](cut.md),
  [Evaluation](eval.md) for the behaviour behind each function.
* [File Formats](formats.md) for the input formats the loaders accept.

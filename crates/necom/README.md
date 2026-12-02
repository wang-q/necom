# necom

Core algorithms for **clustering**, **distance-matrix processing**, and **phylogenetic-tree
manipulation**, extracted from the [`necom`](https://github.com/wang-q/necom) command-line toolkit.

This crate contains no `clap` dependency and performs no `stdout` writes, so it can be embedded in
other Rust programs. Everything is reachable through `necom::libs`.

## What's inside

| Module | Contents |
| --- | --- |
| `libs::clust` | Hierarchical (NN-chain), DBSCAN, k-medoids, MCL, connected components, NJ, UPGMA |
| `libs::cut` | Tree-to-partition strategies (height, K, root distance, clade metrics, dynamic cuts) |
| `libs::eval` | External, distance-based, and coordinate-based cluster metrics |
| `libs::pairmat` | `CondensedMatrix`, `NamedMatrix`, `MatrixView` |
| `libs::phylo` | Newick parsing, tree manipulation and queries, Robinson-Foulds comparison, SVG/DOT/LaTeX rendering |
| `libs::feature` | `FeatureVector` input type for pairwise scoring |
| `libs::linalg` | Distance and similarity primitives |

All fallible functions return `anyhow::Result`.

## Example

```rust
use necom::libs::clust::hier::{linkage_inplace, to_tree, Method};
use necom::libs::pairmat::CondensedMatrix;

fn main() -> anyhow::Result<()> {
    // Condensed upper triangle: d(A,B) = 1, d(A,C) = 4, d(B,C) = 4.
    let matrix = CondensedMatrix::from_vec(3, vec![1.0, 4.0, 4.0])?;
    let steps = linkage_inplace(matrix, Method::Average);

    let names: Vec<String> = ["A", "B", "C"].iter().map(|s| s.to_string()).collect();
    let tree = to_tree(&steps, &names)?;

    assert_eq!(tree.to_newick(), "(C:2,(A:0.5,B:0.5):1.5);");
    Ok(())
}
```

## Notes

* `NodeId` is an arena index and is invalidated by `Tree::compact()`.
* Matrix distances are `f32`; tree branch lengths are `f64`.
* Leaf order from `get_leaves()` is traversal order, not input order.
* The command-line binary lives in the `necom-cli` crate.

## Documentation

* API reference: <https://docs.rs/necom>
* Repository guide, including a longer library walkthrough: <https://github.com/wang-q/necom>

## License

MIT

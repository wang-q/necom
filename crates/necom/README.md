# necom

Core algorithms for **clustering**, **distance-matrix processing**, and **phylogenetic-tree
manipulation**, extracted from the [`necom`](https://github.com/wang-q/necom) command-line toolkit.

This crate contains no `clap` dependency and performs no implicit `stdin`/`stdout` handling, so it
can be embedded in other Rust programs. Loaders accept explicit readers, and the crate never writes
to `stdout`.

## What's inside

| Module | Contents |
| --- | --- |
| `clust` | Hierarchical (NN-chain), DBSCAN, k-medoids, MCL, connected components, NJ, UPGMA |
| `cut` | Tree-to-partition strategies (height, K, root distance, clade metrics, dynamic cuts) |
| `eval` | External, distance-based, and coordinate-based cluster metrics |
| `pairmat` | `CondensedMatrix`, `NamedMatrix`, `MatrixView` |
| `phylo` | Newick parsing, tree manipulation and queries, Robinson-Foulds comparison, SVG/DOT/LaTeX rendering |
| `feature` | `FeatureVector` input type for pairwise scoring |
| `linalg` | Distance and similarity primitives |

Every fallible function returns `necom::Result<T>`, whose error type is the
`necom::Error` enum, so a caller can `match` on the failure kind instead of
parsing a message. Newick syntax errors keep their own `TreeError` type and
arrive wrapped in `Error::Parse`.

## Example

```rust
use necom::clust::{linkage, to_tree, Linkage};
use necom::pairmat::CondensedMatrix;

fn main() -> necom::Result<()> {
    // Condensed upper triangle: d(A,B) = 1, d(A,C) = 4, d(B,C) = 4.
    let matrix = CondensedMatrix::from_vec(3, vec![1.0, 4.0, 4.0])?;
    let steps = linkage(&matrix, Linkage::Average)?;

    let names: Vec<String> = ["A", "B", "C"].iter().map(|s| s.to_string()).collect();
    let tree = to_tree(&steps, &names)?;

    assert_eq!(tree.to_newick(), "(C:2,(A:0.5,B:0.5):1.5);");
    Ok(())
}
```

## Notes

* `NodeId` is an arena index and is invalidated by `Tree::compact()`.
* Matrix distances are `f32`; tree branch lengths are `f64`.
* Leaf order from `leaves()` is document order (left to right in the Newick
  string), which may differ from the row order of an input matrix.
* The command-line binary lives in the `necom-cli` crate.

## Documentation

* API reference: <https://docs.rs/necom>
* Repository guide, including a longer library walkthrough: <https://github.com/wang-q/necom>

## License

MIT

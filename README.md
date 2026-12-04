# necom — NWK, CLUST, and MAT Toolkit

[![Build](https://github.com/wang-q/necom/actions/workflows/build.yml/badge.svg)](https://github.com/wang-q/necom/actions)
[![codecov](https://codecov.io/gh/wang-q/necom/branch/master/graph/badge.svg)](https://codecov.io/gh/wang-q/necom)
[![crates.io](https://img.shields.io/crates/v/necom-cli.svg)](https://crates.io/crates/necom-cli)
[![docs.rs](https://docs.rs/necom/badge.svg)](https://docs.rs/necom)
[![license](https://img.shields.io/github/license/wang-q/necom)](https://github.com/wang-q/necom)
[![MSRV](https://img.shields.io/badge/MSRV-1.89-blue)](https://github.com/wang-q/necom/blob/master/rust-toolchain.toml)
[![Documentation](https://img.shields.io/badge/docs-online-blue)](https://wang-q.github.io/necom/)

`necom` is a toolkit for **clustering**, **distance-matrix processing**, and **phylogenetic-tree
manipulation**, shipped in two forms:

| Crate | Contents |
| --- | --- |
| [`necom-cli`](https://crates.io/crates/necom-cli) | the `necom` command-line program |
| [`necom`](https://crates.io/crates/necom) | the algorithms, as a library with no CLI dependencies |

Pick the binary if you want to run commands on files; pick the library if you want to call the
algorithms from your own Rust code.

The name is formed from its three command families — **NWK**, **CLUST**, and **MAT** — with vowels
inserted in alphabetical order. It also echoes the Latin *nexum* ("tie" or "bond"), reflecting the
toolkit's focus on connections between clusters, matrix entries, and tree nodes.

## Features

- **Clustering** (`necom clust`): hierarchical (NN-chain), DBSCAN, K-medoids, MCL, connected
  components, plus tree-building algorithms (Neighbor-Joining, UPGMA).
- **Evaluation** (`necom eval`): partition metrics (ARI, AMI, NMI, FMI, Jaccard, etc.), tree
  topology distances (Robinson-Foulds, KF), and branch-support replication.
- **Tree cutting** (`necom cut`): split Newick trees into flat partitions by height, K, root
  distance, clade size, dynamic cut, or hybrid dynamic + PAM; parameter sweeps via `scan-*`.
- **Matrix utilities** (`necom mat`): PHYLIP/pair format conversion, subsetting, pairwise
  comparison (Pearson, Spearman, cosine, Jaccard, MAE), and transformations (log, sqrt, normalize,
  etc.); `from-vector` computes pairwise scores from feature vectors.
- **Tree operations** (`necom nwk`): rerooting, pruning, renaming, subtree extraction, topology
  comparison, statistics, distance, and visualization (SVG, DOT, LaTeX Forest).
- **Pipelines** (`necom pl condense`): integrated workflows such as taxonomic tree condensation.
- **Pipeline-friendly**: reads from `stdin` / writes to `stdout` where possible, with predictable
  output and composable subcommands.
- **Embeddable**: the same algorithms are available as the `necom` library crate, without the
  command-line layer.
- **Robust**: Rust implementation with a zero-panic policy for malformed inputs.

## Commands

- `necom clust` — `cc`, `dbscan`, `hier`, `k-medoids`, `mcl`, `nj`, `scan-dbscan`, `upgma`
- `necom cut` — `simple`, `dynamic`, `hybrid`, `scan-simple`, `scan-dynamic`
- `necom eval` — `compare`, `partition`, `replicate`
- `necom mat` — `compare`, `format`, `from-vector`, `subset`, `to-pair`, `to-phylip`, `transform`
- `necom nwk`
    - Information: `stat`, `label`, `distance`
    - Manipulation: `order`, `prune`, `rename`, `replace`, `reroot`, `subtree`, `topo`
    - Visualization: `comment`, `indent`, `to-dot`, `to-svg`, `to-tex`
- `necom pl` — `condense`

## Install

Current release: 0.5.0

`necom` requires Rust 1.89 or newer (stable), auto-installed by `cargo` on first use.

### Command line

```bash
# From crates.io:
cargo install necom-cli

# Or from a checkout:
cargo install --path crates/necom-cli --force
```

Until the first crates.io release lands, use the `--path` form above. Prebuilt binaries for Linux,
macOS, and Windows are attached to each [GitHub release](https://github.com/wang-q/necom/releases).

### Library

```toml
[dependencies]
necom = "0.4"
```

### Versioning

This is a pre-1.0 library: the public API is still settling. Breaking changes are collected into
short release windows rather than sprinkled across patch releases, so an upgrade either compiles
unchanged or breaks in a way that is listed in one place. Check the *Breaking Changes* section of
[`CHANGELOG.md`](https://github.com/wang-q/necom/blob/master/CHANGELOG.md) before upgrading — it says
which names moved and what replaced them.

## Quick start

After installation, the `necom` binary is available in your `PATH`:

```bash
necom --help
necom clust --help
necom cut --help
necom eval --help
necom mat --help
necom nwk --help
necom pl --help
```

### Examples

The examples below use the test data shipped in this repository; run them from the repository root.

```bash
# Hierarchical clustering from a PHYLIP distance matrix
necom clust hier crates/necom-cli/tests/mat/IBPA.phy
# (((IBPA_ECOLI_GA:0.0358,(A0A192CFC5_ECO25,(IBPA_ECOLI,IBPA_ESCF3)):0.0358):0.1467,...

# Compare two distance matrices
necom mat compare crates/necom-cli/tests/mat/IBPA.phy \
    crates/necom-cli/tests/mat/IBPA.71.phy
# Method  Score
# pearson 0.935803

# Tree statistics
necom nwk stat crates/necom-cli/tests/newick/catarrhini.nwk
# Type    phylogram
# nodes   19
# leaves  10
# rooted  Yes
# dichotomies     9
# leaf labels     10
# internal labels 6
# edges with length       18
# edges without length    0
# cherries        3
# sackin  36
# colless 8

# Cut a tree into clusters by height
necom cut simple --height 0.05 crates/necom-cli/tests/newick/catarrhini.nwk
# Cercopithecus
# Colobus
# Gorilla
# ...

# Evaluate a partition against ground truth
necom eval partition result.tsv --other truth.tsv

# Condense a tree by taxonomy
necom pl condense --taxon crates/necom-cli/tests/pipeline/strains.taxon.tsv \
    crates/necom-cli/tests/pipeline/minhash.reroot.newick
```

## Using it as a library

```rust
use necom::clust::{linkage, to_tree, Linkage};
use necom::pairmat::CondensedMatrix;

fn main() -> necom::Result<()> {
    // Condensed upper triangle: d(A,B) = 1, d(A,C) = 4, d(B,C) = 4.
    let matrix = CondensedMatrix::from_vec(3, vec![1.0, 4.0, 4.0])?;
    let steps = linkage(&matrix, Linkage::Average)?;

    let names: Vec<String> = ["A", "B", "C"].iter().map(|s| s.to_string()).collect();
    let tree = to_tree(&steps, &names)?;

    println!("{}", tree.to_newick()); // (C:2,(A:0.5,B:0.5):1.5);
    Ok(())
}
```

All algorithms live directly under the crate root (`clust`, `cut`, `eval`, `pairmat`, `phylo`,
`feature`, `linalg`), and every fallible function returns `necom::Result`; the error type is the
`necom::Error` enum. Newick syntax errors keep their own `TreeError`, wrapped in `Error::Parse`. See
[`docs/library.md`](docs/library.md) for the module map, more examples, and the `NodeId`
invalidation rules that apply after `Tree::compact()`.

## Documentation

Extended documentation for each command is available in `docs/`:

- [`docs/clust.md`](docs/clust.md) — clustering algorithms
- [`docs/cut.md`](docs/cut.md) — tree cutting
- [`docs/eval.md`](docs/eval.md) — evaluation overview (partition & tree comparison)
- [`docs/eval-partition.md`](docs/eval-partition.md) — partition evaluation deep dive
- [`docs/mat.md`](docs/mat.md) — matrix utilities
- [`docs/nwk.md`](docs/nwk.md) — Newick tree operations
- [`docs/nwk-viz.md`](docs/nwk-viz.md) — tree visualization (LaTeX Forest / SVG)
- [`docs/pl.md`](docs/pl.md) — integrated pipelines
- [`docs/formats.md`](docs/formats.md) — shared file format conventions
- [`docs/cli.md`](docs/cli.md) — flags whose meaning depends on the command
- [`docs/library.md`](docs/library.md) — using `necom` as a Rust library

Per-subcommand help text ships inside the `necom-cli` crate under
[`crates/necom-cli/help/`](crates/necom-cli/help/) and is compiled into the binary, so it is
always available via `necom <command> <subcommand> --help`. The rendered mdBook site is published at
[https://wang-q.github.io/necom/](https://wang-q.github.io/necom/), and the API reference at
[docs.rs/necom](https://docs.rs/necom).

## Author

Qiang Wang [wang-q@outlook.com](mailto:wang-q@outlook.com)

## License

MIT.

Copyright by Qiang Wang. 2024-

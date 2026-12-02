# necom-cli

The `necom` command-line toolkit for **clustering**, **distance-matrix processing**, and
**phylogenetic-tree manipulation**.

This crate installs the `necom` binary. The algorithms live in the companion [`necom`](https://crates.io/crates/necom)
crate, which you can depend on directly.

## Install

```bash
cargo install necom-cli
```

Requires Rust 1.89 or newer (stable).

## Commands

- `necom clust` — `cc`, `dbscan`, `hier`, `k-medoids`, `mcl`, `nj`, `scan-dbscan`, `upgma`
- `necom cut` — `simple`, `dynamic`, `hybrid`, `scan-simple`, `scan-dynamic`
- `necom eval` — `compare`, `partition`, `replicate`
- `necom mat` — `compare`, `format`, `from-vector`, `subset`, `to-pair`, `to-phylip`, `transform`
- `necom nwk` — `stat`, `label`, `distance`, `order`, `prune`, `rename`, `replace`, `reroot`,
  `subtree`, `topo`, `comment`, `indent`, `to-dot`, `to-svg`, `to-tex`
- `necom pl` — `condense`

## Example

```bash
# Hierarchical clustering from a PHYLIP distance matrix
necom clust hier dist.phy

# Tree statistics
necom nwk stat tree.nwk

# Cut a tree into clusters by height
necom cut simple --height 0.05 tree.nwk
```

Every subcommand reads `stdin` and writes `stdout` where it makes sense, and `--help` includes the
full reference text for that command.

## Documentation

Full guide: <https://wang-q.github.io/necom/>

## License

MIT

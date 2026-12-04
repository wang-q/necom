# necom pl

The `necom pl` module provides integrated pipelines that combine multiple `necom` operations into a
single command.

Currently, only one pipeline is implemented:

- `condense`: Condense monophyletic subtrees based on a taxonomy TSV file.

For command-line options and usage examples, see [`help/pl/condense.md`](help/pl/condense.md).

## Output files

The condensed trees go to `-o`/`--outfile` (default `stdout`). The optional map file — original node
name and condensed label, tab-separated — is written with `--map` to `condensed.tsv` in the current
working directory, or with `--map-out <path>` to a path of your choice (`--map-out` implies `--map`).
Rows are deduplicated on the `(node name, label)` pair and keep first-occurrence order across all input
trees.

The two outputs must not share a path: `--map-out` equal to `--outfile` is rejected, because the
second write would overwrite the first. Passing `stdout` for either one appends both to the stream
instead (trees first, then the map).

## Full Example with Test Data

```bash
necom pl condense --taxon crates/necom-cli/tests/pipeline/strains.taxon.tsv \
    crates/necom-cli/tests/pipeline/minhash.reroot.newick
```

Writing both outputs to files:

```bash
necom pl condense --taxon strains.taxon.tsv strains.newick \
    -o condensed.nwk --map-out condensed.map.tsv
```


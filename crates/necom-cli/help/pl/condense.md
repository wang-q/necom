Condense monophyletic subtrees whose leaves share the same taxonomic term at a selected rank into a single node.

Input:

* `<infile>`: Newick tree whose leaf labels match the first column of the taxonomy TSV. Use `stdin` for standard input.
* `--taxon <taxon.tsv>`: Tab-separated file without header, containing at least 2 columns:
    * Column 1: node name (must match leaf labels in the Newick file).
    * Column 2+: taxonomic terms (e.g., species, genus, family).

Output:

* Condensed Newick trees written to `-o`/`--outfile` or `stdout`, one compact single-line tree per input tree. A multi-tree input keeps every tree, whether or not a group matched it.
* With `--map` (or `--map-out`), also writes a map file. It contains two tab-separated columns: original node name and condensed label.
    * Default path is `condensed.tsv` in the current working directory; `--map-out <path>` sends it elsewhere. `--map-out` implies `--map`.
    * Both filenames must differ: giving `--map-out` the same path as `--outfile` is an error, since the second write would destroy the first. Pass `stdout` on either side to append both outputs to the same stream instead (trees first, then the map).
    * Rows are deduplicated on the `(node name, label)` pair and keep first-occurrence order, across all input trees.

Notes:

* At most one input may be `stdin`; a second read of standard input starts at EOF.
* Use `--rank` to select which column(s) of the taxonomy TSV to use for grouping (1-based index, default: `2`).
* Multiple `--rank` values may be supplied to condense at multiple levels; they run in the order given, so `--rank 2 --rank 3` and `--rank 3 --rank 2` can produce different trees.
* Only monophyletic subtrees with the same taxonomic term are condensed; non-monophyletic groups are skipped.
* Condensed nodes are named `{term}||{count}`, where `{count}` is the number of leaves in the taxon group, including leaves already absorbed by an earlier rank.
* Condensed nodes carry `member=<count>` and `tri=white` comments for visualization. `member` counts only the leaves that were still separate nodes when the group was condensed, so with nested ranks it can be smaller than `{count}` (e.g. `F||4` with `member=2`).

Examples:

1. Condense by species (2nd column)
   `necom pl condense --taxon taxon.tsv tree.nwk`

2. Condense by genus (3rd column)
   `necom pl condense --taxon taxon.tsv --rank 3 tree.nwk`

3. Condense by multiple ranks
   `necom pl condense --taxon taxon.tsv --rank 2 --rank 3 tree.nwk`

4. Output a mapping file alongside the condensed tree
   `necom pl condense --taxon taxon.tsv --map tree.nwk -o condensed.nwk`

5. Send the map to a specific path (`--map-out` implies `--map`)
   `necom pl condense --taxon taxon.tsv --map-out species_map.tsv tree.nwk -o condensed.nwk`
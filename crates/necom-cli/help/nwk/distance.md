Calculate distances between nodes or generate distance matrices.

Input:

* A valid Newick tree file.
* If the file contains multiple trees, only the first tree is processed.

Notes:

* At most one input may be `stdin`; a second read of standard input starts at EOF.
* `--method` chooses which distance to report (`--method root` by default):
    * `root` (default): distance from each node to the root. Output: `Node \t Distance`.
    * `parent`: distance from each node to its parent. Output: `Node \t Distance`.
    * `pairwise`: distance between every pair of selected nodes, including self-pairs and both `(i, j)` and `(j, i)` orderings. Output: `Node1 \t Node2 \t Distance`.
    * `lca`: distance from each node in a pair to their Lowest Common Ancestor (LCA), for all selected-node pairs. Output: `Node1 \t Node2 \t Dist1 \t Dist2`.
* `--phylip` is an output switch, not a distance: it writes a PHYLIP matrix for the selected nodes instead of a table, and `--method` has no effect. The two are separate because a matrix has a different contract from a table (taxon naming, no row per node).
* All methods use one unit per tree: sums of branch lengths when the tree has any positive non-root branch length, otherwise edge counts. A length on the root is ignored.
* Use `--no-internal` / `-I` to exclude internal nodes and `--no-leaf` / `-L` to exclude leaf nodes.
* Use `-n` / `-l` / `-x` to restrict reported nodes to a name, name-list file, or regex.
* When no name-based filter is given, all selected nodes (respecting `-I`/`-L`) are reported.
* `--phylip` labels unnamed nodes `#<id>` (`_1`, `_2`, … appended on collision). Selected nodes that have a name must not contain whitespace. `-I` excludes every internal node, named ones included; if you need named internal nodes in the matrix, keep them and accept `#<id>` for the unnamed ones. An empty selection fails instead of writing a header with zero taxa.

Examples:

1. Distances to root (default)
   `necom nwk distance tree.nwk`

2. Pairwise distances
   `necom nwk distance tree.nwk --method pairwise`

3. Generate a PHYLIP matrix from the leaves
   `necom nwk distance tree.nwk --phylip -I > matrix.phy`

4. Distances to parent for leaves only
   `necom nwk distance tree.nwk --method parent -I`

5. Distance to root for selected nodes
   `necom nwk distance tree.nwk --method root -n Homo -n Pan`

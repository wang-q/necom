Construct a phylogenetic tree using Neighbor-Joining (NJ).

Input:

* A distance matrix: PHYLIP (relaxed or strict) by default, or a pairwise score list (`name1<TAB>name2<TAB>score`) with `--input-format pair`.
* Non-finite values (`NaN`, `inf`) are rejected with an error naming the cell, diagonal included.

Output:

* A Newick tree rooted at the midpoint of the final edge.

Notes:

* NJ is a bottom-up clustering method suitable for variable evolutionary rates.
* For non-additive distance matrices, negative branch lengths are clamped to 0.

Examples:

1. Build tree from matrix
   `necom clust nj matrix.phy -o tree.nwk`

2. Pipe matrix from stdin
   `cat matrix.phy | necom clust nj stdin > tree.nwk`

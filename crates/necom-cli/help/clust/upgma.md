Construct a phylogenetic tree using UPGMA.

Input:

* A distance matrix: PHYLIP (relaxed or strict) by default, or a pairwise score list (`name1<TAB>name2<TAB>score`) with `--input-format pair`.
* Non-finite values (`NaN`, `inf`) are rejected with an error naming the cell, diagonal included.

Output:

* A rooted Newick tree.

Notes:

* UPGMA assumes an ultrametric (molecular clock): all leaves are equidistant from the root.
* When the input distances violate ultrametricity, the tree is still produced; negative branch lengths are clamped to 0 so the output remains a valid Newick tree.
* For non-ultrametric data, consider `necom clust nj` (neighbor-joining) instead.

Examples:

1. Build tree from matrix
   `necom clust upgma matrix.phy -o tree.nwk`

2. Pipe matrix from stdin
   `cat matrix.phy | necom clust upgma stdin > tree.nwk`

Convert a PHYLIP distance matrix to pairwise distances.

Input:

* PHYLIP distance matrix (full or lower-triangular).
* First line can be sequence count (optional).
* Each line: sequence name followed by distances.

Output:

* Tab-separated values (TSV).
* Three columns: name1, name2, distance.
* Lower-triangular output, including the diagonal.

Notes:

* Useful as an edge list for graph clustering (e.g., `necom clust mcl`) or network visualization (e.g., Cytoscape).
* Non-finite values (`NaN`, `inf`) and empty cells are written as `NA`, which downstream tools accept but `necom`'s own pair reader does not: reading the file back turns those cells into the `--missing` default.

Examples:

1. Convert a PHYLIP matrix
   `necom mat to-pair input.mat -o output.tsv`

2. Output to screen
   `necom mat to-pair input.mat`

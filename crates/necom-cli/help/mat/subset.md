Extract a submatrix from a PHYLIP matrix using a list of names.

Input:

* Matrix: PHYLIP distance matrix (full or lower-triangular), or pairwise TSV with `--input-format pair` (`--same` / `--missing` fill the diagonal and absent pairs).
* All values must be finite; a `NaN` or `inf` cell is rejected with an error naming the pair.
* A pair file has no diagonal rows: the output is still a full PHYLIP matrix, and the diagonal is filled from `--same` (default `0`).
* List: names separated by whitespace (one or more per line).
* Empty lines and lines starting with `#` in the list file are ignored.

Output:

* A full PHYLIP distance matrix containing only the requested names.
* Rows and columns follow the order given in the list file.

Notes:

* At most one input may be `stdin`; a second read of standard input starts at EOF.
* Useful for extracting specific species or gene families from a large matrix.
* Can also be used to reorder a matrix by providing names in the desired order.
* Names in the list that are not found in the matrix are reported as warnings and skipped.

Examples:

1. Create a full submatrix
   `necom mat subset input.phy list.txt -o output.phy`

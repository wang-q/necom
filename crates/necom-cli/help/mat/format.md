Convert a PHYLIP matrix between formats.

Input:

* PHYLIP distance matrix (full or lower-triangular), or pairwise TSV with `--input-format pair` (`--same` / `--missing` fill the diagonal and absent pairs).
* Optional first line: number of sequences.
* Each line: sequence name followed by distances.
* All values must be finite; a `NaN` or `inf` cell is rejected with an error naming the pair.
* A pair file has no diagonal rows: the output still follows the selected PHYLIP layout, and the diagonal is filled from `--same` (default `0`); the `lower` layout omits it.
* A filled value is copied into the output unchanged. `clust hier --method ward` (also `centroid` / `median`) squares the matrix, so it rejects a cell above its limit — a sentinel such as `1e30` fails there rather than producing a wrong tree.

Output:

* `full` (default):
    * Full square matrix.
    * Tab-separated values.
    * Original sequence names preserved.
* `lower`:
    * Lower triangular matrix without diagonal values.
    * Tab-separated values.
    * Original sequence names preserved.
    * Row i contains i tab-separated values.
    * Useful for saving disk space.
* `strict`:
    * Standard PHYLIP format.
    * Names truncated to 10 bytes.
    * Names left-aligned with space padding.
    * Distances formatted to 6 decimal places, space-separated.
    * Space-separated values.
    * Use this for compatibility with the original PHYLIP toolkit.

Notes:

* `strict` mode truncates names to 10 bytes and formats distances to 6 decimal places, which can cause precision loss.
* If truncation would make two names identical, `strict` mode fails with an error instead of writing ambiguous rows; use `full` or `lower` for such names.
* `--matrix-format` selects the layout; `--input-format` selects how the input is read (PHYLIP or pair TSV). The two are separate because a `pair` file has no layout of its own.
* `full` and `lower` preserve original names without truncation.
* `full` and `lower` preserve distance values as-is; `strict` may round them to 6 decimal places.

Examples:

1. Create a full matrix
   `necom mat format input.phy -o output.phy`

2. Create a lower-triangular matrix
   `necom mat format input.phy --matrix-format lower -o output.phy`

3. Create a strict PHYLIP matrix
   `necom mat format input.phy --matrix-format strict -o output.phy`

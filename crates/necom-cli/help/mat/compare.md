Compare two PHYLIP distance matrices and calculate similarity metrics.

Input:

* Two distance matrices, by default in PHYLIP format (full or lower-triangular).
* Use `--input-format pair` for pairwise TSV input; the same format, `--same`, and `--missing` apply to both files.
* With pair input, missing pairs are filled with `--missing` (default `1.0`) and take part in the comparison as if they were real scores — they are not skipped.
* With PHYLIP input, `--same` and `--missing` have no effect; passing them explicitly prints a warning.
* Only the intersection of common IDs is used for comparison.
* All values must be finite; a `NaN` or `inf` cell is rejected with an error naming the pair.

Output:

* Tab-separated values with two columns: Method and Score.
* One row per requested method.

Notes:

* At most one input may be `stdin`; a second read of standard input starts at EOF.
* Available methods:
    * `all`: calculate all metrics below.
    * `pearson`: Pearson correlation coefficient (-1 to 1).
    * `spearman`: Spearman rank correlation (-1 to 1).
    * `mae`: mean absolute error.
    * `cosine`: cosine similarity (-1 to 1).
    * `jaccard`: weighted Jaccard similarity (0 to 1).
    * `euclid`: Euclidean distance.
* Useful for evaluating consistency between distance calculation methods, or measuring information loss before and after clustering (Cophenetic Correlation).
* Default method is `pearson`.
* Multiple methods can be requested as a comma-separated list.
* Non-finite scores (`NaN` / `Inf`) are emitted as `NA` to keep the TSV parseable.

Examples:

1. Compare using Pearson correlation
   `necom mat compare matrix1.phy matrix2.phy --method pearson`

2. Compare using multiple methods
   `necom mat compare matrix1.phy matrix2.phy --method pearson,cosine,jaccard`

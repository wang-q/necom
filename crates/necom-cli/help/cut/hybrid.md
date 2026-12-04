Cut a tree using Dynamic Hybrid Cut.

Input:

* A Newick file containing a single tree.
* A distance matrix in relaxed PHYLIP format (`--matrix`), or a pairwise score list (`name1<TAB>name2<TAB>score`) with `--input-format pair`; `--same` / `--missing` fill the diagonal and absent pairs for `pair` input.

Output:

* `--format cluster` (default): each line contains the members of one cluster; the first member is the representative.
* `--format pair`: each line contains a `(representative, member)` pair.

Notes:

* At most one input may be `stdin`; a second read of standard input starts at EOF.
* The `--matrix` and `--min-size` options are required. `--min-size` must be a positive integer.
* `--max-pam-dist` sets the maximum distance for PAM reassignment (optional).
* `--no-pam-dendro` disables dendrogram respect during PAM reassignment (default: off).
* `--deep-split` enables more aggressive splitting (default: off).
* `--max-tree-height` sets the maximum joining height; if omitted, defaults to `ref_height + 0.99 * (max_height - ref_height)`, where `ref_height` is the 5th percentile of merge heights and `max_height` is the maximum merge height.
* `--rep` selects the cluster representative: `root` (default), `first`, or `medoid`.
* `--support <S>` masks edges whose support is below `S` by setting their length to a finite
  sentinel (`1e20`, not infinity). It is not a uniform filter here: the default cut height is
  derived from `max_height`, and the sentinel raises `max_height` too, so the result may be
  identical to the unfiltered one. Pass `--max-tree-height` to cut against a fixed height instead.
  Nodes without a numeric support count as `100.0`.

Examples:

1. Hybrid cut with min cluster size 20
   `necom cut hybrid tree.nwk --matrix dist.phy --min-size 20`

2. Allow PAM reassignment across high branches
   `necom cut hybrid tree.nwk --matrix dist.phy --min-size 10 --no-pam-dendro`

3. Limit PAM reassignment distance
   `necom cut hybrid tree.nwk --matrix dist.phy --min-size 10 --max-pam-dist 0.3`

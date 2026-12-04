Cut a tree using a static threshold method.

Input:

* A Newick file containing a single tree.
* Branch lengths are used by distance/height-based methods.

Output:

* `--format cluster` (default): each line contains the members of one cluster; the first member is the representative.
* `--format pair`: each line contains a `(representative, member)` pair.

Notes:

* Exactly one method option must be provided: `--k`, `--height`, `--root-dist`, `--max-clade`, `--avg-clade`, `--med-clade`, `--sum-branch`, `--leaf-dist-max`, `--leaf-dist-min`, `--leaf-dist-avg`, `--max-edge` (`--single-linkage`), `--inconsistent`.
* `--k` must be a positive integer. If it exceeds the number of leaves, a warning is printed and every leaf becomes its own cluster.
* `--deep` controls the depth used by the `inconsistent` method (default: `2`). It matches SciPy's `d`, so the node itself counts as the first level; values below `2` are rejected (`1` would leave every inconsistency coefficient at zero).
* `--rep` selects the cluster representative: `root` (default), `first`, or `medoid`.
* `--support <S>` masks edges whose support is below `S` by setting their length to a finite
  sentinel (`1e20`, not infinity), so an absolute threshold cuts there. Under `--root-dist` the
  masked side collapses into one cluster instead of the edge merely staying uncut. Nodes without a
  numeric support count as `100.0`.
* Distance/height thresholds must be non-negative finite numbers.

Examples:

1. Cut into 5 clusters
   `necom cut simple tree.nwk --k 5`

2. Cut at height 0.5
   `necom cut simple tree.nwk --height 0.5`

3. Cut by max pairwise distance
   `necom cut simple tree.nwk --max-clade 0.1`

4. Use pair format
   `necom cut simple tree.nwk --k 3 --format pair`

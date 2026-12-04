Cut a tree using Dynamic Tree Cut.

Input:

* A Newick file containing a single tree.
* Branch lengths are used to compute node heights.

Output:

* `--format cluster` (default): each line contains the members of one cluster; the first member is the representative.
* `--format pair`: each line contains a `(representative, member)` pair.

Notes:

* The `--min-size` option is required and must be a positive integer.
* `--deep-split` enables more aggressive splitting (default: off).
* `--max-tree-height` sets the maximum joining height; if omitted, 99% of the tree height is used.
* `--rep` selects the cluster representative: `root` (default), `first`, or `medoid`.
* `--support <S>` masks edges whose support is below `S` by setting their length to a finite
  sentinel (`1e20`, not infinity). It is not a uniform filter here: the default cut height is 99%
  of the maximum tree height, and the sentinel raises that maximum too, so the result may be
  identical to the unfiltered one. Pass `--max-tree-height` to cut against a fixed height instead.
  Nodes without a numeric support count as `100.0`.
* Leaves that fall below the minimum cluster size are labeled as unassigned (cluster `0`) and are still emitted.

Examples:

1. Dynamic Tree Cut with min cluster size 20
   `necom cut dynamic tree.nwk --min-size 20`

2. Enable deep split
   `necom cut dynamic tree.nwk --min-size 10 --deep-split`

3. Limit maximum joining height
   `necom cut dynamic tree.nwk --min-size 10 --max-tree-height 0.5`

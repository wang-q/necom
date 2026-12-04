Scan static threshold cut parameters.

Input:

* A Newick file containing a single tree.

Output:

* Always writes the long format table `Group\tClusterID\tSampleID` to `--outfile` (`-o`, default: stdout).
* If `--stats-out` is given, also writes a summary table with `Group\tClusters\tSingletons\tNon-Singletons\tMaxSize`.
* `-o` and `--stats-out` may be given together; they are separate files and neither overwrites the other.
* Passing the same file path to both options is an error; the command fails before opening either file. Setting both to `stdout` is allowed, and the two tables share the stream.

Notes:

* Exactly one method flag must be provided: `--k`, `--height`, `--root-dist`, `--max-clade`, `--avg-clade`, `--med-clade`, `--sum-branch`, `--leaf-dist-max`, `--leaf-dist-min`, `--leaf-dist-avg`, `--max-edge` (`--single-linkage`), `--inconsistent`.
* `--range` is required and must be `start,end,step` with comma separators and no spaces.
* `--k --range` requires integer values and the start must be at least `1`.
* `--deep` controls the depth for the `inconsistent` method (default: `2`). It matches SciPy's `d`, so the node itself counts as the first level; values below `2` are rejected.
* Distance/height thresholds must be non-negative finite numbers.
* `--support <S>` masks edges whose support is below `S` by setting their length to a finite
  sentinel (`1e20`, not infinity), so absolute thresholds cut there. Under `--root-dist` the masked
  side collapses into one cluster instead of the edge merely staying uncut. Nodes without a numeric
  support count as `100.0`.
* The `--format` and `--rep` options are not available in scan mode.

Examples:

1. Scan heights and save statistics
   `necom cut scan-simple tree.nwk --height --range 0,1.0,0.05 --stats-out stats.tsv > partitions.tsv`

2. Scan max-clade thresholds
   `necom cut scan-simple tree.nwk --max-clade --range 0,0.5,0.01`

3. Scan cluster counts
   `necom cut scan-simple tree.nwk --k --range 1,5,1`

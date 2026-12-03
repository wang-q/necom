# Change Log

## Unreleased - ReleaseDate

The library had not been published, so this window reshapes the API in place.
Entries give the new contract; the full surface is in `docs/library.md`.

### Breaking Changes

*   `NodeId` is a newtype over the arena index (`id.index()`), with no
    `From<usize>`, so a raw integer cannot stand in for a node.
*   Accessors lost the `get_` prefix (`Tree::root`, `leaf_names`,
    `NamedMatrix::index_of`, …); `MatrixView::get` / `get_or` and
    `NamedMatrix::get_by_name` keep theirs.
*   Accessors that can find nothing return `Option` (`Tree::height`, the
    `diameter` family, `NamedMatrix::index`), and `names` / `diags` return
    borrowed slices instead of allocating.
*   Flags that select a computation are enums: `Weighting` on `height` and the
    `diameter` family, `SortOrder` on `sort_by_name` and `ladderize`. Flags that
    switch one behaviour stay `bool`.
*   Output order is part of the contract: `Partition::assignment` and
    `Partition::clusters`, `Coordinates::data` and the `compute_*` helpers return
    `BTreeMap`.
*   `Node` and `Partition` are read-only from outside; mutation goes through
    `Tree::set_node_*` and `Partition::from_assignment`.
*   `phylo::tree::ops::remove_node` lost its `recursive` flag and always deletes
    the subtree; `Tree::detach_node` takes one out without deleting it.
*   `DistanceMatrix` requires `Send + Sync`, which lets `EvalTarget::Matrix`
    hold a `&dyn DistanceMatrix` across threads.
*   Public enums and option structs are `#[non_exhaustive]`: add `_` to `match`
    arms and `..` to literals. No variant was renamed or removed.
*   Fallible functions return `necom::Result<T>` over one `#[non_exhaustive]`
    `necom::Error` instead of `anyhow::Error`. `Error::Parse` keeps `TreeError`
    reachable; `Display` is the whole report and `source()` stays `None`, so
    match the variant to reach the cause. `Error` implements
    `std::error::Error`, so `anyhow` callers keep `?`.
*   `KMedoids::new` returns `Result<Self>` and rejects `k`, `max_iter`, or
    `runs` below 1, like `Dbscan::new` and `Mcl::new`. `perform_clustering`
    still returns `Vec<Vec<usize>>`; `k >= n` remains the documented
    "n singleton clusters" case.
*   `Mcl::perform_clustering` returns `MclOutcome { clusters, iterations,
    converged }` instead of `Vec<Vec<usize>>`, so a run that exhausted
    `max_iter` can be told apart from a converged one.
*   `MatrixFormat::Strict` no longer writes the leading sequence-count line: a
    strict reader takes the first line as a data row, so the file used to come
    back one row too long.

### Changed

*   Split into a workspace: `necom` for algorithms, `necom-cli` for the tool.
    Console plumbing moved to the CLI, so the library drops `rayon` and
    `crossbeam-channel`.
*   Flat module layout: `necom::libs::clust::hier` is now `necom::clust`. The
    submodules are private; `cut::scan` is the documented exception.
*   Cut entry points share a prefix (`cut_dynamic_tree`, `cut_hybrid`,
    `cut_median_clade`), and the linkage method is `Linkage`, not `Method`.
*   Thresholds and depths are validated in the library, so a bad value fails the
    same way from the CLI and from a library call, before any output file opens.
*   Parameter groups are option structs or typed enums: `StripTopology`,
    `SvgOptions`, `TransformSpec`, `ClusterFormat`, `VectorScoreSpec`.
*   A tree uses one distance unit throughout — branch lengths when some non-root
    edge has one, edge count otherwise — so `nwk distance` and the `eval`
    distance metrics agree.
*   SIMD kernels use `wide` instead of nightly `portable_simd`, so `necom`
    builds on stable Rust.
*   The cluster formatters (`clust::format_flat_clusters`,
    `clust::format_flat_clusters_with_rep`, `cut::format_clusters`,
    `cut::format_scan_rows`) return `String`; writing into one cannot fail.
*   `pl condense` runs entirely in the library: every input tree is written
    back (a multi-tree input no longer loses the trees a group did not match),
    and the output is compact Newick in both the condensed and the untouched
    case instead of switching to `nwk indent` output.
*   `Mcl`'s pruning threshold, sparse floor, and convergence tolerance are three
    separate values (`set_prune_limit`, `set_sparse_threshold`,
    `set_tolerance`). `--prune 0` used to double as a bitwise-equality
    tolerance, so every run exhausted `--max-iter` and returned a truncated
    partition silently; `clust mcl` now prints a warning when that happens.
*   `cut scan-dynamic` sweeps integer min module sizes (`run_count_scan`) and
    labels them as integers, without a `usize -> f64 -> usize` round trip;
    `cut scan-simple -k` does the same.
*   `scan::MAX_SCAN_STEPS` caps the thresholds a range expands to, counting the
    appended `end`, and `ScanRange::values` snaps a last grid point that differs
    from `end` only by rounding instead of emitting a duplicate threshold.
*   `nwk distance --mode phylip` synthesizes `#<id>` labels for unnamed nodes
    instead of rejecting them, and rejects names containing whitespace.
*   The pair loaders (`NamedMatrix::from_pair_scores*`,
    `ScoringMatrix::from_pair_scores*`) reject a non-finite `same` / `missing`
    default, which used to be copied into every unset cell.
*   `cut scan-*` and `clust scan-dbscan` share `scan::ScanRange` /
    `CountRange`: the range rules and the step cap live in one place, and
    `MAX_SCAN_STEPS` moved out of `cut` so `clust` no longer depends on it.

### Added

*   `eval::evaluate_overlap` scores two partitions over the samples they share.
*   Missing pieces of the tree and cut surface: `Tree::set_node_length`,
    `detach_node`, `to_forest`, `cut::validate_method`, `cut::partition_to_labels`,
    the `LeafDist*` cut methods, and `phylo::read_taxonomy_from_path`.
*   `CondensedMatrix` implements `MatrixView<f32>`, so `clust::linkage` takes it
    directly instead of forcing `linkage_inplace` or a wrapper.
*   Documentation as part of the contract: a runnable example in every module
    and on the four entry points the examples build from, `# Errors` on every
    fallible public function, `Debug` on every public type.
*   A `semver` CI job compares the public API against the last tag; advisory
    until the surface settles.
*   `phylo::condense_by_taxonomy` / `CondensedGroup`: condensing a tree by
    taxonomy is a library call, not a CLI pipeline.
*   `scan::{ScanRange, CountRange, MAX_SCAN_STEPS}` and
    `cut::scan::run_count_scan` for integer sweeps.
*   `pairmat::write_pair_scores` with `NonFiniteToken::{Na, Error}` — the write
    direction of the pair TSV, next to `parse_pair_scores`.
*   `eval::{ensure_aligned, ensure_covered, retain_reference}`: the sample-set
    invariants the metrics assume, callable before a metric runs.
*   `DynamicTreeOptions::validate` / `HybridOptions::validate`, so direct library
    callers get the same threshold checks as the CLI.
*   `phylo::tree::support::{prepare_replicates, ensure_leaf_set,
    count_clades_checked}`, `phylo::tree::distance::phylip_id_map`,
    `phylo::tree::format_nhx`, `phylo::read_replacement_table`, and
    `Tree::{from_reader_single, from_reader_allow_empty}`.
*   `EpsCriterion` gained `name`, `FromStr`, `Display`, and `ALL`, matching
    `ClusterFormat`; `TaxonomyTable` exposes the `ranks` it was read with.

### Fixed

*   Empty Newick input reports `no trees found: the input is empty`, and errors
    that carry no position no longer print an empty snippet line.
*   `CondensedMatrix::new` and `from_vec` compute `N * (N - 1) / 2` with
    `checked_mul`. A size above `2^32` used to wrap the product in release
    builds, yielding a matrix whose `size` claimed more cells than `data` held.
    `from_vec` now returns `InvalidParameter`; `new` cannot, so it panics with a
    message saying why.
*   Every CLI file-open failure names the path: `libs::io::reader` and `writer`
    add the context once, so a missing input reports
    `cannot open missing.nwk for reading` instead of a bare
    `No such file or directory`.
*   `Tree::condense_subtree` keeps the condensed clade where its members were.
    It appended the replacement node, so a condensed group jumped to the end of
    its parent and every leaf-order consumer (`to_svg`, `to_dot`, `to_tex`,
    `nwk sort`) saw a reordered tree.
*   `eval::run_batch` writes the header only after every group has been scored,
    so a failure in group 5 no longer leaves a table with one row.
*   A scan range is rejected while parsing `--range`, before either output is
    opened, so an invalid `cut scan-*` invocation no longer creates or truncates
    the `--stats-out` file.
*   `Coordinates::from_path` and `load_partition` report the path in
    `Error::Io`, like the other two path loaders.
*   `linalg::{euclidean_distance, dot_product}` documents that mismatched
    lengths produce a meaningless value rather than a truncated one, and
    `cut::apply_support_filter` documents the two cut methods where a sentinel
    support does not behave as infinity.

## 0.4.3 - 2026-07-29

### Changed

*   Unified tree visualization: removed `nwk to-forest`; `nwk to-svg` now
    matches the LaTeX Forest template and supports the same NHX visual
    annotations (`color`, `dot`, `bar`, `tri`, `rec`, `label`, `comment`).

### Added

*   `nwk lca` accepts two or more comma-separated taxon names.

## 0.4.2 - 2026-07-28

### Changed

*   Restored the pre-0.4.1 `nwk replace` calling convention: the TSV file is
    once again a positional second argument
    (`necom nwk replace tree.nwk names.tsv`) instead of `--replace-tsv`.
*   Restored shorthand flags and aliases across all `nwk` subcommands:
    `--rename` (`-r`), `--text` (`-t`), `--style` (`-s`),
    `--support-as-labels` (`-s`), `--no-default-style` (`-s`/`--style`),
    `--tab` (`-t`), `--extra-column` (`-c`/`--column`), `--string` (`-s`) /
    `--comment-text` (`--comment`), `--mode` (`-m`), and `--alphanumeric`
    (`--an`) / `--alphanumeric-rev` (`--anr`) / `--num-descendants`
    (`--nd`) / `--num-descendants-rev` (`--ndr`).
*   Updated `nwk` help docs to show the restored short flags and aliases.

### Added

*   Comprehensive CLI tests for the restored `nwk` short flags and aliases.

### Fixed

*   Restored Forest output behavior: comments are again rendered only on leaf
    nodes; empty node content preserves the leading comma so `tier`/`dot`
    options are parsed as node options instead of text content.
*   Restored `to_tex` style-marker handling with named constants for
    `%STYLE_BEGIN%`/`%STYLE_END%` and correct marker matching.

## 0.4.1 - 2026-07-21

### Added

*   `nwk order --olo`: Optimal Leaf Ordering via distance-matrix dynamic
    programming.
*   `clust scan-dbscan` subcommand and `--min-pct` cluster filter flag for
    `dbscan`/`kmedoids`/`mcl`/`scan-dbscan`.
*   Davies-Bouldin index in `eval partition`.
*   SciPy parity test suite for clustering and phylogenetic tree construction.

### Fixed

*   NaN safety: replaced `partial_cmp().unwrap_or(Equal)` with `total_cmp`
    across `clust`, `cut`, `phylo`, and `eval` modules.
*   `pairmat` log/normalize now propagate NaN and handle non-finite diagonals
    correctly; `eval partition` rejects non-finite coordinate input.
*   `cut scan-*` defers output headers until first valid dispatch.

## 0.4.0 - 2026-07-20

### Breaking Changes

*   `clust cut` → top-level `cut` (five subcommands: `simple`, `dynamic`,
    `hybrid`, `scan-simple`, `scan-dynamic`); `--method`/`--threshold` →
    `--k`/`--height`/`--max-clade`, `--scan` → `--range`.
*   `clust eval`, `nwk compare`, `nwk support` → `eval`; fixtures and partition
    inputs moved from comma-separated to pure TSV.
*   Libraries reorganized: `tree_cut` → `cut`; evaluation → `libs/eval`;
    feature vectors → `libs/feature`; `absolute_path` → `libs/io`.

### Added

*   `mat from-vector`, `nwk cmp` (later `compare`); PHYLIP lower-triangular
    matrices without a diagonal, with layout detection.
*   SIMD `libs/linalg` helpers (euclidean, cosine, jaccard, Pearson, Spearman,
    MAE) and `MatrixView`, unifying `ScoringMatrix` / `NamedMatrix`.
*   `docs/help/` markdown via `include_str!`; node filters (`-n`/`-l`/`-x`) and
    edge-length stats in `nwk distance` / `nwk stat`; NHX escaping for `:=;,`
    and LaTeX/DOT/SVG special characters.

### Changed

*   `nwk` groups `info`/`ops`/`viz` → `Information`/`Manipulation`/
    `Visualization`; `mat to-pair`/`mat compare` emit `NA` not `NaN`/`Inf`;
    `mat subset` defaults to 6 decimals.
*   Compact upper-triangular storage; `par_run_pairs` uses a local
    `rayon::ThreadPool`; `NN-chain` keeps merge order and falls back to O(N³)
    for non-reducible linkage (centroid, median); DBSCAN sorts by cluster ID.
*   Newick output drops zero, non-finite, and negative lengths
    (`Node::finite_length()`); `ScoringMatrix::set` ignores out-of-bounds
    writes; `CondensedMatrix::from_vec` and the tree mutators return `Result`;
    traversal is iterative postorder.

### Fixed

*   Writers open only after loading and validation, so a failed run cannot
    truncate its target (`clust`/`cut`/`eval`/`mat`/`nwk`/`pl`); `HashMap` order
    stays out of `cut single-linkage`, `hybrid cut`, `scan-simple`.
*   Panics became `anyhow` propagation; `pl condense` buffers stdin; floats
    (`--eps`, `--support`, `--missing`, `--max-pam-dist`) reject `NaN`/`Inf`/
    negatives; `read_lines` surfaces failed reads.
*   Swapped `homogeneity`/`completeness` denominators fixed; negative lengths
    clamp to `0` in NJ/UPGMA output; `tau_score` ties compare exactly; PHYLIP
    strict mode truncates on char boundaries; `pairmat` normalize handles
    negative diagonals (`NEG_INFINITY`); `eval replicate` keeps unnamed leaves.
*   `dynamic` cut caches all heights and uses a finite `1e20` support sentinel;
    `eval compare` checks leaf sets, `eval partition` rejects duplicates,
    `cut scan` validates ranges; `partition` parses `Group`/`Threshold` lines.

### Documentation

*   Rewrote user-facing docs; added `docs/formats/` and `notes/design/`;
    `ignore` fences became doctests; "clade" replaced "monophyletic group".

### Repository

*   Dropped `itertools`, `intspan`, `flate2`; `crossbeam` → `crossbeam-channel`;
    mdBook + Pages CI, `rustfmt.toml`.

## 0.3.0 - 2026-07-15

### Breaking Changes

*   Renamed project from `pgr` to `necom`.
*   Removed all commands outside the clustering / matrix / phylogeny scope:
    `2bit`, `axt`, `chain`, `dist`, `fa`, `fas`, `fq`, `gff`, `lav`, `maf`, `ms`, `net`, `plot`, `psl`.
*   Reduced `necom pl` to the `condense` pipeline; removed `p2m`, `prefilter`, `trf`, `ir`, `rept`, `ucsc`.

### Changed

*   Moved command implementations from `src/cmd_pgr/` to `src/cmd_necom/`.
*   Reorganized shared libraries under `src/libs/` (`phylo/`, `clust/`, `pairmat/`, etc.).
*   Added `rust-toolchain.toml` pinning nightly Rust (required for `portable_simd`).
*   Renamed `necom clust kmedoids` internal module to `k_medoids`.

### Added

*   `necom nwk to-svg`: SVG export for phylogenetic trees.

### Documentation

*   Rewrote user-facing docs (`docs/*.md`) for `clust`, `cut`, `clust eval`, `mat`, `mat transform`, `nwk`, and `pl` to match current CLI options and behavior.
*   Added `docs/pl.md` for the `necom pl condense` pipeline.
*   Reworked `README.md` with the project name origin, a docs index, and the nightly toolchain note.

### Fixed

*   Restored `src/libs/io.rs` after it was accidentally removed during repository history rewriting.

### Repository

*   Rewrote Git history with `git-filter-repo` to remove records of 753 previously deleted files, reducing `.git` size.

## 0.2.0 - 2026-04-05

### New Features

*   `pgr` command-line toolkit for sequence, alignment, clustering, matrix, phylogeny, simulation, and plotting workflows.
*   Commands: `2bit`, `axt`, `chain`, `clust`, `dist`, `fa`, `fas`, `fq`, `gff`, `lav`, `maf`, `mat`, `ms`, `net`, `nwk`, `pl`, `plot`, `psl`.
*   Core libraries for phylogenetics, clustering, sequence I/O, and genomic alignment formats.

## 0.1.0 - 2025-02-08

*   Initial release of `pgr` (version 0.1.0).

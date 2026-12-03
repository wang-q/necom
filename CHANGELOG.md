# Change Log

## Unreleased - ReleaseDate

### Changed

*   Unified the library's API style before the first release. `clust` and `cut`
    now re-export their entry points at the module root (`necom::clust::linkage`,
    `necom::cut::cut_k`, …), so callers no longer have to reach into
    submodules; the submodule paths keep working. `clust::hier::Method` became
    `Linkage`, so the linkage method and the tree-cut method no longer share one
    name.
*   Renamed the cut entry points to one prefix: `cutree_dynamic_tree` →
    `cut_dynamic_tree`, `cutree_hybrid` → `cut_hybrid`, `cut_med_clade` →
    `cut_median_clade`. `Partition::get_clusters` / `get_stats` became
    `clusters` / `stats`, and `Partition` implements `PartialEq` and `Eq` by
    comparing the assignment only.
*   `Partition::num_clusters()` is derived from the assignment on every call
    instead of being cached when the partition is built, so it can no longer
    disagree with `stats()` or `clusters()`.
*   `NamedMatrix::into_parts` now returns the optional diagonal as a third
    element instead of dropping it, and `NamedMatrix::from_parts` rebuilds a
    matrix from those parts.
*   `MatrixFormat` and `RepMode` implement `FromStr` and `Display` instead of
    the ad-hoc `from_mode` / `parse` helpers. All four `FromStr`
    implementations ignore case and share the `unknown <kind>: <value>` error
    message. `eval::format` is private; its items are re-exported from `eval`.
*   The option structs `DynamicTreeOptions`, `HybridOptions`, and `ScanParams`
    are `#[non_exhaustive]` and gained constructors (`new`), so adding a field
    stays a minor change. Their fields stay public, so an instance returned by
    `new` can still be adjusted field by field.
*   `eval::evaluate` now returns `f64::NAN` for every metric when the two
    partitions share no sample, instead of a table of `0.0` that is
    indistinguishable from a chance-level result. Text output renders the
    value as `NA`.
*   `cut_inconsistent` rejects a `depth` below `2`: with a single level every
    inconsistency coefficient is zero, so the cut silently returned one
    cluster.
*   The library now validates every threshold and depth at its own boundary
    (`cut::ensure_threshold`, `cut::ensure_depth`) instead of relying on the
    CLI, and `necom cut scan-simple` validates both ends of the range through
    the library before opening any writer. The duplicated CLI checks are gone.
*   `necom cut simple` and `necom cut scan-simple` now report a rejected
    single-linkage threshold as `max-edge threshold …`, matching the flag that
    produced it; `--single-linkage` remains a hidden alias.
*   `TreeComparison::get_splits` / `get_splits_with_values` and the support
    helpers now exchange `phylo::Split` instead of `fixedbitset::FixedBitSet`,
    and `phylo` no longer re-exports the bit-set type, so callers do not have
    to depend on a matching version of `fixedbitset`. `DetailedError` and
    `DetailedErrorKind` are crate-private.
*   `Node` is read-only outside the crate: `Node::new`, `set_name`,
    `set_length`, `add_property`, `add_property_from_str`, `with_name`, and
    `with_length` are crate-internal, while `Tree::set_node_name`,
    `Tree::set_node_length`, and `Tree::set_node_property` remain the mutation
    path. `get_node` never handed out `&mut Node`, so the only in-repo users
    were label-formatting tests, which now build their nodes by parsing Newick.
*   Flat module layout in the library: its `src/libs/` directory is gone and
    every module is a direct child of the crate root, so
    `necom::libs::clust::hier` is now `necom::clust::hier`. The library had
    never been published, and the extra layer only made paths longer.
*   Replaced the nightly-only `portable_simd` implementation in `linalg`
    with the `wide` crate, so `necom` builds on stable Rust 1.89+.
*   Moved the parallel output plumbing (`spawn_writer_and_pool`,
    `load_two_sets`, `par_run_pairs`) out of the library into the CLI, where it
    is the only consumer. `necom` no longer depends on `rayon` or
    `crossbeam-channel`, which drops seven crates from a library user's
    dependency tree (crossbeam-channel/-deque/-epoch/-utils, either, rayon,
    rayon-core).
*   Moved all I/O plumbing out of the library. The path helpers
    (`current_exe_string`, `path_to_str`, `absolute_path`) and the stream
    helpers (`reader`, `writer`, `read_lines`, `read_names`,
    `read_replace_tsv`) now live in the CLI, their only consumer. The
    library's loaders gained explicit `*_from_reader` entry points, while
    their path-based variants open real files only, so a file literally named
    `stdin` no longer resolves to standard input.
*   Tightened the library's public API before its first release: `Node`
    fields are private (use `id()`, `parent()`, `children()`, `name()`,
    `length()`, `properties()`, `is_deleted()`; `Tree::set_node_name` and
    `Tree::set_node_property` replace direct mutation), and
    `Tree::get_node_mut` is no longer public. `Partition` fields are private
    with `from_assignment`, `assignment()`, and `num_clusters()` accessors.
    The path-based loaders accept `impl AsRef<Path>`.
*   Renamed the distance-matrix `eval::davies_bouldin_score` to
    `davies_bouldin_distance_score`, so the `eval` root no longer exposes two
    different metrics under one name. The coordinate-based
    `davies_bouldin_score` is unchanged.
*   Marked the public enums (`Method`, `CutSpec`, `RepMode`,
    `PartitionFormat`, `MatrixFormat`, `AnnotationMode`, `TreeType`,
    `EvalTarget`) as `#[non_exhaustive]`, and enabled
    `#![warn(missing_docs)]` plus `#![forbid(unsafe_code)]` in the library.
*   Typed the cut dispatch API: `cut::CutSpec` replaces `CutDispatch` with a
    `Standard(Method)` variant, `cut::dispatch_cut` returns only the
    partition, and `cut::scan::run_scan` takes a per-threshold dispatch
    factory instead of nine positional options. Building a `CutSpec` from
    method names, thresholds, and leaf-depth statistics now lives in the CLI.
    Both scan commands validate their thresholds before opening the writers,
    so an invalid threshold no longer truncates an existing `--stats-out`
    file.
*   Collected the CLI's non-command code under `crates/necom-cli/src/libs/`:
    the shared `clap` argument builders (`args.rs`), the reader/writer helpers
    (`io.rs`), the parallel output pipeline (`par.rs`), the `pl condense`
    working-directory context (`ctx.rs`), and the path helpers (`paths.rs`).
    `src/cmd_necom/` now holds subcommand modules only.
*   Split the project into a Cargo workspace:
    `crates/necom` (publish=true, core algorithms only) and
    `crates/necom-cli` (publish=true, command-line toolkit).
    The `pl` pipeline moved to necom-cli (depends on `cmd_lib` and `tempfile`).
*   `nwk distance` (every mode, including `--mode phylip`) now picks one unit
    per tree: branch lengths when some non-root edge has a positive finite
    length, topological edge counts otherwise. The root has no parent edge, so
    its length is ignored; `(A,B)Root:100;` now reports tree distances instead
    of an all-zero matrix. The `eval` distance metrics follow the same rule.
*   `mat format --format strict` now fails when the 10-byte name limit would
    make two names identical (the error names the colliding pair), instead of
    writing ambiguous rows. The check runs before the output file is opened,
    so a failed conversion leaves an existing file untouched.
*   `eval partition` single and batch mode now share the same target loading
    and overlap checks, so the two paths cannot drift. This is an internal
    refactor: the single-target restriction and its error messages are
    unchanged.
*   `nwk subtree` warns when a selection produces no output (no selector,
    non-monophyletic selection, or fewer than two selected leaves) instead of
    exiting silently with an empty result.
*   `nwk stat --style col` separates consecutive trees with a blank line.

### Added

*   `Tree::set_node_length`, `Tree::detach_node`, and `Tree::to_forest` complete
    the tree-building surface: branch lengths can be set, a subtree can be
    detached, and the LaTeX forest rendering is available as a method like the
    other output formats.
*   `cut::validate_method` validates a cut method against a tree without
    cutting it, and `cut::partition_to_labels` converts a cut partition into
    the `HashMap<String, u32>` label map that `eval` consumes.
*   `cut::Method` gained `LeafDistMax`, `LeafDistMin`, and `LeafDistAvg`, so
    the `--leaf-dist-*` semantics live in the library instead of the CLI.

### Fixed

*   An empty Newick input now reports `no trees found: the input is empty`
    instead of a generic nom combinator error (`Many1` / `Alt` / `Char`), and
    errors that carry no input position no longer print an empty `Snippet: ""`
    line.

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

*   Promoted `necom clust cut` to a top-level `necom cut` command with five
    subcommands (`simple`, `dynamic`, `hybrid`, `scan-simple`,
    `scan-dynamic`). The `--method`/`--threshold` interface was replaced with
    dedicated flags (e.g. `--k`, `--height`, `--max-clade`) and `--scan` was
    renamed to `--range`.
*   Migrated `necom clust eval`, `nwk compare`, and `nwk support` into a new
    top-level `necom eval` command with `partition`, `compare`, and
    `replicate` subcommands.
*   Migrated test fixtures and partition input files from comma-separated to
    pure TSV format.
*   Reorganized shared libraries: `tree_cut` → `cut`, clustering evaluation
    extracted to `libs/eval`, feature vectors to `libs/feature`,
    `absolute_path` relocated to `libs/io`.

### Added

*   `necom eval` command suite (`compare`, `partition`, `replicate`) and
    `necom cut` command suite (five cutting modes with parameter sweep
    variants).
*   `necom mat from-vector` subcommand for pairwise similarity/distance
    scoring between feature vectors with optional binarization and parallel
    execution.
*   `necom nwk cmp` (later renamed `compare`) subcommand for tree topology
    comparison.
*   PHYLIP lower-triangular matrix format without diagonal values, with
    automatic layout detection.
*   SIMD-accelerated linear algebra helpers in `libs/linalg` (euclidean,
    cosine, jaccard, Pearson, Spearman, MAE) and `MatrixView` trait unifying
    `ScoringMatrix` / `NamedMatrix` access for clustering algorithms.
*   Centralized markdown help docs under `docs/help/` loaded via
    `include_str!`, plus mdBook online documentation with GitHub Pages CI.
*   Node selection filters (`-n`/`-l`/`-x`) and edge length statistics in
    `nwk distance` / `nwk stat`; NHX value escaping for `:=;,` and
    LaTeX/DOT/SVG special-character escaping.
*   `rustfmt.toml` and `rust-toolchain.toml` pinning nightly Rust for
    `portable_simd`.

### Changed

*   Reorganized `nwk` subcommand groups (`info`/`ops`/`viz` →
    `Information`/`Manipulation`/`Visualization`).
*   Switched pairwise matrix storage to compact upper-triangular indexing and
    refactored `par_run_pairs` to use a local `rayon::ThreadPool`, reducing
    peak memory and allowing repeated invocations in one process.
*   Replaced `crossbeam` with `crossbeam-channel`; removed unused dependencies
    (`itertools`, `intspan`, `flate2`).
*   Newick output now consistently omits zero, non-finite, and negative branch
    lengths; `Node::finite_length()` normalizes length lookups.
*   `ScoringMatrix::set` silently ignores out-of-bounds writes (matching
    `NamedMatrix`); `CondensedMatrix::from_vec` returns `Result` instead of
    panicking.
*   Hierarchical `NN-chain` preserves original merge order and falls back to
    O(N³) for non-reducible linkage methods (centroid, median); DBSCAN output
    sorted by cluster ID for determinism.
*   `mat to-pair` and `mat compare` emit `NA` instead of raw `NaN`/`Inf`;
    `mat subset` defaults to 6 decimal places.
*   `read_lines` propagates IO errors instead of silently truncating;
    `Tree::remove_degree_two_nodes`, `prune_nodes`, `collapse_node`, and
    `set_root` now return `Result`.
*   Reworked tree traversal to iterative stack-based postorder to avoid stack
    overflow on deep trees.

### Fixed

*   Prevented output file truncation across all `clust`, `cut`, `eval`,
    `mat`, `nwk`, and `pl` subcommands: writers are now opened only after
    input loading and validation succeed.
*   Eliminated non-deterministic output in `cut single-linkage`, `hybrid cut`,
    and `scan-simple` caused by `HashMap` iteration order.
*   Replaced panicking `unwrap`/`expect` calls with `anyhow` error
    propagation across clustering, cut, and phylo modules.
*   Fixed `pl condense` stdin double-consumption by buffering stdin to a temp
    file.
*   Added finite-value validation for floating-point parameters (`--eps`,
    `--inflation`, `--support`, `--same`, `--missing`, `--max-tree-height`,
    `--max-pam-dist`) to reject `NaN`/`Inf`/negative values.
*   Corrected asymmetric `homogeneity`/`completeness` calculation (swapped
    denominators) and clamped negative branch lengths to `0` in NJ/UPGMA
    output for non-ultrametric input.
*   Fixed `tau_score` tie handling (exact equality instead of epsilon),
    PHYLIP strict-mode name truncation (char boundaries), `pairmat` normalize
    transform (negative diagonals via `NEG_INFINITY`), and `eval replicate`
    silently skipping unnamed leaves.
*   Fixed `dynamic` tree cut node height caching (all nodes, not just root)
    and support filter sentinel (finite `1e20` instead of `f64::INFINITY`).
*   Added leaf set consistency validation in `eval compare`, duplicate sample
    detection in `eval partition`, and range validation for `cut scan`.
*   Fixed `partition` parser over-skipping lines starting with `Group` or
    `Threshold`; fixed `read_lines` silently discarding failed reads.

### Documentation

*   Rewrote user-facing docs for all command groups to match the new
    structure; added `docs/formats/` and `docs/help/` centralized references.
*   Added design notes under `notes/design/`; replaced `ignore` code fences
    with runnable `rust` doc tests.
*   Standardized "clade" terminology in place of "monophyletic group".

### Repository

*   Removed unused dependencies (`itertools`, `intspan`, `flate2`); switched
    `crossbeam` → `crossbeam-channel`.
*   Added mdBook + GitHub Pages CI workflow, `rustfmt.toml`, and
    `rust-toolchain.toml`.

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

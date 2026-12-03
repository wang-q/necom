# Change Log

## Unreleased - ReleaseDate

The library had not been published, so this window reshapes the API in place
instead of deprecating it in stages. Every bullet under Breaking Changes moves a
public name; the list stays at that level rather than naming each renamed item.

### Breaking Changes

*   `NodeId` is a newtype. A tree hands them out, `id.index()` or
    `usize::from(id)` gives the raw arena index back, and `NodeId` prints as
    that index. There is deliberately no `From<usize>`, so a raw integer cannot
    stand in for a node.
*   Public accessors lost the `get_` prefix: `Tree::root`, `node`, `leaves`,
    `leaf_names`, `height`, `distance`, `lca`, `subtree`, `node_by_name`,
    `property_values`; `Node::property`; `NamedMatrix::names`, `index_of`,
    `diags`; the `query` and `stat` free functions;
    `TreeComparison::splits` and `DistanceMatrix::distance`.
    `MatrixView::get` / `get_or` and `NamedMatrix::get_by_name` keep theirs,
    because there the verb is the meaning.
*   `NamedMatrix::names` returns `Vec<&str>` and `diags` returns
    `Option<&[f32]>`, so reading them no longer allocates.
*   Flags that chose a computation are enums: `Weighting::Weighted` /
    `Unweighted` on `Tree::height`, `Tree::node_distance_in`, `query::height`
    and `stat::diameter`; `SortOrder::Ascending` / `Descending` on
    `algo::sort_by_name` and `algo::ladderize`. `Weighting::for_tree` is the
    one place that looks at branch lengths. Flags that switch a single
    behaviour stay `bool` and now say what `true` does.
*   Order is part of the contract where it used to be incidental:
    `Partition::assignment` and `clusters`, `Coordinates::data`, and the
    `compute_*` helpers return `BTreeMap`, so two runs over one input produce
    the same table.
*   `Node` and `Partition` are read-only from outside. Their fields are
    private; mutation goes through `Tree::set_node_name` / `set_node_length` /
    `set_node_property` and `Partition::from_assignment`.
*   `phylo::tree::ops::remove_node(tree, id)` lost its `recursive` flag and
    deletes the subtree, which is what `Tree::remove_node` always did. Removing
    a node while leaving its children in the arena was reachable only through
    the `false` flag and is now crate-internal; `Tree::detach_node` remains the
    public way to take a subtree out of the tree.
*   Getters that can find nothing return `Option` instead of a sentinel:
    `Tree::height`, the `diameter` family, `leaf_names`
    (`Vec<Option<&str>>`), `NamedMatrix::index`. `MatrixView::get` answers
    "is there a value here", and the new `get_or` answers "what should the
    algorithm use here".
*   `DistanceMatrix` requires `Send + Sync`, which is what lets
    `EvalTarget::Matrix` hold a `&dyn DistanceMatrix` across threads.
*   Every public enum is `#[non_exhaustive]`, so a downstream `match` needs a
    `_` arm: `Algorithm`, `Weighting`, `SortOrder`, `EpsCriterion`, `TreeError`,
    `CutSpec` and the rest. The option and result structs are too (`Metrics`,
    `TransformSpec`, `VectorScoreSpec`, `StripTopology`, `SvgOptions`, and the
    three cut options), so building one from a literal needs `..`. No variant
    was renamed or removed.
*   Fallible functions return `necom::Result<T>` over one `necom::Error` enum
    instead of `anyhow::Error`. The enum is `#[non_exhaustive]`: match the
    variants you handle (`NodeNotFound`, `NoRoot`, `TreeInvariant`,
    `DuplicateName`, `DimensionMismatch`, `InvalidParameter`, `UnknownVariant`,
    `Malformed`, `InputMismatch`, `Parse`, `Context`, `Io`) and let a `_` arm
    cover the rest. `Error::Parse` still carries `TreeError`, so a syntax error
    stays distinguishable from an I/O error. `Display` is the whole report and
    `std::error::Error::source` stays `None` on purpose — a chain printer such
    as `anyhow`'s `Debug` would otherwise repeat the wrapped message — so reach
    the cause by matching the variant. `Error` implements
    `std::error::Error`, so a caller that speaks `anyhow` can keep using `?`;
    the library itself no longer depends on `anyhow`.

### Changed

*   The crate is a workspace: `necom` for algorithms, `necom-cli` for the
    command-line tool. Console plumbing — argument builders, stream helpers,
    the parallel writer pool — lives in the CLI, so the library no longer
    depends on `rayon` or `crossbeam-channel`.
*   Flat module layout: `src/libs/` is gone, so `necom::libs::clust::hier` is
    `necom::clust`. Each module re-exports its entry points at the root and
    keeps its submodules private; `cut::scan` is the documented exception.
*   Cut entry points share one prefix (`cut_dynamic_tree`, `cut_hybrid`,
    `cut_median_clade`), and the linkage method is `Linkage` rather than
    `Method`.
*   Thresholds and depths are validated in the library, so a bad value gives
    the same error from the CLI and from a library call — and is rejected
    before an output file is opened rather than truncating it.
*   Parameters that travelled in groups are option structs or typed enums:
    `StripTopology`, `SvgOptions`, `TransformSpec`, `ClusterFormat`,
    `VectorScoreSpec`.
*   A tree's distances use one unit for the whole tree — branch lengths when
    some non-root edge has one, edge count otherwise — so `nwk distance` and
    the `eval` distance metrics agree.
*   The SIMD kernels use the `wide` crate instead of nightly `portable_simd`,
    so `necom` builds on stable Rust.
*   The cluster formatters (`clust::format_flat_clusters`,
    `clust::format_flat_clusters_with_rep`, `cut::format_clusters`,
    `cut::format_scan_rows`) return `String`. The only step they could fail at
    was writing into a `String`, which cannot fail, so the `Result` wrapper is
    gone and callers drop the `?`.

### Added

*   `eval::evaluate_overlap` scores two partitions over the samples they share.
*   Missing pieces of the tree and cut surface: `Tree::set_node_length`,
    `Tree::detach_node`, `Tree::to_forest`, `cut::validate_method`,
    `cut::partition_to_labels`, the `LeafDist*` cut methods, and
    `phylo::read_taxonomy_from_path`.
*   `CondensedMatrix` implements `MatrixView<f32>`, so `clust::linkage` takes
    it directly instead of forcing `linkage_inplace` or a wrapper.
*   Documentation as part of the contract: a runnable example in every module
    and on the four entry points the examples build from, `# Errors` on every
    fallible public function, `Debug` on every public type.
*   A `semver` CI job compares the public API against the last tag. It is
    advisory until the surface settles.

### Fixed

*   Empty Newick input reports `no trees found: the input is empty` instead of
    a nom combinator error, and errors that carry no position no longer print
    an empty snippet line.
*   `CondensedMatrix::new` and `from_vec` compute `N * (N - 1) / 2` with
    `checked_mul`. A size above `2^32` used to wrap the product in release
    builds, which produced a matrix whose `size` claimed more cells than
    `data` held, and the first `get` past the real length read out of bounds.
    `from_vec` now returns `InvalidParameter`; `new` cannot, so it panics with
    a message saying why.
*   Every CLI file-open failure names the path. `libs::io::reader` and
    `writer` add the context once, so a missing input reports
    `cannot open missing.nwk for reading` instead of a bare
    `No such file or directory`. The 43 call sites that added their own
    "Failed to open writer for ..." no longer do, which is why the message is
    the same everywhere.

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

# Change Log

## Unreleased - ReleaseDate

The library had not been published, so this window reshapes the API in place.
Each entry gives the new contract; the full surface is in `docs/library.md`.

### Breaking Changes

*   `NodeId` is a newtype over the arena index (`id.index()`), with no
    `From<usize>`.
*   Accessors lost the `get_` prefix (`Tree::root`, `leaf_names`,
    `NamedMatrix::index_of`, ...), return `Option` when they can find nothing,
    and return borrowed slices (`names`, `diags`). `MatrixView::get` / `get_or`
    and `NamedMatrix::get_by_name` keep theirs.
*   Flags that select a computation are enums (`Weighting`, `SortOrder`); flags
    that switch one behaviour stay `bool`. Option groups are structs or typed
    enums (`StripTopology`, `SvgOptions`, `TransformSpec`, `ClusterFormat`,
    `VectorScoreSpec`), and every public enum and option struct is
    `#[non_exhaustive]`.
*   Output order is part of the contract: `Partition::assignment` /
    `clusters`, `Coordinates::data`, and the `compute_*` helpers return
    `BTreeMap`.
*   `Node` and `Partition` are read-only from outside; mutation goes through
    `Tree::set_node_*` and `Partition::from_assignment`.
*   `remove_node` always deletes the subtree (`Tree::detach_node` detaches it),
    and `DistanceMatrix` requires `Send + Sync`.
*   Fallible functions return `necom::Result<T>` over one `#[non_exhaustive]`
    `necom::Error` instead of `anyhow::Error`: `Display` is the whole report,
    `source()` is `None`, and `Error::Parse` keeps `TreeError` reachable.
*   `Mcl::perform_clustering` returns `MclOutcome { clusters, iterations,
    converged }`; `KMedoids::new` returns `Result<Self>` and rejects `k`,
    `max_iter`, or `runs` below 1.
*   `MatrixFormat::Strict` no longer writes the sequence-count line, which a
    strict reader had been taking as a data row.
*   `format_flat_clusters_with_rep` takes `clust::FlatRepMode` (`first` or
    `medoid`) instead of a string, so the library has one spelling for the
    representative mode. The CLI already restricted `--rep` to those values
    through clap, so its parsing is unchanged.
*   `Cluster`, `TreeSummary`, `MclOutcome`, and `ScanRow` are
    `#[non_exhaustive]`, so fields can be added without another break.

### Changed

*   Workspace split: `necom` holds the algorithms, `necom-cli` the tool.
    Console plumbing moved out, so the library drops `rayon` and
    `crossbeam-channel`.
*   Flat module layout: `necom::libs::clust::hier` is now `necom::clust`, with
    private submodules (`cut::scan` is the documented exception). Cut entry
    points share a prefix, and the linkage method is `Linkage`.
*   Thresholds, depths, and scan ranges are validated in the library before any
    output opens, so the CLI and a library call fail the same way. `clust
    k-medoids` (`--k`, `--runs`, `--max-iter`), `clust mcl` (`--max-iter`), and
    `clust dbscan` (`--min-points`) dropped their copies of the same bounds, so
    the message is the library's (`k must be at least 1`) rather than the CLI's
    (`--k must be greater than 0`).
*   A tree uses one distance unit throughout — branch lengths when some
    non-root edge has one, edge count otherwise — so `nwk distance` and the
    `eval` metrics agree.
*   `pl condense` runs entirely in the library: every input tree is written
    back (a multi-tree input no longer drops the trees a group did not match)
    and the output is always compact Newick.
*   `Mcl` splits its prune limit, its matrix sparse floor (`1e-5`), and its
    convergence tolerance into three values. `--prune 0` used to double as a
    bitwise-equality tolerance, so every run exhausted `--max-iter` silently;
    `clust mcl` now warns when that happens.
*   `cut scan-dynamic` and `cut scan-simple -k` share `scan::CountRange` /
    `run_count_scan`, with integer labels and no `usize -> f64 -> usize` round
    trip; `scan::MAX_SCAN_STEPS` caps every sweep, counting the appended `end`.
*   `nwk distance --mode phylip` synthesizes `#<id>` labels for unnamed nodes
    instead of rejecting them, and rejects names containing whitespace.
*   Loading a distance matrix rejects non-finite cells with an error naming the
    pair (`matrix cell ('A', 'B') is not finite: NaN`) instead of failing later
    inside a clustering algorithm. `mat transform` can still write `NaN` /
    `Inf`; its output is terminal, since no `necom` reader accepts it.
*   The pair loaders reject a non-finite `same` / `missing` default, which used
    to be copied into every unset cell. The cluster formatters return `String`,
    and SIMD kernels use `wide` instead of nightly `portable_simd`.
*   `cut scan-simple` and `cut scan-dynamic` reject `-o` and `--stats-out`
    pointing at the same file before either is created, so the partition table
    cannot silently replace the statistics.
*   `eval compare` reports leaf-set mismatches with labels from the library
    (`tree 2 in first input file ...`), and `eval partition --tree` reports
    `expected exactly one tree, found N`.

### Added

*   `eval::evaluate_overlap` and the sample-set checks a metric assumes
    (`ensure_aligned`, `ensure_covered`, `retain_reference`).
*   The missing tree and cut pieces: `Tree::{set_node_length, detach_node,
    to_forest, from_reader_single, from_reader_allow_empty}`,
    `cut::{validate_method, partition_to_labels}`, the `LeafDist*` cut methods,
    and `DynamicTreeOptions::validate` / `HybridOptions::validate`.
*   `phylo::{condense_by_taxonomy, CondensedGroup, read_replacement_table,
    read_taxonomy_from_path}`, `phylo::tree::format_nhx`,
    `phylo::tree::distance::phylip_id_map`, and
    `phylo::tree::support::{prepare_replicates, ensure_leaf_set,
    count_clades_checked}`.
*   `scan::{ScanRange, CountRange, MAX_SCAN_STEPS}`, `cut::scan::run_count_scan`,
    and `pairmat::write_pair_scores` with `NonFiniteToken::{Na, Error}`.
*   `cut::MethodKind` (`ALL`, `name`, `from_name`, `with_value`) and
    `Method::{kind, name}`, so method names and their flag spelling have one
    source.
*   `pairmat::{format_score_table, write_pair_row, SCORE_TABLE_HEADER}`,
    `eval::ensure_non_empty`, `phylo::tree::support::leaf_map_for_trees`, and
    `phylo::tree::distance::label_id_map`.
*   `mat compare`, `mat format`, and `mat subset` accept `--input-format pair`
    with `--same` / `--missing`; `pl condense` gained `--map-out`, and `cut
    scan-simple` / `cut scan-dynamic` gained `-o` for the partition table, which
    used to be rejected as an unknown argument (it coexists with `--stats-out`).
*   `CondensedMatrix` implements `MatrixView<f32>`; `EpsCriterion` gained
    `name`, `FromStr`, `Display`, and `ALL`; `TaxonomyTable` exposes `ranks`.
*   Documentation as part of the contract: a runnable example per module,
    `# Errors` on every fallible public function, `Debug` on every public type.
    An advisory `semver` CI job compares the surface against the last tag.

### Fixed

*   Empty Newick input reports `no trees found: the input is empty`, and an
    error without a position no longer prints an empty snippet line.
*   `CondensedMatrix::new` / `from_vec` compute `N * (N - 1) / 2` with
    `checked_mul`; a size above `2^32` used to wrap in release builds.
*   CLI file-open failures name the path (`cannot open missing.nwk for
    reading`) instead of a bare `No such file or directory`.
*   `Tree::condense_subtree` keeps the condensed clade where its members were;
    it appended the node, so `to_svg`, `to_dot`, `to_tex`, and `nwk sort` saw a
    reordered tree.
*   `eval::run_batch` writes the header only after every group has been scored.
*   An invalid `cut scan-*` range is rejected while parsing `--range`, before
    either output opens, so it no longer creates or truncates `--stats-out`.
*   `Coordinates::from_path` and `load_partition` report the path in
    `Error::Io`, like the other path loaders.
*   `linalg::{euclidean_distance, dot_product}` and `cut::apply_support_filter`
    document their sharp edges: mismatched lengths give a meaningless result,
    and two cut methods treat a sentinel support as finite.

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

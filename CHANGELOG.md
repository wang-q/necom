# Change Log

## Unreleased - ReleaseDate

## 0.5.0 - 2026-12-04

The library had not been published, so this window reshapes the API in place.
Each entry gives the new contract; the full surface is in `docs/library.md`.

### Breaking Changes

*   Workspace split: `necom` holds the algorithms, `necom-cli` the tool, and the
    library drops `rayon` / `crossbeam-channel`. Modules are flat
    (`necom::clust`, ...) with private submodules — `cut::scan` is the
    documented exception — and the linkage method is `Linkage`.
*   One error type: fallible functions return `necom::Result<T>` over a single
    `#[non_exhaustive] Error` whose `Display` is the whole report and whose
    `source()` is `None`; `Error::Parse` still reaches `TreeError`, and `anyhow`
    is gone from the library.
*   Types over loose parameters: `NodeId` is a newtype with no `From<usize>`;
    accessors drop `get_` and return `Option` / borrowed slices (`MatrixView::get`
    / `get_or` and `NamedMatrix::get_by_name` keep theirs); computation-selecting
    flags are enums (`Weighting`, `SortOrder`), option groups are structs or
    typed enums, every public enum and option struct is `#[non_exhaustive]`, and
    `format_flat_clusters_with_rep` takes `clust::FlatRepMode` instead of a
    string.
*   Output and ownership are contract: `Partition::assignment` / `clusters`,
    `Coordinates::data` and the `compute_*` helpers return `BTreeMap`;
    `Node` / `Partition` are read-only from outside (`Tree::set_node_*`,
    `Partition::from_assignment`); `remove_node` deletes the subtree while
    `Tree::detach_node` detaches it; `MatrixFormat::Strict` no longer writes the
    count line a strict reader took as a data row.
*   Results instead of partial state: `Mcl::perform_clustering` returns
    `MclOutcome { clusters, iterations, converged }`, `KMedoids::new` returns
    `Result<Self>` and rejects `k` / `max_iter` / `runs` below 1,
    `linkage_inplace` returns `Result<Vec<Step>>` so a matrix it cannot rank is
    reported instead of clustered, and `DistanceMatrix` requires `Send + Sync`.
    `Cluster`, `TreeSummary`, `MclOutcome` and `ScanRow` are `#[non_exhaustive]`.
*   `Tree::set_root` requires a parentless node and reports `TreeInvariant`
    otherwise. Setting an inner node as root used to leave the rest of the tree
    unreachable, a state `validate_tree_integrity` rejects. `detach_node` then
    `set_root` keeps one subtree; `reroot_at` re-roots without losing the rest.
*   `-l` is `--name-list` only: `nwk rename` and `nwk comment` lost their
    `-l` for `--lca`, and `nwk reroot` lost its `-l` for `--lax`. Both options
    stay available by long name. A name list typed where an LCA was meant used
    to be opened as a path (`cannot open A,B`) instead of being rejected.
*   A short flag may be reused by different first-level subcommands, but not
    twice inside one: `nwk` and `mat` are separate tools and never share a
    command line. `nwk` is where letters compete, and every option there keeps a
    letter. Word-initial lowercase first, the same letter uppercase for the next
    option, a free letter after that:

    | New | Was | Command |
    | --- | --- | --- |
    | `-s` | `-s` | `nwk comment --string` (was `nwk stat --style`) |
    | `-S` | `--support-as-labels` | `nwk reroot --support-as-labels` |
    | `-T` | `--text` | `nwk indent --text` |
    | `-k` | `--compact` | `nwk indent --compact` |
    | `-K` | `--comment` | `nwk topo --comment` |
    | `-e` | `--extra-column` | `nwk label --extra-column` |
    | `-R` | `--remove` | `nwk comment --remove` |
    | `-N` | `--no-default-style` | `nwk to-tex --no-default-style` |

    `-c` / `-C` stay `nwk subtree --context` / `--condense`, `-t` stays
    `nwk label --tab`, `-r` stays `nwk rename --rename`. `nwk stat --style` is
    the only long-only option left in the family; it has two values and a
    default. `mat`, `clust`, `cut` and `eval` keep their letters: `-m` is
    `--method` everywhere, `-p` is `--parallel` in `mat` and `--percent` in
    `eval`, `-I` is `--no-internal` in `nwk` and `--inflation` in `clust mcl`. A
    test in `necom.rs` walks each family and fails when one of its letters
    carries two meanings.
*   Option names that meant different things under one spelling are split, and
    the algorithm selector has one name. No hidden aliases: old spellings are
    rejected, not silently accepted.

    | Old | New | Commands |
    | --- | --- | --- |
    | `--format full\|lower\|strict` | `--matrix-format` | `mat format` |
    | `--input-format pair\|cluster\|long` | `--partition-format` | `eval partition` |
    | `--mode` (`-m`) | `--method` | `nwk distance`, `nwk replace`, `mat from-vector` |
    | `--op` | `--method` | `mat transform` |
    | `--mode phylip` | `--phylip` | `nwk distance` |
    | `--scan` | `--range` | `clust scan-dbscan` |
    | `--internal` / `--leaf` | `--no-internal` / `--no-leaf` | `nwk label`, `nwk distance`, `nwk replace`, `nwk topo` |
    | `--style` (alias of `--no-default-style`) | — | `nwk to-tex` |
    | `--comment` (alias of `--comment-text`) | — | `nwk comment` |

    `--format` now only selects the flat cluster layout (`cluster` / `pair`) and
    `--input-format` only the matrix reader (`phylip` / `pair`); the same word
    `pair` meant a three-column score list there and a two-column member list in
    `eval partition`. `nwk distance --phylip` is an output switch, not a
    distance: it no longer appears in `--method`'s value list. Passing `--method`
    together with `--phylip` warns instead of being silently ignored.

    The two node-class filters say what they do. `--internal` and `--leaf` were
    exclusion switches with inclusion names: `nwk label --internal` prints the
    leaves. They are now `--no-internal` / `--no-leaf`, and the letters `-I` /
    `-L` come from `internal` / `leaf`, the words that carry the meaning, not
    from `no`.

### Changed

*   Validation lives in the library: thresholds, depths and scan ranges are
    checked before any output opens, so the CLI and a direct library call fail
    the same way. `clust k-medoids` (`--k`, `--runs`, `--max-iter`), `clust mcl`
    (`--max-iter`) and `clust dbscan` (`--min-points`) dropped their copies of
    the same bounds, so the message is the library's (`k must be at least 1`).
*   `eval partition` in batch mode says which layout `--other` is read with
    (`reading --other as cluster (batch-mode default)`) instead of leaving a
    default that differs from single mode implicit.
*   Non-finite data is rejected where it enters: loading a matrix names the pair
    (`matrix cell ('A', 'B') is not finite: NaN`), and the pair loaders reject a
    non-finite `same` / `missing` instead of copying it into unset cells.
    `linkage` / `linkage_inplace` apply the same rule to a matrix they are
    handed — `CondensedMatrix` stores any `f32`, and a cell with no nearest
    neighbour used to end up merging a cluster with itself. `Ward`, `Centroid`
    and `Median` square the matrix before merging, so they also reject a finite
    distance whose square would overflow: a `1e30` sentinel used to produce a
    zero-height merge or a branch length that silently disappeared.
    `mat transform` can still write `NaN` / `Inf`; its output is terminal, since
    no reader accepts it.
*   A tree uses one distance unit — branch lengths when some non-root edge has
    one, edge count otherwise — so `nwk distance` and the `eval` metrics agree.
*   A command that reads two inputs rejects two `stdin`s instead of letting the
    second read start at EOF and report an empty file: `mat compare` / `subset`
    / `from-vector`, `pl condense`, `nwk distance` / `label` / `order` / `prune`
    / `replace` / `subtree`, and `cut hybrid`.
*   `stat::name_id` maps a duplicated name to the first node that carries it, so
    it agrees with `Tree::node_by_name`; `--node` / `-l` and `nwk replace` now
    hit the same duplicate.
*   `dist_root` walks the tree once instead of walking to the root per node, and
    reports a live node the root cannot reach even when it was not requested.
*   `pl condense` runs entirely in the library and writes every input tree back
    (a multi-tree input no longer drops the trees a group did not match), always
    as compact Newick.
*   `Mcl` splits its prune limit, sparse floor (`1e-5`) and convergence
    tolerance. `--prune 0` used to double as a bitwise-equality tolerance, so
    every run exhausted `--max-iter` silently; `clust mcl` now warns.
*   `cut scan-dynamic` and `cut scan-simple -k` share `scan::CountRange` /
    `run_count_scan`, with integer labels and no `usize -> f64 -> usize` round
    trip; `scan::MAX_SCAN_STEPS` caps every sweep, counting the appended `end`.
    `-o` and `--stats-out` naming one file is rejected before either is created.
*   `nwk distance --phylip` synthesizes `#<id>` labels for unnamed nodes
    instead of rejecting them, and rejects names containing whitespace.
*   Options that a command would ignore now say so instead of doing nothing:
    `cut simple --deep` next to a method other than `--inconsistent`,
    `nwk order --same` / `--missing` / `--olo-format` without `--olo` (and
    `--same` / `--missing` with `--olo-format phylip`), a sort that a later pass
    replaces (`--an` with `--nd`, either with `--name-list`, and
    `--deladderize` after any of them, naming the flag actually typed rather
    than its ascending variant), `nwk label --root` with selectors, `nwk comment`
    with no selector, and `nwk comment --remove` with a selection. `nwk distance`
    with an empty selection writes nothing for the table modes and now fails for
    `--phylip`, which used to emit a `0`-taxon header. Reading a partition
    in `pair` format when a line has more than two columns also warns, and names
    `--partition-format cluster` as the fix.
*   CLI help now matches the code: `--internal` / `--leaf` say "exclude"
    (`nwk distance` no longer claims `-I` only drops unnamed internal nodes),
    `--support` describes the finite `1e20` sentinel instead of "infinite" and
    the method-specific caveats, `--stats-out` no longer mentions a `--format`
    option that scan commands do not have, `mat` inputs name the
    `--input-format pair` requirement, `nwk topo` says it strips lengths and
    comments by default, and `eval partition` documents what each
    `--partition-format` value expects.
*   Smaller cleanups: cluster formatters return `String`, SIMD kernels use
    `wide` instead of nightly `portable_simd`, and `eval` reports leaf-set and
    tree-count mismatches with library labels.
*   `docs/cli.md` lists every flag whose value domain or default depends on the
    command (`--format` / `--matrix-format`, `--input-format` /
    `--partition-format`, `--method`, `--rep`, `--same` / `--missing`,
    `--min-size` / `--min-points`) next to the short-flag allocation.

### Added

*   Evaluation helpers: `eval::evaluate_overlap`, `ensure_aligned`,
    `ensure_covered`, `retain_reference`, `ensure_non_empty`.
*   Tree and cut pieces: `Tree::{set_node_length, detach_node, to_forest,
    from_reader_single, from_reader_allow_empty}`, `cut::{validate_method,
    partition_to_labels}`, the `LeafDist*` methods, and
    `DynamicTreeOptions::validate` / `HybridOptions::validate`.
*   Taxonomy, distance and support: `phylo::{condense_by_taxonomy,
    CondensedGroup, read_replacement_table, read_taxonomy_from_path}`,
    `tree::format_nhx`, `distance::{phylip_id_map, label_id_map}`, and
    `support::{prepare_replicates, ensure_leaf_set, count_clades_checked,
    leaf_map_for_trees}`.
*   Scan and score output: `scan::{ScanRange, CountRange, MAX_SCAN_STEPS}`,
    `cut::scan::run_count_scan`, `pairmat::{write_pair_scores,
    format_score_table, write_pair_row, SCORE_TABLE_HEADER}`, and
    `NonFiniteToken::{Na, Error}`.
*   One spelling for method names: `cut::MethodKind` (`ALL`, `name`, `from_name`,
    `with_value`) and `Method::{kind, name}`.
*   CLI surface: `mat {compare,format,subset} --input-format pair` with `--same`
    / `--missing`, `pl condense --map-out`, and `cut scan-*` `-o` for the
    partition table (previously rejected as unknown; it coexists with
    `--stats-out`).
*   `clust {nj,upgma,hier}` and `cut hybrid --matrix` take `--input-format pair`
    with `--same` / `--missing`, like the `mat` readers. A pairwise list from
    `mat from-vector` no longer needs a `mat to-phylip` step first.
*   `-` is accepted wherever `stdin` / `stdout` is (`nwk label - -o -`), and it
    counts as the standard input for the two-input guard.
*   Assorted: `CondensedMatrix` implements `MatrixView<f32>`, `EpsCriterion`
    gained `name` / `FromStr` / `Display` / `ALL`, and `TaxonomyTable::ranks`.
*   Documentation as contract: a runnable example per module, `# Errors` on
    every fallible public function, `Debug` on every public type, and an
    advisory `semver` CI job comparing the surface against the last tag.

### Fixed

*   Empty Newick input reports `no trees found: the input is empty`, and an
    error without a position no longer prints an empty snippet line.
*   `CondensedMatrix::new` / `from_vec` compute `N * (N - 1) / 2` with
    `checked_mul`; a size above `2^32` used to wrap in release builds.
*   Outputs wait for validation: `eval::run_batch` writes its header only after
    every group is scored, and an invalid `cut scan-*` range is rejected while
    parsing `--range` instead of creating or truncating `--stats-out`.
*   Paths reach the error: CLI file-open failures say `cannot open missing.nwk
    for reading`, and `Coordinates::from_path` / `load_partition` report the
    path in `Error::Io`.
*   `Tree::condense_subtree` keeps the condensed clade where its members were
    (it appended the node, so `to_svg`, `to_dot`, `to_tex` and `nwk sort` saw a
    reordered tree).
*   `linalg::{euclidean_distance, dot_product}` and `cut::apply_support_filter`
    document their sharp edges: mismatched lengths give a meaningless result,
    and two cut methods treat a sentinel support as finite.
*   `nwk to-dot` writes one graph. A multi-tree file used to produce a second
    `digraph` in the same stream — invalid DOT that Graphviz truncates or
    rejects; it now takes the first tree and warns, like `to-svg` / `to-tex`.
*   `eval partition --partition-format pair` reports a duplicated sample as a
    format mistake when the file also has more than two columns per line: a
    three-column score list read as pairs repeats column 2, and the old
    `duplicate sample: C` pointed at the data instead of the layout.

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

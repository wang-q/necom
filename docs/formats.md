# necom File Formats

`necom` commands share a small set of file formats for clustering results, distance matrices,
feature vectors, and phylogenetic trees. This document describes the common formats and points to
command-specific details where applicable.

- For distance-matrix conversion and manipulation, see [`docs/mat.md`](mat.md).
- For Newick tree conventions (label quoting, branch-length handling), see [`docs/nwk.md`](nwk.md).
- For scan-mode partition output, see [`docs/cut.md`](cut.md#output-format-in-scan-mode).

## Standard Streams

Any input path may be the literal word `stdin` or `-`, and any output path the literal word
`stdout` or `-`. Both spellings mean the same stream; only one input per invocation may be the
standard input, and `stdin` next to `-` counts as two. A real file named `stdin`, `stdout` or `-`
is unreachable by that bare name; write `./stdin`, `./stdout` or `./-` to address it.

## Partition Files

Used to represent clustering results (sample-to-cluster mapping). `--format` selects `cluster`
(the default) or `pair` when writing; `--partition-format` selects `pair` (the default), `cluster`,
or `long` when reading. The input side has its own flag because `--input-format` means a distance
matrix (`phylip` / `pair`) in `mat`, where `pair` is a three-column score list.

### Pair Format (`--format pair`)

The most general long-table format; each line is a `(representative, member)` pair.

- **Structure**: `Representative <tab> Member`
- **Representative selection**: For `dbscan` / `mcl` / `k-medoids`, controlled by
  `--rep {medoid|first}`; default `medoid`. `cc` does not read weights and always uses the
  alphabetically first member. The representative is written to the first column; the member to the
  second column. Singletons appear as `Name <tab> Name`.
- **Default format**: The default output format for flat clustering commands is `cluster`; use
  `--format pair` to emit this long-table representation.
- **Characteristics**: Easy to parse; supports streaming.
- **Reading**: A `cluster` line with two or more members is also a legal pair line, so reading such
  a file as `pair` keeps the first two columns and drops the rest. `eval partition` warns when it
  sees more than two columns; pass `--partition-format cluster` to read the file as written.
- **Example**:
  ```text
  GeneA	GeneA
  GeneA	GeneB
  GeneC	GeneC
  ```

### Cluster Format (`--format cluster`)

Wide-table format; each line represents a cluster containing all its members.

- **Structure**: tab-separated items, one cluster per line.
- **Characteristics**: Human-readable; suitable for inspecting results. The line number (1-based)
  is the ClusterID. The first item is the cluster representative when representative selection
  applies.
- **Example**:
  ```text
  GeneA	GeneB
  GeneC
  ```

### Long Format (batch, `--format long`)

A dedicated TSV format (`Group\tClusterID\tSampleID`) for batch evaluation,
auto-emitted by `necom cut scan-simple` and `necom cut scan-dynamic` and consumed by
`necom eval partition --partition-format long`. See [`docs/cut.md`](cut.md#output-format-in-scan-mode)
for the full specification.

## Distance Matrix

Used by `clust hier`, `nj`, `upgma`, `eval partition --matrix`, and `cut hybrid --matrix`.

### PHYLIP Format

`necom` accepts a relaxed PHYLIP format (arbitrary whitespace, optional header). See
[`docs/mat.md`](mat.md#1-phylip-distance-matrix-dense) for full structure, strict vs relaxed
variants, and lower-triangular form.

### Pairwise TSV

A sparse list representation of pairwise distances or similarities:

- **Format**: tab-separated three columns: `name1\tname2\tdistance`
- **Malformed rows**: rows with the wrong number of fields, an invalid score, or an empty name are
  skipped with a warning; the matrix is built from the remaining rows and missing pairs take the
  `--missing` default. This differs from PHYLIP input, where malformed lines are errors.
- **Non-finite scores**: `nan`, `inf`, and `-inf` are *not* malformed rows. They are rejected with
  an error naming the cell, because skipping them would let `--missing` stand in for a value the
  input explicitly provided. The same rule applies to PHYLIP input, diagonal included.
- **Characteristics**: Suitable for sparse graphs or as an exchange format with other tools (e.g.,
  BLAST/MMseqs2).
- **Conversion**: Use `necom mat to-phylip` to assemble into a PHYLIP matrix,
  and `necom mat to-pair` to flatten a PHYLIP matrix into this form. See
  [`docs/mat.md`](mat.md#2-pairwise-tsv-sparse-list-form) for details.

## Coordinates / Feature Vectors

Used by `eval partition --coords` (Davies-Bouldin Index) or future `kmeans/gmm`.

### FeatureVector Format

- **Structure**: `Name <tab> Val1 <tab> Val2 <tab> Val3 ...` (pure TSV)
- **Delimiters**: **Tab** between every pair of adjacent fields.
- **Example**:
  ```text
  GeneA	1.2	0.5	3.3
  GeneB	1.1	0.6	3.1
  ```
- **Compatibility**: A general feature-vector/coordinate representation format.

## Newick Tree Conventions

`necom` uses the Newick format for phylogenetic and hierarchical-clustering trees. Important
conventions include label quoting for reserved characters and normalization of non-finite branch
lengths. See [`docs/nwk.md`](nwk.md) for the full specification.


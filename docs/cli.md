# Command-Line Conventions

`necom` has six command families, and a few option names appear in more than one of them. This page
collects the flags whose meaning depends on the command, so the value domain and default are in one
place. See the Command Reference section for the full option list of each subcommand.

## Long Names

A name means one thing across the tool, so a flag can be read without knowing which command it
belongs to:

| Concept | Flag | Not |
| --- | --- | --- |
| Flat partition layout | `--format` | `--matrix-format` is the square-matrix layout |
| Square-matrix layout | `--matrix-format` | `--format` |
| Partition file layout | `--partition-format` | `--input-format`, which reads a score matrix |
| Algorithm, metric or placement | `--method` | `--mode` / `--op` (former spellings) |

A flag that removes something says so in its name. `--no-internal` / `--no-leaf` are the exclusion
switches of `nwk {label,distance,replace,topo}`; `--internal` would read as the opposite of what it
does. Old spellings are not kept as hidden aliases — `--internal`, `--leaf`, `--mode`, `--op` and
`--scan` are rejected. The "Old to new" table in `CHANGELOG.md` is the migration list.

## Standard Streams

Any input path may be the literal word `stdin` or `-`, and any output path the literal word
`stdout` or `-`. See [File Formats](formats.md#standard-streams).

## `--format` / `--matrix-format`

Two row layouts, two names. `--format` is the flat partition layout (`cluster` / `pair`); the
square-matrix layout is `--matrix-format`, used by one command.

| Commands | Flag | Values | Default | Meaning |
| --- | --- | --- | --- | --- |
| `clust {cc,dbscan,k-medoids,mcl,scan-dbscan}`, `cut {simple,dynamic,hybrid}` | `--format` | `cluster`, `pair` | `cluster` | Row layout of the flat result |
| `mat format` | `--matrix-format` | `full`, `lower`, `strict` | `full` | Which part of the square matrix to write |

`cut scan-simple` / `cut scan-dynamic` have no `--format`: every threshold in the sweep is written
as one long table.

The names are kept apart because a mixed-up value is rejected by clap far from the cause:
`mat format --format pair` and `cut simple --matrix-format full` both fail on the value, not on the
concept.

## `--input-format` / `--partition-format`

The same word `pair` means two different layouts, so the two readers do not share a flag.

| Commands | Flag | Values | Default | `pair` layout |
| --- | --- | --- | --- | --- |
| `mat {compare,format,subset,transform}`, `clust {nj,upgma,hier}`, `cut hybrid` | `--input-format` | `phylip`, `pair` | `phylip` | `name1<TAB>name2<TAB>score` (three columns) |
| `eval partition` | `--partition-format` | `pair`, `cluster`, `long` | `pair` | `representative<TAB>member` (two columns) |

Every command that reads a distance matrix takes `--input-format`, so a pairwise list from
`mat from-vector` feeds `clust nj`, `clust hier` or `cut hybrid --matrix` without a conversion step.
`--same` / `--missing` fill the diagonal and absent pairs for `pair` input (defaults `0.0` / `1.0`);
they are ignored for PHYLIP, and naming one explicitly there warns.

`--partition-format` (`eval partition`) warns when a `pair` line has more than two columns, because
that is what a `cluster`-format line looks like once read as pairs; pass
`--partition-format cluster` for `clust` / `cut --format cluster` output. `--partition-format long` switches
`eval partition` to batch mode.

`--other-format` (only `eval partition`) overrides the format of the `--other` / `--truth` file;
without it, that file uses the `--partition-format` value, except in batch mode (`long`), where the
truth file defaults to `cluster`.

## `--method`

One name for "which algorithm / comparison / placement to run". Two commands had their own word for
it (`--mode`, `--op`); both are now `--method`, and every command that has it shares `-m`.

| Commands | Values | Default |
| --- | --- | --- |
| `clust hier` | `single`, `complete`, `average`, `weighted`, `centroid`, `median`, `ward` | `ward` |
| `mat compare` | correlation / distance metrics, comma-separated or `all` | `pearson` |
| `nwk distance` | `root`, `parent`, `pairwise`, `lca` | `root` |
| `nwk replace` | `label`, `taxid`, `species`, `asis` | `label` |
| `mat from-vector` | `euclid`, `cosine`, `jaccard` | `euclid` |
| `mat transform` | `linear`, `inv-linear`, `log`, `exp`, `square`, `sqrt` | `linear` |

`nwk distance --phylip` is an output switch, not a method: it writes a PHYLIP matrix and `--method`
has no effect. `cut {simple,scan-simple}` deliberately has no `--method`; the method is the flag
itself (`--height`, `--k`, `--max-clade`, …), see `notes/design/denied.md`.

## `--rep`

| Commands | Values | Default | Meaning |
| --- | --- | --- | --- |
| `cut {simple,dynamic,hybrid}` | `root`, `first`, `medoid` | `root` | Representative of a tree-cut cluster |
| `clust {dbscan,k-medoids,mcl,scan-dbscan}` | `medoid`, `first` | `medoid` | Representative of a flat cluster |

`root` exists only for tree cuts, where the cluster root is a node of the tree; flat clusters have
no such node. `first` means the first leaf/member in input order, `medoid` the member with the
smallest average distance to the others.

## `--same` / `--missing`

Both fill gaps in a `pair`-format score list and apply only to that reader.

| Commands | `--same` | `--missing` | Why |
| --- | --- | --- | --- |
| `clust mcl` | `1.0` | `0.0` | MCL consumes similarities: identical pair is the strongest link, absent pair the weakest |
| `clust {dbscan,k-medoids,scan-dbscan}`, `mat {compare,format,subset,to-phylip,transform}`, `nwk order` | `0.0` | `1.0` | Distances: identical pair is zero, absent pair is as far apart as possible |

The defaults are inverted because the quantity is inverted, not out of inconsistency. When the
defaults do not fit your data, pass both values explicitly.

## `--min-size` / `--min-points`

| Commands | Flag | Default | Meaning |
| --- | --- | --- | --- |
| `cut {dynamic,hybrid}` | `--min-size` (required) | — | Smallest accepted cluster after cutting |
| `cut scan-dynamic` | `--range` (required) | — | Sweeps the same threshold; `start` must be at least 1 |
| `clust {dbscan,scan-dbscan}` | `--min-points` | `4` | Points in a dense region, **counting the point itself** |

`clust {dbscan,scan-dbscan}` also accept `--min-pct`, the same threshold as a fraction of the
sample count. The two names are kept apart because the quantities differ: a DBSCAN core point
counts itself, while a cut cluster is measured after the tree is split.

## Short Flags

The unit is one **first-level** subcommand. Inside `nwk` a letter means one option; `mat` may use the
same letter for something else, because `nwk` and `mat` are separate tools and never appear in one
command line. What is ambiguous is two options of the same family answering to one letter, and
`short_flags_are_unique_within_each_command_family` in `crates/necom-cli/src/necom.rs` fails on it.

Shared selectors keep their letter in every family:

| Flag | Meaning |
| --- | --- |
| `-o` | `--outfile` |
| `-n` | `--node` |
| `-l` | `--name-list`; never `--lca` or `--lax` |
| `-x` | `--regex` |
| `-D` | `--descendants` |
| `-M` | `--monophyly` |
| `-I` / `-L` | `--no-internal` / `--no-leaf` |

Inside `nwk`, which is where letters compete, the rule is: the word-initial lowercase for the most
typed option, the same letter uppercase for the next one, and a free letter for the rest. Nothing is
left without a short flag. A `no-` prefix does not count as the word: `--no-internal` / `--no-leaf`
take `I` / `L` from the noun after it, which is also the word that decides what the flag does.

| Flag | Option | Command |
| --- | --- | --- |
| `-s` | `--string` | `nwk comment` |
| `-S` | `--support-as-labels` | `nwk reroot` |
| `-t` | `--tab` | `nwk label` |
| `-T` | `--text` | `nwk indent` |
| `-r` | `--rename` | `nwk rename` |
| `-R` | `--remove` | `nwk comment` |
| `-c` | `--context` | `nwk subtree` |
| `-C` | `--condense` | `nwk subtree` |
| `-k` | `--compact` | `nwk indent` |
| `-K` | `--comment` (keep) | `nwk topo` |
| `-e` | `--extra-column` | `nwk label` |
| `-N` | `--no-default-style` | `nwk to-tex` |
| `-b` | `--bl` | `nwk *` |
| `-i` | `--invert` | `nwk prune` |
| `-d` | `--deroot` | `nwk reroot` |
| `-m` | `--method` | `nwk distance`, `nwk replace` |
| `-w` / `-v` | `--width` / `--vskip` | `nwk to-svg` |

`nwk stat --style` is the one long-only option left in the family: it has two values and a default, so
`--style line` is shorter than most flags that do have a letter. `--extra-column` keeps its `--column`
alias as well.

The other families have fewer collisions. `-m` is `--method` throughout (`mat compare`,
`mat from-vector`, `mat transform`, `clust hier`, `nwk distance`, `nwk replace`). `-p` is
`--parallel` in `mat from-vector` and `--percent` in `eval replicate`. `-r` is `--override-root` in
`eval replicate` (a different family from `nwk rename`), `-k` is `--k` in `clust` and `cut`, `-I` is
`--inflation` in `clust mcl`.

`nwk` is the family that forced a decision: four options want `-s` (`--string`, `--style`,
`--support-as-labels`, `--no-default-style`) and four want `-c` (`--context`, `--condense`,
`--compact`, `--comment`). Lowercase, uppercase, then a free letter spreads them out so that every
option is still one keystroke.

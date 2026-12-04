Replace node names or append annotations in a Newick file using a TSV file.

Input:

* A Newick tree file (first positional argument).
* A TSV file with 2 or more columns: `<original_name> <replacement> [additional_annotations...]` (second positional argument).

Notes:

* At most one input may be `stdin`; a second read of standard input starts at EOF.
* The behavior of the 2nd column (`<replacement>`) depends on `--method`:
    * `label` (default): replaces the node name. An empty string removes the name.
    * `taxid`: appends as NCBI TaxID (`:T=<replacement>`) in NHX.
    * `species`: appends as species name (`:S=<replacement>`) in NHX.
    * `asis`: appends as comments/properties. Values containing `=` are parsed as `key=value` pairs; bare values are stored as keys with empty values.
* Columns 3+ are always appended to the node's comments/properties. Key-value pairs (e.g., `color=red`) are stored as properties; simple tags (e.g., `highlight`) are stored as keys with empty values.
* `-I, --no-internal`: skip internal nodes (don't replace/annotate them).
* `-L, --no-leaf`: skip leaf nodes (don't replace/annotate them).

Examples:

1. Basic renaming of nodes
   `necom nwk replace input.nwk names.tsv > output.nwk`

2. Add species and color annotations
   `necom nwk replace input.nwk annotations.tsv --method species`

3. Remove node names (2nd column is empty)
   `necom nwk replace input.nwk remove.tsv`

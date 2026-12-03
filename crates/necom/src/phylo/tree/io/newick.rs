//! Newick format reader and writer.

use super::super::Tree;
use crate::phylo::node::NodeId;
use crate::phylo::parser::is_newick_reserved;
use anyhow::Context;
use std::fmt::Write as _;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

/// Reads every tree in the stream.
///
/// The whole input is consumed before parsing, so only [`Read`] is required;
/// the returned `Vec` holds one `Tree` per top-level Newick expression, in
/// input order.
///
/// # Errors
///
/// Returns an error if the stream cannot be read, or if the content is not
/// valid Newick (see [`Tree::from_newick_multi`]).
pub fn from_reader<R: Read>(mut reader: R) -> anyhow::Result<Vec<Tree>> {
    let mut newick = String::new();
    reader
        .read_to_string(&mut newick)
        .map_err(|e| anyhow::anyhow!("Read error: {}", e))?;
    Ok(Tree::from_newick_multi(newick.as_str())?)
}

/// Reads every tree in the file.
///
/// A Newick file may hold several top-level expressions, so the result is a
/// `Vec` in input order rather than a single tree.
///
/// The returned [`anyhow::Error`] keeps the underlying
/// [`TreeError`](crate::phylo::TreeError) reachable: `downcast_ref::<TreeError>()`
/// distinguishes a syntax failure from an I/O failure.
///
/// # Errors
///
/// Returns an error if the file cannot be opened or read, or if the content is
/// not valid Newick.
///
/// # Example
/// ```
/// let dir = tempfile::tempdir()?;
/// let path = dir.path().join("tree.nwk");
/// std::fs::write(&path, "((A:1,B:2):3,C:4);")?;
///
/// let trees = necom::phylo::tree::from_file(&path)?;
/// assert_eq!(trees.len(), 1);
/// assert_eq!(trees[0].get_leaves().len(), 3);
/// # Ok::<(), anyhow::Error>(())
/// ```
pub fn from_file<P: AsRef<Path>>(infile: P) -> anyhow::Result<Vec<Tree>> {
    let infile = infile.as_ref();
    let reader = BufReader::new(File::open(infile)?);
    from_reader(reader)
        .with_context(|| format!("failed to parse '{}'", infile.display()))
}

/// Serialize tree to Newick string.
pub fn to_newick(tree: &Tree) -> String {
    to_newick_with_format(tree, "")
}

/// Serialize tree to Newick string with custom formatting options.
/// Currently supports indentation (empty for single line).
pub fn to_newick_with_format(tree: &Tree, indent: &str) -> String {
    if let Some(root) = tree.get_root() {
        let mut s = String::new();
        write_newick(tree, root, indent, &mut s);
        s.push(';');
        s
    } else {
        String::new()
    }
}

/// Serialize a specific subtree to a Newick string.
pub fn to_newick_subtree(tree: &Tree, root: NodeId, indent: &str) -> String {
    let mut s = String::new();
    write_newick(tree, root, indent, &mut s);
    s.push(';');
    s
}

/// Pending write action used by the iterative serializer.
enum WriteTask {
    Node(NodeId, usize),
    Separator,
    Close(NodeId, usize),
}

/// Serialize a tree with an explicit stack so deep trees cannot overflow it.
fn write_newick(tree: &Tree, root: NodeId, indent: &str, s: &mut String) {
    let is_pretty = !indent.is_empty();
    let mut stack = vec![WriteTask::Node(root, 0)];

    while let Some(task) = stack.pop() {
        match task {
            WriteTask::Node(node_id, depth) => {
                let Some(node) = tree.get_node(node_id) else {
                    continue;
                };
                let my_indent = if is_pretty {
                    indent.repeat(depth)
                } else {
                    String::new()
                };

                if node.children.is_empty() {
                    let _ = write!(s, "{}{}", my_indent, node_info(tree, node_id));
                } else {
                    if is_pretty {
                        let _ = writeln!(s, "{}(", my_indent);
                    } else {
                        s.push('(');
                    }
                    stack.push(WriteTask::Close(node_id, depth));
                    for i in (0..node.children.len()).rev() {
                        stack.push(WriteTask::Node(node.children[i], depth + 1));
                        if i > 0 {
                            stack.push(WriteTask::Separator);
                        }
                    }
                }
            }
            WriteTask::Separator => {
                if is_pretty {
                    s.push_str(",\n");
                } else {
                    s.push(',');
                }
            }
            WriteTask::Close(node_id, depth) => {
                if is_pretty {
                    let my_indent = indent.repeat(depth);
                    let _ = write!(s, "\n{}){}", my_indent, node_info(tree, node_id));
                } else {
                    let _ = write!(s, "){}", node_info(tree, node_id));
                }
            }
        }
    }
}

/// Format node info: Label + Length + Comment.
fn node_info(tree: &Tree, node_id: NodeId) -> String {
    let Some(node) = tree.get_node(node_id) else {
        return String::new();
    };

    let mut node_info = String::new();

    if let Some(name) = &node.name {
        node_info.push_str(&quote_label(name));
    }

    let len = node.finite_length();
    if len > 0.0 {
        let _ = write!(node_info, ":{}", len);
    }
    // len == 0.0 (including NaN/inf/negative inputs) is omitted to keep
    // cladograms clean and match the documented output semantics.

    if let Some(props) = &node.properties {
        if !props.is_empty() {
            node_info.push_str("[&&NHX");
            for (k, v) in props {
                if v.is_empty() {
                    let _ = write!(node_info, ":{}", k);
                } else {
                    let _ = write!(node_info, ":{}={}", k, escape_nhx_value(v));
                }
            }
            node_info.push(']');
        }
    }

    node_info
}

fn quote_label(label: &str) -> String {
    let needs_quote = label
        .chars()
        .any(|c| is_newick_reserved(c) || c == '\'' || c == '"' || c.is_whitespace());
    if needs_quote {
        let mut out = String::with_capacity(label.len() + 2);
        out.push('\'');
        for c in label.chars() {
            if c == '\'' {
                out.push_str("''");
            } else {
                out.push(c);
            }
        }
        out.push('\'');
        out
    } else {
        label.to_string()
    }
}

/// Escape characters that are special inside an NHX annotation value.
///
/// Backslashes, closing square brackets, and Newick structural characters
/// (`:`, `=`, `;`, `,`) must be escaped so that the generated Newick string
/// can be re-parsed unambiguously.
pub fn escape_nhx_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '[' => out.push_str("\\["),
            ']' => out.push_str("\\]"),
            ':' => out.push_str("\\:"),
            '=' => out.push_str("\\="),
            ';' => out.push_str("\\;"),
            ',' => out.push_str("\\,"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_to_newick() {
        let mut tree = Tree::new();
        //    Root
        //   /    \
        //  A:0.1  B:0.2
        let n0 = tree.add_node();
        let n1 = tree.add_node();
        let n2 = tree.add_node();

        let _ = tree.set_root(n0);
        tree.add_child(n0, n1).unwrap();
        tree.add_child(n0, n2).unwrap();

        tree.get_node_mut(n0).unwrap().set_name("Root");
        tree.get_node_mut(n1).unwrap().set_name("A");
        tree.get_node_mut(n1).unwrap().length = Some(0.1);
        tree.get_node_mut(n2).unwrap().set_name("B");
        tree.get_node_mut(n2).unwrap().length = Some(0.2);

        // Compact output
        assert_eq!(to_newick(&tree), "(A:0.1,B:0.2)Root;");

        // Pretty output
        let expected_pretty = "(\n  A:0.1,\n  B:0.2\n)Root;";
        assert_eq!(to_newick_with_format(&tree, "  "), expected_pretty);
    }

    #[test]
    fn test_to_newick_complex() {
        let mut tree = Tree::new();
        //      Root
        //     /    \
        //    I1     C
        //   /  \
        //  A    B
        let root = tree.add_node();
        let i1 = tree.add_node();
        let c = tree.add_node();
        let a = tree.add_node();
        let b = tree.add_node();

        let _ = tree.set_root(root);
        tree.get_node_mut(root).unwrap().set_name("Root");

        tree.add_child(root, i1).unwrap();
        tree.add_child(root, c).unwrap();
        tree.get_node_mut(i1).unwrap().set_name("I1");
        tree.get_node_mut(c).unwrap().set_name("C");

        tree.add_child(i1, a).unwrap();
        tree.add_child(i1, b).unwrap();
        tree.get_node_mut(a).unwrap().set_name("A");
        tree.get_node_mut(b).unwrap().set_name("B");

        // Pretty output with tab indentation
        let expected = "(\n\t(\n\t\tA,\n\t\tB\n\t)I1,\n\tC\n)Root;";
        assert_eq!(to_newick_with_format(&tree, "\t"), expected);
    }

    #[test]
    fn test_to_newick_special_chars() {
        let mut tree = Tree::new();
        let n0 = tree.add_node();
        let _ = tree.set_root(n0);
        tree.get_node_mut(n0).unwrap().set_name("Homo sapiens");

        assert_eq!(to_newick(&tree), "'Homo sapiens';");

        tree.get_node_mut(n0).unwrap().set_name("func(x)");
        assert_eq!(to_newick(&tree), "'func(x)';");
    }

    #[test]
    fn test_to_newick_properties() {
        let mut tree = Tree::new();
        let n0 = tree.add_node();
        let _ = tree.set_root(n0);
        tree.get_node_mut(n0).unwrap().set_name("A");
        tree.get_node_mut(n0).unwrap().add_property("color", "red");

        let output = to_newick(&tree);
        // Since BTreeMap order is deterministic (alphabetical keys), but we only have one key here.
        assert!(output.contains("A[&&NHX:color=red];"));
    }

    #[test]
    fn test_to_newick_property_value_escaping_round_trip() {
        let mut tree = Tree::new();
        let n0 = tree.add_node();
        let _ = tree.set_root(n0);
        tree.get_node_mut(n0).unwrap().set_name("A");
        tree.get_node_mut(n0)
            .unwrap()
            .add_property("comment", "a]b\\c");

        let output = to_newick(&tree);
        assert!(output.contains("A[&&NHX:comment=a\\]b\\\\c];"));

        let parsed = Tree::from_newick(&output).unwrap();
        let root = parsed.get_node(parsed.get_root().unwrap()).unwrap();
        assert_eq!(
            root.get_property("comment").map(|s| s.as_str()),
            Some("a]b\\c")
        );
    }

    #[test]
    fn test_to_newick_property_value_escapes_newick_structural_chars() {
        let mut tree = Tree::new();
        let n0 = tree.add_node();
        let _ = tree.set_root(n0);
        tree.get_node_mut(n0).unwrap().set_name("A");
        tree.get_node_mut(n0)
            .unwrap()
            .add_property("comment", "a:b=c;d,e");

        let output = to_newick(&tree);
        assert!(output.contains("A[&&NHX:comment=a\\:b\\=c\\;d\\,e];"));

        let parsed = Tree::from_newick(&output).unwrap();
        let root = parsed.get_node(parsed.get_root().unwrap()).unwrap();
        assert_eq!(
            root.get_property("comment").map(|s| s.as_str()),
            Some("a:b=c;d,e")
        );
    }

    #[test]
    fn test_to_newick_property_value_escapes_open_bracket() {
        // Open square brackets inside NHX values must be escaped so they are
        // not interpreted as the start of a nested comment on re-parsing.
        let mut tree = Tree::new();
        let n0 = tree.add_node();
        let _ = tree.set_root(n0);
        tree.get_node_mut(n0).unwrap().set_name("A");
        tree.get_node_mut(n0)
            .unwrap()
            .add_property("comment", "a[b");

        let output = to_newick(&tree);
        assert!(output.contains("A[&&NHX:comment=a\\[b];"));

        let parsed = Tree::from_newick(&output).unwrap();
        let root = parsed.get_node(parsed.get_root().unwrap()).unwrap();
        assert_eq!(
            root.get_property("comment").map(|s| s.as_str()),
            Some("a[b")
        );
    }

    #[test]
    fn test_to_newick_non_finite_lengths() {
        let mut tree = Tree::new();
        let root = tree.add_node();
        let a = tree.add_node();
        let _ = tree.set_root(root);
        tree.add_child(root, a).unwrap();

        tree.get_node_mut(root).unwrap().set_name("Root");
        tree.get_node_mut(a).unwrap().set_name("A");

        // NaN, infinity, negative, and zero lengths are all omitted on output.
        tree.get_node_mut(a).unwrap().length = Some(f64::NAN);
        assert_eq!(to_newick(&tree), "(A)Root;");

        tree.get_node_mut(a).unwrap().length = Some(f64::INFINITY);
        assert_eq!(to_newick(&tree), "(A)Root;");

        tree.get_node_mut(a).unwrap().length = Some(f64::NEG_INFINITY);
        assert_eq!(to_newick(&tree), "(A)Root;");

        tree.get_node_mut(a).unwrap().length = Some(-1.0);
        assert_eq!(to_newick(&tree), "(A)Root;");

        tree.get_node_mut(a).unwrap().length = Some(0.0);
        assert_eq!(to_newick(&tree), "(A)Root;");

        tree.get_node_mut(a).unwrap().length = Some(0.5);
        assert_eq!(to_newick(&tree), "(A:0.5)Root;");
    }

    #[test]
    fn test_quote_label_escaping() {
        // Whitespace and reserved characters force quoting.
        assert_eq!(quote_label("Homo sapiens"), "'Homo sapiens'");
        assert_eq!(quote_label("A(B)"), "'A(B)'");

        // Single quotes are escaped by doubling.
        assert_eq!(quote_label("A'B"), "'A''B'");

        // Double quotes force quoting too.
        assert_eq!(quote_label("A\"B"), "'A\"B'");

        // Plain labels pass through unchanged.
        assert_eq!(quote_label("AB_123"), "AB_123");
    }

    #[test]
    fn test_to_newick_round_trip_quoted_labels() {
        // Labels that require quoting should round-trip through the parser.
        let labels = [
            "Homo sapiens",
            "A'B",
            "A\"B",
            "A(B)",
            "A,B",
            "A:B",
            "A;B",
            "A[B",
            "A]B",
        ];
        for label in &labels {
            let newick = format!("('{}');", label.replace('\'', "''"));
            let trees = Tree::from_newick_multi(&newick).unwrap();
            assert_eq!(trees.len(), 1, "failed to parse: {}", newick);
            let tree = &trees[0];
            let root = tree.get_root().unwrap();
            let child = tree
                .get_node(tree.get_node(root).unwrap().children[0])
                .unwrap();
            assert_eq!(child.name.as_deref(), Some(*label));
        }
    }

    #[test]
    fn test_from_file_parse_error_includes_location() {
        use std::io::Write;

        let path = std::env::temp_dir().join("necom_test_bad_parse.nwk");
        {
            let mut f = std::fs::File::create(&path).unwrap();
            f.write_all(b"((A,B);").unwrap();
        }

        // The path is the outer context, so the reason only shows up when the
        // whole chain is rendered (`{:#}`), which is also what a `main`
        // returning `anyhow::Result` prints.
        let err = from_file(path.to_str().unwrap()).unwrap_err();
        let chain = format!("{:#}", err);
        assert!(
            chain.contains("line"),
            "error should contain line info: {}",
            chain
        );
        assert!(
            chain.contains("column"),
            "error should contain column info: {}",
            chain
        );
        assert!(
            chain.contains("Snippet"),
            "error should contain snippet: {}",
            chain
        );
        assert!(
            err.downcast_ref::<crate::phylo::TreeError>().is_some(),
            "the typed parser error must survive the path context"
        );

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn test_from_file_empty_input_reports_empty_input() {
        let path = std::env::temp_dir().join("necom_test_empty.nwk");
        std::fs::write(&path, "").unwrap();

        let err = format!("{:#}", from_file(path.to_str().unwrap()).unwrap_err());
        assert!(
            err.contains("no trees found: the input is empty"),
            "error should name the empty input: {}",
            err
        );
        // The previous behaviour surfaced nom's internal combinators instead.
        assert!(
            !err.contains("Many1") && !err.contains("Snippet"),
            "error should not leak parser internals: {}",
            err
        );

        let _ = std::fs::remove_file(&path);
    }
}

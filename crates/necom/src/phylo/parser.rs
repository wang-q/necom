//! Newick parsing.
//!
//! [`parse_newick`](crate::phylo::parser::parse_newick) turns text into a [`Tree`];
//! [`Tree::from_newick_multi`] reads a file holding one tree per line. A syntax failure is a
//! [`TreeError::ParseError`] carrying line, column, and the offending snippet,
//! so a caller can point at the character that broke instead of repeating
//! "invalid Newick".
//!
//! Two limits keep a hostile input from taking the process down: parenthesis
//! nesting above 4096 is rejected before parsing starts, and the parse itself
//! runs on a thread with a 64 MB stack, so a tree that is deep but legal does
//! not overflow the caller's.
//!
//! # Example
//!
//! ```
//! use necom::phylo::parser::parse_newick;
//! use necom::phylo::TreeError;
//!
//! let tree = parse_newick("(A:0.1,B:0.2)root;")?;
//! assert_eq!(tree.leaf_names(), vec![Some("A"), Some("B")]);
//!
//! match parse_newick("(A:oops)root;").unwrap_err() {
//!     TreeError::ParseError { line, column, .. } => {
//!         assert_eq!(line, 1);
//!         assert!(column > 1);
//!     }
//!     other => panic!("expected a syntax error, got {other}"),
//! }
//! # Ok::<(), TreeError>(())
//! ```

use super::error::TreeError;
use super::node::NodeId;
use super::tree::Tree;
use nom::{
    branch::alt,
    bytes::complete::{tag, take_until, take_while},
    character::complete::{char, digit1, multispace0},
    combinator::{cut, map, map_res, opt, recognize},
    error::{context, ContextError, ErrorKind, FromExternalError, ParseError},
    multi::{many1, separated_list1},
    sequence::{delimited, preceded},
    IResult, Offset, Parser,
};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Structural characters that terminate an unquoted Newick label.
pub(crate) const NEWICK_RESERVED: &str = "():;,[]";

/// Check whether a character is a reserved Newick structural character.
pub(crate) fn is_newick_reserved(c: char) -> bool {
    NEWICK_RESERVED.contains(c)
}

// ================================================================================================
// Error Handling Structures
// ================================================================================================

/// Kind of a single detailed parsing error entry.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum DetailedErrorKind {
    /// Human-readable parser context.
    Context(&'static str),
    /// Underlying nom error kind.
    Nom(ErrorKind),
}

/// Detailed Newick parser error with location and context stack.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DetailedError<'a> {
    /// Stack of `(remaining_input, kind)` entries accumulated during parsing.
    pub(crate) errors: Vec<(&'a str, DetailedErrorKind)>,
}

impl<'a> ParseError<&'a str> for DetailedError<'a> {
    fn from_error_kind(input: &'a str, kind: ErrorKind) -> Self {
        DetailedError {
            errors: vec![(input, DetailedErrorKind::Nom(kind))],
        }
    }

    fn append(input: &'a str, kind: ErrorKind, mut other: Self) -> Self {
        other.errors.push((input, DetailedErrorKind::Nom(kind)));
        other
    }
}

impl<'a> ContextError<&'a str> for DetailedError<'a> {
    fn add_context(input: &'a str, ctx: &'static str, mut other: Self) -> Self {
        other.errors.push((input, DetailedErrorKind::Context(ctx)));
        other
    }
}

impl<'a, E> FromExternalError<&'a str, E> for DetailedError<'a> {
    fn from_external_error(input: &'a str, kind: ErrorKind, _e: E) -> Self {
        DetailedError {
            errors: vec![(input, DetailedErrorKind::Nom(kind))],
        }
    }
}

// ================================================================================================
// Intermediate Structure
// ================================================================================================

/// `ParsedNode` is a temporary recursive structure used during parsing.
/// It mirrors the structure of a Newick tree node but exists independently of the final `Tree` arena.
///
/// Parsing a recursive structure like Newick is easier when building a recursive data type.
/// However, the final `Tree` structure in this library uses an arena-based (flat vector) approach
/// for better performance and memory locality.
///
/// After parsing is complete, this structure is converted into the flat, arena-based `Tree`
/// via the `to_tree` method.
#[derive(Debug)]
struct ParsedNode {
    name: Option<String>,
    length: Option<f64>,
    properties: Option<BTreeMap<String, String>>, // For NHX comments: [&&NHX:key=value]
    children: Vec<ParsedNode>,
}

impl ParsedNode {
    fn new() -> Self {
        Self {
            name: None,
            length: None,
            properties: None,
            children: Vec::new(),
        }
    }

    /// Converts this recursive `ParsedNode` into nodes in the provided `Tree` arena.
    /// Returns the `NodeId` of the created node in the arena.
    ///
    /// This function recursively traverses the `ParsedNode` tree, creating `Node`s in the `Tree` struct
    /// and linking them together.
    fn into_tree(self, tree: &mut Tree) -> crate::error::Result<NodeId> {
        let id = tree.add_node();
        for child in self.children {
            let child_id = child.into_tree(tree)?;
            tree.add_child(id, child_id)?;
        }
        if let Some(node) = tree.node_mut(id) {
            node.name = self.name;
            node.length = self.length;
            node.properties = self.properties;
        }
        Ok(id)
    }
}

// ================================================================================================
// Parsers
// ================================================================================================

// 1. Whitespace eater
// In nom 8, we return `impl Parser` instead of `impl FnMut`.
// This parser wraps another parser and ignores surrounding whitespace (spaces, tabs, newlines).
// It's used extensively to make the parser robust against formatting variations.
fn ws<'a, F, O, E>(inner: F) -> impl Parser<&'a str, Output = O, Error = E>
where
    F: Parser<&'a str, Output = O, Error = E>,
    E: ParseError<&'a str>,
{
    delimited(multispace0, inner, multispace0)
}

// 2. Label
// Parses a node label/name.
// Supports:
// - Unquoted strings (stops at reserved chars: "():;,[]")
// - Single quoted strings ('example name') - internal single quotes can be escaped as ''
// - Double quoted strings ("example name") - internal double quotes can be escaped as ""
fn parse_label(input: &str) -> IResult<&str, String, DetailedError<'_>> {
    // Unquoted labels cannot contain Newick structural characters
    let unquoted = map(
        // Take characters until a reserved Newick character is found
        take_while(|c: char| !is_newick_reserved(c)),
        |s: &str| s.trim().to_string(),
    );

    // Single quoted labels: 'Homo sapiens'
    // Two single quotes inside represent one single quote: 'O''Brien' -> O'Brien
    // (Handled by `single_quoted` below, which loops to recognize `''` escapes.)

    // Try quoted formats first, then fall back to unquoted
    context("label", alt((single_quoted, double_quoted, unquoted))).parse(input)
}

/// Parse a double-quoted Newick label, handling `""` as an escaped literal `"`.
fn double_quoted(input: &str) -> IResult<&str, String, DetailedError<'_>> {
    let (input, _) = char('"')(input)?;
    let mut result = String::new();
    let mut rest = input;
    loop {
        // Take content up to the next double quote (may be empty)
        let (after, chunk) = take_until("\"")(rest)?;
        result.push_str(chunk);
        // Consume the closing quote
        let (after, _) = char('"')(after)?;
        // If the next char is also `"`, it's an escaped quote — continue
        if let Ok((after2, _)) = char::<&str, DetailedError<'_>>('"')(after) {
            result.push('"');
            rest = after2;
        } else {
            return Ok((after, result));
        }
    }
}

/// Parse a single-quoted Newick label, handling `''` as an escaped literal `'`.
fn single_quoted(input: &str) -> IResult<&str, String, DetailedError<'_>> {
    let (input, _) = char('\'')(input)?;
    let mut result = String::new();
    let mut rest = input;
    loop {
        // Take content up to the next single quote (may be empty)
        let (after, chunk) = take_until("'")(rest)?;
        result.push_str(chunk);
        // Consume the closing quote
        let (after, _) = char('\'')(after)?;
        // If the next char is also `'`, it's an escaped quote — continue
        if let Ok((after2, _)) = char::<&str, DetailedError<'_>>('\'')(after) {
            result.push('\'');
            rest = after2;
        } else {
            return Ok((after, result));
        }
    }
}

// 3. Length
// Parses the branch length, which follows a colon (e.g., ":0.123").
// Supports standard floating point formats including scientific notation.
// Non-finite (NaN, +/-inf) and negative values are accepted syntactically
// but normalized to `None`, matching the documented "treated as 0.0" semantics.
fn parse_length(input: &str) -> IResult<&str, Option<f64>, DetailedError<'_>> {
    context(
        "length",
        preceded(
            ws(char(':')), // Lengths must start with ':'
            // Use `cut` to prevent backtracking if we found a ':' but failed to parse the number.
            // This gives a better error message ("expected float" instead of trying other branches).
            cut(map_res(
                alt((
                    // Non-finite special values: NaN, +/-inf, +/-infinity.
                    // These are accepted syntactically and normalized to None.
                    recognize((
                        opt(alt((char('-'), char('+')))),
                        alt((tag("NaN"), tag("infinity"), tag("inf"))),
                    )),
                    // Standard floating point formats.
                    recognize((
                        opt(alt((char('+'), char('-')))),
                        alt((
                            recognize((digit1, opt((char('.'), opt(digit1))))),
                            recognize((char('.'), digit1)),
                        )),
                        opt((
                            alt((char('e'), char('E'))),
                            opt(alt((char('+'), char('-')))),
                            digit1,
                        )),
                    )),
                )),
                |s: &str| -> Result<Option<f64>, String> {
                    let value = s.parse::<f64>().map_err(|e| e.to_string())?;
                    // Zero, negative, and non-finite lengths are normalized to
                    // None so that parsed trees match programmatically built
                    // trees (Node::with_length also rejects zero).
                    if value <= 0.0 || !value.is_finite() {
                        Ok(None)
                    } else {
                        Ok(Some(value))
                    }
                },
            )),
        ),
    )
    .parse(input)
}

// 4. Comment
// Parses Newick comments enclosed in square brackets: [comment].
// Specifically handles NHX (New Hampshire eXtended) format comments: [&&NHX:key=value:...]
// Returns:
// - Some(map) if it's an NHX comment with properties
// - None if it's a regular comment (ignored)

/// Parse a plain `[...]` comment and return its raw content.
///
/// Supports nested `[...]` brackets and `\]` escapes. The parser keeps a
/// nesting depth counter and only terminates when the outer bracket closes.
fn parse_plain_comment(input: &str) -> IResult<&str, &str, DetailedError<'_>> {
    let (input, _) = ws(char('[')).parse(input)?;

    let mut depth = 1usize;
    let mut content_end = 0usize;
    let mut chars = input.char_indices().peekable();

    while let Some((idx, c)) = chars.next() {
        if c == '\\' {
            // Escaped character: consume the escape target and continue.
            chars.next();
            continue;
        }
        if c == '[' {
            depth += 1;
        } else if c == ']' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                content_end = idx;
                break;
            }
        }
    }

    if depth != 0 {
        return Err(nom::Err::Error(DetailedError::from_error_kind(
            input,
            ErrorKind::Tag,
        )));
    }

    let content = &input[..content_end];
    let input = &input[content_end..];
    ws(char(']')).parse(input).map(|(rest, _)| (rest, content))
}

/// Unescape an NHX property value.
///
/// Reverses `escape_nhx_value` from the writer: `\]`, `\\`, `\:`, `\=`,
/// `\;`, and `\,` are restored to their original characters.
fn unescape_nhx_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(&next) = chars.peek() {
                if next == '\\'
                    || next == '['
                    || next == ']'
                    || next == ':'
                    || next == '='
                    || next == ';'
                    || next == ','
                {
                    chars.next();
                    out.push(next);
                    continue;
                }
            }
        }
        out.push(c);
    }
    out
}

/// Split a string on `delimiter`, treating `\<delimiter>` as an escaped
/// literal and `\\` as an escaped backslash.
fn split_escaped(s: &str, delimiter: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut chars = s.char_indices().peekable();

    while let Some((idx, c)) = chars.next() {
        if c == '\\' {
            // Skip the escaped character so it is never treated as a delimiter.
            chars.next();
            continue;
        }
        if c == delimiter {
            parts.push(&s[start..idx]);
            start = idx + c.len_utf8();
        }
    }
    parts.push(&s[start..]);
    parts
}

/// Parse NHX properties from the content of an NHX comment.
///
/// Input is expected to start with `&&NHX` (the leading marker itself is
/// skipped). Properties are colon-separated `key=value` pairs; bare keys
/// without a value get an empty string. Escaped colons and equals signs
/// inside values are preserved.
fn parse_nhx_content(content: &str) -> Option<BTreeMap<String, String>> {
    if !content.starts_with("&&NHX") {
        return None;
    }

    let mut props = BTreeMap::new();
    for part in split_escaped(content, ':') {
        if part == "&&NHX" || part.trim().is_empty() {
            continue;
        }
        let kv = split_escaped(part, '=');
        match kv.len() {
            1 => {
                props.insert(unescape_nhx_value(kv[0]).to_string(), String::new());
            }
            _ => {
                // First unescaped `=` separates key from value; any further
                // unescaped `=` are restored into the value.
                let value = kv[1..].join("=");
                props.insert(
                    unescape_nhx_value(kv[0]).to_string(),
                    unescape_nhx_value(&value),
                );
            }
        }
    }

    if props.is_empty() {
        None
    } else {
        Some(props)
    }
}

/// Parse simple `key=value` properties from a regular comment.
///
/// Properties are whitespace-separated. Only `key=value` pairs are extracted.
fn parse_simple_properties(content: &str) -> Option<BTreeMap<String, String>> {
    let mut props = BTreeMap::new();
    for part in content.split_whitespace() {
        if let Some((k, v)) = part.split_once('=') {
            props.insert(k.to_string(), v.to_string());
        }
    }

    if props.is_empty() {
        None
    } else {
        Some(props)
    }
}

/// Parse a Newick comment and extract any structured properties.
///
/// NHX comments (`[&&NHX:...]`) and simple `key=value` comments yield a
/// property map; all other comments are ignored and return `None`.
fn parse_comment(
    input: &str,
) -> IResult<&str, Option<BTreeMap<String, String>>, DetailedError<'_>> {
    context(
        "comment",
        map(opt(parse_plain_comment), |content: Option<&str>| {
            content.and_then(|s| {
                parse_nhx_content(s).or_else(|| parse_simple_properties(s))
            })
        }),
    )
    .parse(input)
}

// 5. Subtree
// Recursive parser for a tree node and its children.
// General Newick Structure: (child1, child2, ...)Label:Length[Comment]
fn parse_subtree(input: &str) -> IResult<&str, ParsedNode, DetailedError<'_>> {
    // 1. Children: optional list of subtrees enclosed in parens
    // Example: (A:0.1, B:0.2)
    let (input, children) = context(
        "children",
        opt(delimited(
            ws(char('(')),
            separated_list1(ws(char(',')), parse_subtree), // Comma-separated list of subtrees
            ws(char(')')),
        )),
    )
    .parse(input)?;

    // 2. Label: optional node name
    // Example: Homo_sapiens
    let (input, label) = opt(parse_label).parse(input)?;

    // 3. Properties/Comments/Length:
    // Newick allows comments before or after length, so we parse both.
    // Example: :0.1[&&NHX:...] or [&&NHX:..]:0.1
    let (input, comment1) = parse_comment(input)?;
    let (input, length) = opt(parse_length).parse(input)?;
    let (input, comment2) = parse_comment(input)?;

    // Construct the intermediate ParsedNode
    let mut node = ParsedNode::new();
    if let Some(c) = children {
        node.children = c;
    }
    if let Some(l) = label {
        if !l.is_empty() {
            node.name = Some(l);
        }
    }
    node.length = length.flatten();

    // Merge properties from comments found before and after length
    if comment1.is_some() || comment2.is_some() {
        let mut props = BTreeMap::new();

        if let Some(p) = comment1 {
            props.extend(p);
        }
        if let Some(p) = comment2 {
            props.extend(p);
        }

        if !props.is_empty() {
            node.properties = Some(props);
        }
    }

    Ok((input, node))
}

// ================================================================================================
// Entry Points
// ================================================================================================

/// Maximum supported Newick nesting depth.
///
/// The parser and the intermediate tree structure are recursive; deeper input
/// is rejected with a parse error instead of risking a stack overflow.
const MAX_NEWICK_DEPTH: usize = 4096;

/// Reject input whose parenthesis nesting exceeds [`MAX_NEWICK_DEPTH`].
///
/// Quotes and comments are skipped so that parentheses inside labels or
/// comments do not count as nesting.
fn check_nesting_depth(input: &str) -> Result<(), TreeError> {
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    let mut comment_depth = 0usize;
    let mut escaped = false;
    let mut chars = input.char_indices().peekable();

    while let Some((idx, c)) = chars.next() {
        if comment_depth > 0 {
            if escaped {
                escaped = false;
            } else {
                match c {
                    '\\' => escaped = true,
                    '[' => comment_depth += 1,
                    ']' => comment_depth -= 1,
                    _ => {}
                }
            }
            continue;
        }
        if let Some(q) = quote {
            if c == q {
                if chars.peek().map(|&(_, next)| next) == Some(q) {
                    chars.next();
                } else {
                    quote = None;
                }
            }
            continue;
        }
        match c {
            '\'' | '"' => quote = Some(c),
            '[' => comment_depth = 1,
            '(' => {
                depth += 1;
                if depth > MAX_NEWICK_DEPTH {
                    let (line, column) = line_column(input, idx);
                    return Err(TreeError::ParseError {
                        message: format!(
                            "tree nesting depth exceeds the supported maximum of {}",
                            MAX_NEWICK_DEPTH
                        ),
                        line,
                        column,
                        snippet: input[idx..].chars().take(50).collect(),
                    });
                }
            }
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    Ok(())
}

/// Run the recursive parser on a thread with a large stack.
///
/// The parser recurses once per nesting level and the caller's stack (often
/// the 1 MiB main thread stack) is far too small for deep trees; the depth cap
/// guarantees that this stack is always sufficient.
fn with_parser_stack<T, F>(f: F) -> Result<T, TreeError>
where
    T: Send,
    F: FnOnce() -> Result<T, TreeError> + Send,
{
    std::thread::scope(|scope| {
        let handle = std::thread::Builder::new()
            .name("newick-parser".to_string())
            .stack_size(64 * 1024 * 1024)
            .spawn_scoped(scope, f)
            .map_err(|e| {
                TreeError::LogicError(format!("failed to spawn parser thread: {}", e))
            })?;
        handle.join().unwrap_or_else(|_| {
            Err(TreeError::LogicError("parser thread panicked".to_string()))
        })
    })
}

// 6. Entry point - Single Tree
/// Parses a single Newick tree string.
/// Expects the tree to end with a semicolon ';'.
///
/// # Arguments
/// * `input` - The Newick string to parse.
///
/// # Returns
/// * `Result<Tree, TreeError>` - The parsed tree or an error.
///
/// # Errors
///
/// Returns [`TreeError::ParseError`] with line, column, and snippet for a
/// syntax failure — a missing semicolon, an unbalanced parenthesis, a bad
/// branch length — or for a nesting depth above the supported maximum.
/// [`TreeError::LogicError`] covers the cases where the parsed nodes cannot be
/// assembled into a tree, or the parser thread cannot be spawned.
pub fn parse_newick(input: &str) -> Result<Tree, TreeError> {
    let input = input.trim_start_matches('\u{feff}');
    check_nesting_depth(input)?;
    with_parser_stack(|| parse_newick_impl(input))
}

fn parse_newick_impl(input: &str) -> Result<Tree, TreeError> {
    let mut parser = (ws(parse_subtree), ws(char(';')));

    match parser.parse(input) {
        Ok((_, (root_node, _))) => {
            let mut tree = Tree::new();
            let root_id = root_node.into_tree(&mut tree).map_err(|e| {
                TreeError::LogicError(format!(
                    "failed to build tree from parsed nodes: {}",
                    e
                ))
            })?;
            tree.set_root(root_id).map_err(|e| {
                TreeError::LogicError(format!("failed to set root node: {}", e))
            })?;
            Ok(tree)
        }
        Err(nom::Err::Error(e)) | Err(nom::Err::Failure(e)) => {
            Err(make_tree_error(input, e))
        }
        Err(nom::Err::Incomplete(_)) => Err(TreeError::ParseError {
            message: "Incomplete input".to_string(),
            line: 0,
            column: 0,
            snippet: "".to_string(),
        }),
    }
}

// Entry point - Multiple Trees
/// Parses a string containing multiple Newick trees.
/// Handles standard trees ending in ';' as well as "garbage" or comments
/// (like file headers) that are enclosed in square brackets `[...]` but are not part of a tree.
///
/// This is useful for parsing files that contain multiple trees or have metadata headers.
///
/// # Errors
///
/// Returns [`TreeError::ParseError`] for empty input, for a syntax failure (with
/// line, column, and snippet), or for a nesting depth above the supported
/// maximum, and [`TreeError::LogicError`] when the parsed nodes cannot be
/// assembled into a tree.
pub fn parse_newick_multi(input: &str) -> Result<Vec<Tree>, TreeError> {
    let input = input.trim_start_matches('\u{feff}');
    // Reject empty input up front: `many1` would otherwise fail with a generic
    // nom combinator error (`Many1`/`Alt`/`Char`) that says nothing about the
    // real problem, which is an empty file.
    if input.trim().is_empty() {
        return Err(TreeError::ParseError {
            message: "no trees found: the input is empty".to_string(),
            line: 0,
            column: 0,
            snippet: String::new(),
        });
    }
    check_nesting_depth(input)?;
    with_parser_stack(|| parse_newick_multi_impl(input))
}

fn parse_newick_multi_impl(input: &str) -> Result<Vec<Tree>, TreeError> {
    // A valid tree is a subtree followed by a semicolon
    let valid_tree = map((ws(parse_subtree), ws(char(';'))), |(root, _)| Some(root));

    // "Garbage" blocks are top-level comments [ ... ] that are ignored.
    // Some tree files (like from Nexus) might have headers in comments.
    // Reuse the same comment scanner used by `parse_subtree` so nested
    // brackets and escaped `]` are handled consistently.
    let garbage = map(parse_plain_comment, |_| None);

    // Parse many occurrences of either valid trees or garbage
    let mut parser = many1(alt((valid_tree, garbage)));

    match parser.parse(input) {
        Ok((remaining, trees_data)) => {
            // Reject trailing unparsed content.
            if !remaining.trim().is_empty() {
                let offset = input.offset(remaining);
                let (line, column) = line_column(input, offset);
                return Err(TreeError::ParseError {
                    message: "trailing unparsed input".to_string(),
                    line,
                    column,
                    snippet: remaining.chars().take(50).collect(),
                });
            }

            let mut trees = Vec::new();
            for root_node in trees_data.into_iter().flatten() {
                let mut tree = Tree::new();
                let root_id = root_node.into_tree(&mut tree).map_err(|e| {
                    TreeError::LogicError(format!(
                        "failed to build tree from parsed nodes: {}",
                        e
                    ))
                })?;
                tree.set_root(root_id).map_err(|e| {
                    TreeError::LogicError(format!("failed to set root node: {}", e))
                })?;
                trees.push(tree);
            }

            if trees.is_empty() {
                return Err(TreeError::ParseError {
                    message: "no valid Newick tree found".to_string(),
                    line: 0,
                    column: 0,
                    snippet: input.chars().take(50).collect(),
                });
            }

            Ok(trees)
        }
        Err(nom::Err::Error(e)) | Err(nom::Err::Failure(e)) => {
            Err(make_tree_error(input, e))
        }
        Err(nom::Err::Incomplete(_)) => Err(TreeError::ParseError {
            message: "Incomplete input".to_string(),
            line: 0,
            column: 0,
            snippet: "".to_string(),
        }),
    }
}

/// Compute 1-based (line, column) for an offset in a string.
fn line_column(input: &str, offset: usize) -> (usize, usize) {
    let prefix = &input[..offset];
    let line = prefix.chars().filter(|&c| c == '\n').count() + 1;
    let last_newline = prefix.rfind('\n').map(|p| p + 1).unwrap_or(0);
    let column = offset - last_newline + 1;
    (line, column)
}

// Helper to convert nom errors into friendly TreeError
fn make_tree_error(input: &str, e: DetailedError) -> TreeError {
    let Some((remaining, _)) = e.errors.first() else {
        return TreeError::ParseError {
            message: "unknown parse error".to_string(),
            line: 0,
            column: 0,
            snippet: "".to_string(),
        };
    };
    let offset = input.offset(remaining);
    let (line, column) = line_column(input, offset);

    let mut msg = String::new();
    for (_, kind) in e.errors.iter().rev() {
        match kind {
            DetailedErrorKind::Context(ctx) => {
                let _ = writeln!(msg, "while parsing {}:", ctx);
            }
            DetailedErrorKind::Nom(k) => {
                let _ = writeln!(msg, "  error: {:?}", k);
            }
        }
    }

    TreeError::ParseError {
        message: msg,
        line,
        column,
        snippet: remaining.chars().take(50).collect(),
    }
}

impl Tree {
    /// Parse a Newick string into a Tree.
    ///
    /// # Examples
    ///
    /// ```
    /// use necom::phylo::{Tree, TreeError};
    ///
    /// let tree = Tree::from_newick("(A:0.1,B:0.2)Root;")?;
    /// assert_eq!(tree.len(), 3);
    ///
    /// // A syntax failure is a typed error carrying line and column.
    /// let err = Tree::from_newick("(A,B:invalid)C;").unwrap_err();
    /// assert!(matches!(err, TreeError::ParseError { .. }));
    /// # Ok::<(), TreeError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// See [`parse_newick`]: a syntax failure is a [`TreeError::ParseError`]
    /// carrying line, column, and snippet.
    pub fn from_newick(input: &str) -> Result<Self, TreeError> {
        parse_newick(input)
    }

    /// Parse a string containing multiple Newick trees into a vector of Trees.
    ///
    /// # Errors
    ///
    /// See [`parse_newick_multi`]: empty input, a syntax failure, or a nesting
    /// depth above the supported maximum.
    pub fn from_newick_multi(input: &str) -> Result<Vec<Self>, TreeError> {
        parse_newick_multi(input)
    }
}

/// Sanitize a string for safe use as a Newick label by replacing reserved chars.
pub fn newick_safe(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '(' | ')' | '[' | ']' | ',' | ':' | ';' | ' ' | '/' | '\\' => '_',
            _ => c,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parser_simple() {
        let input = "(A,B)C;";
        let tree = Tree::from_newick(input).unwrap();
        assert_eq!(tree.len(), 3);

        let root = tree.node(tree.root().unwrap()).unwrap();
        assert_eq!(root.name.as_deref(), Some("C"));
        assert_eq!(root.children.len(), 2);
    }

    #[test]
    fn test_parser_lengths() {
        let input = "(A:0.1, B:0.2e-1)Root:100;";
        let tree = Tree::from_newick(input).unwrap();

        let root = tree.node(tree.root().unwrap()).unwrap();
        assert_eq!(root.name.as_deref(), Some("Root"));
        assert_eq!(root.length, Some(100.0));

        let child1 = tree.node(root.children[0]).unwrap();
        assert_eq!(child1.name.as_deref(), Some("A"));
        assert_eq!(child1.length, Some(0.1));

        let child2 = tree.node(root.children[1]).unwrap();
        assert_eq!(child2.name.as_deref(), Some("B"));
        assert_eq!(child2.length, Some(0.02)); // 0.2e-1
    }

    #[test]
    fn test_parser_nhx() {
        let input = "(A:0.1,B:0.2)n1[&&NHX:S=human:E=1.5];";
        let tree = Tree::from_newick(input).unwrap();

        let root = tree.node(tree.root().unwrap()).unwrap();
        assert_eq!(root.name.as_deref(), Some("n1"));

        let props = root.properties.as_ref().unwrap();
        assert_eq!(props.get("S").map(|s| s.as_str()), Some("human"));
        assert_eq!(props.get("E").map(|s| s.as_str()), Some("1.5"));
    }

    #[test]
    fn test_parser_nhx_escaped_values() {
        // `\]` and `\\` inside an NHX value must be unescaped by the parser.
        let input = r"(A:0.1,B:0.2)n1[&&NHX:comment=a\]b\\c];";
        let tree = Tree::from_newick(input).unwrap();

        let root = tree.node(tree.root().unwrap()).unwrap();
        let props = root.properties.as_ref().unwrap();
        assert_eq!(props.get("comment").map(|s| s.as_str()), Some("a]b\\c"));
    }

    #[test]
    fn test_parser_nhx_escaped_structural_chars() {
        // `:`, `=`, `;`, `,` inside an NHX value must be unescaped by the parser.
        let input = r"(A:0.1,B:0.2)n1[&&NHX:comment=a\:b\=c\;d\,e];";
        let tree = Tree::from_newick(input).unwrap();

        let root = tree.node(tree.root().unwrap()).unwrap();
        let props = root.properties.as_ref().unwrap();
        assert_eq!(props.get("comment").map(|s| s.as_str()), Some("a:b=c;d,e"));
    }

    #[test]
    fn test_parser_whitespace() {
        let input = "  (  A : 0.1 ,  B  )  ;  ";
        let tree = Tree::from_newick(input).unwrap();
        assert_eq!(tree.len(), 3);
    }

    #[test]
    fn test_parser_multiline_whitespace() {
        // User request: support extensive whitespace and newlines for readability
        let input = "
        (
            A : 0.1,
            B : 0.2
        ) Root ;
        ";
        let tree = Tree::from_newick(input).unwrap();
        assert_eq!(tree.len(), 3);

        let root = tree.node(tree.root().unwrap()).unwrap();
        assert_eq!(root.name.as_deref(), Some("Root"));

        let c0 = tree.node(root.children[0]).unwrap();
        assert_eq!(c0.name.as_deref(), Some("A"));
        assert_eq!(c0.length, Some(0.1));

        let c1 = tree.node(root.children[1]).unwrap();
        assert_eq!(c1.name.as_deref(), Some("B"));
        assert_eq!(c1.length, Some(0.2));
    }

    #[test]
    fn test_parser_complex_formatting() {
        // A more complex example with nested structure and comments across lines
        // Note: Commas must come AFTER the node info (label:length[comment]),
        // so [Comment] must be before the comma if it belongs to that node.
        let input = "
        (
            (
                'Human' : 0.1    [Comment on Human],
                'Chimp' : 0.12    [Comment on Chimp]
            )Hominidae : 0.5,
            'Gorilla' : 0.6
        )Hominoidea;
        ";
        let tree = Tree::from_newick(input).unwrap();
        // Structure:
        //        Hominoidea
        //       /          \
        //  Hominidae      Gorilla
        //    /   \
        // Human Chimp

        assert_eq!(tree.len(), 5);
        let root = tree.node(tree.root().unwrap()).unwrap();
        assert_eq!(root.name.as_deref(), Some("Hominoidea"));

        let gorilla = tree.node(root.children[1]).unwrap();
        assert_eq!(gorilla.name.as_deref(), Some("Gorilla"));

        let hominidae = tree.node(root.children[0]).unwrap();
        assert_eq!(hominidae.name.as_deref(), Some("Hominidae"));
        assert_eq!(hominidae.children.len(), 2);
    }

    #[test]
    fn test_parser_whitespace_details() {
        // Case 1: Spaces around unquoted labels
        // "( A , B )" -> names should be "A" and "B" without spaces
        let input = "( A , B )Root;";
        let tree = Tree::from_newick(input).unwrap();
        let root = tree.node(tree.root().unwrap()).unwrap();
        let c0 = tree.node(root.children[0]).unwrap();
        assert_eq!(c0.name.as_deref(), Some("A"));
        let c1 = tree.node(root.children[1]).unwrap();
        assert_eq!(c1.name.as_deref(), Some("B"));

        // Case 2: Spaces inside quoted labels (should be preserved by parser)
        let input = "(' A ', ' B ')Root;";
        let tree = Tree::from_newick(input).unwrap();
        let root = tree.node(tree.root().unwrap()).unwrap();
        let c0 = tree.node(root.children[0]).unwrap();
        let c1 = tree.node(root.children[1]).unwrap();

        assert_eq!(c0.name.as_deref(), Some(" A "));
        assert_eq!(c1.name.as_deref(), Some(" B "));

        // Case 3: Mixed spaces
        let input = "(  A:0.1  ,  B:0.2  )  Root  ;";
        let tree = Tree::from_newick(input).unwrap();
        let root = tree.node(tree.root().unwrap()).unwrap();
        let c0 = tree.node(root.children[0]).unwrap();
        let c1 = tree.node(root.children[1]).unwrap();

        assert_eq!(c0.name.as_deref(), Some("A"));
        assert_eq!(c1.name.as_deref(), Some("B"));
        assert_eq!(root.name.as_deref(), Some("Root"));
    }

    #[test]
    fn test_parser_user_scenario_emulation() {
        // Emulate the user's cleaning logic to show it's mostly redundant for unquoted,
        // but works for quoted if that's what they want.
        let input = "(' A ', B )Root;";
        let mut tree = Tree::from_newick(input).unwrap();

        // Before cleaning
        let root = tree.node(tree.root().unwrap()).unwrap();
        let c0 = tree.node(root.children[0]).unwrap(); // ' A '
        let c1 = tree.node(root.children[1]).unwrap(); // B

        assert_eq!(c0.name.as_deref(), Some(" A "));
        assert_eq!(c1.name.as_deref(), Some("B"));

        // User's cleaning logic
        let root_id = tree.root().unwrap();
        let traversal = tree.preorder(root_id);

        for id in traversal {
            let node = tree.node_mut(id).unwrap();
            if let Some(ref name) = node.name.clone() {
                let trimmed = name.trim().to_string();
                if trimmed.is_empty() {
                    node.name = None;
                } else {
                    node.set_name(trimmed);
                }
            }
        }

        // After cleaning
        let root = tree.node(tree.root().unwrap()).unwrap();
        let c0 = tree.node(root.children[0]).unwrap();
        let c1 = tree.node(root.children[1]).unwrap();

        assert_eq!(c0.name.as_deref(), Some("A")); // Trimmed!
        assert_eq!(c1.name.as_deref(), Some("B")); // Unchanged
    }

    #[test]
    fn test_parser_double_quoted() {
        let input = "(\"Homo sapiens\":0.1, \"Mus musculus\":0.2);";
        let tree = Tree::from_newick(input).unwrap();
        let root = tree.node(tree.root().unwrap()).unwrap();

        let c1 = tree.node(root.children[0]).unwrap();
        assert_eq!(c1.name.as_deref(), Some("Homo sapiens"));

        let c2 = tree.node(root.children[1]).unwrap();
        assert_eq!(c2.name.as_deref(), Some("Mus musculus"));
    }

    #[test]
    fn test_parser_double_quoted_escape() {
        // "" inside a double-quoted label represents a literal "
        let input = "(\"O\"\"Brien\":0.1, \"Smith\"\"s\"):0.2;";
        let tree = Tree::from_newick(input).unwrap();
        let root = tree.node(tree.root().unwrap()).unwrap();

        let c1 = tree.node(root.children[0]).unwrap();
        assert_eq!(c1.name.as_deref(), Some("O\"Brien"));

        let c2 = tree.node(root.children[1]).unwrap();
        assert_eq!(c2.name.as_deref(), Some("Smith\"s"));

        // Round-trip: serialize back and re-parse
        let out = tree.to_newick();
        let tree2 = Tree::from_newick(&out).unwrap();
        let root2 = tree2.node(tree2.root().unwrap()).unwrap();
        let c1 = tree2.node(root2.children[0]).unwrap();
        assert_eq!(c1.name.as_deref(), Some("O\"Brien"));
        let c2 = tree2.node(root2.children[1]).unwrap();
        assert_eq!(c2.name.as_deref(), Some("Smith\"s"));
    }

    #[test]
    fn test_parser_quoted() {
        let input = "('Homo sapiens':0.1, 'Mus musculus':0.2);";
        let tree = Tree::from_newick(input).unwrap();
        let root = tree.node(tree.root().unwrap()).unwrap();

        let c1 = tree.node(root.children[0]).unwrap();
        assert_eq!(c1.name.as_deref(), Some("Homo sapiens"));

        let c2 = tree.node(root.children[1]).unwrap();
        assert_eq!(c2.name.as_deref(), Some("Mus musculus"));
    }

    #[test]
    fn test_parser_single_quoted_escape() {
        // '' inside a single-quoted label represents a literal '
        let input = "('O''Brien':0.1, 'Smith''s'):0.2;";
        let tree = Tree::from_newick(input).unwrap();
        let root = tree.node(tree.root().unwrap()).unwrap();

        let c1 = tree.node(root.children[0]).unwrap();
        assert_eq!(c1.name.as_deref(), Some("O'Brien"));

        let c2 = tree.node(root.children[1]).unwrap();
        assert_eq!(c2.name.as_deref(), Some("Smith's"));

        // Round-trip: serialize back and re-parse
        let out = tree.to_newick();
        let tree2 = Tree::from_newick(&out).unwrap();
        let root2 = tree2.node(tree2.root().unwrap()).unwrap();
        let c1 = tree2.node(root2.children[0]).unwrap();
        assert_eq!(c1.name.as_deref(), Some("O'Brien"));
        let c2 = tree2.node(root2.children[1]).unwrap();
        assert_eq!(c2.name.as_deref(), Some("Smith's"));
    }

    #[test]
    fn test_parser_negative_length() {
        let input = "(A,B:-0.5)C;";
        let tree = Tree::from_newick(input).unwrap();
        let root = tree.node(tree.root().unwrap()).unwrap();
        let b = tree.node(root.children[1]).unwrap();
        assert_eq!(b.name.as_deref(), Some("B"));
        assert_eq!(
            b.length, None,
            "negative branch length should be normalized to None"
        );
    }

    #[test]
    fn test_parser_zero_length_normalized() {
        // Zero branch lengths are normalized to None, matching Node::with_length.
        let tree = Tree::from_newick("(A:0.0,B:0)R;").unwrap();
        let root = tree.node(tree.root().unwrap()).unwrap();
        for &child_id in &root.children {
            let child = tree.node(child_id).unwrap();
            assert_eq!(child.length, None, "{:?} should be None", child.name);
        }

        // Round-trip: zero lengths are omitted from output.
        assert_eq!(tree.to_newick(), "(A,B)R;");
    }

    #[test]
    fn test_parser_non_finite_lengths() {
        // NaN and infinities are normalized to None.
        let tree = Tree::from_newick("(A:NaN,B:inf,C:-inf)R;").unwrap();
        let root = tree.node(tree.root().unwrap()).unwrap();
        for &child_id in &root.children {
            let child = tree.node(child_id).unwrap();
            assert_eq!(child.length, None, "{:?} should be None", child.name);
        }
    }

    #[test]
    fn test_parser_length_formats() {
        // Leading dot (no integer part)
        let tree = Tree::from_newick("(A:.5,B:.25)C;").unwrap();
        let root = tree.node(tree.root().unwrap()).unwrap();
        let a = tree.node(root.children[0]).unwrap();
        let b = tree.node(root.children[1]).unwrap();
        assert!((a.length.unwrap() - 0.5).abs() < 1e-9);
        assert!((b.length.unwrap() - 0.25).abs() < 1e-9);

        // Explicit positive sign and scientific notation
        let tree = Tree::from_newick("(A:+.5e1,B:+1.2e-3)C;").unwrap();
        let root = tree.node(tree.root().unwrap()).unwrap();
        let a = tree.node(root.children[0]).unwrap();
        let b = tree.node(root.children[1]).unwrap();
        assert!((a.length.unwrap() - 5.0).abs() < 1e-9);
        assert!((b.length.unwrap() - 0.0012).abs() < 1e-9);
    }

    #[test]
    fn test_parser_nested_comment() {
        // Nested brackets are supported.
        let input = "(A[outer [inner] end],B)R;";
        let tree = Tree::from_newick(input).unwrap();
        assert_eq!(tree.len(), 3);
    }

    #[test]
    fn test_parser_escaped_bracket() {
        // An escaped `]` does not terminate the comment.
        let input = "(A[comment with \\] bracket],B)R;";
        let tree = Tree::from_newick(input).unwrap();
        assert_eq!(tree.len(), 3);
    }

    #[test]
    fn test_parser_unescaped_bracket_still_error() {
        // An unescaped `]` inside a comment without nesting/escaping is invalid.
        let input = "(A[comment with ] bracket])R;";
        assert!(Tree::from_newick(input).is_err());
    }

    #[test]
    fn test_parser_error() {
        // Case 1: Missing semicolon
        let input = "(A,B)C";
        let res = Tree::from_newick(input);
        match res {
            Err(TreeError::ParseError { line, column, .. }) => {
                assert_eq!(line, 1);
                // (A,B)C -> length 6. Expects ; at col 7.
                assert_eq!(column, 7);
            }
            _ => panic!("Expected ParseError, got {:?}", res),
        }

        // Case 2: Invalid length
        let input2 = "(A,B:invalid)C;";
        let res2 = Tree::from_newick(input2);
        match res2 {
            Err(TreeError::ParseError { line, message, .. }) => {
                assert_eq!(line, 1);
                assert!(message.contains("length"));
            }
            _ => panic!("Expected ParseError, got {:?}", res2),
        }
    }

    #[test]
    fn test_parse_newick_multi_skips_nested_comments() {
        // Top-level comments may be nested or contain escaped brackets.
        let input = "[header [nested] end] (A,B)R; [tail \\] ok] (C,D)S;";
        let trees = Tree::from_newick_multi(input).unwrap();
        assert_eq!(trees.len(), 2);

        let first = &trees[0];
        let root = first.node(first.root().unwrap()).unwrap();
        assert_eq!(root.name.as_deref(), Some("R"));

        let second = &trees[1];
        let root = second.node(second.root().unwrap()).unwrap();
        assert_eq!(root.name.as_deref(), Some("S"));
    }

    #[test]
    fn test_parse_newick_multi_rejects_garbage_only() {
        let input = "[header]\n";
        let res = Tree::from_newick_multi(input);
        assert!(
            matches!(res, Err(TreeError::ParseError { ref message, .. }) if message == "no valid Newick tree found"),
            "expected no valid tree error, got {:?}",
            res
        );
    }

    #[test]
    fn test_parse_newick_multi_rejects_empty_input() {
        for input in ["", "   \n\t ", "\u{feff}"] {
            let res = Tree::from_newick_multi(input);
            assert!(
                matches!(res, Err(TreeError::ParseError { ref message, .. }) if message == "no trees found: the input is empty"),
                "expected empty-input error for {:?}, got {:?}",
                input,
                res
            );
            let displayed = res.unwrap_err().to_string();
            assert_eq!(displayed, "no trees found: the input is empty");
        }
    }

    #[test]
    fn test_parse_newick_multi_rejects_trailing_garbage() {
        let input = "[header]\nnot_a_tree";
        let res = Tree::from_newick_multi(input);
        assert!(
            matches!(res, Err(TreeError::ParseError { ref message, .. }) if message == "trailing unparsed input"),
            "expected trailing input error, got {:?}",
            res
        );
    }

    #[test]
    fn test_deep_tree_round_trip() {
        // Deep cladograms must parse and serialize without overflowing the
        // caller's stack.
        let deep_tree = "(".repeat(2000) + "A" + &")".repeat(2000) + ";";
        let trees = Tree::from_newick_multi(&deep_tree).unwrap();
        assert_eq!(trees.len(), 1);
        let serialized = trees[0].to_newick();
        assert!(serialized.contains("A"));
        assert_eq!(
            Tree::from_newick(&serialized).unwrap().to_newick(),
            serialized
        );
    }

    #[test]
    fn test_excessive_nesting_is_rejected() {
        let deep_tree = "(".repeat(MAX_NEWICK_DEPTH + 1)
            + "A"
            + &")".repeat(MAX_NEWICK_DEPTH + 1)
            + ";";
        let res = Tree::from_newick(&deep_tree);
        match res {
            Err(TreeError::ParseError { message, line, .. }) => {
                assert!(message.contains("nesting depth"), "{}", message);
                assert_eq!(line, 1);
            }
            _ => panic!("expected nesting-depth parse error"),
        }
    }

    #[test]
    fn test_nesting_check_ignores_quotes_and_comments() {
        let depth = MAX_NEWICK_DEPTH - 2;
        let input = format!(
            "{}('{}',B)R[{}]{};",
            "(".repeat(depth),
            "(".repeat(10),
            "(".repeat(10),
            ")".repeat(depth)
        );
        assert!(Tree::from_newick(&input).is_ok());
    }

    #[test]
    fn test_utf8_bom_is_stripped() {
        let tree = Tree::from_newick("\u{feff}(A,B);").unwrap();
        assert_eq!(tree.leaf_names().len(), 2);
    }

    #[test]
    fn test_reserved_characters_round_trip() {
        // All Newick reserved characters in quoted labels must round-trip.
        let reserved = ["A(B)", "A,B", "A:B", "A;B", "A[B", "A]B"];
        for label in &reserved {
            let quoted = format!("('{}');", label.replace('\'', "''"));
            let trees = Tree::from_newick_multi(&quoted).unwrap();
            assert_eq!(trees.len(), 1, "failed to parse: {}", quoted);
            let root = trees[0].root().unwrap();
            let child = trees[0]
                .node(trees[0].node(root).unwrap().children[0])
                .unwrap();
            assert_eq!(child.name.as_deref(), Some(*label));
        }
    }

    #[test]
    fn test_very_long_label_round_trip() {
        // A 10,000-character label should parse and serialize without panic.
        let label = "x".repeat(10_000);
        let quoted = format!("('{}');", label.replace('\'', "''"));
        let trees = Tree::from_newick_multi(&quoted).unwrap();
        assert_eq!(trees.len(), 1);
        let root = trees[0].root().unwrap();
        let child = trees[0]
            .node(trees[0].node(root).unwrap().children[0])
            .unwrap();
        assert_eq!(child.name.as_deref(), Some(label.as_str()));

        // Round-trip through Newick serialization.
        let serialized = trees[0].to_newick();
        let trees2 = Tree::from_newick_multi(&serialized).unwrap();
        let root2 = trees2[0].root().unwrap();
        let child2 = trees2[0]
            .node(trees2[0].node(root2).unwrap().children[0])
            .unwrap();
        assert_eq!(child2.name.as_deref(), Some(label.as_str()));
    }

    #[test]
    fn test_whitespace_only_input_rejected() {
        // All-whitespace input must return a parse error, not panic.
        let inputs = ["", "   ", "\n\t "];
        for input in &inputs {
            let res = Tree::from_newick_multi(input);
            assert!(
                matches!(res, Err(TreeError::ParseError { .. })),
                "expected ParseError for whitespace-only input {:?}, got {:?}",
                input,
                res
            );
        }
    }
}

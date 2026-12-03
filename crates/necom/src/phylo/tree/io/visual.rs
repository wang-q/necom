//! Shared visual annotation parser for tree output formats.
//!
//! Node visual properties are stored as NHX-style key/value pairs on the node.
//! This module extracts them into a structured form so that SVG, Forest, and
//! other renderers can apply them consistently.

use crate::phylo::node::Node;
use std::collections::BTreeMap;

/// Visual annotations attached to a node.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct VisualProps<'a> {
    /// Text color for the node name and labels.
    pub color: Option<&'a str>,
    /// Explicit label (rendered beside the node).
    pub label: Option<&'a str>,
    /// Draw a dot at the node. `Some(None)` means the property is present
    /// without a value and the default color should be used; `Some(Some(c))`
    /// means the property has color `c`.
    pub dot: Option<Option<&'a str>>,
    /// Draw a vertical bar. Same option encoding as `dot`.
    pub bar: Option<Option<&'a str>>,
    /// Draw a background rectangle around the subtree. Same option encoding.
    pub rec: Option<Option<&'a str>>,
    /// Draw a triangle to the right of the node. Same option encoding.
    pub tri: Option<Option<&'a str>>,
    /// Joined comment text for leaf nodes.
    pub comment: Option<String>,
}

/// Convert raw text for display by replacing underscores with spaces.
pub fn format_display_text(s: &str) -> String {
    s.replace('_', " ")
}

/// Parse an optional-value property from `props`.
///
/// Returns `None` when the key is absent, `Some(None)` when the key is present
/// with an empty value, and `Some(Some(v))` when a non-empty value is present.
fn parse_optional_prop<'a>(
    props: &'a BTreeMap<String, String>,
    key: &str,
) -> Option<Option<&'a str>> {
    props
        .get(key)
        .map(|v| if v.is_empty() { None } else { Some(v.as_str()) })
}

/// Parse visual properties from a node's NHX properties.
pub fn parse_visual_props(node: &Node) -> VisualProps<'_> {
    let props = match node.properties.as_ref() {
        Some(p) => p,
        None => {
            return VisualProps::default();
        }
    };

    let mut comment = String::new();
    for key in ["comment", "T", "S", "rank", "member"] {
        if let Some(v) = props.get(key) {
            if !comment.is_empty() {
                comment.push(' ');
            }
            comment.push_str(&format_display_text(v));
        }
    }

    VisualProps {
        color: props.get("color").map(|s| s.as_str()),
        label: props.get("label").map(|s| s.as_str()),
        dot: parse_optional_prop(props, "dot"),
        bar: parse_optional_prop(props, "bar"),
        rec: parse_optional_prop(props, "rec"),
        tri: parse_optional_prop(props, "tri"),
        comment: if comment.is_empty() {
            None
        } else {
            Some(comment)
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phylo::node::NodeId;

    #[test]
    fn parse_visual_props_empty() {
        let node = Node::new(NodeId::new(0));
        let props = parse_visual_props(&node);
        assert!(props.color.is_none());
        assert!(props.label.is_none());
        assert!(props.dot.is_none());
        assert!(props.bar.is_none());
        assert!(props.rec.is_none());
        assert!(props.tri.is_none());
        assert!(props.comment.is_none());
    }

    #[test]
    fn parse_visual_props_color_and_label() {
        let mut node = Node::new(NodeId::new(0));
        node.add_property("color", "red");
        node.add_property("label", "Important");
        let props = parse_visual_props(&node);
        assert_eq!(props.color, Some("red"));
        assert_eq!(props.label, Some("Important"));
    }

    #[test]
    fn parse_visual_props_optional_values() {
        let mut node = Node::new(NodeId::new(0));
        node.add_property("dot", "");
        node.add_property("bar", "purple");
        node.add_property("rec", "Thistle");
        node.add_property("tri", "");
        let props = parse_visual_props(&node);
        assert_eq!(props.dot, Some(None));
        assert_eq!(props.bar, Some(Some("purple")));
        assert_eq!(props.rec, Some(Some("Thistle")));
        assert_eq!(props.tri, Some(None));
    }

    #[test]
    fn parse_visual_props_comment_joined() {
        let mut node = Node::new(NodeId::new(0));
        node.add_property("comment", "note");
        node.add_property("T", "9606");
        node.add_property("S", "Homo_sapiens");
        let props = parse_visual_props(&node);
        assert_eq!(props.comment.as_deref(), Some("note 9606 Homo sapiens"));
    }

    #[test]
    fn format_display_text_replaces_underscore() {
        assert_eq!(format_display_text("Homo_sapiens"), "Homo sapiens");
        assert_eq!(format_display_text("plain"), "plain");
    }
}

//! SVG format writer.

use super::super::Tree;
use super::util::compute_scale_bar;
use super::visual::{format_display_text, parse_visual_props};
use crate::phylo::node::NodeId;
use std::collections::HashMap;
use std::fmt::Write as _;

const DEFAULT_BLACK: &str = "rgb(26,25,25)";
const DEFAULT_GREY: &str = "rgb(129,130,132)";
const DEFAULT_REC: &str = "Thistle";

/// Map TeX template color names to SVG-compatible RGB values.
///
/// SVG/CSS does not recognize the custom names defined in the LaTeX template,
/// so they must be converted before use as fill/stroke attributes.
fn map_color(name: &str) -> &str {
    match name {
        "black" => "rgb(26,25,25)",
        "grey" => "rgb(129,130,132)",
        "red" => "rgb(188,36,46)",
        "brown" => "rgb(121,37,0)",
        "green" => "rgb(32,128,108)",
        "purple" => "rgb(160,90,150)",
        "blue" => "rgb(0,103,149)",
        "LemonChiffon" => "rgb(251,248,204)",
        "ChampagnePink" => "rgb(253,228,207)",
        "TeaRose" => "rgb(255,207,210)",
        "PinkLavender" => "rgb(241,192,232)",
        "Mauve" => "rgb(207,186,240)",
        "JordyBlue" => "rgb(163,196,243)",
        "NonPhotoBlue" => "rgb(144,219,244)",
        "ElectricBlue" => "rgb(142,236,245)",
        "Aquamarine" => "rgb(152,245,225)",
        "Celadon" => "rgb(185,251,192)",
        _ => name,
    }
}

/// Canvas and spacing parameters for [`to_svg`].
///
/// The three fields used to be consecutive bare `f64` arguments, so callers
/// could swap `height` and `vskip` without the compiler noticing. Naming them
/// makes the call site self-describing.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct SvgOptions {
    /// Vertical scale. `0.0` selects tier-based cladogram mode; a positive
    /// value scales branches to that height.
    pub height: f64,
    /// Vertical spacing between adjacent leaves, in pixels.
    pub vskip: f64,
    /// Canvas width, in pixels.
    pub width: f64,
}

impl Default for SvgOptions {
    fn default() -> Self {
        Self {
            height: 0.0,
            vskip: 30.0,
            width: 750.0,
        }
    }
}

impl SvgOptions {
    /// Creates options for the given `height`, with default spacing and width.
    pub fn new(height: f64) -> Self {
        Self {
            height,
            ..Self::default()
        }
    }
}

/// Serialize tree to SVG format.
pub fn to_svg(tree: &Tree, opts: SvgOptions) -> String {
    let root = match tree.get_root() {
        Some(r) => r,
        None => return String::new(),
    };

    let positions =
        compute_svg_positions(tree, root, opts.height, opts.vskip, opts.width);

    // Calculate bounding box
    let mut max_x = 0.0_f64;
    let mut max_y = 0.0_f64;
    for (x, y) in positions.values() {
        max_x = max_x.max(*x);
        max_y = max_y.max(*y);
    }

    // Estimate the longest leaf label width (rough: ~9px per char at 16px sans-serif)
    let nodes = tree.preorder(root);
    let max_label_width = nodes
        .iter()
        .filter_map(|&id| {
            tree.get_node(id)
                .filter(|n| n.is_leaf())
                .and_then(|n| n.name.as_ref())
                .map(|name| name.len() as f64 * 9.0 + 10.0)
        })
        .fold(0.0_f64, f64::max);

    // Add margins for labels
    let margin_left = 20.0;
    let margin_right = max_label_width.max(80.0); // at least 80px for short labels
    let margin_top = 10.0;
    let margin_bottom = 35.0; // space for scale bar

    let svg_width = max_x + margin_left + margin_right;
    let svg_height = max_y + margin_top + margin_bottom;

    let mut s = String::new();

    // SVG header
    let _ = writeln!(
        s,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <svg xmlns=\"http://www.w3.org/2000/svg\" \
         width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\">",
        svg_width, svg_height, svg_width, svg_height
    );

    // Embedded styles matching template.tex.
    // Leaf names and node labels share the same font size (Forest renders
    // labels in the body font). The scale bar uses a smaller size matching
    // LaTeX \scriptsize (~0.6x of body text).
    s.push_str(
        "<style>\n\
         \tline { stroke: rgb(129,130,132); stroke-width: 1pt; stroke-linecap: round; }\n\
         \ttext { font-family: \"Fira Sans Light\", \"Fira Sans\", \"Noto Sans\", sans-serif; font-size: 16px; font-weight: 300; fill: rgb(26,25,25); }\n\
         \t.label { font-size: 16px; }\n\
         \t.scale-text { font-size: 10px; }\n\
         \t.comment-text { font-size: 14px; fill: rgb(129,130,132); }\n\
         </style>\n",
    );

    // White background so the image looks correct on non-white surfaces
    let _ = writeln!(
        s,
        "\t<rect x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" fill=\"rgb(255,255,255)\"/>",
        svg_width, svg_height
    );

    let ox = margin_left;
    let oy = margin_top;

    let postorder = tree.postorder(root);
    let subtree_bboxes = compute_subtree_bboxes(tree, &positions, &postorder);

    // Layer 0: Background rectangles (rec) behind everything
    for &id in &nodes {
        let node = match tree.get_node(id) {
            Some(n) => n,
            None => continue,
        };
        let Some(&(nx, ny)) = positions.get(&id) else {
            continue;
        };
        let props = parse_visual_props(node);

        if let Some(rec_color) = props.rec {
            let color = map_color(rec_color.unwrap_or(DEFAULT_REC));
            if let Some(&(min_x, min_y, max_x, max_y)) = subtree_bboxes.get(&id) {
                // Match Forest's `inner sep=-2pt`: shrink the rectangle by
                // ~2pt on each side so it sits just inside the subtree.
                let padding = -2.7;
                let x = min_x - padding;
                let y = min_y - padding;
                let w = max_x - min_x + 2.0 * padding;
                let h = max_y - min_y + 2.0 * padding;
                let _ = writeln!(
                    s,
                    "\t<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\"/>",
                    ox + x,
                    oy + y,
                    w,
                    h,
                    xml_attr_value(color),
                );
            }
        }

        // Triangles (tri) are drawn on top of rec but behind edges/dots.
        // Size matches Forest's template: base at least 1.212em to the left
        // of the node, total height 1.4em.
        if let Some(tri_color) = props.tri {
            let color = map_color(tri_color.unwrap_or("white"));
            let w = 19.4;
            let h = 11.2;
            let _ = writeln!(
                s,
                "\t<polygon points=\"{},{} {},{} {},{}\" fill=\"{}\" stroke=\"{}\"/>",
                ox + nx - w,
                oy + ny,
                ox + nx,
                oy + ny - h,
                ox + nx,
                oy + ny + h,
                xml_attr_value(color),
                xml_attr_value(DEFAULT_GREY),
            );
        }
    }

    // Layer 1: Draw all edges first (so labels render on top)
    for &id in &nodes {
        let node = match tree.get_node(id) {
            Some(n) => n,
            None => continue,
        };
        let Some(&(nx, ny)) = positions.get(&id) else {
            continue;
        };

        // Horizontal branch line (from parent to this node)
        if let Some(parent_id) = node.parent {
            if let Some(&(px, _)) = positions.get(&parent_id) {
                let _ = writeln!(
                    s,
                    "\t<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"/>",
                    ox + px,
                    oy + ny,
                    ox + nx,
                    oy + ny
                );
            }
        }

        // Vertical connector line between children
        if node.children.len() >= 2 {
            let first_child = node.children[0];
            let Some(&last_child) = node.children.last() else {
                continue;
            };
            if let (Some(&(_, first_y)), Some(&(_, last_y))) =
                (positions.get(&first_child), positions.get(&last_child))
            {
                let _ = writeln!(
                    s,
                    "\t<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"/>",
                    ox + nx,
                    oy + first_y,
                    ox + nx,
                    oy + last_y
                );
            }
        }
    }

    // Layer 2: Draw bars (on top of edges)
    for &id in &nodes {
        let node = match tree.get_node(id) {
            Some(n) => n,
            None => continue,
        };
        let props = parse_visual_props(node);
        let Some(bar_color) = props.bar else {
            continue;
        };
        let Some(parent_id) = node.parent else {
            continue;
        };
        let Some(&(nx, ny)) = positions.get(&id) else {
            continue;
        };
        let Some(&(px, _)) = positions.get(&parent_id) else {
            continue;
        };

        let color = map_color(bar_color.unwrap_or(DEFAULT_BLACK));
        let mid_x = (px + nx) / 2.0;
        // Bar height matches Forest's 1em vertical span.
        let half_h = 8.0;
        let _ = writeln!(
            s,
            "\t<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{}\" stroke-width=\"2pt\" stroke-linecap=\"round\"/>",
            ox + mid_x,
            oy + ny - half_h,
            ox + mid_x,
            oy + ny + half_h,
            xml_attr_value(color),
        );
    }

    // Layer 3: Draw dots and shapes
    for &id in &nodes {
        let node = match tree.get_node(id) {
            Some(n) => n,
            None => continue,
        };
        let Some(&(nx, ny)) = positions.get(&id) else {
            continue;
        };
        let props = parse_visual_props(node);

        let draw_dot = props.dot.is_some() || (!node.is_leaf() && node.name.is_some());
        if draw_dot {
            let color = map_color(props.dot.and_then(|c| c).unwrap_or(DEFAULT_BLACK));
            let _ = writeln!(
                s,
                "\t<circle class=\"dot\" cx=\"{}\" cy=\"{}\" r=\"2.5\" fill=\"{}\"/>",
                ox + nx,
                oy + ny,
                xml_attr_value(color),
            );
        }
    }

    // Layer 4: Draw all text labels and comments
    for &id in &nodes {
        let node = match tree.get_node(id) {
            Some(n) => n,
            None => continue,
        };
        let Some(&(nx, ny)) = positions.get(&id) else {
            continue;
        };
        let props = parse_visual_props(node);
        let fill_attr = props
            .color
            .map(|c| format!(" fill=\"{}\"", xml_attr_value(map_color(c))))
            .unwrap_or_default();

        if node.is_leaf() {
            // Leaf label: right of node
            if let Some(name) = node.name.as_deref().filter(|n| !n.is_empty()) {
                let _ = write!(
                    s,
                    "\t<text x=\"{}\" y=\"{}\" text-anchor=\"start\" dominant-baseline=\"middle\"{}>",
                    ox + nx + 8.0,
                    oy + ny,
                    fill_attr,
                );
                let _ = write_label_content(&mut s, name);
                let _ = writeln!(s, "</text>");
            }

            // Leaf comment: below the label
            if let Some(comment) = props.comment {
                let _ = write!(
                    s,
                    "\t<text x=\"{}\" y=\"{}\" text-anchor=\"start\" dominant-baseline=\"middle\" class=\"comment-text\">",
                    ox + nx + 8.0,
                    oy + ny + 16.0,
                );
                let _ = write_xml_escaped(&mut s, &comment);
                let _ = writeln!(s, "</text>");
            }
        }

        // Internal node name and explicit labels are rendered below-left of
        // the node to match Forest's `label position=below left` with the
        // default `label distance=.1em`.  In Forest the label's north-east
        // corner sits just below-left of the node anchor, so in SVG we align
        // the text's top-right corner to the same spot using
        // `text-anchor="end"` and `dominant-baseline="hanging"`.
        if let Some(label) = if !node.is_leaf() {
            node.name.as_deref().filter(|n| !n.is_empty())
        } else {
            props.label
        } {
            let _ = write!(
                s,
                "\t<text x=\"{}\" y=\"{}\" text-anchor=\"end\" dominant-baseline=\"hanging\" class=\"label\"{}>",
                ox + nx - 2.0,
                oy + ny + 2.0,
                fill_attr,
            );
            let _ = write_label_content(&mut s, label);
            let _ = writeln!(s, "</text>");
        }
    }

    // Scale bar (phylogram mode only). It is aligned with the right edge of
    // the image (with a small margin), matching the placement in the LaTeX
    // Forest template where the bar is drawn just inside the bounding box.
    if opts.height > 0.0 {
        let (scale, _) = compute_scale_bar(opts.height);
        let scale_px = scale * (max_x / opts.height);

        let right_margin = 20.0;
        let bar_x_end = svg_width - right_margin;
        let bar_x = (bar_x_end - scale_px).max(ox);
        let bar_y = svg_height - 20.0;

        let _ = writeln!(
            s,
            "\t<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"/>",
            bar_x,
            bar_y,
            bar_x + scale_px,
            bar_y
        );
        let _ = writeln!(
            s,
            "\t<text x=\"{}\" y=\"{}\" text-anchor=\"middle\" class=\"scale-text\">{}</text>",
            bar_x + scale_px / 2.0,
            bar_y + 14.0,
            crate::phylo::cmp::format_float(scale)
        );
    }

    s.push_str("</svg>\n");
    s
}

/// Compute (x, y) positions for all nodes in the tree.
fn compute_svg_positions(
    tree: &Tree,
    root: NodeId,
    height: f64,
    vskip: f64,
    width: f64,
) -> HashMap<NodeId, (f64, f64)> {
    let mut positions = HashMap::new();

    // Get non-deleted leaves in order
    let nodes = tree.preorder(root);

    // Precompute depths in O(n) to avoid O(n^2) repeated node_depth calls
    let depths = super::util::compute_depths(tree);

    let leaves: Vec<NodeId> = nodes
        .iter()
        .filter(|&&id| tree.get_node(id).map(|n| n.is_leaf()).unwrap_or(false))
        .copied()
        .collect();

    let leaf_count = leaves.len();
    if leaf_count == 0 {
        return positions;
    }

    let y_step = vskip;

    // Assign y positions to leaves
    for (i, &leaf_id) in leaves.iter().enumerate() {
        let y = y_step * (i + 1) as f64;
        positions.insert(leaf_id, (0.0, y)); // x will be set later
    }

    // Compute cumulative branch length from root for phylogram mode
    let cum_length = if height > 0.0 {
        let mut cl = HashMap::new();
        cl.insert(root, 0.0);
        for &id in &nodes {
            let node = match tree.get_node(id) {
                Some(n) => n,
                None => continue,
            };
            let parent_len = *cl.get(&id).unwrap_or(&0.0);
            for &child_id in &node.children {
                if let Some(child) = tree.get_node(child_id) {
                    let edge = child.finite_length();
                    cl.insert(child_id, parent_len + edge);
                }
            }
        }
        cl
    } else {
        HashMap::new()
    };

    // Compute max depth for cladogram alignment
    let max_depth = if height == 0.0 {
        leaves
            .iter()
            .filter_map(|&id| depths.get(&id).copied().filter(|&d| d > 0))
            .max()
            .unwrap_or(1)
    } else {
        0
    };

    // Scale factor: map tree width to the requested SVG width
    let hskip = if height > 0.0 {
        width / height // pixels per unit of branch length
    } else {
        width / (max_depth as f64 + 1.0) // pixels per depth level
    };

    // Post-order traversal to compute y (center over children) and x
    let postorder = tree.postorder(root);
    for &id in &postorder {
        let node = match tree.get_node(id) {
            Some(n) => n,
            None => continue,
        };

        if node.is_leaf() {
            // x position for leaves
            let x = if height > 0.0 {
                let cl = cum_length.get(&id).copied().unwrap_or(0.0);
                cl * hskip
            } else {
                // Cladogram: all leaves aligned at max_depth * hskip
                max_depth as f64 * hskip
            };
            if let Some(pos) = positions.get_mut(&id) {
                pos.0 = x;
            }
        } else {
            // Internal node: y = center of children, x from depth or branch length
            let children = &node.children;
            if children.is_empty() {
                continue;
            }

            let child_ys: Vec<f64> = children
                .iter()
                .filter_map(|&c| positions.get(&c).map(|p| p.1))
                .collect();
            if child_ys.is_empty() {
                continue;
            }
            let y = child_ys.iter().sum::<f64>() / child_ys.len() as f64;

            let x = if height > 0.0 {
                let cl = cum_length.get(&id).copied().unwrap_or(0.0);
                cl * hskip
            } else {
                // Cladogram: x is proportional to the node's depth from the root.
                let depth = *depths.get(&id).unwrap_or(&0);
                depth as f64 * hskip
            };

            positions.insert(id, (x, y));
        }
    }

    positions
}

/// Compute the bounding box of each node's subtree in layout coordinates.
fn compute_subtree_bboxes(
    tree: &Tree,
    positions: &HashMap<NodeId, (f64, f64)>,
    postorder: &[NodeId],
) -> HashMap<NodeId, (f64, f64, f64, f64)> {
    let mut bboxes = HashMap::new();
    for &id in postorder {
        let Some(node) = tree.get_node(id) else {
            continue;
        };
        let Some(&(x, y)) = positions.get(&id) else {
            continue;
        };
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (x, y, x, y);
        for &child_id in &node.children {
            if let Some(&(cmin_x, cmin_y, cmax_x, cmax_y)) = bboxes.get(&child_id) {
                min_x = min_x.min(cmin_x);
                min_y = min_y.min(cmin_y);
                max_x = max_x.max(cmax_x);
                max_y = max_y.max(cmax_y);
            }
        }
        bboxes.insert(id, (min_x, min_y, max_x, max_y));
    }
    bboxes
}

/// Return `s` with XML special characters escaped, suitable for an attribute value.
fn xml_attr_value(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let _ = write_xml_escaped(&mut out, s);
    out
}

/// Push a single XML-escaped character into `s`.
fn push_xml_escaped(s: &mut String, c: char) {
    match c {
        '&' => s.push_str("&amp;"),
        '<' => s.push_str("&lt;"),
        '>' => s.push_str("&gt;"),
        '"' => s.push_str("&quot;"),
        '\'' => s.push_str("&apos;"),
        c => s.push(c),
    }
}

/// Escape special XML characters into `s`.
pub(crate) fn write_xml_escaped(s: &mut String, text: &str) -> std::fmt::Result {
    for c in text.chars() {
        push_xml_escaped(s, c);
    }
    Ok(())
}

/// Write a label into `s` with underscores replaced by spaces and XML-escaped.
fn write_label_content(s: &mut String, label: &str) -> std::fmt::Result {
    write_xml_escaped(s, &format_display_text(label))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phylo::tree::Tree;

    #[test]
    fn cladogram_internal_node_x_greater_than_parent() {
        // Tree: ((A,B),(C,D));  root has two internal children, each with two leaves.
        let tree = Tree::from_newick("((A,B),(C,D));").unwrap();
        let root = tree.get_root().unwrap();
        let positions = compute_svg_positions(&tree, root, 0.0, 20.0, 800.0);

        let root_pos = positions.get(&root).unwrap();
        assert_eq!(root_pos.0, 0.0, "root x should be 0");

        let root_node = tree.get_node(root).unwrap();
        for &child_id in &root_node.children {
            let child_pos = positions.get(&child_id).unwrap();
            assert!(
                child_pos.0 > root_pos.0,
                "internal node x should be greater than root x"
            );

            let child_node = tree.get_node(child_id).unwrap();
            for &leaf_id in &child_node.children {
                let leaf_pos = positions.get(&leaf_id).unwrap();
                assert!(
                    leaf_pos.0 > child_pos.0,
                    "leaf x should be greater than its parent internal node x"
                );
            }
        }
    }

    #[test]
    fn test_xml_escape() {
        let mut out = String::new();
        write_xml_escaped(&mut out, "A & B").unwrap();
        assert_eq!(out, "A &amp; B");

        out.clear();
        write_xml_escaped(&mut out, "A < B").unwrap();
        assert_eq!(out, "A &lt; B");

        out.clear();
        write_xml_escaped(&mut out, "A > B").unwrap();
        assert_eq!(out, "A &gt; B");

        out.clear();
        write_xml_escaped(&mut out, "A\"B").unwrap();
        assert_eq!(out, "A&quot;B");

        out.clear();
        write_xml_escaped(&mut out, "A'B").unwrap();
        assert_eq!(out, "A&apos;B");

        out.clear();
        write_xml_escaped(&mut out, "plain").unwrap();
        assert_eq!(out, "plain");
    }

    #[test]
    fn test_to_svg_escapes_special_chars() {
        let tree = Tree::from_newick("('A<B&C\"D');").unwrap();
        let svg = to_svg(
            &tree,
            SvgOptions {
                height: 0.0,
                vskip: 20.0,
                width: 800.0,
            },
        );
        assert!(svg.contains("A&lt;B&amp;C&quot;D"));
        assert!(!svg.contains("A<B"));
    }

    #[test]
    fn svg_has_white_background() {
        let tree = Tree::from_newick("(A,B);").unwrap();
        let svg = to_svg(
            &tree,
            SvgOptions {
                height: 0.0,
                vskip: 20.0,
                width: 800.0,
            },
        );
        assert!(
            svg.contains(r#"<rect x="0" y="0""#),
            "expected white background rect, got: {}",
            svg
        );
        assert!(
            svg.contains(r#"fill="rgb(255,255,255)""#),
            "expected white fill, got: {}",
            svg
        );
    }

    #[test]
    fn svg_renders_colored_leaf() {
        let mut tree = Tree::new();
        let root = tree.add_node();
        let leaf = tree.add_node();
        let _ = tree.set_root(root);
        tree.add_child(root, leaf).unwrap();

        if let Some(node) = tree.get_node_mut(leaf) {
            node.name = Some("Leaf_A".to_string());
            node.add_property("color", "red");
        }

        let svg = to_svg(
            &tree,
            SvgOptions {
                height: 0.0,
                vskip: 20.0,
                width: 800.0,
            },
        );
        // Named colors are mapped to their LaTeX template RGB equivalents.
        assert!(
            svg.contains(r#"fill="rgb(188,36,46)""#),
            "expected mapped red color, got: {}",
            svg
        );
        assert!(svg.contains("Leaf A"));
    }

    #[test]
    fn svg_renders_dot_property() {
        let mut tree = Tree::new();
        let root = tree.add_node();
        let leaf = tree.add_node();
        let _ = tree.set_root(root);
        tree.add_child(root, leaf).unwrap();

        if let Some(node) = tree.get_node_mut(leaf) {
            node.add_property("dot", "blue");
        }

        let svg = to_svg(
            &tree,
            SvgOptions {
                height: 0.0,
                vskip: 20.0,
                width: 800.0,
            },
        );
        assert!(
            svg.contains(r#"fill="rgb(0,103,149)""#),
            "expected mapped blue color, got: {}",
            svg
        );
        assert!(svg.contains("<circle"));
    }

    #[test]
    fn svg_renders_bar_property() {
        let mut tree = Tree::new();
        let root = tree.add_node();
        let child = tree.add_node();
        let leaf = tree.add_node();
        let _ = tree.set_root(root);
        tree.add_child(root, child).unwrap();
        tree.add_child(child, leaf).unwrap();

        if let Some(node) = tree.get_node_mut(child) {
            node.add_property("bar", "purple");
        }

        let svg = to_svg(
            &tree,
            SvgOptions {
                height: 0.0,
                vskip: 20.0,
                width: 800.0,
            },
        );
        assert!(
            svg.contains(r#"stroke="rgb(160,90,150)""#),
            "expected mapped purple color, got: {}",
            svg
        );
        assert!(svg.contains("stroke-width=\"2pt\""));
    }

    #[test]
    fn svg_renders_rec_property() {
        let mut tree = Tree::new();
        let root = tree.add_node();
        let child = tree.add_node();
        let leaf1 = tree.add_node();
        let leaf2 = tree.add_node();
        let _ = tree.set_root(root);
        tree.add_child(root, child).unwrap();
        tree.add_child(child, leaf1).unwrap();
        tree.add_child(child, leaf2).unwrap();

        if let Some(node) = tree.get_node_mut(child) {
            node.add_property("rec", "LemonChiffon");
        }

        let svg = to_svg(
            &tree,
            SvgOptions {
                height: 0.0,
                vskip: 20.0,
                width: 800.0,
            },
        );
        assert!(svg.contains("<rect"), "expected rect for rec, got: {}", svg);
        assert!(
            svg.contains(r#"fill="rgb(251,248,204)""#),
            "expected mapped LemonChiffon color, got: {}",
            svg
        );
    }

    #[test]
    fn svg_renders_tri_property() {
        let mut tree = Tree::new();
        let root = tree.add_node();
        let leaf = tree.add_node();
        let _ = tree.set_root(root);
        tree.add_child(root, leaf).unwrap();

        if let Some(node) = tree.get_node_mut(leaf) {
            node.name = Some("A".to_string());
            node.add_property("tri", "green");
        }

        let svg = to_svg(
            &tree,
            SvgOptions {
                height: 0.0,
                vskip: 20.0,
                width: 800.0,
            },
        );
        assert!(
            svg.contains("<polygon"),
            "expected polygon for tri, got: {}",
            svg
        );
        assert!(
            svg.contains(r#"fill="rgb(32,128,108)""#),
            "expected mapped green color, got: {}",
            svg
        );
    }

    #[test]
    fn svg_renders_leaf_comment() {
        let mut tree = Tree::new();
        let root = tree.add_node();
        let leaf = tree.add_node();
        let _ = tree.set_root(root);
        tree.add_child(root, leaf).unwrap();

        if let Some(node) = tree.get_node_mut(leaf) {
            node.name = Some("A".to_string());
            node.add_property("comment", "hello_world");
            node.add_property("T", "9606");
        }

        let svg = to_svg(
            &tree,
            SvgOptions {
                height: 0.0,
                vskip: 20.0,
                width: 800.0,
            },
        );
        assert!(
            svg.contains("class=\"comment-text\""),
            "expected comment text element, got: {}",
            svg
        );
        assert!(
            svg.contains("hello world 9606"),
            "expected joined comment text, got: {}",
            svg
        );
    }

    #[test]
    fn svg_escapes_color_value_in_attribute() {
        let mut tree = Tree::new();
        let root = tree.add_node();
        let leaf = tree.add_node();
        let _ = tree.set_root(root);
        tree.add_child(root, leaf).unwrap();

        if let Some(node) = tree.get_node_mut(leaf) {
            node.name = Some("A".to_string());
            node.add_property("color", "#FF0000");
        }

        let svg = to_svg(
            &tree,
            SvgOptions {
                height: 0.0,
                vskip: 20.0,
                width: 800.0,
            },
        );
        assert!(
            svg.contains(r##"fill="#FF0000""##),
            "expected escaped color value, got: {}",
            svg
        );
    }

    #[test]
    fn svg_internal_node_name_draws_dot() {
        let mut tree = Tree::new();
        let root = tree.add_node();
        let leaf = tree.add_node();
        let _ = tree.set_root(root);
        tree.add_child(root, leaf).unwrap();

        if let Some(node) = tree.get_node_mut(root) {
            node.name = Some("Root".to_string());
        }

        let svg = to_svg(
            &tree,
            SvgOptions {
                height: 0.0,
                vskip: 20.0,
                width: 800.0,
            },
        );
        assert!(
            svg.contains("<circle"),
            "expected dot for internal named node, got: {}",
            svg
        );
    }
}

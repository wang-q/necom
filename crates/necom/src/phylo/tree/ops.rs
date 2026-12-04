use super::Tree;
use crate::error::{Error, Result};
use crate::phylo::node::NodeId;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::BufRead;

/// Read a `name<TAB>replacement...` table, one row per annotation.
///
/// This is the companion reader for [`replace_annotations`]: the returned map
/// is exactly its `mapping` parameter. Lines with fewer than two columns are
/// skipped with a warning. A repeated key keeps its first occurrence and warns;
/// later rows cannot silently override it.
///
/// # Errors
///
/// Returns an error if `reader` fails (including invalid UTF-8).
pub fn read_replacement_table<R: BufRead>(
    reader: R,
) -> Result<BTreeMap<String, Vec<String>>> {
    let mut map: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for line in reader.lines() {
        let line = line?;
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 2 {
            log::warn!("skipping malformed line in replace file: {}", line);
            continue;
        }

        let name = parts[0].to_string();
        let replacements: Vec<String> =
            parts.iter().skip(1).map(|s| s.to_string()).collect();
        match map.entry(name) {
            std::collections::btree_map::Entry::Occupied(entry) => {
                log::warn!(
                    "duplicate replacement key '{}' in replace file, keeping first occurrence",
                    entry.key()
                );
            }
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(replacements);
            }
        }
    }

    Ok(map)
}

/// Check if `ancestor` is on the parent chain of `descendant`.
fn is_ancestor_of(tree: &Tree, ancestor: NodeId, descendant: NodeId) -> bool {
    let mut current = descendant;
    while let Some(node) = tree.node(current) {
        if let Some(parent_id) = node.parent {
            if parent_id == ancestor {
                return true;
            }
            current = parent_id;
        } else {
            break;
        }
    }
    false
}

/// Validate basic tree invariants after destructive operations.
///
/// Checks that:
/// * the root exists and is not deleted,
/// * every non-deleted node is reachable from the root,
/// * every non-root node has exactly one parent and appears in that parent's
///   children list,
/// * the root has no parent.
fn validate_tree_integrity(tree: &Tree) -> Result<()> {
    let root = tree.root().ok_or(Error::NoRoot)?;
    if tree.node(root).is_none() {
        return Err(Error::NodeNotFound { id: root });
    }

    // Reachability from root.
    let mut reachable = HashSet::new();
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        if !reachable.insert(id) {
            continue;
        }
        let Some(node) = tree.node(id) else {
            return Err(Error::NodeNotFound { id });
        };
        for &child in &node.children {
            if tree.node(child).is_none() {
                return Err(Error::NodeNotFound { id: child });
            }
            stack.push(child);
        }
    }

    for (raw_id, node) in tree.nodes.iter().enumerate() {
        let id = NodeId::new(raw_id);
        if node.deleted {
            continue;
        }
        if !reachable.contains(&id) {
            return Err(Error::TreeInvariant(format!(
                "node {id} is not reachable from root"
            )));
        }
        if id == root {
            if node.parent.is_some() {
                return Err(Error::TreeInvariant(format!(
                    "root node {id} has a parent"
                )));
            }
            continue;
        }
        let parent = node.parent.ok_or_else(|| {
            Error::TreeInvariant(format!("non-root node {id} has no parent"))
        })?;
        let parent_node = tree
            .node(parent)
            .ok_or(Error::NodeNotFound { id: parent })?;
        if !parent_node.children.contains(&id) {
            return Err(Error::TreeInvariant(format!(
                "node {id} is not listed as a child of parent {parent}"
            )));
        }
    }

    Ok(())
}

/// Add a child to a parent node.
/// Updates both parent's `children` list and child's `parent` field.
///
/// # Errors
///
/// Returns an error if either node id does not resolve, if `parent_id` equals
/// `child_id`, if the child already has a parent, or if the move would create
/// a cycle.
pub fn add_child(tree: &mut Tree, parent_id: NodeId, child_id: NodeId) -> Result<()> {
    if parent_id == child_id {
        return Err(Error::InvalidParameter(
            "a node cannot be its own child".to_string(),
        ));
    }
    if tree.node(parent_id).is_none() {
        return Err(Error::NodeNotFound { id: parent_id });
    }
    if tree.node(child_id).is_none() {
        return Err(Error::NodeNotFound { id: child_id });
    }

    // Check if child already has a parent
    let child_parent = {
        let child = tree
            .node(child_id)
            .ok_or(Error::NodeNotFound { id: child_id })?;
        child.parent
    };
    if let Some(old_parent) = child_parent {
        return Err(Error::TreeInvariant(format!(
            "node {child_id} already has parent {old_parent}"
        )));
    }
    if is_ancestor_of(tree, child_id, parent_id) {
        return Err(Error::TreeInvariant(format!(
            "adding node {child_id} as a child of {parent_id} would create a cycle"
        )));
    }

    if let Some(child) = tree.node_mut(child_id) {
        child.parent = Some(parent_id);
    }
    if let Some(parent) = tree.node_mut(parent_id) {
        parent.children.push(child_id);
    }

    Ok(())
}

/// Remove a node from its parent's children list, mark it as deleted, and
/// clear its parent/children pointers. Updates the tree root if necessary.
fn detach_and_delete(tree: &mut Tree, id: NodeId) {
    if tree.node(id).is_none() {
        return;
    }
    let parent_id = tree.node(id).and_then(|n| n.parent);
    if let Some(parent_id) = parent_id {
        if let Some(parent) = tree.node_mut(parent_id) {
            parent.children.retain(|&child| child != id);
        }
    }

    if let Some(node) = tree.node_mut(id) {
        node.children.clear();
        node.parent = None;
    }
    tree.mark_deleted(id);

    if tree.root == Some(id) {
        tree.root = None;
    }
}

/// Soft-delete a node and every node below it.
///
/// The counterpart of [`Tree::remove_node`], which is the usual entry point.
/// Deleted nodes keep their arena slots; [`Tree::compact`] reclaims them.
pub fn remove_node(tree: &mut Tree, id: NodeId) {
    if tree.node(id).is_none() {
        return;
    }

    // Collect all descendants using an explicit stack. `std::mem::take`
    // moves the children vector out in place, avoiding a clone of every
    // child list during recursive deletion.
    let mut to_remove = vec![id];
    let mut stack = vec![id];
    while let Some(cur) = stack.pop() {
        // Guard against malformed trees where a child ID is out of bounds or deleted.
        if tree.node(cur).is_none() {
            continue;
        }
        let children = if let Some(node) = tree.node_mut(cur) {
            std::mem::take(&mut node.children)
        } else {
            continue;
        };
        for child_id in children {
            stack.push(child_id);
            to_remove.push(child_id);
        }
    }
    for cur in to_remove {
        detach_and_delete(tree, cur);
    }
}

/// Delete `id` itself and leave its children in the arena, parentless.
///
/// Crate-internal on purpose: [`Tree::remove_node_keeping_children`] is the
/// only caller, and "delete a node but keep its children reachable from
/// nowhere" is not an operation the public API offers.
pub(crate) fn remove_keeping_children(tree: &mut Tree, id: NodeId) {
    let children = if let Some(node) = tree.node_mut(id) {
        std::mem::take(&mut node.children)
    } else {
        return;
    };
    for child_id in children {
        if let Some(child) = tree.node_mut(child_id) {
            child.parent = None;
        }
    }
    detach_and_delete(tree, id);
}

/// Collapse a node, removing it and connecting its children to its parent.
/// Edge lengths are summed (parent->node + node->child). Non-finite,
/// negative, and zero lengths are normalized to 0.0 before summing, and sums
/// that are not positive are stored as `None`.
///
/// # Errors
///
/// Returns an error if the node id does not resolve, or if it is the root
/// (which has no parent to connect the children to).
pub fn collapse_node(tree: &mut Tree, id: NodeId) -> Result<()> {
    if tree.node(id).is_none() {
        return Err(Error::NodeNotFound { id });
    }
    if tree.root == Some(id) {
        return Err(Error::TreeInvariant(
            "the root has no parent to collapse into".to_string(),
        ));
    }

    // 1. Get info. `finite_length()` normalizes non-finite/negative/zero
    // lengths to 0.0, matching the global branch-length semantics. We use the
    // normalized value for both "has length" and "length value" decisions so
    // that a `Some(0.0)` parent edge is treated the same as an absent length.
    let (parent_id, parent_len) = {
        let node = tree.node(id).ok_or(Error::NodeNotFound { id })?;
        let parent_id = node.parent.ok_or_else(|| {
            Error::TreeInvariant(format!("node {id} has no parent edge"))
        })?;
        (parent_id, node.finite_length())
    };
    let children_info: Vec<(NodeId, f64)> = tree
        .node(id)
        .map(|node| {
            node.children
                .iter()
                .filter_map(|&c| tree.node(c).map(|child| (c, child.finite_length())))
                .collect()
        })
        .unwrap_or_default();

    // 2. Re-parent children
    let mut new_children_ids = Vec::new();
    for (child_id, child_len) in children_info {
        let new_edge = match (parent_len > 0.0, child_len > 0.0) {
            (true, true) => {
                let sum = parent_len + child_len;
                if sum > 0.0 {
                    Some(sum)
                } else {
                    None
                }
            }
            (true, false) => Some(parent_len),
            (false, true) => Some(child_len),
            (false, false) => None,
        };

        // Update child
        if let Some(child) = tree.node_mut(child_id) {
            child.parent = Some(parent_id);
            child.length = new_edge;
        }
        new_children_ids.push(child_id);
    }

    // 3. Update parent's children list
    if let Some(parent) = tree.node_mut(parent_id) {
        let pos = parent
            .children
            .iter()
            .position(|&x| x == id)
            .ok_or_else(|| {
                Error::TreeInvariant(format!(
                    "node {id} is not recorded as a child of parent {parent_id}"
                ))
            })?;
        parent.children.splice(pos..pos + 1, new_children_ids);
    }

    // 4. Detach and mark deleted
    detach_and_delete(tree, id);

    Ok(())
}

/// Compact the tree by removing soft-deleted nodes and remapping IDs.
/// This invalidates all existing NodeIds held outside!
pub fn compact(tree: &mut Tree) {
    let mut old_to_new: std::collections::HashMap<usize, usize> =
        std::collections::HashMap::new();
    let mut new_nodes = Vec::with_capacity(tree.nodes.len());
    let mut new_idx = 0;

    // 1. Build mapping and new node list (without edges first)
    for old_node in &tree.nodes {
        if !old_node.deleted {
            old_to_new.insert(old_node.id.index(), new_idx);
            // Create a shallow copy with updated ID but empty edges (will fill later)
            let mut new_node = old_node.clone();
            new_node.id = NodeId::new(new_idx);
            new_node.parent = None; // Reset relations
            new_node.children.clear();
            new_nodes.push(new_node);
            new_idx += 1;
        }
    }

    // 2. Reconstruct edges using the mapping
    for (old_idx, node) in tree.nodes.iter().enumerate() {
        if node.deleted {
            continue;
        }

        let Some(&new_self_idx) = old_to_new.get(&old_idx) else {
            continue;
        };

        // Remap parent
        if let Some(old_parent) = node.parent {
            if let Some(&new_parent) = old_to_new.get(&old_parent.index()) {
                new_nodes[new_self_idx].parent = Some(NodeId::new(new_parent));
            }
        }

        // Remap children
        for &old_child in &node.children {
            if let Some(&new_child) = old_to_new.get(&old_child.index()) {
                new_nodes[new_self_idx]
                    .children
                    .push(NodeId::new(new_child));
            }
        }
    }

    // 3. Update root
    if let Some(old_root) = tree.root {
        tree.root = old_to_new.get(&old_root.index()).copied().map(NodeId::new);
    }

    // 4. Swap. Every slot here is live, so the cached count is the new length.
    tree.nodes = new_nodes;
    tree.live_count = tree.nodes.len();
}

/// Insert a node in the middle of the desired node and its parent.
/// Returns the new parent node ID.
///
/// # Errors
///
/// Returns an error if the node id does not resolve, or if the node is the
/// root and therefore has no parent edge to split.
pub fn insert_parent(tree: &mut Tree, id: NodeId) -> Result<NodeId> {
    let node = tree.node(id).ok_or(Error::NodeNotFound { id })?;
    let parent = node.parent.ok_or_else(|| {
        Error::TreeInvariant(format!("node {id} has no parent edge to split"))
    })?;
    let half_len = node.finite_length() / 2.0;

    let new_node = tree.add_node();

    // Link parent -> new_node
    add_child(tree, parent, new_node)?;
    if let Some(n) = tree.node_mut(new_node) {
        n.set_length(half_len);
    }

    // Unlink parent -> id
    if let Some(p_node) = tree.node_mut(parent) {
        p_node.children.retain(|&c| c != id);
    }
    // Update id parent
    if let Some(node) = tree.node_mut(id) {
        node.parent = None;
    }

    // Link new_node -> id
    add_child(tree, new_node, id)?;
    if let Some(node) = tree.node_mut(id) {
        node.set_length(half_len);
    }

    Ok(new_node)
}

/// Insert a new parent node above two sibling nodes.
/// Returns the new parent node ID.
///
/// # Errors
///
/// Returns an error if the nodes do not share the same parent, or if either
/// node is not found. Restricting this to siblings prevents creating cycles
/// when one node is an ancestor of the other.
pub fn insert_parent_pair(tree: &mut Tree, id1: NodeId, id2: NodeId) -> Result<NodeId> {
    if id1 == id2 {
        return Err(Error::InvalidParameter(format!(
            "a common parent needs two distinct nodes, got {id1} twice"
        )));
    }

    let node1 = tree.node(id1).ok_or(Error::NodeNotFound { id: id1 })?;
    let node2 = tree.node(id2).ok_or(Error::NodeNotFound { id: id2 })?;

    let parent1 = node1
        .parent
        .ok_or_else(|| Error::TreeInvariant(format!("node {id1} has no parent edge")))?;
    let parent2 = node2
        .parent
        .ok_or_else(|| Error::TreeInvariant(format!("node {id2} has no parent edge")))?;

    if parent1 != parent2 {
        return Err(Error::TreeInvariant(format!(
            "nodes {id1} and {id2} are not siblings (parents {parent1} and {parent2} differ)"
        )));
    }

    let old = parent1;
    let edge1 = node1.finite_length();
    let edge2 = node2.finite_length();

    // New node with parent (old) has no edge length
    let new = tree.add_node();
    add_child(tree, old, new)?;

    // Move children to new node
    // 1. Unlink from their current parent
    if let Some(p_node) = tree.node_mut(old) {
        p_node.children.retain(|&c| c != id1 && c != id2);
    }

    if let Some(node) = tree.node_mut(id1) {
        node.parent = None;
    }
    if let Some(node) = tree.node_mut(id2) {
        node.parent = None;
    }

    // 2. Link to new
    add_child(tree, new, id1)?;
    if let Some(node) = tree.node_mut(id1) {
        node.set_length(edge1);
    }

    add_child(tree, new, id2)?;
    if let Some(node) = tree.node_mut(id2) {
        node.set_length(edge2);
    }

    Ok(new)
}

/// Remove nodes that have a parent and exactly one child (degree 2 nodes).
/// This is often used after rerooting to clean up the tree.
///
/// # Errors
///
/// Returns an error if a collapse fails, which cannot happen for a node found
/// by the degree-2 scan (it always has a parent and is not the root).
pub fn remove_degree_two_nodes(tree: &mut Tree) -> Result<()> {
    // Collect all degree-2 nodes in one pass.
    // Collapsing a degree-2 node replaces it with its child in the parent's
    // children list, so the parent's degree is unchanged and no new degree-2
    // nodes are created.
    let to_remove: Vec<NodeId> =
        tree.find_nodes(|n| n.parent.is_some() && n.children.len() == 1);

    for id in to_remove {
        // Skip nodes that may have been altered by a previous collapse
        let need_remove = tree
            .node(id)
            .map(|n| n.parent.is_some() && n.children.len() == 1)
            .unwrap_or(false);
        if need_remove {
            collapse_node(tree, id)?;
        }
    }

    Ok(())
}

/// Deroot the tree by converting a bifurcating root into a multifurcating root.
///
/// Internal children of a bifurcating root are removed and their children are
/// promoted to be direct children of the root; leaf children remain attached
/// to the root. Edge lengths from the root to each removed internal child are
/// added to that child's descendants, matching the behavior of
/// `collapse_node`. Non-finite, negative, and zero lengths are normalized to
/// 0.0 before summing, and non-positive sums are stored as `None`.
///
/// If the root is not bifurcating (already multifurcating or degenerate),
/// the tree is left unchanged and the call succeeds.
///
/// # Errors
///
/// Returns an error if the tree is empty or the root node id stops resolving.
pub fn deroot(tree: &mut Tree) -> Result<()> {
    let root = tree.root.ok_or(Error::NoRoot)?;
    let children = tree
        .node(root)
        .ok_or(Error::NodeNotFound { id: root })?
        .children
        .clone();

    if children.len() != 2 {
        // If the root already has != 2 children, there is no bifurcating root to
        // expand. A multifurcating root is already derooted; a degenerate root
        // with 0 or 1 child has nothing meaningful to promote.
        return Ok(());
    }

    let mut new_children = Vec::new();
    let mut to_delete = Vec::new();

    for &child_id in &children {
        let is_leaf = tree
            .node(child_id)
            .map(|child| child.is_leaf())
            .unwrap_or(false);

        if is_leaf {
            // Leaf children remain direct children of the root.
            new_children.push(child_id);
        } else {
            to_delete.push(child_id);
            let (parent_len, grandchildren) = {
                let child = tree
                    .node(child_id)
                    .ok_or(Error::NodeNotFound { id: child_id })?;
                (child.finite_length(), child.children.clone())
            };
            for &grandchild_id in &grandchildren {
                if let Some(grandchild) = tree.node_mut(grandchild_id) {
                    grandchild.parent = Some(root);
                    // `finite_length()` normalizes non-finite/negative/zero
                    // lengths to 0.0; non-positive sums become `None`.
                    let new_len = parent_len + grandchild.finite_length();
                    grandchild.length = if new_len > 0.0 { Some(new_len) } else { None };
                }
                new_children.push(grandchild_id);
            }
        }
    }

    if let Some(root_node) = tree.node_mut(root) {
        root_node.children = new_children;
    }

    for id in to_delete {
        detach_and_delete(tree, id);
    }

    Ok(())
}

/// Reroot the tree at the specified node.
///
/// This reverses the direction of edges along the path from the old root to the
/// new root.
///
/// `process_support_values` keeps node labels attached to the right edge: pass
/// `true` to move internal-node names (support values) along the path as the
/// edges flip, and `false` to leave every name where it is. Kept as a `bool`
/// because it is a single switch whose meaning fits in the parameter name.
///
/// # Errors
///
/// Returns an error if the new root id does not resolve, if the tree has no
/// root, or if reversing an edge fails.
pub fn reroot_at(
    tree: &mut Tree,
    new_root_id: NodeId,
    process_support_values: bool,
) -> Result<()> {
    if tree.node(new_root_id).is_none() {
        return Err(Error::NodeNotFound { id: new_root_id });
    }

    let old_root_id = tree.root.ok_or(Error::NoRoot)?;
    if old_root_id == new_root_id {
        return Ok(());
    }

    // 1. Get path from old root to new root
    let path = tree.path_from_root(new_root_id)?;

    // 1.5 Process Support Values (Labels)
    // Shift internal node labels along the path to align with edge reversals.
    // Internal node names are treated as support values for the edge immediately
    // above them (the edge connecting the node to its parent). When rerooting,
    // edges along the path are reversed, so each support label must follow the
    // edge it annotates. Leaves keep their taxon names and are never modified.
    if process_support_values {
        let new_root_is_leaf = tree
            .node(new_root_id)
            .map(|n| n.children.is_empty())
            .unwrap_or(false);

        // Capture original names
        let mut names = Vec::with_capacity(path.len());
        for &id in &path {
            let node = tree.node(id).ok_or(Error::NodeNotFound { id })?;
            names.push(node.name.clone());
        }

        // Each internal node's name annotates the edge to its parent. After
        // reversing the edges on the path, the label must move to the node
        // that now sits on that edge. The old root absorbs the label from the
        // node directly below it; leaves keep their taxon names.
        for i in 0..path.len() {
            let node_id = path[i];
            // Only modify internal nodes (leaves keep Taxon names)
            // Note: All nodes on path except possibly the last one are ancestors, thus internal.
            let is_leaf = (i == path.len() - 1) && new_root_is_leaf;

            if !is_leaf {
                let new_name = if i < path.len() - 1 {
                    // Take from next node, UNLESS next node is a leaf (Taxon)
                    let next_is_leaf = (i + 1 == path.len() - 1) && new_root_is_leaf;
                    if next_is_leaf {
                        None
                    } else {
                        names[i + 1].clone()
                    }
                } else {
                    // New root (internal): takes label from old root
                    names[0].clone()
                };

                if let Some(node) = tree.node_mut(node_id) {
                    node.name = new_name;
                }
            }
        }
    }

    // 2. Collect edge lengths along the path
    // path[i]'s length represents edge (path[i-1] -> path[i])
    let mut lengths = Vec::with_capacity(path.len());
    for &id in &path {
        let node = tree.node(id).ok_or(Error::NodeNotFound { id })?;
        lengths.push(node.length);
    }

    // 3. Reverse edges
    for i in (1..path.len()).rev() {
        let child_id = path[i];
        let parent_id = path[i - 1];
        let length = lengths[i];

        // Defensive check: detect malformed input that would introduce a cycle.
        if tree
            .node(child_id)
            .map(|n| n.children.contains(&parent_id))
            .unwrap_or(false)
        {
            return Err(Error::TreeInvariant(format!(
                "rerooting would create a cycle between nodes {parent_id} and {child_id}"
            )));
        }

        // a. Remove child from parent's children
        if let Some(parent) = tree.node_mut(parent_id) {
            parent.children.retain(|&x| x != child_id);
        }

        // b. Add parent to child's children
        if let Some(child) = tree.node_mut(child_id) {
            child.children.push(parent_id);
        }

        // c. Update parent's parent pointer and length
        if let Some(parent) = tree.node_mut(parent_id) {
            parent.parent = Some(child_id);
            parent.set_length(length.unwrap_or(0.0));
        }
    }

    // 4. Finalize new root
    if let Some(new_root) = tree.node_mut(new_root_id) {
        new_root.parent = None;
        new_root.length = None;
    }

    tree.root = Some(new_root_id);

    // Defensive: ensure the rerooted tree is still a valid rooted tree.
    validate_tree_integrity(tree)
}

/// Prune nodes that match a predicate.
/// Warning: This removes the matching nodes AND their descendants.
///
/// Ids are collected from a live snapshot, but an earlier removal in the same
/// batch can delete a descendant of a later match; such ids are skipped.
pub fn prune_where<F>(tree: &mut Tree, predicate: F)
where
    F: Fn(&crate::phylo::node::Node) -> bool,
{
    // We need to collect IDs first to avoid borrowing issues
    let to_remove: Vec<NodeId> = tree
        .nodes
        .iter()
        .filter(|n| !n.deleted && predicate(n))
        .map(|n| n.id)
        .collect();

    for id in to_remove {
        if tree.node(id).is_some() {
            remove_node(tree, id);
        }
    }
}

/// Condense the subtree rooted at `sub_root_id` into a single node with the given name.
/// The new node inherits the edge length of the subtree root and gets `member` and `tri=white` properties.
///
/// # Errors
///
/// Returns an error if the subtree root id does not resolve, or if setting the
/// condensed node as root fails.
pub fn condense_subtree(
    tree: &mut Tree,
    sub_root_id: NodeId,
    name: &str,
    member_count: usize,
) -> Result<()> {
    let sub_root = tree
        .node(sub_root_id)
        .ok_or(Error::NodeNotFound { id: sub_root_id })?;
    let parent_id_opt = sub_root.parent;
    let edge_len = sub_root.length;

    if let Some(parent_id) = parent_id_opt {
        // Subtree root has a parent: replace subtree with a single child node.
        let new_node_id = tree.add_node();
        if let Some(node) = tree.node_mut(new_node_id) {
            node.set_name(name);
            node.set_length(edge_len.unwrap_or(0.0));
            node.add_property("member", member_count.to_string());
            node.add_property("tri", "white");
        }

        // Remember where the condensed clade sat in the parent's child list.
        // `add_child` appends, which would move the replacement to the end of
        // the parent and silently reorder every downstream leaf-order consumer
        // (`to_svg`, `to_dot`, `to_tex`, `sort`).
        let slot = tree
            .node(parent_id)
            .and_then(|parent| parent.children.iter().position(|&c| c == sub_root_id));

        remove_node(tree, sub_root_id);
        tree.add_child(parent_id, new_node_id)?;

        if let Some(index) = slot {
            if let Some(parent) = tree.node_mut(parent_id) {
                if let Some(pos) = parent.children.iter().position(|&c| c == new_node_id)
                {
                    let child = parent.children.remove(pos);
                    // `remove_node` already dropped the old entry, so `index`
                    // is exactly the position the clade used to occupy.
                    let index = index.min(parent.children.len());
                    parent.children.insert(index, child);
                }
            }
        }
    } else {
        // Subtree root is the tree root: replace entire tree with a single root node.
        remove_node(tree, sub_root_id);

        let new_root = tree.add_node();
        tree.set_root(new_root)?;
        if let Some(node) = tree.node_mut(new_root) {
            node.set_name(name);
            node.add_property("member", member_count.to_string());
            node.add_property("tri", "white");
        }
    }

    Ok(())
}

/// Remove node properties matching a regex.
///
/// For every node in `tree`, each property entry is serialized as `key=value`
/// (or just `key` when the value is empty) and tested against `pattern`
/// (case-insensitive, ASCII-only). Matching entries are removed in place.
///
/// # Errors
///
/// Returns an error if `pattern` is not a valid regular expression.
pub fn remove_properties_matching(tree: &mut Tree, pattern: &str) -> Result<()> {
    let re = regex::RegexBuilder::new(pattern)
        .case_insensitive(true)
        .unicode(false)
        .build()
        .map_err(|err| {
            Error::InvalidParameter(format!("bad property pattern: {err}"))
        })?;

    for i in 0..tree.nodes.len() {
        if let Some(node) = tree.node_mut(NodeId::new(i)) {
            if let Some(props) = &mut node.properties {
                let mut to_remove = Vec::new();
                for (k, v) in props.iter() {
                    let entry = if v.is_empty() {
                        k.to_string()
                    } else {
                        format!("{}={}", k, v)
                    };
                    if re.is_match(&entry) {
                        to_remove.push(k.clone());
                    }
                }
                for k in to_remove {
                    props.remove(&k);
                }
            }
        }
    }

    Ok(())
}

/// Mode for replacing node annotations in `replace_annotations`.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum AnnotationMode {
    /// Replace the node name.
    Label,
    /// Add an NCBI TaxID property (`:T=`).
    TaxId,
    /// Add a species name property (`:S=`).
    Species,
    /// Append property/comment as-is.
    AsIs,
}

/// Append a single property entry parsed as `key=value` or a bare key.
fn append_property_item(node: &mut crate::phylo::node::Node, item: &str) {
    if let Some((key, value)) = item.split_once('=') {
        node.add_property(key, value);
    } else {
        node.add_property(item, "");
    }
}

/// Append remaining non-empty replacement values as property entries.
fn append_remaining_properties<'a>(
    node: &mut crate::phylo::node::Node,
    values: impl Iterator<Item = &'a String>,
) {
    for item in values.filter(|s| !s.is_empty()) {
        append_property_item(node, item);
    }
}

/// Replace node names or append NHX-style annotations from a mapping.
///
/// `skip_internal` skips nodes that are not leaves, and `skip_leaf` skips
/// leaves; `true` in either position means "do not touch these nodes". Passing
/// both leaves the tree unchanged. Kept as two `bool`s because they are
/// independent filters, not a mode.
///
/// # Errors
///
/// Never: a mapping key that names no node is skipped, and a key matching
/// several nodes updates only the first match with a warning.
pub fn replace_annotations(
    tree: &mut Tree,
    mode: AnnotationMode,
    mapping: &BTreeMap<String, Vec<String>>,
    skip_internal: bool,
    skip_leaf: bool,
) -> Result<()> {
    // One index for the whole table: `node_by_name` is a full scan, so looking
    // up every key would cost O(nodes x keys) string comparisons.
    let index = super::stat::name_id(tree);
    let duplicates = super::stat::duplicate_names(tree);
    for (original, replacements) in mapping {
        let Some(&id) = index.get(original) else {
            continue;
        };
        if duplicates.contains(original) {
            log::warn!(
                "duplicate node name '{}' matched multiple nodes; replacing only the first match",
                original
            );
        }
        let is_leaf = tree.node(id).map(|n| n.is_leaf()).unwrap_or(true);
        if skip_internal && !is_leaf {
            continue;
        }
        if skip_leaf && is_leaf {
            continue;
        }
        let Some(node) = tree.node_mut(id) else {
            continue;
        };

        let mut values = replacements.iter();
        match mode {
            AnnotationMode::Label => {
                if let Some(first) = values.next() {
                    if first.is_empty() {
                        node.name = None;
                    } else {
                        node.set_name(first);
                    }
                }
                append_remaining_properties(node, values);
            }
            AnnotationMode::TaxId => {
                if let Some(first) = values.next().filter(|s| !s.is_empty()) {
                    node.add_property("T", first);
                }
                append_remaining_properties(node, values);
            }
            AnnotationMode::Species => {
                if let Some(first) = values.next().filter(|s| !s.is_empty()) {
                    node.add_property("S", first);
                }
                append_remaining_properties(node, values);
            }
            AnnotationMode::AsIs => {
                append_remaining_properties(node, values);
            }
        }
    }
    Ok(())
}

/// Which attributes [`strip_topology`] keeps.
///
/// Every field is a `keep_*` flag and the default is all-`false`, i.e. "strip
/// everything". Uniform polarity matters: the previous mix of `keep_*` and
/// `remove_*` parameters read the same at the call site but meant the opposite,
/// so `strip_topology(true, false, true, false)` was impossible to review.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct StripTopology {
    /// Keep branch lengths.
    pub keep_length: bool,
    /// Keep node comments / properties.
    pub keep_comment: bool,
    /// Keep names on internal nodes.
    pub keep_internal_labels: bool,
    /// Keep names on leaves.
    pub keep_leaf_labels: bool,
}

/// Strip branch lengths, comments, and/or labels according to `opts`.
pub fn strip_topology(tree: &mut Tree, opts: StripTopology) {
    let ids: Vec<NodeId> = tree
        .nodes
        .iter()
        .filter(|n| !n.deleted)
        .map(|n| n.id)
        .collect();
    for id in ids {
        if let Some(node) = tree.node_mut(id) {
            if !opts.keep_length {
                node.length = None;
            }
            if !opts.keep_comment {
                node.properties = None;
            }
            if node.is_leaf() {
                if !opts.keep_leaf_labels {
                    node.name = None;
                }
            } else if !opts.keep_internal_labels {
                node.name = None;
            }
        }
    }
}

/// Reroot the tree on the edge above the LCA of `target_ids`.
///
/// When `lax` is true and the LCA equals the current root, falls back to the
/// complement LCA (unspecified leaves). Returns `Ok(())` with the tree
/// unchanged when the LCA is already the root.
///
/// # Errors
///
/// Returns an error if a target id does not resolve, if the LCA cannot be
/// computed, or if the reroot itself fails.
pub fn reroot_at_lca(
    tree: &mut Tree,
    target_ids: &BTreeSet<NodeId>,
    lax: bool,
    process_support: bool,
) -> Result<()> {
    if target_ids.is_empty() {
        return Ok(());
    }

    let nodes: Vec<NodeId> = target_ids.iter().cloned().collect();
    let mut sub_root_id = tree.lca(&nodes)?;

    let old_root = tree.root().ok_or(Error::NoRoot)?;

    if old_root == sub_root_id && lax {
        if let Some(comp_lca) =
            crate::phylo::tree::query::lax_complement_lca(tree, target_ids, old_root)
        {
            sub_root_id = comp_lca;
        }
    }

    if old_root == sub_root_id {
        return Ok(());
    }

    let new_root = tree.insert_parent(sub_root_id)?;
    tree.reroot_at(new_root, process_support)?;
    tree.remove_degree_two_nodes()?;

    Ok(())
}

/// Reroot at the midpoint of the longest branch. No-op when the tree has no
/// edges.
///
/// # Errors
///
/// Returns an error if the longest edge cannot be found or if the reroot
/// itself fails.
pub fn reroot_at_longest_branch(tree: &mut Tree, process_support: bool) -> Result<()> {
    // Skip when no meaningful branch lengths exist (cladogram); otherwise
    // node_with_longest_edge would return an arbitrary node due to
    // tie-breaking, producing a meaningless reroot.
    // Use finite_length() so that NaN/inf are normalized to 0.0, consistent
    // with the rest of the branch-length semantics.
    let has_length = tree
        .nodes
        .iter()
        .any(|n| !n.deleted && n.finite_length() > 0.0);
    if !has_length {
        log::debug!(
            "reroot_at_longest_branch: tree has no positive branch lengths, skipping"
        );
        return Ok(());
    }

    if let Some(longest_node) = tree.node_with_longest_edge() {
        let new_root = tree.insert_parent(longest_node)?;
        tree.reroot_at(new_root, process_support)?;
        tree.remove_degree_two_nodes()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phylo::tree::Tree;

    #[test]
    fn collapse_node_sums_finite_lengths() {
        let mut tree = Tree::from_newick("(A:0.1,(B:0.2,C:0.3)D:0.4)Root;").unwrap();
        let d_id = tree.node_by_name("D").unwrap();
        collapse_node(&mut tree, d_id).unwrap();

        let root = tree.root().unwrap();
        let children: Vec<NodeId> = tree.node(root).unwrap().children.clone();
        assert_eq!(children.len(), 3);
        let child_lengths: Vec<f64> = children
            .iter()
            .map(|&id| tree.node(id).unwrap().finite_length())
            .collect();
        assert!(child_lengths.contains(&0.1));
        assert!(child_lengths.contains(&(0.2 + 0.4)));
        assert!(child_lengths.contains(&(0.3 + 0.4)));
    }

    #[test]
    fn collapse_node_zero_parent_length_uses_child_lengths() {
        let mut tree = Tree::from_newick("(A:0.1,(B:0.2,C:0.3)D:0.0)Root;").unwrap();
        let d_id = tree.node_by_name("D").unwrap();
        collapse_node(&mut tree, d_id).unwrap();

        let root = tree.root().unwrap();
        let child_lengths: Vec<f64> = tree
            .node(root)
            .unwrap()
            .children
            .iter()
            .map(|&id| tree.node(id).unwrap().finite_length())
            .collect();
        assert!(child_lengths.contains(&0.1));
        assert!(child_lengths.contains(&0.2));
        assert!(child_lengths.contains(&0.3));
    }

    #[test]
    fn collapse_node_nan_child_length_treated_as_zero() {
        let mut tree = Tree::from_newick("(A:0.1,(B:0.2,C:0.3)D:0.4)Root;").unwrap();
        let b_id = tree.node_by_name("B").unwrap();
        tree.node_mut(b_id).unwrap().length = Some(f64::NAN);
        let d_id = tree.node_by_name("D").unwrap();
        collapse_node(&mut tree, d_id).unwrap();

        // NaN child length is normalized to 0.0, so B gets only the parent length.
        let b_new_len = tree.node(b_id).unwrap().finite_length();
        assert!((b_new_len - 0.4).abs() < 1e-9);
        let c_new_len = tree.node_by_name("C").unwrap();
        let c_new_len = tree.node(c_new_len).unwrap().finite_length();
        assert!((c_new_len - 0.7).abs() < 1e-9);
    }

    #[test]
    fn replace_annotations_handles_duplicate_names() {
        // Two nodes named A; the replacement must hit the first one, matching
        // `node_by_name` and the design document. Asserting on `names()` alone
        // cannot tell the two A's apart, so check the preorder position: the
        // first leaf stays first.
        let mut tree = Tree::from_newick("((A:1,A:2),B);").unwrap();
        let mut mapping = BTreeMap::new();
        mapping.insert("A".to_string(), vec!["X".to_string()]);
        replace_annotations(&mut tree, AnnotationMode::Label, &mapping, false, false)
            .unwrap();

        assert_eq!(tree.names(), vec!["X", "A", "B"]);
        let renamed = tree.node_by_name("X").unwrap();
        assert_eq!(
            tree.node(renamed).unwrap().length(),
            Some(1.0),
            "the first A keeps its own length"
        );
    }

    #[test]
    fn reroot_at_rejects_malformed_tree() {
        // Manually corrupt a tree so a node has the wrong parent pointer.
        // reroot_at should detect the invariant violation and return an error.
        let mut tree = Tree::from_newick("((A,B),(C,D));").unwrap();
        let a_id = tree.node_by_name("A").unwrap();
        // Make A its own parent to break the tree.
        tree.node_mut(a_id).unwrap().parent = Some(a_id);
        assert!(reroot_at(&mut tree, a_id, false).is_err());
    }

    #[test]
    fn reroot_at_to_child_shifts_support_labels() {
        // Original tree: root 90 with two internal children 70 and 80.
        // Reroot at the internal node labeled 70.
        // The old root label (90) moves to the new root; the node that used
        // to be 70 now sits below the new root and takes label 70.
        let mut tree = Tree::from_newick("((A,B)70,(C,D)80)90;").unwrap();
        let target = tree.node_by_name("70").unwrap();
        reroot_at(&mut tree, target, true).unwrap();

        assert_eq!(tree.to_newick(), "(A,B,((C,D)80)70)90;");
        let names: std::collections::HashSet<_> = tree.names().into_iter().collect();
        assert!(names.contains("90"));
        assert!(names.contains("80"));
        assert!(names.contains("70"));
    }

    #[test]
    fn reroot_at_to_leaf_preserves_leaf_name_and_clears_path_internal() {
        // Reroot at leaf C. The internal node directly above C (80) is
        // converted into the new root's child and must lose its support label
        // so that leaf C keeps its taxon name.
        let mut tree = Tree::from_newick("((A,B)70,(C,D)80)90;").unwrap();
        let target = tree.node_by_name("C").unwrap();
        reroot_at(&mut tree, target, true).unwrap();

        assert_eq!(tree.to_newick(), "((D,((A,B)70)80))C;");
        let names: std::collections::HashSet<_> = tree.names().into_iter().collect();
        assert!(names.contains("C"));
        assert!(names.contains("70"));
        assert!(names.contains("80"));
        // The node directly above C should no longer have a support label.
        assert!(!names.contains("90"));
    }

    #[test]
    fn reroot_at_support_values_do_not_overwrite_other_internals() {
        // Reroot at the right internal node. The untouched left internal node
        // keeps its original support label.
        let mut tree = Tree::from_newick("((A,B)70,(C,D)80)90;").unwrap();
        let target = tree.node_by_name("80").unwrap();
        reroot_at(&mut tree, target, true).unwrap();

        let names: std::collections::HashSet<_> = tree.names().into_iter().collect();
        assert!(
            names.contains("70"),
            "untouched internal label should be preserved"
        );
        assert!(names.contains("80"));
        assert!(names.contains("90"));
    }

    #[test]
    fn reroot_at_longest_branch_ignores_non_finite_lengths() {
        // Trees with only NaN/inf/zero lengths should be treated as cladograms
        // and left unchanged by midpoint rerooting.
        let mut tree_nan = Tree::from_newick("(A:NaN,B:NaN);").unwrap();
        let original_nan = tree_nan.to_newick();
        reroot_at_longest_branch(&mut tree_nan, false).unwrap();
        assert_eq!(tree_nan.to_newick(), original_nan);

        let mut tree_inf = Tree::from_newick("(A:inf,B:inf);").unwrap();
        let original_inf = tree_inf.to_newick();
        reroot_at_longest_branch(&mut tree_inf, false).unwrap();
        assert_eq!(tree_inf.to_newick(), original_inf);
    }

    #[test]
    fn reroot_at_longest_branch_actually_reroots_with_positive_lengths() {
        // With a real positive length, the tree should be rerooted (topology
        // changes because the midpoint of the longest edge becomes the new root).
        let mut tree = Tree::from_newick("(A:0.1,B:1.0);").unwrap();
        reroot_at_longest_branch(&mut tree, false).unwrap();
        // The longest edge (B:1.0) is bisected, producing two edges of 0.5.
        let out = tree.to_newick();
        assert!(
            out.contains(":0.5"),
            "expected bisected length, got {}",
            out
        );
    }
}

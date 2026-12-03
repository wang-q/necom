//! Arena-based tree representation and operations.
//!
//! Provides the core `Tree` type plus modules for traversal, topology
//! operations, statistics, and queries.
//!
//! # Supported submodules
//!
//! [`algo`](crate::phylo::tree::algo), [`balance`](crate::phylo::tree::balance),
//! [`distance`](crate::phylo::tree::distance), [`ops`](crate::phylo::tree::ops), [`query`](crate::phylo::tree::query),
//! [`stat`](crate::phylo::tree::stat), [`support`](crate::phylo::tree::support), and
//! [`traversal`](crate::phylo::tree::traversal) are public API, not internals. The `Tree`
//! methods are thin wrappers around them, so both entry points are supported:
//! use a method when the tree is the subject, and a free function when the same
//! operation has to be applied without a `Tree` receiver. Crates that already
//! call `necom::phylo::tree::ops::…` from their own code (the CLI does) are on a
//! supported path; these modules will not be made private without a documented
//! deprecation window.
//!
//! Format I/O is re-exported from this module rather than exposed as a
//! submodule. Both a method and a free function exist for most formats: use
//! the method (`tree.to_newick()`) for a single tree, and the free function
//! (`to_newick(&tree)`, `from_reader`) when streaming or handling a forest.

/// Tree ordering and rotation algorithms.
pub mod algo;
/// Balance index calculations (cherries, Colless, Sackin).
pub mod balance;
/// Distance calculations between nodes.
pub mod distance;
mod io;
/// Topology operations (add, remove, reroot, collapse, etc.).
pub mod ops;
/// Path, LCA, and monophyly queries.
pub mod query;
/// Tree statistics and property collectors.
pub mod stat;
/// Bootstrap support value calculations.
pub mod support;
#[cfg(test)]
mod tests;
/// Tree traversal algorithms.
pub mod traversal;

pub use io::{
    compute_scale_bar, escape_nhx_value, format_display_text, from_file, from_reader,
    parse_visual_props, to_dot, to_forest, to_newick, to_newick_subtree,
    to_newick_with_format, to_svg, SvgOptions,
};
pub use ops::{AnnotationMode, StripTopology};

use super::node::{Node, NodeId};
use std::collections::BTreeMap;

/// Arena-based phylogenetic tree.
#[derive(Debug, Default, Clone)]
pub struct Tree {
    /// Arena storage for all nodes
    pub(super) nodes: Vec<Node>,

    /// Optional root ID (a tree might be empty or in construction)
    pub(super) root: Option<NodeId>,
}

impl Tree {
    /// Create a new empty tree
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a new node to the tree. Returns the new node's ID.
    pub fn add_node(&mut self) -> NodeId {
        let id = self.nodes.len();
        let node = Node::new(id);
        self.nodes.push(node);
        id
    }

    /// Get number of non-deleted nodes.
    ///
    /// This is O(n) in the node count (it scans every slot), so avoid calling it
    /// inside loops over nodes.
    pub fn len(&self) -> usize {
        self.nodes.iter().filter(|n| !n.deleted).count()
    }

    /// Check if the tree has no non-deleted nodes. O(n); see [`Tree::len`].
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Get root ID
    pub fn get_root(&self) -> Option<NodeId> {
        self.root
    }

    /// Get a reference to a node by ID.
    pub fn get_node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id).filter(|n| !n.deleted)
    }

    /// Get a mutable reference to a node by ID.
    pub(crate) fn get_node_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        self.nodes.get_mut(id).filter(|n| !n.deleted)
    }

    /// Set the name of a node.
    ///
    /// Bails when the node is missing or deleted.
    pub fn set_node_name(
        &mut self,
        id: NodeId,
        name: impl Into<String>,
    ) -> anyhow::Result<()> {
        match self.get_node_mut(id) {
            Some(node) => {
                node.set_name(name);
                Ok(())
            }
            None => anyhow::bail!("node {} not found or deleted", id),
        }
    }

    /// Attach a structured (e.g. NHX) property to a node.
    ///
    /// Bails when the node is missing or deleted.
    pub fn set_node_property(
        &mut self,
        id: NodeId,
        key: &str,
        value: &str,
    ) -> anyhow::Result<()> {
        match self.get_node_mut(id) {
            Some(node) => {
                node.add_property(key, value);
                Ok(())
            }
            None => anyhow::bail!("node {} not found or deleted", id),
        }
    }

    /// Set the length of a node's branch.
    ///
    /// Bails when the node is missing or deleted. Non-finite and non-positive
    /// lengths are stored as "no length", so `NaN`, `-1.0`, and `0.0` all clear
    /// the branch length.
    pub fn set_node_length(&mut self, id: NodeId, length: f64) -> anyhow::Result<()> {
        match self.get_node_mut(id) {
            Some(node) => {
                node.set_length(length);
                Ok(())
            }
            None => anyhow::bail!("node {} not found or deleted", id),
        }
    }

    /// Detach a node and its subtree from its parent without deleting it.
    ///
    /// The detached node becomes parentless. Bails when the node is missing or
    /// deleted. The subtree stays in the arena, so [`Self::len`] still counts
    /// it even though no traversal from the root reaches it — this is the only
    /// remaining way to produce such a state, since [`Self::remove_node`] is
    /// always recursive.
    pub fn detach_node(&mut self, id: NodeId) -> anyhow::Result<()> {
        let parent = match self.get_node(id) {
            Some(node) => node.parent(),
            None => anyhow::bail!("node {} not found or deleted", id),
        };
        if let Some(parent_id) = parent {
            if let Some(parent_node) = self.get_node_mut(parent_id) {
                parent_node.children.retain(|&child| child != id);
            }
        }
        if let Some(node) = self.get_node_mut(id) {
            node.parent = None;
        }
        Ok(())
    }

    /// Set a node as the root of the tree.
    pub fn set_root(&mut self, id: NodeId) -> anyhow::Result<()> {
        if self.get_node(id).is_none() {
            anyhow::bail!("node {} not found or deleted", id);
        }
        self.root = Some(id);
        Ok(())
    }

    // --- Delegation to ops ---

    /// Add a child node under a parent.
    pub fn add_child(
        &mut self,
        parent_id: NodeId,
        child_id: NodeId,
    ) -> anyhow::Result<()> {
        ops::add_child(self, parent_id, child_id)
    }

    /// Remove a node and its whole subtree.
    ///
    /// Bails when the node is missing or already deleted. Use
    /// [`Self::detach_node`] to detach a subtree without deleting it.
    pub fn remove_node(&mut self, id: NodeId) -> anyhow::Result<()> {
        if self.get_node(id).is_none() {
            anyhow::bail!("node {} not found or deleted", id);
        }
        ops::remove_node(self, id, true);
        Ok(())
    }

    /// Delete `id` itself while keeping its children in the arena.
    ///
    /// The children lose their parent (`parent` becomes `None`), so they stay
    /// alive but unreachable from the root. Reattach them first if they must
    /// remain in the tree; the usual pattern is to promote the only child and
    /// then delete the old parent. Unknown or deleted ids are a no-op; the
    /// caller is expected to have a live id from the same tree.
    pub(crate) fn remove_node_keeping_children(&mut self, id: NodeId) {
        ops::remove_node(self, id, false)
    }

    /// Collapse an internal node by splicing its children to its parent.
    pub fn collapse_node(&mut self, id: NodeId) -> anyhow::Result<()> {
        ops::collapse_node(self, id)
    }

    /// Permanently remove soft-deleted nodes and reclaim arena slots.
    ///
    /// # Warning
    ///
    /// Compaction rewrites the arena, so every `NodeId` obtained before the
    /// call becomes invalid; re-resolve IDs afterwards.
    pub fn compact(&mut self) {
        ops::compact(self)
    }

    /// Insert a new parent above `child_id`, returning the new node's ID.
    pub fn insert_parent(&mut self, child_id: NodeId) -> anyhow::Result<NodeId> {
        ops::insert_parent(self, child_id)
    }

    /// Insert a common parent above two sibling nodes.
    pub fn insert_parent_pair(
        &mut self,
        id1: NodeId,
        id2: NodeId,
    ) -> anyhow::Result<NodeId> {
        ops::insert_parent_pair(self, id1, id2)
    }

    /// Remove all internal nodes with exactly one child.
    pub fn remove_degree_two_nodes(&mut self) -> anyhow::Result<()> {
        ops::remove_degree_two_nodes(self)
    }

    /// Deroot the tree by converting a binary root into a multifurcating root.
    pub fn deroot(&mut self) -> anyhow::Result<()> {
        ops::deroot(self)
    }

    /// Strip branch lengths, comments, and/or labels.
    ///
    /// [`StripTopology`] defaults to stripping everything; each `keep_*` flag
    /// opts one attribute back in.
    pub fn strip_topology(&mut self, opts: StripTopology) {
        ops::strip_topology(self, opts);
    }

    /// Replace node names or append NHX-style annotations from a mapping.
    pub fn replace_annotations(
        &mut self,
        mode: AnnotationMode,
        mapping: &std::collections::BTreeMap<String, Vec<String>>,
        skip_internal: bool,
        skip_leaf: bool,
    ) -> anyhow::Result<()> {
        ops::replace_annotations(self, mode, mapping, skip_internal, skip_leaf)
    }

    /// Reroot the tree at `new_root_id`, optionally shifting support values.
    pub fn reroot_at(
        &mut self,
        new_root_id: NodeId,
        process_support_values: bool,
    ) -> anyhow::Result<()> {
        ops::reroot_at(self, new_root_id, process_support_values)
    }

    /// Remove all nodes matching `predicate`.
    pub fn prune_where<F>(&mut self, predicate: F)
    where
        F: Fn(&Node) -> bool,
    {
        ops::prune_where(self, predicate)
    }

    /// Condense the subtree rooted at `sub_root_id` into a single named node.
    pub fn condense_subtree(
        &mut self,
        sub_root_id: NodeId,
        name: &str,
        member_count: usize,
    ) -> anyhow::Result<()> {
        ops::condense_subtree(self, sub_root_id, name, member_count)
    }

    // --- Delegation to traversal ---

    /// Pre-order traversal returning node IDs.
    pub fn preorder(&self, start_node: NodeId) -> Vec<NodeId> {
        traversal::preorder(self, start_node)
    }

    /// Post-order traversal returning node IDs.
    pub fn postorder(&self, start_node: NodeId) -> Vec<NodeId> {
        traversal::postorder(self, start_node)
    }

    /// Level-order (BFS) traversal returning node IDs.
    pub fn levelorder(&self, start_node: NodeId) -> Vec<NodeId> {
        traversal::levelorder(self, start_node)
    }

    /// Extract a subtree rooted at `root_id` as a new Tree.
    pub fn extract_subtree(&self, root_id: NodeId) -> anyhow::Result<Tree> {
        traversal::extract_subtree(self, root_id)
    }

    /// Return all node IDs in the subtree rooted at `root_id`.
    pub fn get_subtree(&self, root_id: NodeId) -> Vec<NodeId> {
        traversal::preorder(self, root_id)
    }

    // --- Delegation to query ---

    /// Return the path from root to `id` (inclusive).
    pub fn get_path_from_root(&self, id: NodeId) -> anyhow::Result<Vec<NodeId>> {
        query::get_path_from_root(self, id)
    }

    /// Find the Lowest Common Ancestor (LCA) of two nodes.
    pub fn get_common_ancestor(&self, a: NodeId, b: NodeId) -> anyhow::Result<NodeId> {
        query::get_common_ancestor(self, a, b)
    }

    /// Find the Lowest Common Ancestor (LCA) of multiple nodes.
    pub fn get_lca(&self, nodes: &[NodeId]) -> anyhow::Result<NodeId> {
        query::get_lca(self, nodes)
    }

    /// Return (weighted distance, edge count) between two nodes.
    ///
    /// The weighted distance sums branch lengths, treating a missing length as
    /// `0.0`; on a cladogram it is therefore `0.0` for adjacent nodes. Use
    /// [`Tree::node_distance`] when a single unit should be chosen for the
    /// whole tree.
    pub fn get_distance(&self, a: NodeId, b: NodeId) -> anyhow::Result<(f64, usize)> {
        query::get_distance(self, a, b)
    }

    /// Distance between two nodes. Uses branch lengths if the tree has any
    /// non-root branch length, else edge count.
    pub fn node_distance(&self, a: NodeId, b: NodeId) -> anyhow::Result<f64> {
        query::node_distance(self, a, b)
    }

    /// Distance between two nodes in an explicit unit (`true` = sum of branch
    /// lengths, `false` = edge count).
    ///
    /// Prefer this over [`Self::node_distance`] in loops: pick the unit once and
    /// reuse it, so the tree is not rescanned per call.
    pub fn node_distance_in(
        &self,
        a: NodeId,
        b: NodeId,
        weighted: bool,
    ) -> anyhow::Result<f64> {
        query::node_distance_in(self, a, b, weighted)
    }

    /// Find all nodes matching a predicate.
    pub fn find_nodes<F>(&self, predicate: F) -> Vec<NodeId>
    where
        F: Fn(&Node) -> bool,
    {
        query::find_nodes(self, predicate)
    }

    /// Get node ID by name, returning the first match.
    pub fn get_node_by_name(&self, name: &str) -> Option<NodeId> {
        query::get_node_by_name(self, name)
    }

    /// Check if a set of nodes forms a monophyletic clade.
    pub fn is_monophyletic(&self, nodes: &[NodeId]) -> bool {
        query::is_monophyletic(self, nodes)
    }

    /// Check if a set of nodes forms a clade (monophyletic group with at least two nodes).
    pub fn is_clade(&self, nodes: &[NodeId]) -> bool {
        query::is_clade(self, nodes)
    }

    /// IDs of all named leaves under `id`, in document order.
    pub fn get_named_leaves(&self, id: NodeId) -> Vec<NodeId> {
        query::get_named_leaves(self, id)
    }

    /// Get height of a node (max distance to any leaf in its subtree).
    ///
    /// `None` when `id` is missing or deleted.
    pub fn get_height(&self, id: NodeId, weighted: bool) -> Option<f64> {
        query::get_height(self, id, weighted)
    }

    // --- Delegation to stat ---

    /// Return IDs of all leaves in the tree.
    ///
    /// Leaf IDs in document order (left to right in the Newick string).
    pub fn get_leaves(&self) -> Vec<NodeId> {
        if let Some(root) = self.root {
            stat::get_leaves(self, root)
        } else {
            Vec::new()
        }
    }

    /// Leaf names in document order; `None` for unnamed leaves.
    pub fn get_leaf_names(&self) -> Vec<Option<&str>> {
        if let Some(root) = self.root {
            stat::get_leaf_names(self, root)
        } else {
            Vec::new()
        }
    }

    /// Check if the tree is binary (all internal nodes have 2 children).
    pub fn is_binary(&self) -> bool {
        stat::is_binary(self)
    }

    /// Check if the tree is rooted (root has exactly 2 children).
    pub fn is_rooted(&self) -> bool {
        stat::is_rooted(self)
    }

    /// Calculate the weighted tree diameter (longest path using branch lengths).
    ///
    /// `None` for an empty tree.
    pub fn diameter_weighted(&self) -> Option<f64> {
        stat::diameter(self, true)
    }

    /// Calculate the unweighted tree diameter (longest path by edge count).
    ///
    /// `None` for an empty tree.
    pub fn diameter_unweighted(&self) -> Option<f64> {
        stat::diameter(self, false)
    }

    /// Calculate the tree diameter (longest path between any two nodes).
    ///
    /// This is an alias for [`Self::diameter_weighted`], which sums branch
    /// lengths; use [`Self::diameter_unweighted`] for edge counts.
    pub fn diameter(&self) -> Option<f64> {
        self.diameter_weighted()
    }

    /// Return all node names in document order (internal nodes included,
    /// unnamed nodes skipped).
    pub fn get_names(&self) -> Vec<&str> {
        stat::get_names(self)
    }

    /// Return a map from node name to node ID.
    pub fn get_name_id(&self) -> BTreeMap<String, NodeId> {
        stat::get_name_id(self)
    }

    /// Return a map from node ID to property value for a given key.
    pub fn get_property_values(&self, key: &str) -> BTreeMap<NodeId, String> {
        stat::get_property_values(self, key)
    }

    /// Return the node ID with the longest edge length.
    pub fn get_node_with_longest_edge(&self) -> Option<NodeId> {
        stat::get_node_with_longest_edge(self)
    }

    // --- Delegation to io ---

    /// Read Newick trees from a reader.
    ///
    /// The whole input is consumed before parsing, so only `std::io::Read` is
    /// required.
    ///
    /// # Example
    /// ```
    /// use std::io::Cursor;
    ///
    /// let trees = necom::phylo::tree::Tree::from_reader(Cursor::new("((A:1,B:2):3,C:4);"))?;
    /// assert_eq!(trees.len(), 1);
    /// assert_eq!(trees[0].get_leaves().len(), 3);
    /// # Ok::<(), anyhow::Error>(())
    /// ```
    pub fn from_reader<R: std::io::Read>(reader: R) -> anyhow::Result<Vec<Tree>> {
        io::from_reader(reader)
    }

    /// Read Newick trees from a file.
    ///
    /// Reads every tree in the file: a Newick file may hold several top-level
    /// expressions, so the result is a `Vec` in input order rather than a single
    /// tree. Use [`Tree::from_newick`] when the input is known to hold exactly
    /// one tree.
    ///
    /// The returned `anyhow::Error` keeps the underlying
    /// [`TreeError`](crate::phylo::TreeError) reachable through
    /// `downcast_ref::<TreeError>()`, which separates a syntax failure from an
    /// I/O failure.
    ///
    /// # Errors
    ///
    /// Returns an error if the file cannot be opened or read, or if the content
    /// is not valid Newick.
    pub fn from_file<P: AsRef<std::path::Path>>(infile: P) -> anyhow::Result<Vec<Tree>> {
        io::from_file(infile)
    }

    /// Serialize the tree to a Newick string.
    pub fn to_newick(&self) -> String {
        io::to_newick(self)
    }

    /// Serialize a subtree to a Newick string.
    pub fn to_newick_subtree(&self, root: NodeId) -> String {
        io::to_newick_subtree(self, root, "")
    }

    /// Serialize the tree to a Newick string with indentation.
    pub fn to_newick_with_format(&self, indent: &str) -> String {
        io::to_newick_with_format(self, indent)
    }

    /// Serialize the tree to Graphviz DOT format.
    pub fn to_dot(&self) -> String {
        io::to_dot(self)
    }

    /// Serialize the tree to SVG format.
    pub fn to_svg(&self, opts: SvgOptions) -> String {
        io::to_svg(self, opts)
    }

    /// Serialize the tree to a LaTeX Forest specification.
    ///
    /// `height` must be non-negative. `0.0` selects the tier-based cladogram
    /// mode; a positive value scales the branches to that height. A negative
    /// height is an error.
    pub fn to_forest(&self, height: f64) -> anyhow::Result<String> {
        io::to_forest(self, height)
    }
}

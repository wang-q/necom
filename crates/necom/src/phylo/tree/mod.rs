//! Arena-based tree representation and operations.
//!
//! Provides the core `Tree` type plus modules for traversal, topology
//! operations, statistics, and queries.
//!
//! # Example
//!
//! ```
//! use necom::phylo::tree::{self, Tree};
//!
//! let tree = Tree::from_newick("((A:1,B:2)AB:3,C:4)Root;")?;
//!
//! // Leaves in document order — left to right in the Newick text.
//! assert_eq!(tree.leaf_names(), vec![Some("A"), Some("B"), Some("C")]);
//! assert_eq!(tree.len(), 5);
//!
//! // The same query through a free function: `stat` takes the tree as an
//! // argument, so it also works on a node that is not the root.
//! let root = tree.root().expect("a parsed tree has a root");
//! assert_eq!(tree::stat::leaves(&tree, root), tree.leaves());
//!
//! // Serializing is the inverse of parsing, so a round trip is byte-identical.
//! assert_eq!(tree.to_newick(), "((A:1,B:2)AB:3,C:4)Root;");
//! # Ok::<(), necom::phylo::TreeError>(())
//! ```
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
    compute_scale_bar, escape_nhx_value, format_display_text, format_nhx, from_file,
    from_reader, parse_visual_props, to_dot, to_forest, to_newick, to_newick_subtree,
    to_newick_with_format, to_svg, SvgOptions,
};
pub use ops::{read_replacement_table, AnnotationMode, StripTopology};

use super::node::{Node, NodeId};
use crate::error::{Error, Result};
use std::collections::BTreeMap;

/// Whether a distance-like query sums branch lengths or counts edges.
///
/// Replaces the bare `bool` that [`Tree::height`], [`Tree::node_distance_in`]
/// and [`stat::diameter`] used to take, so a call site reads
/// `Weighting::Unweighted` instead of an unexplained `false`.
///
/// `#[non_exhaustive]`, so a downstream `match` needs a `_` arm and a future
/// variant can be added without a breaking release.
///
/// # Example
///
/// ```
/// use necom::phylo::tree::{Tree, Weighting};
///
/// let tree = Tree::from_newick("((A:1,B:1):2,C:3);")?;
/// let root = tree.root().expect("parsed trees have a root");
///
/// assert_eq!(tree.height(root, Weighting::Weighted), Some(3.0));
/// assert_eq!(tree.height(root, Weighting::Unweighted), Some(2.0));
/// # Ok::<(), necom::phylo::TreeError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Weighting {
    /// Sum branch lengths along the path.
    #[default]
    Weighted,
    /// Count edges (topological distance).
    Unweighted,
}

impl Weighting {
    /// The unit a tree can actually distinguish.
    ///
    /// Returns [`Weighting::Weighted`] when at least one non-root branch length
    /// is set, and [`Weighting::Unweighted`] otherwise. Callers that loop over
    /// many pairs should call this once and reuse the result.
    pub fn for_tree(tree: &Tree) -> Self {
        if stat::has_branch_lengths(tree) {
            Self::Weighted
        } else {
            Self::Unweighted
        }
    }

    /// `true` for [`Weighting::Weighted`].
    pub(crate) fn is_weighted(self) -> bool {
        matches!(self, Self::Weighted)
    }
}

/// Sort direction for [`algo::sort_by_name`] and [`algo::ladderize`].
///
/// `#[non_exhaustive]`, so a downstream `match` needs a `_` arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum SortOrder {
    /// Smallest first (`A` before `B`, fewest descendants first).
    #[default]
    Ascending,
    /// Largest first.
    Descending,
}

/// Arena-based phylogenetic tree.
#[derive(Debug, Default, Clone)]
pub struct Tree {
    /// Arena storage for all nodes
    pub(super) nodes: Vec<Node>,

    /// Optional root ID (a tree might be empty or in construction)
    pub(super) root: Option<NodeId>,

    /// Slots with `deleted == false`, kept in step by [`Tree::add_node`],
    /// [`Tree::mark_deleted`] and `compact`. Cached because [`Tree::len`] is
    /// called in loops; `nodes` is `pub(super)`, so nothing outside this crate
    /// can flip the flag behind its back.
    pub(super) live_count: usize,
}

impl Tree {
    /// Create a new empty tree
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a new node to the tree. Returns the new node's ID.
    pub fn add_node(&mut self) -> NodeId {
        let id = NodeId::new(self.nodes.len());
        let node = Node::new(id);
        self.nodes.push(node);
        self.live_count += 1;
        id
    }

    /// Soft-delete a node: [`Self::len`] stops counting it, its edges are left
    /// alone for the caller to clear.
    ///
    /// The only place that sets `deleted`, so the cached count cannot drift.
    pub(crate) fn mark_deleted(&mut self, id: NodeId) {
        if let Some(node) = self.nodes.get_mut(id.index()) {
            if !node.deleted {
                node.deleted = true;
                self.live_count -= 1;
            }
        }
    }

    /// Get number of non-deleted nodes.
    ///
    /// O(1): the count is maintained as nodes are added and deleted. Debug
    /// builds recount the arena to catch a missed update.
    pub fn len(&self) -> usize {
        debug_assert_eq!(
            self.live_count,
            self.nodes.iter().filter(|n| !n.deleted).count(),
            "live_count is out of step with the arena"
        );
        self.live_count
    }

    /// Check if the tree has no non-deleted nodes. O(1); see [`Tree::len`].
    pub fn is_empty(&self) -> bool {
        // Through `len` so the debug recount covers this path too.
        self.len() == 0
    }

    /// Number of arena slots, deleted ones included.
    ///
    /// Callers that index an array by [`NodeId::index`] need this rather than
    /// [`Self::len`]: a soft-deleted slot at the end still has an index.
    pub(crate) fn slot_count(&self) -> usize {
        self.nodes.len()
    }

    /// Get root ID
    pub fn root(&self) -> Option<NodeId> {
        self.root
    }

    /// Get a reference to a node by ID.
    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id.index()).filter(|n| !n.deleted)
    }

    /// Get a mutable reference to a node by ID.
    pub(crate) fn node_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        self.nodes.get_mut(id.index()).filter(|n| !n.deleted)
    }

    /// Set the name of a node.
    ///
    /// # Errors
    ///
    /// Bails when the node is missing or deleted.
    pub fn set_node_name(&mut self, id: NodeId, name: impl Into<String>) -> Result<()> {
        match self.node_mut(id) {
            Some(node) => {
                node.set_name(name);
                Ok(())
            }
            None => Err(Error::NodeNotFound { id }),
        }
    }

    /// Attach a structured (e.g. NHX) property to a node.
    ///
    /// # Errors
    ///
    /// Bails when the node is missing or deleted.
    pub fn set_node_property(
        &mut self,
        id: NodeId,
        key: &str,
        value: &str,
    ) -> Result<()> {
        match self.node_mut(id) {
            Some(node) => {
                node.add_property(key, value);
                Ok(())
            }
            None => Err(Error::NodeNotFound { id }),
        }
    }

    /// Set the length of a node's branch.
    ///
    /// # Errors
    ///
    /// Bails when the node is missing or deleted. Non-finite and non-positive
    /// lengths are stored as "no length", so `NaN`, `-1.0`, and `0.0` all clear
    /// the branch length.
    pub fn set_node_length(&mut self, id: NodeId, length: f64) -> Result<()> {
        match self.node_mut(id) {
            Some(node) => {
                node.set_length(length);
                Ok(())
            }
            None => Err(Error::NodeNotFound { id }),
        }
    }

    /// Detach a node and its subtree from its parent without deleting it.
    ///
    /// The detached node becomes parentless, which is what [`Self::set_root`]
    /// requires: detach first, then set the detached node as root to keep just
    /// that subtree. The rest stays in the arena, so [`Self::len`] still counts
    /// it even though no traversal from the root reaches it, and
    /// [`Self::remove_node`] would delete the whole subtree rather than release
    /// it.
    ///
    /// # Errors
    ///
    /// Bails when the node is missing or deleted.
    pub fn detach_node(&mut self, id: NodeId) -> Result<()> {
        let Some(node) = self.node(id) else {
            return Err(Error::NodeNotFound { id });
        };
        let parent = node.parent();
        if let Some(parent_id) = parent {
            if let Some(parent_node) = self.node_mut(parent_id) {
                parent_node.children.retain(|&child| child != id);
            }
        }
        if let Some(node) = self.node_mut(id) {
            node.parent = None;
        }
        Ok(())
    }

    /// Set a node as the root of the tree.
    ///
    /// The node must be parentless. Two ways to get there: [`Self::detach_node`]
    /// to detach the subtree you want to keep, or
    /// [`crate::phylo::tree::ops::reroot_at`] to re-root without losing the old
    /// root's side of the tree.
    ///
    /// This does not make the tree well-formed on its own: `detach_node` leaves
    /// the rest of the arena live, so the nodes outside the new root stay
    /// allocated, still counted by [`Self::len`], and unreachable — only
    /// [`Self::remove_node`] releases them. [`Self::compact`] drops
    /// soft-deleted slots only, so it will not clean this up.
    ///
    /// # Errors
    ///
    /// [`Error::NodeNotFound`] when the node is missing or deleted, and
    /// [`Error::TreeInvariant`] when it still has a parent — setting it as root
    /// would leave everything above it unreachable.
    pub fn set_root(&mut self, id: NodeId) -> Result<()> {
        let Some(node) = self.node(id) else {
            return Err(Error::NodeNotFound { id });
        };
        if node.parent().is_some() {
            return Err(Error::TreeInvariant(format!(
                "cannot set node {id} as root: it still has a parent; detach it first, or use reroot_at"
            )));
        }
        self.root = Some(id);
        Ok(())
    }

    // --- Delegation to ops ---

    /// Add a child node under a parent.
    ///
    /// # Errors
    ///
    /// Bails when either id is missing or deleted, when `child_id` already has
    /// a parent, or when `parent_id` and `child_id` are the same.
    pub fn add_child(&mut self, parent_id: NodeId, child_id: NodeId) -> Result<()> {
        ops::add_child(self, parent_id, child_id)
    }

    /// Remove a node and its whole subtree.
    ///
    /// Use [`Self::detach_node`] to detach a subtree without deleting it.
    ///
    /// # Errors
    ///
    /// Bails when the node is missing or already deleted.
    pub fn remove_node(&mut self, id: NodeId) -> Result<()> {
        if self.node(id).is_none() {
            return Err(Error::NodeNotFound { id });
        }
        ops::remove_node(self, id);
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
        ops::remove_keeping_children(self, id)
    }

    /// Collapse an internal node by splicing its children to its parent.
    ///
    /// # Errors
    ///
    /// Bails when the node is missing or deleted, or when it is the root.
    pub fn collapse_node(&mut self, id: NodeId) -> Result<()> {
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
    ///
    /// # Errors
    ///
    /// Bails when `child_id` is missing or deleted, or when it has no parent
    /// (the root).
    pub fn insert_parent(&mut self, child_id: NodeId) -> Result<NodeId> {
        ops::insert_parent(self, child_id)
    }

    /// Insert a common parent above two sibling nodes.
    ///
    /// # Errors
    ///
    /// Bails when `id1` and `id2` are the same node, when either is missing or
    /// deleted, or when the two nodes are not siblings.
    pub fn insert_parent_pair(&mut self, id1: NodeId, id2: NodeId) -> Result<NodeId> {
        ops::insert_parent_pair(self, id1, id2)
    }

    /// Remove all internal nodes with exactly one child.
    ///
    /// # Errors
    ///
    /// Never in practice: the ids are collected and re-checked immediately
    /// before each collapse, so the two conditions `collapse_node` rejects (a
    /// missing node, or the root) cannot reach it. The `Result` is kept for
    /// symmetry with the other topology operations.
    pub fn remove_degree_two_nodes(&mut self) -> Result<()> {
        ops::remove_degree_two_nodes(self)
    }

    /// Deroot the tree by converting a binary root into a multifurcating root.
    ///
    /// # Errors
    ///
    /// Bails when the tree is empty or its root id no longer resolves. A root
    /// that is not binary is returned unchanged, not reported as an error.
    pub fn deroot(&mut self) -> Result<()> {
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
    ///
    /// `skip_internal: true` leaves internal nodes untouched; `skip_leaf: true`
    /// leaves leaves untouched. A name that matches several nodes rewrites only
    /// the first and logs a warning.
    ///
    /// # Errors
    ///
    /// Never: a mapping entry that matches no node is skipped rather than
    /// reported. The `Result` is kept so a future strict mode can reject a
    /// partial mapping without changing the signature.
    pub fn replace_annotations(
        &mut self,
        mode: AnnotationMode,
        mapping: &std::collections::BTreeMap<String, Vec<String>>,
        skip_internal: bool,
        skip_leaf: bool,
    ) -> Result<()> {
        ops::replace_annotations(self, mode, mapping, skip_internal, skip_leaf)
    }

    /// Reroot the tree at `new_root_id`, optionally shifting support values.
    ///
    /// `process_support_values: true` moves the support value found at the old
    /// root onto its new position; `false` leaves support annotations where
    /// they are.
    ///
    /// # Errors
    ///
    /// Bails when `new_root_id` is missing or deleted, or when the reroot walk
    /// would create a cycle (only reachable for a hand-built arena).
    pub fn reroot_at(
        &mut self,
        new_root_id: NodeId,
        process_support_values: bool,
    ) -> Result<()> {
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
    ///
    /// # Errors
    ///
    /// Bails when `sub_root_id` is missing or deleted, or when the replacement
    /// node cannot be attached to the old parent.
    pub fn condense_subtree(
        &mut self,
        sub_root_id: NodeId,
        name: &str,
        member_count: usize,
    ) -> Result<()> {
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
    ///
    /// # Errors
    ///
    /// Bails when `root_id` is missing or deleted.
    pub fn extract_subtree(&self, root_id: NodeId) -> Result<Tree> {
        traversal::extract_subtree(self, root_id)
    }

    /// Return all node IDs in the subtree rooted at `root_id`.
    ///
    /// Preorder, so this is document order and the first element is `root_id`.
    pub fn subtree(&self, root_id: NodeId) -> Vec<NodeId> {
        traversal::preorder(self, root_id)
    }

    // --- Delegation to query ---

    /// Return the path from root to `id` (inclusive).
    ///
    /// # Errors
    ///
    /// Bails when `id` is missing or deleted, when it is detached from the
    /// root, or when the parent chain contains a cycle.
    pub fn path_from_root(&self, id: NodeId) -> Result<Vec<NodeId>> {
        query::path_from_root(self, id)
    }

    /// Find the Lowest Common Ancestor (LCA) of two nodes.
    ///
    /// # Errors
    ///
    /// Bails when either id is missing or detached from the root, or when the
    /// two nodes have no common ancestor (they come from different trees).
    pub fn common_ancestor(&self, a: NodeId, b: NodeId) -> Result<NodeId> {
        query::common_ancestor(self, a, b)
    }

    /// Find the Lowest Common Ancestor (LCA) of multiple nodes.
    ///
    /// # Errors
    ///
    /// Bails when `nodes` is empty, or when any id is missing or detached from
    /// the root, or when two of them have no common ancestor.
    pub fn lca(&self, nodes: &[NodeId]) -> Result<NodeId> {
        query::lca(self, nodes)
    }

    /// Return (weighted distance, edge count) between two nodes.
    ///
    /// The weighted distance sums branch lengths, treating a missing length as
    /// `0.0`; on a cladogram it is therefore `0.0` for adjacent nodes. Use
    /// [`Tree::node_distance`] when a single unit should be chosen for the
    /// whole tree.
    ///
    /// # Errors
    ///
    /// Bails when either node is missing or detached from the root, or when the
    /// ancestor walk detects a cycle.
    pub fn distance(&self, a: NodeId, b: NodeId) -> Result<(f64, usize)> {
        query::distance(self, a, b)
    }

    /// Distance between two nodes. Uses branch lengths if the tree has any
    /// non-root branch length, else edge count.
    ///
    /// # Errors
    ///
    /// Bails under the same conditions as [`Self::distance`]: a missing or
    /// detached node, or a cycle in the parent chain.
    pub fn node_distance(&self, a: NodeId, b: NodeId) -> Result<f64> {
        query::node_distance(self, a, b)
    }

    /// Distance between two nodes in an explicit unit.
    ///
    /// Prefer this over [`Self::node_distance`] in loops: pick the unit once
    /// with [`Weighting::for_tree`] and reuse it, so the tree is not rescanned
    /// per call.
    ///
    /// # Errors
    ///
    /// Bails under the same conditions as [`Self::distance`]: a missing or
    /// detached node, or a cycle in the parent chain.
    pub fn node_distance_in(
        &self,
        a: NodeId,
        b: NodeId,
        weighting: Weighting,
    ) -> Result<f64> {
        query::node_distance_in(self, a, b, weighting)
    }

    /// Find all nodes matching a predicate.
    pub fn find_nodes<F>(&self, predicate: F) -> Vec<NodeId>
    where
        F: Fn(&Node) -> bool,
    {
        query::find_nodes(self, predicate)
    }

    /// Get node ID by name, returning the first match.
    pub fn node_by_name(&self, name: &str) -> Option<NodeId> {
        query::node_by_name(self, name)
    }

    /// Check if a set of nodes forms a monophyletic clade.
    pub fn is_monophyletic(&self, nodes: &[NodeId]) -> bool {
        query::is_monophyletic(self, nodes)
    }

    /// Check if a set of nodes forms a clade (monophyletic group with at least two nodes).
    pub fn is_clade(&self, nodes: &[NodeId]) -> bool {
        query::is_clade(self, nodes)
    }

    /// LCA of `nodes` when they form a monophyletic group.
    ///
    /// `None` for an empty set or a non-monophyletic one. Inside the crate this
    /// replaces `is_clade` followed by `lca`, which walked the tree twice.
    pub(crate) fn clade_root(&self, nodes: &[NodeId]) -> Option<NodeId> {
        query::clade_root(self, nodes)
    }

    /// IDs of all named leaves under `id`, in document order.
    pub fn named_leaves(&self, id: NodeId) -> Vec<NodeId> {
        query::named_leaves(self, id)
    }

    /// Get height of a node (max distance to any leaf in its subtree).
    ///
    /// `None` when `id` is missing or deleted.
    pub fn height(&self, id: NodeId, weighting: Weighting) -> Option<f64> {
        query::height(self, id, weighting)
    }

    // --- Delegation to stat ---

    /// Return IDs of all leaves in the tree.
    ///
    /// Leaf IDs in document order (left to right in the Newick string).
    pub fn leaves(&self) -> Vec<NodeId> {
        if let Some(root) = self.root {
            stat::leaves(self, root)
        } else {
            Vec::new()
        }
    }

    /// Leaf names in document order; `None` for unnamed leaves.
    pub fn leaf_names(&self) -> Vec<Option<&str>> {
        if let Some(root) = self.root {
            stat::leaf_names(self, root)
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
        stat::diameter(self, Weighting::Weighted)
    }

    /// Calculate the unweighted tree diameter (longest path by edge count).
    ///
    /// `None` for an empty tree.
    pub fn diameter_unweighted(&self) -> Option<f64> {
        stat::diameter(self, Weighting::Unweighted)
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
    pub fn names(&self) -> Vec<&str> {
        stat::names(self)
    }

    /// Return a map from node name to node ID.
    pub fn name_id(&self) -> BTreeMap<String, NodeId> {
        stat::name_id(self)
    }

    /// Return a map from node ID to property value for a given key.
    pub fn property_values(&self, key: &str) -> BTreeMap<NodeId, String> {
        stat::property_values(self, key)
    }

    /// Return the node ID with the longest edge length.
    pub fn node_with_longest_edge(&self) -> Option<NodeId> {
        stat::node_with_longest_edge(self)
    }

    // --- Delegation to io ---

    /// Read Newick trees from a reader.
    ///
    /// The whole input is consumed before parsing, so only `std::io::Read` is
    /// required.
    ///
    /// # Errors
    ///
    /// Returns an error if the reader fails or if the content is not valid
    /// Newick.
    ///
    /// # Example
    /// ```
    /// use std::io::Cursor;
    ///
    /// let trees = necom::phylo::tree::Tree::from_reader(Cursor::new("((A:1,B:2):3,C:4);"))?;
    /// assert_eq!(trees.len(), 1);
    /// assert_eq!(trees[0].leaves().len(), 3);
    /// # Ok::<(), necom::Error>(())
    /// ```
    pub fn from_reader<R: std::io::Read>(reader: R) -> Result<Vec<Tree>> {
        io::from_reader(reader)
    }

    /// Read exactly one tree, failing on zero or multiple trees.
    ///
    /// Use this instead of calling [`Tree::from_reader`] and indexing `[0]`:
    /// indexing silently accepts a multi-tree file and panics on an empty one.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidParameter`] when the input holds zero or more
    /// than one tree, or any error from [`Tree::from_reader`].
    ///
    /// # Example
    /// ```
    /// use std::io::Cursor;
    ///
    /// let tree = necom::phylo::tree::Tree::from_reader_single(
    ///     Cursor::new("(A:1,B:2);"),
    /// )?;
    /// assert_eq!(tree.leaves().len(), 2);
    ///
    /// assert!(necom::phylo::tree::Tree::from_reader_single(
    ///     Cursor::new("(A,B);(C,D);")
    /// )
    /// .is_err());
    /// # Ok::<(), necom::Error>(())
    /// ```
    pub fn from_reader_single<R: std::io::Read>(reader: R) -> Result<Tree> {
        let mut trees = Self::from_reader(reader)?;
        match trees.len() {
            0 => Err(Error::InvalidParameter(
                "no trees found in input".to_string(),
            )),
            1 => Ok(trees.remove(0)),
            n => Err(Error::InvalidParameter(format!(
                "expected exactly one tree, found {n}"
            ))),
        }
    }

    /// Read all trees, treating empty (or whitespace-only) input as zero trees.
    ///
    /// [`Tree::from_reader`] rejects an empty stream because the parser has no
    /// tree to return; callers that legitimately accept "no trees" (a batch
    /// comparison over an empty replicate file, for example) use this instead
    /// of reading the text, trimming it, and calling `from_newick_multi`.
    ///
    /// # Errors
    ///
    /// Returns an error if the reader fails or if the content is not valid
    /// Newick.
    pub fn from_reader_allow_empty<R: std::io::Read>(
        mut reader: R,
    ) -> Result<Vec<Tree>> {
        let mut content = String::new();
        reader.read_to_string(&mut content)?;
        if content.trim().is_empty() {
            Ok(Vec::new())
        } else {
            Ok(Self::from_newick_multi(&content)?)
        }
    }

    /// Read Newick trees from a file.
    ///
    /// Reads every tree in the file: a Newick file may hold several top-level
    /// expressions, so the result is a `Vec` in input order rather than a single
    /// tree. Use [`Tree::from_newick`] when the input is known to hold exactly
    /// one tree.
    ///
    /// A syntax failure comes back as [`Error::Parse`], which carries the
    /// [`TreeError`](crate::phylo::TreeError); an I/O failure comes back as
    /// [`Error::Io`] with the path attached.
    ///
    /// # Examples
    ///
    /// ```
    /// use necom::{Error, Result};
    /// use necom::phylo::Tree;
    ///
    /// fn read(dir: &std::path::Path) -> Result<usize> {
    ///     let path = dir.join("trees.nwk");
    ///     std::fs::write(&path, "((A:1,B:2):3,C:4);\n(D:1,E:1);\n")?;
    ///     let trees = Tree::from_file(&path)?;
    ///     Ok(trees.len()) // every top-level expression is kept
    /// }
    ///
    /// let dir = tempfile::tempdir()?;
    /// assert_eq!(read(dir.path())?, 2);
    ///
    /// // A syntax error is `Error::Parse`, an I/O error is `Error::Io`.
    /// let missing = dir.path().join("absent.nwk");
    /// assert!(matches!(
    ///     Tree::from_file(&missing),
    ///     Err(Error::Io { .. })
    /// ));
    /// # Ok::<(), necom::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Returns an error if the file cannot be opened or read, or if the content
    /// is not valid Newick.
    pub fn from_file<P: AsRef<std::path::Path>>(infile: P) -> Result<Vec<Tree>> {
        io::from_file(infile)
    }

    /// Serialize the tree to a Newick string.
    #[must_use]
    pub fn to_newick(&self) -> String {
        io::to_newick(self)
    }

    /// Serialize a subtree to a Newick string.
    #[must_use]
    pub fn to_newick_subtree(&self, root: NodeId) -> String {
        io::to_newick_subtree(self, root, "")
    }

    /// Serialize the tree to a Newick string with indentation.
    #[must_use]
    pub fn to_newick_with_format(&self, indent: &str) -> String {
        io::to_newick_with_format(self, indent)
    }

    /// Serialize the tree to Graphviz DOT format.
    #[must_use]
    pub fn to_dot(&self) -> String {
        io::to_dot(self)
    }

    /// Serialize the tree to SVG format.
    #[must_use]
    pub fn to_svg(&self, opts: SvgOptions) -> String {
        io::to_svg(self, opts)
    }

    /// Serialize the tree to a LaTeX Forest specification.
    ///
    /// `height` must be non-negative. `0.0` selects the tier-based cladogram
    /// mode; a positive value scales the branches to that height. A negative
    /// height is an error.
    ///
    /// # Errors
    ///
    /// Bails when `height` is negative.
    pub fn to_forest(&self, height: f64) -> Result<String> {
        io::to_forest(self, height)
    }
}

use std::collections::BTreeMap;

/// Index into the [`Tree`](crate::phylo::Tree) node arena.
///
/// A `NodeId` is only meaningful for the tree that produced it. Two trees can
/// hand out the same id for different nodes, and
/// [`Tree::compact`](crate::phylo::Tree::compact) renumbers the arena, so every
/// id obtained before a compaction must be treated as invalid afterwards.
///
/// The wrapper exists so that a node id cannot be confused with a leaf index
/// ([`Split`](crate::phylo::Split) uses `usize`), a row number, or a
/// cluster id. There is deliberately no `From<usize>`: turn a raw index into an
/// id only through the tree (`add_node`, `node_by_name`, …), and read it
/// back with [`NodeId::index`].
///
/// # Example
///
/// ```
/// use necom::phylo::Tree;
///
/// let tree = Tree::from_newick("(A:1,B:2);")?;
/// let root = tree.root().expect("parsed trees have a root");
/// let first_child = tree.node(root).unwrap().children()[0];
///
/// assert_eq!(tree.node(root).unwrap().id(), root);
/// assert_eq!(root.index() + 1, first_child.index());
/// assert_eq!(usize::from(first_child), 1);
/// # Ok::<(), necom::phylo::TreeError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(usize);

impl NodeId {
    /// Wrap a raw arena index.
    ///
    /// Crate-internal: an id is only valid if the tree produced it.
    pub(crate) fn new(index: usize) -> Self {
        Self(index)
    }

    /// The raw arena index this id wraps.
    pub fn index(self) -> usize {
        self.0
    }
}

impl From<NodeId> for usize {
    fn from(id: NodeId) -> Self {
        id.0
    }
}

/// Prints the raw index, so error messages read `node 5 not found`.
impl std::fmt::Display for NodeId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// A node in a phylogenetic tree.
#[derive(Debug, Clone)]
pub struct Node {
    /// Unique identifier for the node (index in the arena).
    pub(crate) id: NodeId,

    /// Parent node ID (None for root).
    pub(crate) parent: Option<NodeId>,

    /// List of child node IDs.
    pub(crate) children: Vec<NodeId>,

    /// Node name/label (e.g., "human", "internal_1").
    pub(crate) name: Option<String>,

    /// Branch length to parent.
    pub(crate) length: Option<f64>,

    /// Structured properties (e.g., NHX tags like [&&NHX:S=human]).
    pub(crate) properties: Option<BTreeMap<String, String>>,

    /// Soft deletion flag.
    pub(crate) deleted: bool,
}

impl Node {
    /// Create a new empty node with a specific ID.
    ///
    /// Crate-internal: nodes are meaningful only inside a [`Tree`](crate::phylo::Tree),
    /// which owns the arena and exposes `Tree::set_node_*` for mutation.
    pub(crate) fn new(id: NodeId) -> Self {
        Self {
            id,
            parent: None,
            children: Vec::new(),
            name: None,
            length: None,
            properties: None,
            deleted: false,
        }
    }

    /// Arena index of this node.
    pub fn id(&self) -> NodeId {
        self.id
    }

    /// Parent node ID (`None` for the root).
    pub fn parent(&self) -> Option<NodeId> {
        self.parent
    }

    /// Child node IDs in insertion order.
    pub fn children(&self) -> &[NodeId] {
        &self.children
    }

    /// Node name, when set.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Branch length to the parent, when set.
    pub fn length(&self) -> Option<f64> {
        self.length
    }

    /// Structured properties (e.g. NHX tags), when present.
    pub fn properties(&self) -> Option<&BTreeMap<String, String>> {
        self.properties.as_ref()
    }

    /// Whether the node has been soft-deleted.
    pub fn is_deleted(&self) -> bool {
        self.deleted
    }

    /// Set the name of the node.
    ///
    /// Crate-internal; external callers use `Tree::set_node_name`, which also
    /// checks that the node exists.
    pub(crate) fn set_name(&mut self, name: impl Into<String>) {
        self.name = Some(name.into());
    }

    /// Set the name of the node (builder pattern).
    #[cfg(test)]
    pub(crate) fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Set the branch length.
    #[cfg(test)]
    pub(crate) fn with_length(mut self, length: f64) -> Self {
        self.set_length(length);
        self
    }

    /// Set the branch length, normalizing non-finite, negative, and zero values to `None`.
    ///
    /// Crate-internal; external callers use `Tree::set_node_length`.
    pub(crate) fn set_length(&mut self, length: f64) {
        self.length = if length.is_finite() && length > 0.0 {
            Some(length)
        } else {
            None
        };
    }

    /// Return the branch length as a finite, non-negative value.
    pub fn finite_length(&self) -> f64 {
        match self.length {
            Some(v) if v.is_finite() && v >= 0.0 => v,
            _ => 0.0,
        }
    }

    /// Add a property (key-value pair).
    ///
    /// Keys containing Newick/NHX reserved characters (`=`, `:`, `[`, `]`, `;`,
    /// `,`, or whitespace) are silently ignored to keep the output valid.
    ///
    /// Crate-internal; external callers use `Tree::set_node_property`.
    pub(crate) fn add_property(
        &mut self,
        key: impl Into<String>,
        value: impl Into<String>,
    ) {
        let key = key.into();
        if key.is_empty() || key.chars().any(|c| "=:[];, \t\r\n".contains(c)) {
            return;
        }
        self.properties
            .get_or_insert_with(BTreeMap::new)
            .insert(key, value.into());
    }

    /// Add properties from a string in "key=value[:key=value...]" format.
    #[cfg(test)]
    pub(crate) fn add_property_from_str(&mut self, props_str: &str) {
        for part in props_str.split(':') {
            if let Some((key, value)) = part.split_once('=') {
                self.add_property(key, value);
            }
        }
    }

    /// Get the value of a property by key.
    pub fn property(&self, key: &str) -> Option<&String> {
        self.properties.as_ref().and_then(|p| p.get(key))
    }

    /// Returns true if this node has no children.
    pub fn is_leaf(&self) -> bool {
        self.children.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_node_creation() {
        let node = Node::new(NodeId::new(10));
        assert_eq!(node.id.index(), 10);
        assert!(node.children.is_empty());
        assert!(node.name.is_none());
        assert!(node.length.is_none());
        assert!(node.properties.is_none());
        assert!(!node.deleted);
    }

    #[test]
    fn test_builder_methods() {
        let node = Node::new(NodeId::new(1))
            .with_name("Species_A")
            .with_length(0.12345);

        assert_eq!(node.name, Some("Species_A".to_string()));
        assert_eq!(node.length, Some(0.12345));
    }

    #[test]
    fn test_set_name() {
        let mut node = Node::new(NodeId::new(1));
        node.set_name("Species_B");
        assert_eq!(node.name, Some("Species_B".to_string()));
    }

    #[test]
    fn test_properties() {
        let mut node = Node::new(NodeId::new(1));

        // Test add_property
        node.add_property("key1", "value1");
        assert_eq!(node.property("key1"), Some(&"value1".to_string()));

        // Test add_property_from_str single
        node.add_property_from_str("key2=value2");
        assert_eq!(node.property("key2"), Some(&"value2".to_string()));

        // Test add_property_from_str multiple
        node.add_property_from_str("key3=value3:key4=value4");
        assert_eq!(node.property("key3"), Some(&"value3".to_string()));
        assert_eq!(node.property("key4"), Some(&"value4".to_string()));

        // Test overwrite
        node.add_property("key1", "new_value");
        assert_eq!(node.property("key1"), Some(&"new_value".to_string()));

        // Test malformed string (should be ignored)
        node.add_property_from_str("malformed_entry");
        assert_eq!(node.property("malformed_entry"), None);

        // Test malformed string with only key
        node.add_property_from_str("onlykey=");
        assert_eq!(node.property("onlykey"), Some(&"".to_string()));
    }

    #[test]
    fn test_is_leaf() {
        let mut node = Node::new(NodeId::new(1));
        assert!(node.is_leaf());

        node.children.push(NodeId::new(2));
        assert!(!node.is_leaf());
    }

    #[test]
    fn test_set_length_normalization() {
        let mut node = Node::new(NodeId::new(1));

        node.set_length(1.5);
        assert_eq!(node.length, Some(1.5));

        node.set_length(0.0);
        assert_eq!(node.length, None);

        node.set_length(-0.5);
        assert_eq!(node.length, None);

        node.set_length(f64::NAN);
        assert_eq!(node.length, None);

        node.set_length(f64::INFINITY);
        assert_eq!(node.length, None);

        node.set_length(f64::NEG_INFINITY);
        assert_eq!(node.length, None);
    }
}

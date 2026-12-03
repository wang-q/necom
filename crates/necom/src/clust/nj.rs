use crate::pairmat::{MatrixView, NamedMatrix};
use crate::phylo::node::NodeId;
use crate::phylo::tree::Tree;
use anyhow::Result;

/// Build a tree from a distance matrix using the Neighbor-Joining algorithm.
///
/// NJ (Neighbor-Joining) is a bottom-up clustering method.
/// This implementation roots the tree at the midpoint of the last edge.
///
/// # Errors
///
/// Never in practice for a [`NamedMatrix`]: its names, size, and cells are
/// consistent by construction, so the internal node and distance lookups cannot
/// fail. The `Result` lets those lookups report an inconsistency instead of
/// panicking.
pub fn nj(matrix: &NamedMatrix) -> Result<Tree> {
    let names = matrix.names();
    let n = names.len();

    if n == 0 {
        return Ok(Tree::new());
    }
    if n == 1 {
        let mut tree = Tree::new();
        let root = tree.add_node();
        tree.set_root(root)?;
        let node = tree
            .node_mut(root)
            .ok_or_else(|| anyhow::anyhow!("node {} not found", root))?;
        node.name = Some(names[0].to_string());
        return Ok(tree);
    }

    let mut tree = Tree::new();

    // Active nodes: map from matrix index to Tree NodeId
    let mut active_nodes: Vec<NodeId> = Vec::with_capacity(n);

    // Initialize leaves
    for name in &names {
        let id = tree.add_node();
        let node = tree
            .node_mut(id)
            .ok_or_else(|| anyhow::anyhow!("node {} not found", id))?;
        node.name = Some(name.to_string());
        active_nodes.push(id);
    }

    // Initialize distance matrix
    // We use a HashMap for sparse updates
    let mut dists = std::collections::HashMap::new();

    for i in 0..n {
        for j in (i + 1)..n {
            let d = matrix.get_or(i, j) as f64;
            let id1 = active_nodes[i];
            let id2 = active_nodes[j];
            dists.insert((id1.min(id2), id1.max(id2)), d);
        }
    }

    // NJ Loop
    while active_nodes.len() > 2 {
        let k = active_nodes.len();

        // 1. Calculate net divergence r
        let mut r = std::collections::HashMap::new();
        for &id in &active_nodes {
            let mut sum_d = 0.0;
            for &other in &active_nodes {
                if id == other {
                    continue;
                }
                let key = (id.min(other), id.max(other));
                sum_d += *dists.get(&key).ok_or_else(|| {
                    anyhow::anyhow!("missing distance for pair ({}, {})", key.0, key.1)
                })?;
            }
            r.insert(id, sum_d);
        }

        // 2. Find pair with min Q
        let mut min_q = f64::MAX;
        let mut pair = (0, 0); // Indices in active_nodes

        for i in 0..k {
            for j in (i + 1)..k {
                let id1 = active_nodes[i];
                let id2 = active_nodes[j];
                let key = (id1.min(id2), id1.max(id2));
                let d = *dists.get(&key).ok_or_else(|| {
                    anyhow::anyhow!("distance not found for pair {:?}", key)
                })?;
                let r1 = r[&id1];
                let r2 = r[&id2];

                // Saitou-Nei Q-matrix criterion (Saitou & Nei, 1987): the pair
                // minimizing Q minimizes the total tree length at each step.
                let q = (k as f64 - 2.0) * d - r1 - r2;

                if q < min_q {
                    min_q = q;
                    pair = (i, j);
                }
            }
        }

        // 3. Merge nodes
        let (idx1, idx2) = pair;
        let id1 = active_nodes[idx1];
        let id2 = active_nodes[idx2];

        let d12 = *dists.get(&(id1.min(id2), id1.max(id2))).ok_or_else(|| {
            anyhow::anyhow!("distance not found for pair ({}, {})", id1, id2)
        })?;
        let r1 = r[&id1];
        let r2 = r[&id2];

        let new_node = tree.add_node();

        // Calculate branch lengths. For non-additive distance matrices the
        // raw NJ estimates can be negative; clamp to zero so the resulting
        // Newick tree remains valid.
        // NJ branch length estimate: len(u) = d(u,v)/2 + (r(u)-r(v)) / (2*(k-2)).
        let len1 = (0.5 * d12 + (r1 - r2) / (2.0 * (k as f64 - 2.0))).max(0.0);
        let len2 = (d12 - len1).max(0.0);

        // Add children
        tree.add_child(new_node, id1)
            .map_err(|e| anyhow::anyhow!(e))?;
        tree.add_child(new_node, id2)
            .map_err(|e| anyhow::anyhow!(e))?;

        tree.node_mut(id1)
            .ok_or_else(|| anyhow::anyhow!("node {} not found", id1))?
            .set_length(len1);
        tree.node_mut(id2)
            .ok_or_else(|| anyhow::anyhow!("node {} not found", id2))?
            .set_length(len2);

        // 4. Update distances
        let mut new_dists = Vec::new();
        for (idx, &other_id) in active_nodes.iter().enumerate() {
            if idx == idx1 || idx == idx2 {
                continue;
            }

            let d1 = *dists
                .get(&(id1.min(other_id), id1.max(other_id)))
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "distance not found for pair ({}, {})",
                        id1,
                        other_id
                    )
                })?;
            let d2 = *dists
                .get(&(id2.min(other_id), id2.max(other_id)))
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "distance not found for pair ({}, {})",
                        id2,
                        other_id
                    )
                })?;

            let d_new = 0.5 * (d1 + d2 - d12);
            new_dists.push((other_id, d_new));
        }

        // Update active_nodes
        if idx1 > idx2 {
            active_nodes.remove(idx1);
            active_nodes.remove(idx2);
        } else {
            active_nodes.remove(idx2);
            active_nodes.remove(idx1);
        }

        active_nodes.push(new_node);
        for (other_id, d) in new_dists {
            dists.insert((new_node.min(other_id), new_node.max(other_id)), d);
        }
    }

    // Final 2 nodes
    if active_nodes.len() == 2 {
        let id1 = active_nodes[0];
        let id2 = active_nodes[1];
        let d = *dists.get(&(id1.min(id2), id1.max(id2))).ok_or_else(|| {
            anyhow::anyhow!("distance not found for pair ({}, {})", id1, id2)
        })?;

        // Create a root node between them
        let root = tree.add_node();
        tree.set_root(root)?;

        tree.add_child(root, id1).map_err(|e| anyhow::anyhow!(e))?;
        tree.add_child(root, id2).map_err(|e| anyhow::anyhow!(e))?;

        let len = (d / 2.0).max(0.0);
        tree.node_mut(id1)
            .ok_or_else(|| anyhow::anyhow!("node {} not found", id1))?
            .set_length(len);
        tree.node_mut(id2)
            .ok_or_else(|| anyhow::anyhow!("node {} not found", id2))?
            .set_length(len);
    }

    Ok(tree)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pairmat::NamedMatrix;
    use std::io::Write;

    #[test]
    fn test_nj_simple() {
        // Matrix:
        //   A B C D
        // A 0 7 11 14
        // B 7 0 6 9
        // C 11 6 0 7
        // D 14 9 7 0

        let content = "4
A 0 7 11 14
B 7 0 6 9
C 11 6 0 7
D 14 9 7 0
";
        let temp = tempfile::TempDir::new().unwrap();
        let filename = temp.path().join("test_nj.phy");
        let mut file = std::fs::File::create(&filename).unwrap();
        file.write_all(content.as_bytes()).unwrap();

        let mat = NamedMatrix::from_relaxed_phylip(filename.to_str().unwrap()).unwrap();

        let tree = nj(&mat).unwrap();
        let newick = tree.to_newick();

        assert!(newick.contains("A:"));
        assert!(newick.contains("B:"));
        assert!(newick.contains("C:"));
        assert!(newick.contains("D:"));
    }

    #[test]
    fn test_nj_empty() {
        let mat = NamedMatrix::new(vec![]).unwrap();
        let tree = nj(&mat).unwrap();
        assert!(tree.root().is_none());
    }

    #[test]
    fn test_nj_single() {
        let mat = NamedMatrix::new(vec!["A".to_string()]).unwrap();
        let tree = nj(&mat).unwrap();
        let root = tree.root().unwrap();
        let node = tree.node(root).unwrap();
        assert!(node.is_leaf());
        assert_eq!(node.name.as_deref(), Some("A"));
    }

    #[test]
    fn test_nj_two() {
        let mut mat = NamedMatrix::new(vec!["A".to_string(), "B".to_string()]).unwrap();
        mat.set(0, 1, 4.0).unwrap();

        let tree = nj(&mat).unwrap();
        let root = tree.root().unwrap();
        assert_eq!(tree.node(root).unwrap().children.len(), 2);

        let leaves = tree.leaves();
        assert_eq!(leaves.len(), 2);
        for &leaf in &leaves {
            let node = tree.node(leaf).unwrap();
            assert!((node.length.unwrap() - 2.0).abs() < 1e-6);
        }
    }

    #[test]
    fn test_nj_non_additive_no_negative_lengths() {
        // A deliberately non-additive matrix that can produce negative raw NJ
        // branch lengths without clamping.
        let content = "4
A 0 1 1 1
B 1 0 10 10
C 1 10 0 10
D 1 10 10 0
";
        let temp = tempfile::TempDir::new().unwrap();
        let filename = temp.path().join("test_nj_non_add.phy");
        let mut file = std::fs::File::create(&filename).unwrap();
        file.write_all(content.as_bytes()).unwrap();

        let mat = NamedMatrix::from_relaxed_phylip(filename.to_str().unwrap()).unwrap();
        let tree = nj(&mat).unwrap();

        // All assigned branch lengths must be non-negative.
        for raw_id in 0..tree.len() {
            let id = NodeId::new(raw_id);
            if let Some(node) = tree.node(id) {
                if let Some(len) = node.length {
                    assert!(
                        len >= 0.0 || len.abs() < 1e-12,
                        "negative branch length {} on node {:?}",
                        len,
                        node.name
                    );
                }
            }
        }

        // The resulting Newick string must remain parseable.
        let nwk = tree.to_newick();
        let reparsed = Tree::from_newick(&nwk).unwrap();
        assert_eq!(reparsed.len(), tree.len());
    }
}

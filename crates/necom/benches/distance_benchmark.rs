//! Distance writers: `dist_root` is one traversal over the whole tree, so the
//! cost must not grow with the depth of the nodes it reports on.

use criterion::{black_box, criterion_group, criterion_main, Criterion};
use necom::phylo::tree::distance::dist_root;
use necom::phylo::tree::Tree;
use necom::phylo::NodeId;
use std::collections::BTreeMap;

/// A ladder: each internal node has one leaf and one deeper child, so the tree
/// is as deep as it has leaves. That is the worst case for a per-node walk to
/// the root.
fn ladder(depth: usize) -> (Tree, BTreeMap<String, NodeId>) {
    let mut tree = Tree::new();
    let mut ids = BTreeMap::new();

    let root = tree.add_node();
    tree.set_root(root).unwrap();
    let mut tip = root;
    for i in 0..depth {
        let leaf = tree.add_node();
        tree.set_node_name(leaf, format!("L{i}")).unwrap();
        tree.set_node_length(leaf, 1.0).unwrap();
        tree.add_child(tip, leaf).unwrap();
        ids.insert(format!("L{i}"), leaf);

        let child = tree.add_node();
        tree.add_child(tip, child).unwrap();
        tip = child;
    }

    (tree, ids)
}

fn bench_dist_root(c: &mut Criterion) {
    let mut group = c.benchmark_group("dist_root");
    for depth in [500usize, 2000] {
        let (tree, ids) = ladder(depth);
        group.bench_function(format!("ladder-{depth}"), |b| {
            b.iter(|| {
                let mut out = Vec::new();
                dist_root(black_box(&tree), black_box(&ids), &mut out).unwrap();
                black_box(out.len())
            })
        });
    }
    group.finish();
}

criterion_group!(benches, bench_dist_root);
criterion_main!(benches);

//! Bipartition representation shared by tree comparison and support counting.

use fixedbitset::FixedBitSet;

/// One side of a bipartition, stored as a bit set over leaf indices.
///
/// Indices come from the `leaf_map` that the comparison methods and the support
/// helpers take (`0..number_of_leaves`). A bipartition has two equally valid
/// sides, so the comparison code canonicalizes every split to the side that
/// contains leaf index `0`; splits you receive are already canonical.
///
/// The backing bit set is private so that `fixedbitset` does not appear in this
/// crate's public API. Callers therefore do not need to depend on a matching
/// version of it, and the representation can change without a breaking release.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Split(FixedBitSet);

impl Split {
    /// Create an empty split sized for `num_leaves` leaves.
    pub fn with_capacity(num_leaves: usize) -> Self {
        Self(FixedBitSet::with_capacity(num_leaves))
    }

    /// Build a split from leaf indices.
    ///
    /// Indices at or beyond `num_leaves` are ignored.
    pub fn from_indices(
        num_leaves: usize,
        indices: impl IntoIterator<Item = usize>,
    ) -> Self {
        let mut bits = FixedBitSet::with_capacity(num_leaves);
        for index in indices {
            if index < num_leaves {
                bits.insert(index);
            }
        }
        Self(bits)
    }

    /// Add leaf `index` to this side. Out-of-range indices are ignored.
    pub fn insert(&mut self, index: usize) {
        if index < self.0.len() {
            self.0.insert(index);
        }
    }

    /// Number of leaves on this side.
    pub fn len(&self) -> usize {
        self.0.count_ones(..)
    }

    /// `true` when this side holds no leaf.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// `true` when leaf `index` lies on this side.
    pub fn contains(&self, index: usize) -> bool {
        index < self.0.len() && self.0.contains(index)
    }

    /// Leaf indices on this side, in ascending order.
    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.0.ones()
    }

    /// Add every leaf of `other` to this side.
    pub(crate) fn union_with(&mut self, other: &Self) {
        self.0.union_with(&other.0);
    }

    /// Replace this side with its complement over `num_leaves` bits.
    pub(crate) fn complement(&mut self, num_leaves: usize) {
        let mut flipped = FixedBitSet::with_capacity(num_leaves);
        for index in 0..num_leaves {
            if !self.0.contains(index) {
                flipped.insert(index);
            }
        }
        self.0 = flipped;
    }
}

#[cfg(test)]
mod tests {
    use super::Split;

    #[test]
    fn from_indices_ignores_out_of_range() {
        let split = Split::from_indices(3, [0, 2, 7]);
        assert_eq!(split.len(), 2);
        assert!(split.contains(0));
        assert!(split.contains(2));
        assert!(!split.contains(1));
        assert!(!split.contains(7));
        assert_eq!(split.iter().collect::<Vec<_>>(), vec![0, 2]);
    }

    #[test]
    fn insert_is_bounded_by_capacity() {
        let mut split = Split::with_capacity(2);
        split.insert(1);
        split.insert(9);
        assert_eq!(split.len(), 1);
        assert!(!split.is_empty());
    }

    #[test]
    fn complement_flips_every_leaf() {
        let mut split = Split::from_indices(4, [0, 3]);
        split.complement(4);
        assert_eq!(split.iter().collect::<Vec<_>>(), vec![1, 2]);
    }
}

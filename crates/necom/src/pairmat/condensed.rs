use crate::error::{Error, Result};

/// A condensed distance matrix (upper triangle only, no diagonal).
///
/// Stores only the upper triangular part of a symmetric matrix, reducing memory usage
/// from N^2 to N(N-1)/2. This is the standard condensed distance matrix layout used by
/// hierarchical clustering algorithms (including `necom clust hier`) and is the core
/// storage engine for `NamedMatrix`.
///
/// # Storage Layout
/// For N=3, indices (0,1), (0,2), (1,2) are stored at 0, 1, 2.
/// The diagonal is implicitly 0.0. The matrix is symmetric.
///
/// # As a `MatrixView`
///
/// `CondensedMatrix` implements [`MatrixView<f32>`](crate::pairmat::MatrixView),
/// so it can be handed straight to generic algorithms such as
/// [`clust::linkage`](crate::clust::linkage). The diagonal is not stored, but
/// reads back as `Some(0.0)` rather than as "no value".
///
/// # Examples
/// ```
/// # use necom::pairmat::CondensedMatrix;
/// let mut m = CondensedMatrix::new(3);
/// m.set(0, 1, 0.5).unwrap();
/// m.set(0, 2, 0.8).unwrap();
/// m.set(1, 2, 0.3).unwrap();
///
/// assert_eq!(m.get(0, 1), Some(0.5));
/// assert_eq!(m.get(1, 0), Some(0.5)); // Symmetric
/// assert_eq!(m.get(0, 0), Some(0.0)); // Diagonal is always 0
/// ```
#[derive(Debug, Clone)]
pub struct CondensedMatrix {
    size: usize,
    data: Vec<f32>,
}

impl CondensedMatrix {
    /// Create a new condensed matrix of size N x N.
    ///
    /// # Panics
    ///
    /// Panics if `N * (N - 1) / 2` overflows `usize`, which on a 64-bit target
    /// takes a size above `2^32`. No such matrix can be allocated anyway — the
    /// check exists so the arithmetic cannot wrap first and hand back a matrix
    /// whose `size` claims more cells than `data` holds.
    pub fn new(size: usize) -> Self {
        let Some(len) = condensed_len(size) else {
            panic!(
                "a {size}x{size} condensed matrix has more cells than a usize can index"
            )
        };
        Self {
            size,
            data: vec![0.0; len],
        }
    }

    /// Create from existing data vector.
    ///
    /// # Errors
    ///
    /// Returns an error if `data.len()` is not exactly `N * (N - 1) / 2`, or if
    /// that count overflows `usize` (see [`CondensedMatrix::new`]).
    pub fn from_vec(size: usize, data: Vec<f32>) -> Result<Self> {
        let expected = condensed_len(size).ok_or_else(|| {
            Error::InvalidParameter(format!(
                "a {size}x{size} condensed matrix has more cells than a usize can index"
            ))
        })?;
        if data.len() != expected {
            return Err(Error::DimensionMismatch {
                expected,
                actual: data.len(),
            });
        }
        Ok(Self { size, data })
    }

    /// Number of rows/columns in the matrix.
    pub fn size(&self) -> usize {
        self.size
    }

    /// Get the underlying data vector.
    pub fn data(&self) -> &[f32] {
        &self.data
    }

    /// Get the underlying data vector as a mutable slice.
    ///
    /// Crate-internal: `set` is the only supported way for callers to write a
    /// cell, and it is the only place that can report a rejected write.
    pub(crate) fn data_mut(&mut self) -> &mut [f32] {
        &mut self.data
    }

    /// Get the value at `(row, col)`.
    ///
    /// Returns `None` when either index is out of bounds. The diagonal is not
    /// stored but is mathematically part of the matrix, so `get(i, i)` is
    /// `Some(0.0)`.
    pub fn get(&self, row: usize, col: usize) -> Option<f32> {
        if row >= self.size || col >= self.size {
            return None;
        }
        if row == col {
            Some(0.0)
        } else {
            let idx = condensed_index(self.size, row.min(col), row.max(col));
            Some(self.data[idx])
        }
    }

    /// Set the value at `(row, col)`.
    ///
    /// # Errors
    ///
    /// Bails when either index is out of bounds, and when `row == col`: this
    /// type has no diagonal storage, so a silent no-op would lose the write.
    pub fn set(&mut self, row: usize, col: usize, value: f32) -> Result<()> {
        if row >= self.size || col >= self.size {
            return Err(Error::InvalidParameter(format!(
                "index ({row}, {col}) out of bounds for a {}x{} matrix",
                self.size, self.size
            )));
        }
        if row == col {
            return Err(Error::InvalidParameter(
                "CondensedMatrix does not store a diagonal; use NamedMatrix if \
                 per-row diagonal values are needed"
                    .to_string(),
            ));
        }
        let idx = condensed_index(self.size, row.min(col), row.max(col));
        self.data[idx] = value;
        Ok(())
    }
}

impl super::MatrixView<f32> for CondensedMatrix {
    fn size(&self) -> usize {
        self.size()
    }

    fn get(&self, row: usize, col: usize) -> Option<f32> {
        self.get(row, col)
    }

    fn get_or(&self, row: usize, col: usize) -> f32 {
        CondensedMatrix::get(self, row, col).unwrap_or(0.0)
    }
}

/// Number of cells above the diagonal: `N * (N - 1) / 2`.
///
/// `None` when that count does not fit in a `usize`. The product is computed
/// with `checked_mul` because wrapping would be silent: a wrapped length is
/// small enough to allocate, so the matrix would appear to be built while its
/// `size` claimed far more cells than `data` holds, and the first out-of-range
/// `get` would read past the end.
pub(crate) const fn condensed_len(size: usize) -> Option<usize> {
    if size == 0 {
        return Some(0);
    }
    match size.checked_mul(size - 1) {
        Some(product) => Some(product / 2),
        None => None,
    }
}

/// Convert row, col (where row < col) to linear index in condensed array (upper triangle).
///
/// Based on formula: k = N*row - row*(row+1)/2 + col - row - 1
///
/// The arithmetic is unchecked on purpose: the buffer it indexes was sized by
/// `condensed_len` for the same `size` (`CondensedMatrix::new` / `from_vec`),
/// and `linkage_with_algo` runs that check before copying a `MatrixView` whose
/// dimensions it does not control. With `row < col < size` the result stays
/// below `condensed_len(size)`, so no term can wrap.
#[inline]
pub(crate) fn condensed_index(size: usize, row: usize, col: usize) -> usize {
    debug_assert!(row < col);
    debug_assert!(col < size);
    size * row - (row * (row + 1)) / 2 + col - row - 1
}

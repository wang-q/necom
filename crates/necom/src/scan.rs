//! Validated sweep ranges for parameter scans.
//!
//! A scan range is `start,end,step` with `start <= end`, `step > 0`, finite
//! bounds, and a cap on how many thresholds it may expand to. The same rules
//! apply to `cut scan-*`, `clust scan-dbscan`, and any external caller, so they
//! live here rather than in each consumer.
//!
//! This module deliberately depends on neither [`crate::cut`] nor
//! [`crate::clust`]: both need the range, and the previous location
//! (`cut::scan`) made `clust` depend on `cut`.
//!
//! # Example
//!
//! ```
//! use necom::scan::ScanRange;
//!
//! let range = ScanRange::new(0.0, 0.3, 0.1)?;
//! assert_eq!(range.values(), vec![0.0, 0.1, 0.2, 0.3]);
//!
//! // The endpoint is appended when the step does not land on it.
//! let range = ScanRange::new(0.0, 0.25, 0.1)?;
//! assert_eq!(range.values(), vec![0.0, 0.1, 0.2, 0.25]);
//! # Ok::<(), necom::Error>(())
//! ```

use crate::error::{Error, Result};

/// Maximum number of thresholds a single scan range may expand to.
///
/// [`ScanRange::values`] and [`CountRange::values`] append `end` when the step
/// does not land on it, and the cap counts that appended value.
pub const MAX_SCAN_STEPS: usize = 1_000_000;

/// Tolerance, relative to the step, for treating the last grid point as `end`.
const END_EPSILON: f64 = 1e-9;

/// Whether [`ScanRange::values`] appends `end` beyond the last grid point.
fn appends_end(start: f64, end: f64, step: f64, n_steps: usize) -> bool {
    if n_steps == 0 {
        return end > start;
    }
    let last = start + (n_steps as f64) * step;
    end > last && end - last > END_EPSILON * step
}

/// A validated `f64` sweep range.
///
/// [`ScanRange::values`] always includes `end`, appending it when the step does
/// not divide the interval evenly.
#[derive(Debug, Clone, PartialEq)]
pub struct ScanRange {
    start: f64,
    end: f64,
    step: f64,
    n_steps: usize,
}

impl ScanRange {
    /// Validate `start <= end`, `step > 0`, finite bounds, and the step cap.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidParameter`] when a bound is not finite, when
    /// `start > end`, when `step <= 0`, or when the range expands to more than
    /// [`MAX_SCAN_STEPS`] thresholds (counting the appended `end`).
    pub fn new(start: f64, end: f64, step: f64) -> Result<Self> {
        if !start.is_finite() || !end.is_finite() || !step.is_finite() {
            return Err(Error::InvalidParameter(
                "scan range values must be finite numbers".to_string(),
            ));
        }
        if start > end {
            return Err(Error::InvalidParameter(
                "scan start must not exceed end".to_string(),
            ));
        }
        if step <= 0.0 {
            return Err(Error::InvalidParameter(
                "scan step must be positive".to_string(),
            ));
        }

        let n_steps_f = ((end - start) / step).floor();
        if !n_steps_f.is_finite() || n_steps_f < 0.0 {
            return Err(Error::InvalidParameter(format!(
                "scan range too large: start={start}, end={end}, step={step} (maximum {MAX_SCAN_STEPS} thresholds)"
            )));
        }
        if n_steps_f >= MAX_SCAN_STEPS as f64 {
            return Err(Error::InvalidParameter(format!(
                "scan range too large: start={start}, end={end}, step={step} (maximum {MAX_SCAN_STEPS} thresholds)"
            )));
        }

        let n_steps = n_steps_f as usize;
        let thresholds =
            n_steps + 1 + usize::from(appends_end(start, end, step, n_steps));
        if thresholds > MAX_SCAN_STEPS {
            return Err(Error::InvalidParameter(format!(
                "scan range too large: start={start}, end={end}, step={step} (maximum {MAX_SCAN_STEPS} thresholds)"
            )));
        }

        Ok(Self {
            start,
            end,
            step,
            n_steps,
        })
    }

    /// Starting value.
    pub fn start(&self) -> f64 {
        self.start
    }

    /// Ending value (inclusive).
    pub fn end(&self) -> f64 {
        self.end
    }

    /// Step size.
    pub fn step(&self) -> f64 {
        self.step
    }

    /// Expand to thresholds, appending `end` when the step does not land on it.
    ///
    /// The last grid point is replaced by `end` when the two differ only by
    /// floating-point rounding, so `end` is always present and never duplicated.
    pub fn values(&self) -> Vec<f64> {
        let mut values: Vec<f64> = (0..=self.n_steps)
            .map(|i| self.start + (i as f64) * self.step)
            .collect();
        if self.end <= self.start {
            return values;
        }
        if self.n_steps == 0 {
            // A one-step range is `start` plus `end`; snapping would drop the
            // start.
            values.push(self.end);
            return values;
        }
        if let Some(last) = values.last_mut() {
            if self.end > *last {
                if self.end - *last <= END_EPSILON * self.step {
                    *last = self.end;
                } else {
                    values.push(self.end);
                }
            }
        }
        values
    }

    /// Number of steps, excluding the appended `end`.
    pub fn n_steps(&self) -> usize {
        self.n_steps
    }
}

/// A validated integer sweep range (`--min-size`, `-k`).
///
/// Kept separate from [`ScanRange`] so integer thresholds never round-trip
/// through `f64`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CountRange {
    start: usize,
    end: usize,
    step: usize,
}

impl CountRange {
    /// Validate `start <= end`, `step > 0`, and the step cap.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidParameter`] when `start > end`, when `step` is
    /// zero, or when the range expands to more than [`MAX_SCAN_STEPS`] values
    /// (counting the appended `end`).
    pub fn new(start: usize, end: usize, step: usize) -> Result<Self> {
        if start > end {
            return Err(Error::InvalidParameter(
                "scan start must not exceed end".to_string(),
            ));
        }
        if step == 0 {
            return Err(Error::InvalidParameter(
                "scan step must be positive".to_string(),
            ));
        }
        let n_steps = (end - start) / step;
        if n_steps >= MAX_SCAN_STEPS {
            return Err(Error::InvalidParameter(format!(
                "scan range too large: start={start}, end={end}, step={step} (maximum {MAX_SCAN_STEPS} thresholds)"
            )));
        }
        let thresholds = n_steps + 1 + usize::from(!(end - start).is_multiple_of(step));
        if thresholds > MAX_SCAN_STEPS {
            return Err(Error::InvalidParameter(format!(
                "scan range too large: start={start}, end={end}, step={step} (maximum {MAX_SCAN_STEPS} thresholds)"
            )));
        }
        Ok(Self { start, end, step })
    }

    /// Starting value.
    pub fn start(&self) -> usize {
        self.start
    }

    /// Ending value (inclusive).
    pub fn end(&self) -> usize {
        self.end
    }

    /// Step size.
    pub fn step(&self) -> usize {
        self.step
    }

    /// Expand to values, appending `end` when the step does not land on it.
    pub fn values(&self) -> Vec<usize> {
        let mut values: Vec<usize> =
            (self.start..=self.end).step_by(self.step).collect();
        if values.last().copied() != Some(self.end) {
            values.push(self.end);
        }
        values
    }

    /// Number of steps, excluding the appended `end`.
    pub fn n_steps(&self) -> usize {
        (self.end - self.start) / self.step
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_include_end_when_step_divides_evenly() {
        let range = ScanRange::new(0.0, 0.3, 0.1).unwrap();
        assert_eq!(range.values(), vec![0.0, 0.1, 0.2, 0.3]);
    }

    #[test]
    fn values_append_end_when_step_overshoots() {
        let range = ScanRange::new(0.0, 0.25, 0.1).unwrap();
        assert_eq!(range.values(), vec![0.0, 0.1, 0.2, 0.25]);
    }

    #[test]
    fn range_rejects_bad_bounds() {
        assert!(ScanRange::new(f64::NAN, 1.0, 0.1).is_err());
        assert!(ScanRange::new(1.0, 0.0, 0.1).is_err());
        assert!(ScanRange::new(0.0, 1.0, 0.0).is_err());
        assert!(ScanRange::new(0.0, 1.0, -0.1).is_err());
    }

    #[test]
    fn range_rejects_more_than_the_cap() {
        // `MAX` grid values already exceed the cap once `end` is counted.
        assert!(ScanRange::new(0.0, MAX_SCAN_STEPS as f64, 1.0).is_err());
        // `MAX - 1` steps plus the appended end is one threshold too many.
        assert!(ScanRange::new(0.0, MAX_SCAN_STEPS as f64 - 0.5, 1.0).is_err());
        // `MAX - 1` steps landing exactly on `end` is still accepted.
        assert!(ScanRange::new(0.0, (MAX_SCAN_STEPS - 1) as f64, 1.0).is_ok());
    }

    #[test]
    fn end_is_kept_when_the_remainder_is_below_the_epsilon() {
        // `end` only 1e-10 past `start` used to be dropped: the last grid
        // point is `start`, and the difference was below the epsilon.
        let range = ScanRange::new(0.0, 1e-10, 1.0).unwrap();
        assert_eq!(range.values(), vec![0.0, 1e-10]);
    }

    #[test]
    fn last_grid_point_snaps_to_end_instead_of_duplicating_it() {
        let end = 0.1 + 1e-10;
        let range = ScanRange::new(0.0, end, 0.1).unwrap();
        assert_eq!(range.values(), vec![0.0, end]);
    }

    #[test]
    fn n_steps_excludes_the_appended_end() {
        assert_eq!(ScanRange::new(0.0, 0.25, 0.1).unwrap().n_steps(), 2);
        assert_eq!(CountRange::new(2, 7, 2).unwrap().n_steps(), 2);
    }

    #[test]
    fn count_range_values_include_end() {
        let range = CountRange::new(2, 7, 2).unwrap();
        assert_eq!(range.values(), vec![2, 4, 6, 7]);
    }

    #[test]
    fn count_range_rejects_bad_bounds() {
        assert!(CountRange::new(5, 1, 1).is_err());
        assert!(CountRange::new(1, 5, 0).is_err());
    }

    #[test]
    fn count_range_shares_the_step_cap() {
        assert!(CountRange::new(1, MAX_SCAN_STEPS + 2, 1).is_err());
        // `MAX` values, landing exactly on the end: accepted.
        assert!(CountRange::new(1, MAX_SCAN_STEPS, 1).is_ok());
        // `MAX / 2` steps with a step of 2 also fits.
        assert!(CountRange::new(1, MAX_SCAN_STEPS + 1, 2).is_ok());
    }

    #[test]
    fn count_range_does_not_round_trip_through_f64() {
        // Above 2^53 an `f64` cannot represent every integer, so a scan that
        // converted `usize -> f64 -> usize` would silently change the value.
        let big = (1u64 << 53) + 2;
        let range = CountRange::new(big as usize, (big + 4) as usize, 2).unwrap();
        assert_eq!(
            range.values(),
            vec![big as usize, (big + 2) as usize, (big + 4) as usize]
        );
    }
}

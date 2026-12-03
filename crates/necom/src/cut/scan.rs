//! Parameter-scan support for tree cutting.

use crate::cut::CutSpec;
use crate::error::{Error, Result};
use crate::phylo::tree::Tree;
use std::io::Write;

/// Parameters controlling a scan threshold sweep.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct ScanParams {
    /// Starting threshold value.
    pub start: f64,
    /// Ending threshold value (inclusive).
    pub end: f64,
    /// Step size between threshold values.
    pub step: f64,
    /// Label used for the `Group` column (usually the method name).
    pub label: &'static str,
}

impl ScanParams {
    /// Creates scan parameters for the given sweep range and group label.
    pub fn new(start: f64, end: f64, step: f64, label: &'static str) -> Self {
        Self {
            start,
            end,
            step,
            label,
        }
    }
}

/// Run a parameter sweep over a single tree.
///
/// `make_dispatch` builds the cut request for each threshold value. Nothing is
/// written until the first dispatch succeeds, so validation failures do not
/// leave a header-only output file.
///
/// # Errors
///
/// Returns an error if the scan range is invalid (non-positive step, `NaN`
/// bounds, or more than [`MAX_SCAN_STEPS`] steps), if `make_dispatch` rejects a
/// threshold, if a cut fails, or if a writer fails.
pub fn run_scan<F>(
    tree: &Tree,
    writer: &mut dyn Write,
    stats_writer: &mut Option<Box<dyn Write>>,
    params: &ScanParams,
    make_dispatch: F,
) -> Result<()>
where
    F: Fn(f64) -> Result<CutSpec>,
{
    // Validate the scan range before writing any output headers.
    let n_steps = compute_n_steps(params.start, params.end, params.step)?;

    let mut values: Vec<f64> = Vec::with_capacity((n_steps + 2) as usize);
    for i in 0..=n_steps {
        values.push(params.start + (i as f64) * params.step);
    }
    // Ensure the explicit end value is included even when step does not
    // evenly divide the interval (e.g. 0,10,3 should emit 10).
    if let Some(&last) = values.last() {
        if params.end > last + 1e-9 {
            values.push(params.end);
        }
    }

    let mut header_written = false;

    for val in values {
        let spec = make_dispatch(val)?;
        let partition = crate::cut::dispatch_cut(tree, spec)?;
        // Format `val` with fixed precision then strip trailing zeros so that
        // floating-point drift (e.g. 0.1+0.1+0.1 = 0.30000000000000004) does
        // not leak into the Group label.
        let group_label = format!("{}={}", params.label, format_scan_value(val));

        if !header_written {
            writer.write_all(b"Group\tClusterID\tSampleID\n")?;
            if let Some(w) = stats_writer.as_deref_mut() {
                w.write_all(b"Group\tClusters\tSingletons\tNon-Singletons\tMaxSize\n")?;
            }
            header_written = true;
        }

        if let Some(w) = stats_writer.as_deref_mut() {
            let (n_clusters, n_single, n_non_single, max_size) = partition.stats();
            w.write_fmt(format_args!(
                "{}\t{}\t{}\t{}\t{}\n",
                group_label, n_clusters, n_single, n_non_single, max_size
            ))?;
        }

        let rows = crate::cut::format_scan_rows(&partition, tree, &group_label);
        writer.write_all(rows.as_bytes())?;
    }

    if header_written {
        writer.flush()?;
    }
    Ok(())
}

/// Maximum number of thresholds a single scan range may expand to, plus the
/// optional trailing `end` value that `run_scan` appends when the range does
/// not land exactly on it.
pub const MAX_SCAN_STEPS: usize = 1_000_000;

/// Compute the number of scan steps using integer arithmetic to avoid
/// floating-point drift.
fn compute_n_steps(start: f64, end: f64, step: f64) -> Result<usize> {
    let n_steps_f = ((end - start) / step).floor();
    if !n_steps_f.is_finite() || n_steps_f < 0.0 || n_steps_f >= MAX_SCAN_STEPS as f64 {
        return Err(Error::InvalidParameter(format!(
            "scan range too large: start={start}, end={end}, step={step} (maximum {MAX_SCAN_STEPS} steps)"
        )));
    }
    Ok(n_steps_f as usize)
}

/// Format a scan threshold value for display, stripping trailing zeros and
/// the decimal point so that floating-point drift (e.g. `0.1 + 0.1 + 0.1`
/// yielding `0.30000000000000004`) does not leak into Group labels.
fn format_scan_value(val: f64) -> String {
    let s = format!("{:.10}", val);
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cut::Method;

    fn tiny_tree() -> Tree {
        Tree::from_newick("((A:0.1,B:0.1):0.1,C:0.2);").expect("valid newick")
    }

    fn height_spec(val: f64) -> Result<CutSpec> {
        Ok(CutSpec::Standard(Method::Height(val)))
    }

    #[test]
    fn test_format_scan_value_strips_drift() {
        // Floating-point drift from 0.1+0.1+0.1 must not appear in the label.
        assert_eq!(format_scan_value(0.30000000000000004), "0.3");
        assert_eq!(format_scan_value(0.6000000000000001), "0.6");
        assert_eq!(format_scan_value(0.7000000000000001), "0.7");
    }

    #[test]
    fn test_format_scan_value_integers_and_clean_values() {
        assert_eq!(format_scan_value(0.0), "0");
        assert_eq!(format_scan_value(1.0), "1");
        assert_eq!(format_scan_value(3.0), "3");
        assert_eq!(format_scan_value(0.1), "0.1");
        assert_eq!(format_scan_value(0.25), "0.25");
    }

    #[test]
    fn test_run_scan_includes_end_when_step_not_divisor() {
        let tree = tiny_tree();
        let mut output = Vec::new();
        let mut stats: Option<Box<dyn std::io::Write>> = None;
        let params = ScanParams {
            start: 0.0,
            end: 0.2,
            step: 0.15,
            label: "height",
        };
        run_scan(&tree, &mut output, &mut stats, &params, height_spec)
            .expect("scan should succeed");
        let out = String::from_utf8(output).expect("valid utf-8");
        let groups: Vec<&str> = out
            .lines()
            .skip(1)
            .filter_map(|l| l.split('\t').next())
            .collect();
        // 0.15 does not divide 0.2; the explicit end 0.2 must still appear.
        assert!(groups.contains(&"height=0"), "missing height=0");
        assert!(groups.contains(&"height=0.15"), "missing height=0.15");
        assert!(groups.contains(&"height=0.2"), "missing height=0.2");
    }

    #[test]
    fn test_run_scan_no_duplicate_end_when_step_divides_evenly() {
        let tree = tiny_tree();
        let mut output = Vec::new();
        let mut stats: Option<Box<dyn std::io::Write>> = None;
        let params = ScanParams {
            start: 0.0,
            end: 0.2,
            step: 0.1,
            label: "height",
        };
        run_scan(&tree, &mut output, &mut stats, &params, height_spec)
            .expect("scan should succeed");
        let out = String::from_utf8(output).expect("valid utf-8");
        let groups: Vec<&str> = out
            .lines()
            .skip(1)
            .filter_map(|l| l.split('\t').next())
            .collect();
        // One block of rows per threshold; a duplicated end value would
        // produce a fourth block with the same label.
        let mut runs = 0;
        let mut prev = "";
        for &group in &groups {
            if group != prev {
                runs += 1;
                prev = group;
            }
        }
        assert_eq!(
            runs, 3,
            "each threshold must form exactly one block: {:?}",
            groups
        );
        assert!(groups.contains(&"height=0"));
        assert!(groups.contains(&"height=0.1"));
        assert!(groups.contains(&"height=0.2"));
    }

    /// Regression: an error from the caller's dispatch factory must not leave
    /// a header-only output file behind.
    #[test]
    fn test_run_scan_closure_error_writes_no_header() {
        let tree = tiny_tree();
        let mut output = Vec::new();
        let mut stats: Option<Box<dyn std::io::Write>> = None;
        let params = ScanParams {
            start: 0.0,
            end: 0.1,
            step: 0.1,
            label: "height",
        };
        let result = run_scan(&tree, &mut output, &mut stats, &params, |_| {
            Err(Error::InvalidParameter(
                "method name required for non-dynamic scan".to_string(),
            ))
        });
        assert!(result.is_err(), "expected error, got {:?}", result);
        let msg = result.err().unwrap().to_string();
        assert!(
            msg.contains("method name required"),
            "unexpected error message: {}",
            msg
        );
        assert!(
            output.is_empty(),
            "no header should be written on factory failure, got: {:?}",
            String::from_utf8_lossy(&output)
        );
    }

    /// Regression: `run_scan` must validate the scan range *before* writing
    /// the output header. An oversized range (rejected by `compute_n_steps`)
    /// must leave the caller's writer untouched.
    #[test]
    fn test_run_scan_oversized_range_writes_no_header() {
        let tree = tiny_tree();
        let mut output = Vec::new();
        let mut stats: Option<Box<dyn std::io::Write>> = None;
        // Range too large: (1e308 - 0.0) / 1e-10 > i64::MAX.
        let params = ScanParams {
            start: 0.0,
            end: 1e308,
            step: 1e-10,
            label: "height",
        };
        let result = run_scan(&tree, &mut output, &mut stats, &params, height_spec);
        assert!(result.is_err(), "expected error for oversized range");
        assert!(
            output.is_empty(),
            "no header should be written on validation failure, got: {:?}",
            String::from_utf8_lossy(&output)
        );
    }

    /// Regression: when the dispatch factory rejects the first threshold, the
    /// ranging itself succeeded but nothing may be written.
    #[test]
    fn test_run_scan_rejects_negative_height_before_header() {
        let tree = tiny_tree();
        let mut output = Vec::new();
        let mut stats: Option<Box<dyn std::io::Write>> = None;
        let params = ScanParams {
            start: -1.0,
            end: 1.0,
            step: 1.0,
            label: "height",
        };
        let result = run_scan(&tree, &mut output, &mut stats, &params, |val| {
            if val < 0.0 {
                return Err(Error::InvalidParameter(format!(
                    "height threshold must be a non-negative finite number, got {val}"
                )));
            }
            height_spec(val)
        });
        assert!(result.is_err(), "expected error for negative height");
        let msg = result.err().unwrap().to_string();
        assert!(
            msg.contains("non-negative finite number"),
            "unexpected error message: {}",
            msg
        );
        assert!(
            output.is_empty(),
            "no header should be written when first dispatch fails, got: {:?}",
            String::from_utf8_lossy(&output)
        );
    }
}

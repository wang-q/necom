use anyhow::Result;
use clap::{ArgMatches, Command};
use necom::cut;

use crate::cmd_necom::cut::{init_stats_writer, load_tree, DispatchBuilder};
use crate::libs::args::{self, parse_scan_range_usize};

/// Build the `cut scan-dynamic` subcommand.
pub fn make_subcommand() -> Command {
    Command::new("scan-dynamic")
        .about("Scans dynamic tree cut min cluster sizes")
        .after_help(include_str!("../../../help/cut/scan-dynamic.md"))
        .arg(args::infile_arg_required_with_help("Input Newick file"))
        .arg(args::range_arg().required(true))
        .arg(args::deep_split_arg())
        .arg(args::max_tree_height_arg())
        .arg(args::stats_out_arg())
        .arg(args::support_arg())
}

/// Execute the `cut scan-dynamic` subcommand.
pub fn execute(args: &ArgMatches) -> Result<()> {
    let tree = load_tree(args)?;

    let range_str = args.get_one::<String>("range").unwrap();
    let (start, end, step) = parse_scan_range_usize(range_str)?;
    if start == 0 {
        anyhow::bail!("--range start must be at least 1 for dynamic-tree min cluster size scanning");
    }

    let deep_split = args.get_flag("deep_split");
    let max_tree_height = args.get_one::<f64>("max_tree_height").copied();

    if let Some(h) = max_tree_height {
        if !h.is_finite() || h < 0.0 {
            anyhow::bail!(
                "max-tree-height must be a non-negative finite number, got {}",
                h
            );
        }
    }

    let params = cut::scan::ScanParams::new(
        start as f64,
        end as f64,
        step as f64,
        "dynamic-tree",
    );

    let mut writer = crate::libs::io::writer("stdout")?;
    let mut stats_writer = init_stats_writer(args)?;

    cut::scan::run_scan(&tree, &mut writer, &mut stats_writer, &params, |val| {
        let min_size = dynamic_scan_value(val).map_err(crate::libs::err::to_necom)?;
        DispatchBuilder::dynamic(min_size)
            .deep_split(deep_split)
            .max_tree_height(max_tree_height)
            .build()
            .map_err(crate::libs::err::to_necom)
    })?;

    Ok(())
}

/// Convert one scan threshold into a dynamic-tree min cluster size.
fn dynamic_scan_value(val: f64) -> Result<usize> {
    if !val.is_finite() || val < 0.0 || val > usize::MAX as f64 {
        anyhow::bail!(
            "scan value must be a non-negative integer for dynamic-tree: {}",
            val
        );
    }
    if val.fract() != 0.0 {
        anyhow::bail!("scan value must be an integer for dynamic-tree: {}", val);
    }
    Ok(val as usize)
}

#[cfg(test)]
mod tests {
    use super::dynamic_scan_value;

    #[test]
    fn test_dynamic_scan_value_rejects_negative_and_non_finite() {
        for value in [-1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let err = dynamic_scan_value(value).expect_err("expected rejection");
            assert!(
                err.to_string().contains("must be a non-negative integer"),
                "unexpected message for {value}: {err}"
            );
        }
    }

    #[test]
    fn test_dynamic_scan_value_rejects_fraction() {
        let err = dynamic_scan_value(1.5).expect_err("expected rejection");
        assert_eq!(
            err.to_string(),
            "scan value must be an integer for dynamic-tree: 1.5"
        );
    }

    #[test]
    fn test_dynamic_scan_value_accepts_integers() {
        assert_eq!(dynamic_scan_value(1.0).unwrap(), 1);
        assert_eq!(dynamic_scan_value(500.0).unwrap(), 500);
    }
}

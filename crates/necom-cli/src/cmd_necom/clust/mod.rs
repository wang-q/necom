//! Subcommand group for clustering algorithms.
//!
//! Provides tree-building (`hier`, `nj`, `upgma`) and flat-clustering
//! (`cc`, `dbscan`, `k-medoids`, `mcl`) subcommands.

pub mod cc;
pub mod dbscan;
pub mod hier;
pub mod k_medoids;
pub mod mcl;
pub mod nj;
pub mod scan_dbscan;
pub mod upgma;

use clap::{ArgMatches, Command};

/// Build the clap subcommand for `clust`.
pub fn make_subcommand() -> Command {
    Command::new("clust")
        .about("Clusters entries via various algorithms")
        .after_help(include_str!("../../../../../docs/help/clust.md"))
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(cc::make_subcommand())
        .subcommand(dbscan::make_subcommand())
        .subcommand(hier::make_subcommand())
        .subcommand(k_medoids::make_subcommand())
        .subcommand(mcl::make_subcommand())
        .subcommand(nj::make_subcommand())
        .subcommand(scan_dbscan::make_subcommand())
        .subcommand(upgma::make_subcommand())
}
/// Execute the clust command.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    match args.subcommand() {
        Some(("cc", sub_matches)) => cc::execute(sub_matches),
        Some(("dbscan", sub_matches)) => dbscan::execute(sub_matches),
        Some(("hier", sub_matches)) => hier::execute(sub_matches),
        Some(("k-medoids", sub_matches)) => k_medoids::execute(sub_matches),
        Some(("mcl", sub_matches)) => mcl::execute(sub_matches),
        Some(("nj", sub_matches)) => nj::execute(sub_matches),
        Some(("scan-dbscan", sub_matches)) => scan_dbscan::execute(sub_matches),
        Some(("upgma", sub_matches)) => upgma::execute(sub_matches),
        _ => anyhow::bail!("unrecognized clust subcommand"),
    }
}

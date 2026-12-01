use clap::{ArgMatches, Command};

pub mod compare;
pub mod format;
pub mod from_vector;
pub mod subset;
pub mod to_pair;
pub mod to_phylip;
pub mod transform;
/// Build the clap subcommand for mat.
pub fn make_subcommand() -> Command {
    Command::new("mat")
        .about("Operates on matrices")
        .after_help(include_str!("../../../../../docs/help/mat.md"))
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(compare::make_subcommand())
        .subcommand(format::make_subcommand())
        .subcommand(from_vector::make_subcommand())
        .subcommand(to_pair::make_subcommand())
        .subcommand(to_phylip::make_subcommand())
        .subcommand(subset::make_subcommand())
        .subcommand(transform::make_subcommand())
}
/// Execute the mat command.
pub fn execute(args: &ArgMatches) -> anyhow::Result<()> {
    match args.subcommand() {
        Some(("compare", sub_matches)) => compare::execute(sub_matches),
        Some(("format", sub_matches)) => format::execute(sub_matches),
        Some(("from-vector", sub_matches)) => from_vector::execute(sub_matches),
        Some(("to-pair", sub_matches)) => to_pair::execute(sub_matches),
        Some(("to-phylip", sub_matches)) => to_phylip::execute(sub_matches),
        Some(("subset", sub_matches)) => subset::execute(sub_matches),
        Some(("transform", sub_matches)) => transform::execute(sub_matches),
        _ => anyhow::bail!("unrecognized mat subcommand"),
    }
}

use clap::{crate_authors, crate_version, ColorChoice, Command};

mod cmd_necom;
mod libs;

/// One group of top-level subcommands, as listed in the top-level help.
///
/// The top-level command only prints the six `about` lines, so the full list
/// lives in `after_help`. Keeping it as data instead of a string literal means
/// [`group_list_help`] and the `GROUP_LIST` test read the same source, and a
/// subcommand cannot be added without the help noticing.
struct Group {
    /// Top-level subcommand name, e.g. `nwk`.
    name: &'static str,
    /// Heading shown in the help, e.g. `Phylogeny`.
    heading: &'static str,
    /// One-line description placed before the subcommand names.
    summary: &'static str,
    /// Subcommands of `name`, in the order the help lists them.
    commands: &'static [&'static str],
}

const GROUP_LIST: &[Group] = &[
    Group {
        name: "clust",
        heading: "Clustering",
        summary: "Algorithms",
        commands: &[
            "cc",
            "dbscan",
            "hier",
            "k-medoids",
            "mcl",
            "nj",
            "scan-dbscan",
            "upgma",
        ],
    },
    Group {
        name: "cut",
        heading: "Tree cutting",
        summary: "Cut a Newick tree into flat partitions",
        commands: &["simple", "dynamic", "hybrid", "scan-simple", "scan-dynamic"],
    },
    Group {
        name: "eval",
        heading: "Evaluation",
        summary: "Metrics",
        commands: &["compare", "partition", "replicate"],
    },
    Group {
        name: "mat",
        heading: "Matrix",
        summary: "Processing",
        commands: &[
            "compare",
            "format",
            "from-vector",
            "subset",
            "to-pair",
            "to-phylip",
            "transform",
        ],
    },
    Group {
        name: "nwk",
        heading: "Phylogeny",
        summary: "Newick tools",
        commands: &[
            "stat", "distance", "reroot", "prune", "label", "order", "indent",
            "comment", "rename", "replace", "subtree", "topo", "to-dot", "to-svg",
            "to-tex",
        ],
    },
    Group {
        name: "pl",
        heading: "Pipelines",
        summary: "Workflows",
        commands: &["condense"],
    },
];

/// Render the top-level `after_help` block from [`GROUP_LIST`].
fn group_list_help() -> String {
    let mut help = String::from("Subcommand groups:\n\n");
    for group in GROUP_LIST {
        help.push_str(&format!("* {}:\n", group.heading));
        help.push_str(&format!(
            "    * {:<5} - {}: {}\n\n",
            group.name,
            group.summary,
            group.commands.join(", ")
        ));
    }
    help
}

/// Build the top-level command tree.
///
/// Split out of `main` so the tests can inspect the registered subcommands
/// without spawning a process.
fn build_cli() -> Command {
    Command::new("necom")
        .version(crate_version!())
        .author(crate_authors!())
        .about("`necom` - Clustering, Matrix, and Phylogeny Toolkit")
        .propagate_version(true)
        .arg_required_else_help(true)
        .color(ColorChoice::Auto)
        .subcommand(cmd_necom::clust::make_subcommand())
        .subcommand(cmd_necom::cut::make_subcommand())
        .subcommand(cmd_necom::eval::make_subcommand())
        .subcommand(cmd_necom::mat::make_subcommand())
        .subcommand(cmd_necom::nwk::make_subcommand())
        .subcommand(cmd_necom::pl::make_subcommand())
        .after_help(group_list_help())
}

fn main() -> anyhow::Result<()> {
    // Default to `info` level so progress/warning messages remain visible by default,
    // matching the previous `eprintln!` behavior. Users can override via RUST_LOG.
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .init();

    match build_cli().get_matches().subcommand() {
        Some(("clust", sub_matches)) => cmd_necom::clust::execute(sub_matches),
        Some(("cut", sub_matches)) => cmd_necom::cut::execute(sub_matches),
        Some(("eval", sub_matches)) => cmd_necom::eval::execute(sub_matches),
        Some(("mat", sub_matches)) => cmd_necom::mat::execute(sub_matches),
        Some(("nwk", sub_matches)) => cmd_necom::nwk::execute(sub_matches),
        Some(("pl", sub_matches)) => cmd_necom::pl::execute(sub_matches),
        _ => anyhow::bail!("unknown subcommand"),
    }?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The help list and the command tree must agree in both directions.
    ///
    /// One direction catches "new subcommand, help not updated" (how `nwk topo`
    /// and `pl condense` went missing); the other catches a stale entry that
    /// advertises a command clap would reject. Comparison is by set, because
    /// the help groups names for reading while clap registers them
    /// alphabetically.
    #[test]
    fn group_list_matches_registered_subcommands() {
        let app = build_cli();

        for group in GROUP_LIST {
            let sub = app.find_subcommand(group.name).unwrap_or_else(|| {
                panic!(
                    "GROUP_LIST lists '{}', but build_cli does not register it",
                    group.name
                )
            });
            let mut registered: Vec<&str> =
                sub.get_subcommands().map(|c| c.get_name()).collect();
            let mut listed: Vec<&str> = group.commands.to_vec();
            registered.sort_unstable();
            listed.sort_unstable();
            assert_eq!(
                listed, registered,
                "GROUP_LIST and build_cli disagree about '{}'",
                group.name
            );
        }

        let mut unlisted: Vec<&str> = app
            .get_subcommands()
            .map(|c| c.get_name())
            .filter(|name| !GROUP_LIST.iter().any(|g| g.name == *name))
            .collect();
        unlisted.sort_unstable();
        assert!(
            unlisted.is_empty(),
            "build_cli registers subcommands missing from GROUP_LIST: {unlisted:?}"
        );
    }

    /// `after_help` is wired to the generated block, not to a leftover literal.
    #[test]
    fn after_help_comes_from_group_list() {
        let app = build_cli();
        let help = app.get_after_help().expect("after_help is not set");
        assert_eq!(help.to_string(), group_list_help());
    }

    /// `-l` means one thing across the CLI: `--name-list`.
    ///
    /// `--lca` and `reroot --lax` also took `-l`, so a comma-separated name list
    /// typed where an LCA was meant was opened as a path (`cannot open A,B`).
    /// Both are long-only now; this walks every registered subcommand so a new
    /// builder cannot take the letter back.
    #[test]
    fn short_l_is_reserved_for_name_list() {
        fn walk(cmd: &Command, path: &str, offenders: &mut Vec<String>) {
            for arg in cmd.get_arguments() {
                if arg.get_short() == Some('l') && arg.get_id().as_str() != "name_list" {
                    offenders.push(format!("{path}: --{}", arg.get_id()));
                }
            }
            for sub in cmd.get_subcommands() {
                walk(sub, &format!("{path} {}", sub.get_name()), offenders);
            }
        }

        let mut offenders = Vec::new();
        walk(&build_cli(), "necom", &mut offenders);
        assert!(
            offenders.is_empty(),
            "-l is reserved for --name-list, but it is also bound to {offenders:?}"
        );
    }

    /// One letter per first-level subcommand family.
    ///
    /// `nwk stat -s` and `mat compare -s` live in different families (`nwk` and
    /// `mat` are separate tools, and a family is the unit a user keeps in their
    /// head), so the letter may carry a different meaning in each. Inside one
    /// family it may not: `-s` in `nwk` is `--style`, so `nwk comment --string`
    /// and `nwk to-tex --no-default-style` are long-only, and
    /// `nwk reroot --support-as-labels` takes `-S`.
    #[test]
    fn short_flags_are_unique_within_each_command_family() {
        use std::collections::BTreeMap;

        fn collect(
            cmd: &Command,
            path: &str,
            seen: &mut BTreeMap<char, BTreeMap<String, Vec<String>>>,
        ) {
            for arg in cmd.get_arguments() {
                let Some(short) = arg.get_short() else {
                    continue;
                };
                let long = arg
                    .get_long()
                    .map(str::to_string)
                    .unwrap_or_else(|| arg.get_id().to_string());
                seen.entry(short)
                    .or_default()
                    .entry(long)
                    .or_default()
                    .push(path.to_string());
            }
            for sub in cmd.get_subcommands() {
                collect(sub, &format!("{path} {}", sub.get_name()), seen);
            }
        }

        let mut offenders: Vec<String> = Vec::new();
        for family in build_cli().get_subcommands() {
            let mut seen = BTreeMap::new();
            collect(family, &format!("necom {}", family.get_name()), &mut seen);
            for (short, longs) in &seen {
                if longs.len() > 1 {
                    offenders.push(format!(
                        "necom {}: -{short} is {}",
                        family.get_name(),
                        longs
                            .keys()
                            .map(|l| format!("--{l}"))
                            .collect::<Vec<_>>()
                            .join(" and ")
                    ));
                }
            }
        }
        assert!(
            offenders.is_empty(),
            "inside one first-level subcommand a letter must mean one thing: {offenders:?}"
        );
    }
}

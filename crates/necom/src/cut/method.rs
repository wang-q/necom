use crate::error::{Error, Result};

/// Cut strategies for tree partitioning.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Method {
    /// Cut into exactly K clusters.
    ///
    /// Iteratively splits the cluster with the largest height (distance to farthest leaf).
    K(usize),

    /// Cut at specific height (distance from leaves).
    ///
    /// Useful for ultrametric trees where height represents time/divergence.
    Height(f64),

    /// Cut at specific distance from root.
    ///
    /// Useful for defining clusters based on divergence from a common ancestor (root).
    RootDist(f64),

    /// TreeCluster: Max pairwise distance in clade <= threshold.
    ///
    /// Ensures that for every cluster, the maximum distance between any two leaves
    /// in that cluster is at most `threshold`.
    MaxClade(f64),

    /// TreeCluster: Average pairwise distance in clade <= threshold.
    AvgClade(f64),

    /// TreeCluster: Median pairwise distance in clade <= threshold.
    MedClade(f64),

    /// TreeCluster: Sum of branch lengths in clade <= threshold.
    SumBranch(f64),

    /// SciPy: Inconsistent coefficient <= threshold.
    ///
    /// Splits nodes if their inconsistency coefficient > threshold.
    /// Requires checking inconsistency of all descendants.
    /// Parameters: (threshold, depth).
    Inconsistent(f64, usize),

    /// Cut at a fixed root distance below the deepest leaf.
    ///
    /// Keeps every cluster whose root distance stays within `max - threshold`,
    /// where `max` is the largest root-to-leaf distance. A threshold larger
    /// than that maximum is an error.
    LeafDistMax(f64),

    /// Cut at a fixed root distance below the shallowest leaf.
    LeafDistMin(f64),

    /// Cut at a fixed root distance below the average leaf depth.
    LeafDistAvg(f64),

    /// TreeCluster: Single Linkage.
    ///
    /// Removes any edge (branch) with length > threshold.
    /// The resulting connected components (subtrees) form clusters.
    /// Note: This is equivalent to `Height` on ultrametric trees but generalizes to any tree.
    /// It effectively breaks "long branches".
    SingleLinkage(f64),
}

impl Method {
    /// The payload-free kind of this method.
    pub fn kind(self) -> MethodKind {
        match self {
            Method::K(_) => MethodKind::K,
            Method::Height(_) => MethodKind::Height,
            Method::RootDist(_) => MethodKind::RootDist,
            Method::MaxClade(_) => MethodKind::MaxClade,
            Method::AvgClade(_) => MethodKind::AvgClade,
            Method::MedClade(_) => MethodKind::MedClade,
            Method::SumBranch(_) => MethodKind::SumBranch,
            Method::Inconsistent(..) => MethodKind::Inconsistent,
            Method::LeafDistMax(_) => MethodKind::LeafDistMax,
            Method::LeafDistMin(_) => MethodKind::LeafDistMin,
            Method::LeafDistAvg(_) => MethodKind::LeafDistAvg,
            Method::SingleLinkage(_) => MethodKind::SingleLinkage,
        }
    }

    /// Canonical name of this method, identical to [`MethodKind::name`].
    pub fn name(self) -> &'static str {
        self.kind().name()
    }
}

/// A [`Method`] without its payload.
///
/// The variants follow `Method`'s declaration order and hold the single
/// canonical spelling of each strategy: the underscored name that the CLI
/// already uses as its clap argument key and as the `Group` value in
/// `cut scan-*` output. Error messages and the CLI both read it from here, so
/// the library cannot drift into `root-dist` while the CLI says `root_dist`.
///
/// The flag spelling is derived from it (`--` + name with `_` → `-`), which is
/// why [`MethodKind::SingleLinkage`] is named `max_edge`: the flag has always
/// been `--max-edge`, and `single-linkage` is only a hidden alias for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum MethodKind {
    /// See [`Method::K`].
    K,
    /// See [`Method::Height`].
    Height,
    /// See [`Method::RootDist`].
    RootDist,
    /// See [`Method::MaxClade`].
    MaxClade,
    /// See [`Method::AvgClade`].
    AvgClade,
    /// See [`Method::MedClade`].
    MedClade,
    /// See [`Method::SumBranch`].
    SumBranch,
    /// See [`Method::Inconsistent`].
    Inconsistent,
    /// See [`Method::LeafDistMax`].
    LeafDistMax,
    /// See [`Method::LeafDistMin`].
    LeafDistMin,
    /// See [`Method::LeafDistAvg`].
    LeafDistAvg,
    /// See [`Method::SingleLinkage`] (CLI flag `--max-edge`).
    SingleLinkage,
}

impl MethodKind {
    /// Every kind, in [`Method`] declaration order.
    ///
    /// This is *not* the CLI detection order: `cut`'s flag table is ordered by
    /// how specifically a flag names its method, which is a separate concern.
    pub const ALL: [MethodKind; 12] = [
        MethodKind::K,
        MethodKind::Height,
        MethodKind::RootDist,
        MethodKind::MaxClade,
        MethodKind::AvgClade,
        MethodKind::MedClade,
        MethodKind::SumBranch,
        MethodKind::Inconsistent,
        MethodKind::LeafDistMax,
        MethodKind::LeafDistMin,
        MethodKind::LeafDistAvg,
        MethodKind::SingleLinkage,
    ];

    /// Canonical underscored name, also the CLI argument key and scan `Group`.
    pub fn name(self) -> &'static str {
        match self {
            MethodKind::K => "k",
            MethodKind::Height => "height",
            MethodKind::RootDist => "root_dist",
            MethodKind::MaxClade => "max_clade",
            MethodKind::AvgClade => "avg_clade",
            MethodKind::MedClade => "med_clade",
            MethodKind::SumBranch => "sum_branch",
            MethodKind::Inconsistent => "inconsistent",
            MethodKind::LeafDistMax => "leaf_dist_max",
            MethodKind::LeafDistMin => "leaf_dist_min",
            MethodKind::LeafDistAvg => "leaf_dist_avg",
            MethodKind::SingleLinkage => "max_edge",
        }
    }

    /// Parse a canonical name.
    ///
    /// Only [`MethodKind::name`] spellings are accepted: `root-dist` and the
    /// `single-linkage` alias are flag spellings, resolved by clap before the
    /// name reaches the library.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnknownVariant`] naming the rejected value.
    pub fn from_name(name: &str) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.name() == name)
            .ok_or_else(|| Error::UnknownVariant {
                kind: "cut method",
                value: name.to_string(),
            })
    }

    /// Build the corresponding [`Method`], checking the payload.
    ///
    /// `K` is the only kind whose payload cannot be validated downstream:
    /// callers reach this point with a threshold (`f64`) even for `--k`, and an
    /// `as usize` conversion would silently floor `1.5` to `1` and turn `-1.0`
    /// into `0`. So the integer and `>= 1` checks happen here, with the same
    /// wording [`cut_k`](super::cut_k) uses. `Inconsistent` takes its depth
    /// from `depth`; every other kind is a plain threshold, whose range is
    /// checked by [`validate_method`](super::validate_method).
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidParameter`] when `K` is not a whole number or is
    /// below one.
    pub fn with_value(self, value: f64, depth: usize) -> Result<Method> {
        match self {
            MethodKind::K => {
                // `f64::fract` is NaN for infinities, so this rejects
                // non-finite values as well.
                if value.fract() != 0.0 {
                    return Err(Error::InvalidParameter(format!(
                        "K must be a whole number, got {value}"
                    )));
                }
                if value < 1.0 {
                    return Err(Error::InvalidParameter(format!(
                        "K must be >= 1, got {value}"
                    )));
                }
                Ok(Method::K(value as usize))
            }
            MethodKind::Height => Ok(Method::Height(value)),
            MethodKind::RootDist => Ok(Method::RootDist(value)),
            MethodKind::MaxClade => Ok(Method::MaxClade(value)),
            MethodKind::AvgClade => Ok(Method::AvgClade(value)),
            MethodKind::MedClade => Ok(Method::MedClade(value)),
            MethodKind::SumBranch => Ok(Method::SumBranch(value)),
            MethodKind::Inconsistent => Ok(Method::Inconsistent(value, depth)),
            MethodKind::LeafDistMax => Ok(Method::LeafDistMax(value)),
            MethodKind::LeafDistMin => Ok(Method::LeafDistMin(value)),
            MethodKind::LeafDistAvg => Ok(Method::LeafDistAvg(value)),
            MethodKind::SingleLinkage => Ok(Method::SingleLinkage(value)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Method, MethodKind};

    #[test]
    fn all_covers_every_variant_in_declaration_order() {
        // The list is spelled out here rather than compared against `ALL`
        // itself: a variant added to `Method` must fail this test, not silently
        // inherit an `ALL` entry somebody remembered to add.
        assert_eq!(
            MethodKind::ALL,
            [
                MethodKind::K,
                MethodKind::Height,
                MethodKind::RootDist,
                MethodKind::MaxClade,
                MethodKind::AvgClade,
                MethodKind::MedClade,
                MethodKind::SumBranch,
                MethodKind::Inconsistent,
                MethodKind::LeafDistMax,
                MethodKind::LeafDistMin,
                MethodKind::LeafDistAvg,
                MethodKind::SingleLinkage,
            ]
        );
    }

    #[test]
    fn names_are_unique_and_underscored() {
        let mut names: Vec<&str> = MethodKind::ALL.iter().map(|k| k.name()).collect();
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count, "two kinds share a name");
        for kind in MethodKind::ALL {
            assert!(
                !kind.name().contains('-'),
                "{} must be underscored: the CLI derives the flag by replacing `_` with `-`",
                kind.name()
            );
        }
    }

    #[test]
    fn single_linkage_is_named_max_edge() {
        // The main flag has always been `--max-edge`; `single-linkage` is a
        // hidden alias. Naming the kind anything else would rename the flag.
        assert_eq!(MethodKind::SingleLinkage.name(), "max_edge");
    }

    #[test]
    fn from_name_round_trips_every_kind() {
        for kind in MethodKind::ALL {
            assert_eq!(MethodKind::from_name(kind.name()).unwrap(), kind);
        }
    }

    #[test]
    fn from_name_rejects_unknown_and_flag_spellings() {
        // Flag spellings and the alias are resolved by clap, not here.
        for bad in ["", "root-dist", "max-edge", "single-linkage", "Height"] {
            let err = MethodKind::from_name(bad).unwrap_err().to_string();
            assert!(
                err.contains("unknown cut method"),
                "{bad} should be rejected, got: {err}"
            );
        }
    }

    #[test]
    fn method_name_delegates_to_kind() {
        let methods = [
            Method::Height(1.0),
            Method::Inconsistent(0.5, 2),
            Method::SingleLinkage(1.0),
        ];
        assert_eq!(methods[0].name(), "height");
        assert_eq!(methods[1].name(), "inconsistent");
        assert_eq!(methods[2].name(), "max_edge");
        assert_eq!(methods[2].kind(), MethodKind::SingleLinkage);
    }

    #[test]
    fn with_value_maps_every_payload() {
        assert_eq!(MethodKind::K.with_value(2.0, 2).unwrap(), Method::K(2));
        assert_eq!(
            MethodKind::Height.with_value(0.5, 2).unwrap(),
            Method::Height(0.5)
        );
        assert_eq!(
            MethodKind::RootDist.with_value(0.5, 2).unwrap(),
            Method::RootDist(0.5)
        );
        assert_eq!(
            MethodKind::MaxClade.with_value(0.5, 2).unwrap(),
            Method::MaxClade(0.5)
        );
        assert_eq!(
            MethodKind::AvgClade.with_value(0.5, 2).unwrap(),
            Method::AvgClade(0.5)
        );
        assert_eq!(
            MethodKind::MedClade.with_value(0.5, 2).unwrap(),
            Method::MedClade(0.5)
        );
        assert_eq!(
            MethodKind::SumBranch.with_value(0.5, 2).unwrap(),
            Method::SumBranch(0.5)
        );
        assert_eq!(
            MethodKind::LeafDistMax.with_value(0.5, 2).unwrap(),
            Method::LeafDistMax(0.5)
        );
        assert_eq!(
            MethodKind::LeafDistMin.with_value(0.5, 2).unwrap(),
            Method::LeafDistMin(0.5)
        );
        assert_eq!(
            MethodKind::LeafDistAvg.with_value(0.5, 2).unwrap(),
            Method::LeafDistAvg(0.5)
        );
        assert_eq!(
            MethodKind::SingleLinkage.with_value(0.5, 2).unwrap(),
            Method::SingleLinkage(0.5)
        );
    }

    #[test]
    fn with_value_uses_depth_only_for_inconsistent() {
        assert_eq!(
            MethodKind::Inconsistent.with_value(0.5, 4).unwrap(),
            Method::Inconsistent(0.5, 4)
        );
        // Every other kind ignores it, including `K`.
        assert_eq!(
            MethodKind::Height.with_value(0.5, 4).unwrap(),
            Method::Height(0.5)
        );
    }

    #[test]
    fn with_value_rejects_bad_k() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1.5] {
            let err = MethodKind::K.with_value(bad, 2).unwrap_err().to_string();
            assert!(
                err.contains("whole number"),
                "{bad} should be rejected as non-integral, got: {err}"
            );
        }
        for bad in [0.0, -1.0] {
            let err = MethodKind::K.with_value(bad, 2).unwrap_err().to_string();
            assert_eq!(err, format!("invalid parameter: K must be >= 1, got {bad}"));
        }
        assert_eq!(MethodKind::K.with_value(1.0, 2).unwrap(), Method::K(1));
    }

    #[test]
    fn with_value_leaves_threshold_checks_to_validate_method() {
        // `with_value` only assembles; the range check is `validate_method`'s,
        // so a negative threshold must survive this call and be rejected there.
        assert_eq!(
            MethodKind::Height.with_value(-1.0, 2).unwrap(),
            Method::Height(-1.0)
        );
    }
}

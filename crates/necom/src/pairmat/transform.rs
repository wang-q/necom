use super::named::NamedMatrix;

/// Element-wise transformation understood by [`transform_matrix`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum TransformMethod {
    /// `val * scale + offset`.
    Linear,
    /// `max_val - val`.
    InvLinear,
    /// `-ln(val)`; non-positive values become `+Infinity`.
    Log,
    /// `exp(-val)`.
    Exp,
    /// `val * val`.
    Square,
    /// `sqrt(val)`; negative values become `NaN`.
    Sqrt,
}

impl TransformMethod {
    /// Every method, in the order the command line lists them.
    pub const ALL: [TransformMethod; 6] = [
        TransformMethod::Linear,
        TransformMethod::InvLinear,
        TransformMethod::Log,
        TransformMethod::Exp,
        TransformMethod::Square,
        TransformMethod::Sqrt,
    ];

    /// Canonical name, as accepted on the command line.
    pub fn name(self) -> &'static str {
        match self {
            TransformMethod::Linear => "linear",
            TransformMethod::InvLinear => "inv-linear",
            TransformMethod::Log => "log",
            TransformMethod::Exp => "exp",
            TransformMethod::Square => "square",
            TransformMethod::Sqrt => "sqrt",
        }
    }

    /// Whether [`TransformSpec::max_val`] has any effect on this method.
    pub fn uses_max_val(self) -> bool {
        matches!(self, TransformMethod::InvLinear)
    }

    /// Whether [`TransformSpec::scale`] and [`TransformSpec::offset`] have any
    /// effect on this method.
    pub fn uses_affine(self) -> bool {
        matches!(self, TransformMethod::Linear)
    }
}

impl std::str::FromStr for TransformMethod {
    type Err = crate::error::Error;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "linear" => Ok(TransformMethod::Linear),
            "inv-linear" => Ok(TransformMethod::InvLinear),
            "log" => Ok(TransformMethod::Log),
            "exp" => Ok(TransformMethod::Exp),
            "square" => Ok(TransformMethod::Square),
            "sqrt" => Ok(TransformMethod::Sqrt),
            _ => Err(crate::error::Error::UnknownVariant {
                kind: "transformation operation",
                value: s.to_string(),
            }),
        }
    }
}

impl std::fmt::Display for TransformMethod {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// Parameters for [`transform_matrix`].
///
/// Only the fields that the selected [`TransformMethod`] consults are read:
/// `max_val` for [`TransformMethod::InvLinear`], `scale` and `offset` for
/// [`TransformMethod::Linear`]. [`TransformSpec::new`] leaves the unused ones at
/// neutral values, so a caller that only sets what it needs cannot get the
/// argument order wrong.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct TransformSpec {
    /// Transformation to apply.
    pub method: TransformMethod,
    /// Upper bound subtracted from each value (`InvLinear` only).
    pub max_val: f32,
    /// Multiplier (`Linear` only).
    pub scale: f32,
    /// Addend (`Linear` only).
    pub offset: f32,
    /// Divide off-diagonal values by `sqrt(d_i * d_j)` before transforming.
    pub normalize: bool,
}

impl TransformSpec {
    /// A spec for `method` with the command-line defaults (`max_val = 1`,
    /// `scale = 1`, `offset = 0`, no normalization).
    ///
    /// `max_val` defaults to `1` rather than `0` because `InvLinear` is the
    /// classic "distance to similarity" map `1 - d`: with `max_val = 0` every
    /// value would come out negative.
    pub fn new(method: TransformMethod) -> Self {
        Self {
            method,
            max_val: 1.0,
            scale: 1.0,
            offset: 0.0,
            normalize: false,
        }
    }

    /// Set [`TransformSpec::max_val`].
    #[must_use]
    pub fn with_max_val(mut self, max_val: f32) -> Self {
        self.max_val = max_val;
        self
    }

    /// Set [`TransformSpec::scale`].
    #[must_use]
    pub fn with_scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }

    /// Set [`TransformSpec::offset`].
    #[must_use]
    pub fn with_offset(mut self, offset: f32) -> Self {
        self.offset = offset;
        self
    }

    /// Set [`TransformSpec::normalize`].
    #[must_use]
    pub fn with_normalize(mut self, normalize: bool) -> Self {
        self.normalize = normalize;
        self
    }
}

/// Apply a single transformation operation to a scalar value.
fn apply_transform(val: f32, spec: &TransformSpec) -> f32 {
    match spec.method {
        TransformMethod::Linear => val * spec.scale + spec.offset,
        TransformMethod::InvLinear => spec.max_val - val,
        TransformMethod::Log => {
            if val.is_nan() {
                f32::NAN
            } else if val > 0.0 {
                -val.ln()
            } else {
                f32::INFINITY
            }
        }
        TransformMethod::Exp => (-val).exp(),
        TransformMethod::Square => val * val,
        TransformMethod::Sqrt => {
            if val >= 0.0 {
                val.sqrt()
            } else {
                f32::NAN
            }
        }
    }
}

/// Apply mathematical transformations to a matrix element-wise.
///
/// Supports every [`TransformMethod`]. When [`TransformSpec::normalize`] is
/// true, off-diagonal values are divided by `sqrt(d_i * d_j)` and diagonal
/// values are normalized to 1.0 (or 0.0 if the original diag <= 1e-9).
///
/// `Sqrt` of a negative value yields `NaN` and `Log` of a non-positive value
/// yields `+Infinity`, so invalid input stays visible instead of being clamped
/// to a plausible-looking number. The output formatters render both as `NA`.
///
/// # Errors
///
/// Never in practice for a cloned `NamedMatrix`: every index written is inside
/// the matrix it was cloned from. The `Result` covers the `set`/`set_diags`
/// bound checks.
pub fn transform_matrix(
    matrix: &NamedMatrix,
    spec: TransformSpec,
) -> crate::error::Result<NamedMatrix> {
    let mut result = matrix.clone();
    let size = result.size();
    let method = spec.method;

    // Get original diagonals (used for normalize and for transforming diagonal elements).
    // Missing diagonals are treated as zeros.
    let diags: Vec<f32> = result
        .diags()
        .map(<[f32]>::to_vec)
        .unwrap_or_else(|| vec![0.0; size]);
    let has_diags = result.diags().is_some();

    // Warn if normalize is requested but diagonals are missing, non-positive,
    // or non-finite. Any of these conditions trigger the `d_i <= 1e-9` branch
    // in the normalize step, which zeros out the corresponding off-diagonal
    // values, making the transformation a no-op for those rows/columns.
    if spec.normalize {
        if !has_diags {
            log::warn!("normalize requested but no diagonal values found; treating them as 0.0.");
        }
        // Start from NEG_INFINITY so all-negative diagonals report their true
        // max instead of being masked by a 0.0 initial value.
        let max_diag = diags.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        if max_diag <= 0.0 {
            log::warn!(
                "normalize requested but all diagonal values are non-positive (max = {}).",
                max_diag
            );
        }
        let non_finite_count = diags.iter().filter(|d| !d.is_finite()).count();
        if non_finite_count > 0 {
            log::warn!(
                "normalize requested but {} diagonal value(s) are NaN or Inf; \
                 treating them as zero.",
                non_finite_count
            );
        }
    }

    // Transform off-diagonal elements (upper triangle)
    for i in 0..size {
        for j in (i + 1)..size {
            // Both indices are in range and off-diagonal, so the cell exists.
            let mut val = result.get(i, j).unwrap_or(0.0);

            // 1. Normalize
            // Non-finite diagonals (NaN/Inf) are treated as zero, matching the
            // warning emitted above. Using `is_finite() && d > 1e-9` ensures
            // Inf is handled consistently with NaN instead of relying on the
            // side effect that dividing by Infinity yields 0.0.
            if spec.normalize {
                let d_i = diags[i];
                let d_j = diags[j];
                if d_i.is_finite() && d_i > 1e-9 && d_j.is_finite() && d_j > 1e-9 {
                    val /= (d_i * d_j).sqrt();
                } else {
                    val = 0.0;
                }
            }

            // 2. Transform
            val = apply_transform(val, &spec);

            result.set(i, j, val)?;
        }
    }

    // Transform diagonal elements.
    // Normalize sets d to 1.0 (if original d is finite and > 1e-9) or 0.0,
    // matching off-diagonal behavior where x_norm(i,i) = 1.0 for a valid
    // positive diagonal. Non-finite diagonals are treated as zero here too,
    // consistent with the off-diagonal branch and the warning above.
    let mut new_diags = vec![0.0; size];
    for i in 0..size {
        let mut d = if has_diags { diags[i] } else { 0.0 };
        if spec.normalize {
            d = if d.is_finite() && d > 1e-9 { 1.0 } else { 0.0 };
        }
        d = match method {
            // Keep the diagonal at 0 for a valid distance matrix.
            TransformMethod::InvLinear => 0.0,
            // log of a non-positive diagonal is defined as 0 (unlike off-diagonal Inf);
            // NaN is propagated so invalid input remains visible.
            TransformMethod::Log => {
                if d.is_nan() {
                    f32::NAN
                } else if d > 0.0 {
                    -d.ln()
                } else {
                    0.0
                }
            }
            _ => apply_transform(d, &spec),
        };
        new_diags[i] = d;
    }
    result.set_diags(new_diags)?;

    // The transform itself is contractual: `log` of a non-positive value is
    // `+Infinity`, `sqrt` of a negative value is `NaN` (documented in
    // `docs/mat.md`). But the output cannot be read back — every reader now
    // rejects non-finite cells — so say so instead of failing (D4a).
    let non_finite = (0..size)
        .flat_map(|i| ((i + 1)..size).map(move |j| (i, j)))
        .filter(|&(i, j)| !result.get(i, j).unwrap_or(0.0).is_finite())
        .count()
        + result
            .diags()
            .unwrap_or(&[])
            .iter()
            .filter(|d| !d.is_finite())
            .count();
    if non_finite > 0 {
        log::warn!(
            "output has {non_finite} non-finite cell(s); necom readers reject them"
        );
    }

    Ok(result)
}

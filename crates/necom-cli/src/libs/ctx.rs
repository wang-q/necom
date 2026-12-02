//! Working-directory context for the `pl condense` pipeline.

use super::paths::{absolute_path, current_exe_string};
use cmd_lib::run_cmd;
use std::path::PathBuf;

/// Shared pipeline context: necom executable and tempdir.
///
/// Created at the start of a pipeline; call [`PipelineCtx::enter`] to switch
/// into the tempdir. The returned [`CwdGuard`] restores the original working
/// directory on drop, so CWD is always restored — even on error.
pub struct PipelineCtx {
    /// Absolute path to the current `necom` executable.
    pub necom: String,
    /// Owned tempdir; dropped when the ctx is dropped.
    pub tempdir: tempfile::TempDir,
}

impl PipelineCtx {
    /// Create a new context with a tempdir using `prefix` (e.g. `"necom_rm_"`).
    ///
    /// Prints the `==> Paths` info block.
    pub fn new(prefix: &str) -> anyhow::Result<Self> {
        let curdir = std::env::current_dir()?;
        let necom = current_exe_string()?;
        let tempdir = tempfile::Builder::new().prefix(prefix).tempdir()?;
        let tempdir_str = tempdir
            .path()
            .to_str()
            .ok_or_else(|| anyhow::anyhow!("tempdir path is not utf-8"))?;

        run_cmd!(info "==> Paths")?;
        run_cmd!(info "    \"necom\"   = ${necom}")?;
        run_cmd!(info "    \"curdir\"  = ${curdir:?}")?;
        run_cmd!(info "    \"tempdir\" = ${tempdir_str}")?;

        Ok(Self { necom, tempdir })
    }

    /// Resolve `p` to an absolute path string.
    pub fn abs_path(&self, p: &str) -> anyhow::Result<String> {
        Ok(absolute_path(p)?.display().to_string())
    }

    /// Switch the current working directory into the tempdir.
    ///
    /// Returns a [`CwdGuard`] whose `Drop` restores the previous working
    /// directory, ensuring cleanup even when the pipeline errors out.
    pub fn enter(&self) -> anyhow::Result<CwdGuard> {
        let tempdir_str = self
            .tempdir
            .path()
            .to_str()
            .ok_or_else(|| anyhow::anyhow!("tempdir path is not utf-8"))?;
        run_cmd!(info "==> Switch to tempdir")?;
        CwdGuard::enter(tempdir_str)
    }
}

/// RAII guard that restores the working directory on drop.
pub struct CwdGuard {
    prev_dir: PathBuf,
}

impl CwdGuard {
    /// Change to `new_dir` and return a guard that restores the previous
    /// directory on drop.
    pub fn enter(new_dir: &str) -> anyhow::Result<Self> {
        let prev_dir = std::env::current_dir()?;
        std::env::set_current_dir(new_dir)?;
        Ok(Self { prev_dir })
    }
}

impl Drop for CwdGuard {
    fn drop(&mut self) {
        if let Err(e) = std::env::set_current_dir(&self.prev_dir) {
            log::warn!("failed to restore working directory: {}", e);
        }
    }
}

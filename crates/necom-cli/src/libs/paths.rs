//! Path helpers for command implementations.
//!
//! Resolving relative paths against the working directory and turning paths
//! into UTF-8 strings is a command-line concern: the library is given paths it
//! can use directly, so these live here rather than in the library.

use std::path::{Component, Path, PathBuf};

/// Return the current executable path as a UTF-8 string.
pub fn current_exe_string() -> anyhow::Result<String> {
    let exe = std::env::current_exe()?;
    exe.to_str()
        .map(|s| s.to_string())
        .ok_or_else(|| anyhow::anyhow!("current executable path is not UTF-8"))
}

/// Convert a path to a UTF-8 string slice.
pub fn path_to_str(path: &Path) -> anyhow::Result<&str> {
    path.to_str()
        .ok_or_else(|| anyhow::anyhow!("path is not UTF-8: {}", path.display()))
}

/// Resolve a path to an absolute, normalized path.
///
/// If the path is relative, it is resolved against the current working directory.
/// Components such as `.` and `..` are collapsed.
pub fn absolute_path<P: AsRef<Path>>(path: P) -> anyhow::Result<PathBuf> {
    let path = path.as_ref();
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    Ok(clean_path(&absolute))
}

fn clean_path(path: &Path) -> PathBuf {
    let mut cleaned = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => {
                cleaned.push(component.as_os_str());
            }
            Component::CurDir => {}
            Component::ParentDir => {
                if cleaned.as_os_str().is_empty() {
                    cleaned.push("..");
                } else if cleaned.components().count() == 1
                    && matches!(
                        cleaned.components().next(),
                        Some(Component::Prefix(_) | Component::RootDir)
                    )
                {
                    // Already at filesystem root or prefix; ignore `..`.
                } else if !cleaned.pop() {
                    cleaned.push("..");
                }
            }
            Component::Normal(name) => {
                cleaned.push(name);
            }
        }
    }
    if cleaned.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::absolute_path;

    #[test]
    fn absolute_path_resolves_relative_against_cwd() {
        let cwd = std::env::current_dir().unwrap();
        assert_eq!(
            absolute_path("data/../tree.nwk").unwrap(),
            cwd.join("tree.nwk")
        );
    }

    #[test]
    fn absolute_path_collapses_dot_and_dotdot() {
        let cwd = std::env::current_dir().unwrap();
        assert_eq!(absolute_path(".").unwrap(), cwd);
        assert_eq!(absolute_path("..").unwrap(), cwd.parent().unwrap());
    }

    #[test]
    fn absolute_path_leaves_absolute_paths_alone() {
        let cwd = std::env::current_dir().unwrap();
        let input = cwd.join("a").join("..").join("b");
        assert_eq!(absolute_path(&input).unwrap(), cwd.join("b"));
        assert_eq!(absolute_path(cwd.clone()).unwrap(), cwd);
    }

    #[test]
    fn absolute_path_reaches_a_normalized_path() {
        // The result must not carry `.` or `..` components on any platform.
        let p = absolute_path("x/./y/../z").unwrap();
        assert!(
            p.is_absolute(),
            "expected absolute path, got {}",
            p.display()
        );
        for component in p.components() {
            assert!(
                matches!(
                    component,
                    std::path::Component::Prefix(_)
                        | std::path::Component::RootDir
                        | std::path::Component::Normal(_)
                ),
                "unexpected component in {}: {:?}",
                p.display(),
                component
            );
        }
        assert_eq!(p.file_name().unwrap(), "z");
    }
}

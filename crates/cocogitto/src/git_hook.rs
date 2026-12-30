//! Run git hooks on Windows, where the kernel cannot interpret shebangs.
//!
//! A hook runs directly when it is a native executable. Otherwise its interpreter
//! is parsed from `#!`: `env` keeps its options and assignments, and missing
//! POSIX shells fall back to the shell shipped with Git for Windows.

use std::io;
use std::path::Path;
use std::process::{Command, ExitStatus};

use crate::git::error::Git2Error;

#[cfg(any(windows, test))]
mod shebang;
#[cfg(not(windows))]
mod unix;
#[cfg(windows)]
mod windows;

pub(crate) fn run_hook(hook_path: &Path, args: &[String]) -> Result<ExitStatus, Git2Error> {
    #[cfg(windows)]
    {
        windows::run_hook(hook_path, args)
    }

    #[cfg(not(windows))]
    {
        unix::run_hook(hook_path, args)
    }
}

/// git ignores hooks that are not set as executable, except on Windows.
pub(crate) fn is_executable(hook_path: &Path) -> bool {
    cfg!(windows) || which::which(hook_path).is_ok()
}

fn hook_spawn_error(hook_path: &Path, error: io::Error) -> Git2Error {
    Git2Error::GitHookSpawnFailed {
        path: hook_path.to_path_buf(),
        err: error,
    }
}

fn run_hook_command(mut command: Command, args: &[String]) -> io::Result<ExitStatus> {
    command.args(args).status()
}

#[cfg(test)]
mod git_hook_test {
    use crate::git::error::Git2Error;

    #[test]
    fn missing_hook_reports_hook_path() {
        // Arrange
        let dir = tempfile::tempdir().expect("temp dir should be created");
        let hook = dir.path().join("pre-commit");

        // Act
        let error = super::run_hook(&hook, &[]).expect_err("missing hook should fail");

        // Assert
        assert!(matches!(
            &error,
            Git2Error::GitHookSpawnFailed { path, .. } if path == &hook
        ));
        assert!(error.to_string().contains("pre-commit"));
    }

    #[cfg(unix)]
    #[test]
    fn hook_without_shebang_falls_back_to_sh() {
        use std::os::unix::fs::PermissionsExt;

        // Arrange
        let dir = tempfile::tempdir().expect("temp dir should be created");
        let hook = dir.path().join("pre-commit");
        std::fs::write(&hook, "test \"$1\" = passed\n").expect("hook should be written");
        let mut permissions = std::fs::metadata(&hook)
            .expect("hook metadata should be read")
            .permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(&hook, permissions).expect("hook should be executable");

        // Act
        let status = super::run_hook(&hook, &["passed".to_owned()]).expect("hook should run");

        // Assert
        assert!(status.success());
    }
}

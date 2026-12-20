use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use anyhow::Result;

use ::log::warn;
use conventional_commit_parser::commit::{CommitType, ConventionalCommit};
use conventional_commit_parser::parse_footers;
use once_cell::sync::Lazy;

use conventional::commit::{Commit, CommitConfig};
use conventional::version::IncrementCommand;
use error::BumpError;
use git::repository::Repository;

use settings::Settings;

use crate::git::error::{Git2Error, TagError};

use crate::git::tag::Tag;

pub mod command;
pub mod conventional;
pub mod error;
pub mod git;
pub mod hook;
pub mod log;
/// Settings module containing configuration structures and functions for Cocogitto
pub mod settings;
pub mod target;

pub const DEFAULT_CONFIG_PATH: &str = "cog.toml";
/// Config file location used when there is no `cog.toml` at the repository root.
pub const DOT_CONFIG_PATH: &str = ".config/cog.toml";
static CONFIG_PATH: OnceLock<String> = OnceLock::new();
static DEFAULT_CONFIG_PATH_STRING: Lazy<String> = Lazy::new(|| DEFAULT_CONFIG_PATH.to_owned());

/// The config path given with `--config`, or `cog.toml` when none was given.
pub fn get_config_path() -> &'static String {
    CONFIG_PATH.get().unwrap_or(&DEFAULT_CONFIG_PATH_STRING)
}

/// The config file to use for the repository in `repo_dir`, relative to it: the path given with
/// `--config` if any, otherwise `cog.toml`, or `.config/cog.toml` when only that one exists.
pub fn resolve_config_path(repo_dir: &Path) -> PathBuf {
    if let Some(path) = CONFIG_PATH.get() {
        return PathBuf::from(path);
    }

    if !repo_dir.join(DEFAULT_CONFIG_PATH).exists() && repo_dir.join(DOT_CONFIG_PATH).exists() {
        return PathBuf::from(DOT_CONFIG_PATH);
    }

    PathBuf::from(DEFAULT_CONFIG_PATH)
}

/// Check that the config file of the repository in the current directory, if any, is valid.
pub fn check_settings() -> Result<()> {
    if let Ok(repo) = Repository::open(".") {
        Settings::get(&repo)?;
    }
    Ok(())
}

pub fn set_config_path(path: String) {
    CONFIG_PATH
        .set(path)
        .expect("config path should not be set");
}

pub static SETTINGS: Lazy<Settings> = Lazy::new(|| {
    if let Ok(repo) = Repository::open(".") {
        let settings = Settings::get(&repo);
        if let Err(err) = settings.as_ref() {
            warn!("Failed to get config, falling back to default: {err}");
        }

        return settings.unwrap_or_default();
    }

    Settings::default()
});

// This cannot be carried by `Cocogitto` struct since we need it to be available in `Changelog`,
// `Commit` etc. Be sure that `CocoGitto::new` is called before using this  in order to bypass
// unwrapping in case of error.
pub static COMMITS_METADATA: Lazy<HashMap<CommitType, CommitConfig>> =
    Lazy::new(|| SETTINGS.load_commit_types());

#[derive(Debug)]
pub struct CocoGitto {
    repository: Repository,
}

pub enum CommitHook {
    PreCommit,
    PrepareCommitMessage(String),
    CommitMessage,
    PostCommit,
}

/// Build the command used to execute a git hook.
///
/// On Windows the kernel cannot interpret shebangs, so hooks are run through
/// the interpreter named in the shebang, or through a POSIX shell shipped with
/// Git when the hook has no shebang or uses a shell one. On Unix, shebang hooks
/// are executed directly and the kernel resolves the interpreter for us.
#[cfg(windows)]
fn git_hook_command(hook_path: &Path, first_line: &str) -> Result<Command, Git2Error> {
    if let Some(interpreter) = shebang_interpreter(first_line) {
        let tokens: Vec<&str> = interpreter.split_whitespace().collect();

        if tokens.is_empty() {
            return windows_shell_command(hook_path);
        }

        let file_name = Path::new(tokens[0])
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();

        if is_posix_shell(file_name) {
            return windows_shell_command(hook_path);
        }

        // `#!/usr/bin/env python3`: resolve `python3` from PATH.
        // `#!/usr/bin/env -S python3 -u`: skip flags, resolve `python3`, forward `-u`.
        let (interpreter_name, interpreter_args) = if file_name == "env" {
            let name_pos = tokens
                .iter()
                .skip(1)
                .position(|token| !token.starts_with('-'));

            match name_pos {
                Some(pos) => {
                    let idx = pos + 1;
                    (tokens[idx], &tokens[idx + 1..])
                }
                None => {
                    return Err(Git2Error::GitHookError(format!(
                        "Cannot run hook {}: shebang uses 'env' but no interpreter was specified",
                        hook_path.display()
                    )));
                }
            }
        } else {
            (file_name, &tokens[1..])
        };

        let resolved = which::which(interpreter_name).ok();

        if let Some(interpreter_path) = resolved {
            let mut command = Command::new(interpreter_path);
            command.args(interpreter_args);
            command.arg(hook_path);
            return Ok(command);
        }

        return Err(Git2Error::GitHookError(format!(
            "Cannot run hook {}: interpreter '{}' from shebang was not found on PATH",
            hook_path.display(),
            interpreter_name
        )));
    }

    // No shebang: run through the POSIX shell.
    windows_shell_command(hook_path)
}

#[cfg(not(windows))]
fn git_hook_command(hook_path: &Path, has_shebang: bool) -> Result<Command, Git2Error> {
    if has_shebang {
        return Ok(Command::new(hook_path));
    }

    let mut command = Command::new("sh");
    command.arg(hook_path);
    Ok(command)
}

/// Extract the interpreter path from a shebang line (`#!...`).
#[cfg(windows)]
fn shebang_interpreter(first_line: &str) -> Option<String> {
    first_line
        .strip_prefix("#!")
        .map(str::trim)
        .filter(|rest| !rest.is_empty())
        .map(str::to_owned)
}

/// Check whether the interpreter name is a POSIX shell.
#[cfg(windows)]
fn is_posix_shell(name: &str) -> bool {
    matches!(name, "sh" | "bash" | "zsh" | "ksh" | "dash")
}

/// Build a command that runs `hook_path` through the POSIX shell shipped with Git.
#[cfg(windows)]
fn windows_shell_command(hook_path: &Path) -> Result<Command, Git2Error> {
    if let Some(sh) = windows_shell() {
        let mut command = Command::new(sh);
        command.arg(hook_path);
        return Ok(command);
    }

    Err(Git2Error::GitHookError(
        "No POSIX shell found on Windows. Install Git for Windows or add sh.exe to PATH to run git hooks."
            .to_string(),
    ))
}

/// Path to a POSIX shell on Windows, resolved once and reused across hooks.
#[cfg(windows)]
static WINDOWS_SHELL: Lazy<Option<PathBuf>> = Lazy::new(windows_shell_resolve);

/// Resolve the POSIX shell path on Windows: first `sh` on PATH, then the
/// Git for Windows installation (`usr/bin/sh.exe` or `bin/sh.exe` next to `git`).
#[cfg(windows)]
fn windows_shell_resolve() -> Option<PathBuf> {
    if let Ok(sh) = which::which("sh") {
        return Some(sh);
    }

    let git = which::which("git").ok()?;
    shell_from_git_path(&git)
}

/// Look for `sh.exe` in the Git for Windows installation containing `git_path`
/// (the parent of the directory holding `git.exe`).
#[cfg(windows)]
fn shell_from_git_path(git_path: &Path) -> Option<PathBuf> {
    let git_root = git_path.parent().and_then(Path::parent)?;
    [
        git_root.join("usr").join("bin").join("sh.exe"),
        git_root.join("bin").join("sh.exe"),
    ]
    .into_iter()
    .find(|path| path.exists())
}

#[cfg(windows)]
fn windows_shell() -> Option<PathBuf> {
    WINDOWS_SHELL.clone()
}

impl CocoGitto {
    pub fn get_at(path: PathBuf) -> Result<Self> {
        let repository = Repository::open(&path)?;
        let _settings = Settings::get(&repository)?;
        let _changelog_path = settings::changelog_path();

        Ok(CocoGitto { repository })
    }

    pub fn get() -> Result<Self> {
        CocoGitto::get_at(std::env::current_dir()?)
    }

    pub fn get_committer(&self) -> Result<String, Git2Error> {
        self.repository.get_author()
    }

    /// Tries to get a commit message conforming to the Conventional Commit spec.
    /// If the commit message does _not_ conform, `None` is returned instead.
    pub fn get_conventional_message(
        commit_type: &str,
        scope: Option<String>,
        summary: String,
        body: Option<String>,
        footer: Option<String>,
        is_breaking_change: bool,
    ) -> Result<String> {
        // Ensure commit type is known
        let commit_type = CommitType::from(commit_type);

        // Ensure footers are correctly formatted
        let footers = match footer {
            Some(footers) => parse_footers(&footers)?,
            None => Vec::with_capacity(0),
        };

        let conventional_message = ConventionalCommit {
            commit_type,
            scope,
            body,
            footers,
            summary,
            is_breaking_change,
        }
        .to_string();

        // Validate the message
        conventional_commit_parser::parse(&conventional_message)?;

        Ok(conventional_message)
    }

    pub fn run_commit_hook(&self, hook: CommitHook) -> Result<(), Git2Error> {
        let git_dir = self.repository.get_git_dir();
        let repo_dir = self.repository.get_repo_dir().expect("git repository");
        let git_config = self.repository.0.config()?;
        let hooks_dir = git_config
            .get_string("core.hooksPath")
            .map(|path| repo_dir.join(path))
            .unwrap_or_else(|_| git_dir.join("hooks"));

        let edit_message = git_dir.join("COMMIT_EDITMSG");
        let edit_message = edit_message.to_string_lossy();

        let (hook_path, args) = match hook {
            CommitHook::PreCommit => (hooks_dir.join("pre-commit"), vec![]),
            CommitHook::PrepareCommitMessage(template) => (
                hooks_dir.join("prepare-commit-msg"),
                vec![edit_message.to_string(), template],
            ),
            CommitHook::CommitMessage => {
                (hooks_dir.join("commit-msg"), vec![edit_message.to_string()])
            }
            CommitHook::PostCommit => (hooks_dir.join("post-commit"), vec![]),
        };

        if hook_path.exists() {
            let file = File::open(&hook_path)?;
            let mut reader = io::BufReader::new(file);
            let mut first_line = String::new();
            reader.read_line(&mut first_line)?;

            #[cfg(windows)]
            let mut command = git_hook_command(&hook_path, &first_line)?;
            #[cfg(not(windows))]
            let mut command = git_hook_command(&hook_path, first_line.starts_with("#!"))?;

            let status = command
                .args(&args)
                .stdout(Stdio::inherit())
                .stdin(Stdio::inherit())
                .stderr(Stdio::inherit())
                .output()?
                .status;

            if !status.success() {
                return Err(Git2Error::GitHookNonZeroExit(status.code().unwrap_or(1)));
            }
        }

        Ok(())
    }

    pub fn prepare_edit_message_path(&self) -> PathBuf {
        self.repository.get_git_dir().join("COMMIT_EDITMSG")
    }

    // Currently only used in test to force rebuild the tag cache
    pub fn clear_cache(&self) {
        self.repository.get_cache().clear();
    }
}

#[cfg(test)]
pub mod test_helpers {
    use crate::git::repository::Repository;
    use cmd_lib::{run_cmd, run_fun};

    pub(crate) fn git_init_no_gpg() -> anyhow::Result<Repository> {
        run_cmd!(
            git init -b master;
            git config --local commit.gpgsign false;
        )?;

        Ok(Repository::open(".")?)
    }

    pub(crate) fn commit(message: &str) -> anyhow::Result<String> {
        Ok(run_fun!(
            git commit --allow-empty -q -m $message;
            git log --format=%H -n 1;
        )?)
    }

    pub(crate) fn git_tag(version: &str) -> anyhow::Result<()> {
        run_fun!(git tag $version;)?;
        Ok(())
    }

    pub(crate) fn mkdir(dirs: &[&str]) -> anyhow::Result<()> {
        for dir in dirs {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod config_path_test {
    use std::fs;
    use std::path::{Path, PathBuf};

    use sealed_test::prelude::*;
    use speculoos::prelude::*;

    use crate::{resolve_config_path, DEFAULT_CONFIG_PATH, DOT_CONFIG_PATH};

    #[sealed_test]
    fn resolve_config_path_defaults_to_root_config() {
        // Act
        let path = resolve_config_path(Path::new("."));

        // Assert
        assert_that!(path).is_equal_to(PathBuf::from(DEFAULT_CONFIG_PATH));
    }

    #[sealed_test]
    fn resolve_config_path_uses_dot_config_when_only_one() -> anyhow::Result<()> {
        // Arrange
        fs::create_dir(".config")?;
        fs::write(DOT_CONFIG_PATH, "")?;

        // Act
        let path = resolve_config_path(Path::new("."));

        // Assert
        assert_that!(path).is_equal_to(PathBuf::from(DOT_CONFIG_PATH));
        Ok(())
    }

    #[sealed_test]
    fn resolve_config_path_prefers_root_config() -> anyhow::Result<()> {
        // Arrange
        fs::write(DEFAULT_CONFIG_PATH, "")?;
        fs::create_dir(".config")?;
        fs::write(DOT_CONFIG_PATH, "")?;

        // Act
        let path = resolve_config_path(Path::new("."));

        // Assert
        assert_that!(path).is_equal_to(PathBuf::from(DEFAULT_CONFIG_PATH));
        Ok(())
    }
}

#[cfg(all(test, windows))]
mod windows_shell_test {
    use std::fs;

    use super::{shell_from_git_path, windows_shell};

    #[test]
    fn shell_from_git_path_finds_usr_bin_sh() {
        // Arrange
        let temp = tempfile::tempdir().expect("tempdir");
        let git_root = temp.path();
        let git_dir = git_root.join("cmd");
        fs::create_dir_all(&git_dir).expect("git dir");
        let git_exe = git_dir.join("git.exe");
        fs::write(&git_exe, "").expect("git.exe");
        let sh_dir = git_root.join("usr").join("bin");
        fs::create_dir_all(&sh_dir).expect("sh dir");
        let sh_exe = sh_dir.join("sh.exe");
        fs::write(&sh_exe, "").expect("sh.exe");

        // Act
        let resolved = shell_from_git_path(&git_exe);

        // Assert
        assert_eq!(resolved, Some(sh_exe));
    }

    #[test]
    fn shell_from_git_path_finds_bin_sh() {
        // Arrange
        let temp = tempfile::tempdir().expect("tempdir");
        let git_root = temp.path();
        let git_dir = git_root.join("cmd");
        fs::create_dir_all(&git_dir).expect("git dir");
        let git_exe = git_dir.join("git.exe");
        fs::write(&git_exe, "").expect("git.exe");
        let sh_dir = git_root.join("bin");
        fs::create_dir_all(&sh_dir).expect("sh dir");
        let sh_exe = sh_dir.join("sh.exe");
        fs::write(&sh_exe, "").expect("sh.exe");

        // Act
        let resolved = shell_from_git_path(&git_exe);

        // Assert
        assert_eq!(resolved, Some(sh_exe));
    }

    #[test]
    fn shell_from_git_path_returns_none_when_no_sh() {
        // Arrange
        let temp = tempfile::tempdir().expect("tempdir");
        let git_root = temp.path();
        let git_dir = git_root.join("cmd");
        fs::create_dir_all(&git_dir).expect("git dir");
        let git_exe = git_dir.join("git.exe");
        fs::write(&git_exe, "").expect("git.exe");

        // Act
        let resolved = shell_from_git_path(&git_exe);

        // Assert
        assert_eq!(resolved, None);
    }

    #[test]
    fn windows_shell_is_resolved_from_git() {
        // Arrange
        let sh = windows_shell();

        // Act
        let sh = sh.expect("sh should be resolvable on Windows via Git for Windows");

        // Assert
        assert!(
            sh.is_file(),
            "resolved shell should exist on disk: {}",
            sh.display()
        );
        assert_eq!(
            sh.file_name().and_then(|name| name.to_str()),
            Some("sh.exe")
        );
    }
}

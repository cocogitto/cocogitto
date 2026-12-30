use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::Result;

use ::log::warn;
use conventional_commit_parser::commit::{CommitType, ConventionalCommit};
use conventional_commit_parser::parse_footers;
use once_cell::sync::Lazy;

use conventional::commit::Commit;
use conventional::version::IncrementCommand;
use error::BumpError;
use git::repository::Repository;

use cocogitto_settings::{CommitConfig, Settings};

use crate::git::error::{Git2Error, TagError};

use crate::git::tag::Tag;

pub mod command;
pub mod conventional;
pub mod error;
pub mod git;
mod git_hook;
pub mod hook;
pub mod log;
pub mod target;

/// Check that the config file of the repository in the current directory, if any, is valid.
pub fn check_settings() -> Result<()> {
    if let Ok(repo) = Repository::open(".") {
        Settings::get(&repo)?;
    }
    Ok(())
}

impl TryFrom<&Repository> for Settings {
    type Error = cocogitto_settings::SettingError;

    fn try_from(repo: &Repository) -> Result<Self, Self::Error> {
        match repo.get_repo_dir() {
            Some(repo_path) => Settings::try_from(repo_path),
            None => Ok(Settings::default()),
        }
    }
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

impl CocoGitto {
    pub fn get_at(path: PathBuf) -> Result<Self> {
        let repository = Repository::open(&path)?;
        let _settings = Settings::get(&repository)?;
        let _changelog_path = SETTINGS.changelog_path();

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
        let hooks_dir = if git_config.get_entry("core.hooksPath").is_ok() {
            // `get_path` expands a leading `~/`, as git does
            repo_dir.join(git_config.get_path("core.hooksPath")?)
        } else {
            // Linked worktrees share the hooks of the main one
            self.repository.0.commondir().join("hooks")
        };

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

        if hook_path.exists() && git_hook::is_executable(&hook_path) {
            let status = git_hook::run_hook(&hook_path, &args)?;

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
mod settings_test {
    use std::fs;

    use conventional_commit_parser::commit::CommitType;
    use sealed_test::prelude::*;
    use speculoos::prelude::*;

    use super::{Settings, COMMITS_METADATA};
    use crate::git::repository::Repository;
    use crate::test_helpers::git_init_no_gpg;

    #[sealed_test]
    fn should_disable_default_commit_type() -> anyhow::Result<()> {
        git_init_no_gpg()?;
        let settings = r#"
[commit_types]
feat = {}
"#;

        fs::write("cog.toml", settings)?;
        let repo = Repository::open(".")?;
        let _settings = Settings::get(&repo)?;
        assert_that!(COMMITS_METADATA.keys()).does_not_contain(&CommitType::Feature);
        assert_that!(COMMITS_METADATA.keys()).contains(&CommitType::BugFix);
        Ok(())
    }

    #[sealed_test]
    fn should_load_summary_rules_settings() -> anyhow::Result<()> {
        // Arrange
        git_init_no_gpg()?;
        let settings = r#"
disallow_trailing_whitespace = true
description_case = "uppercase"
"#;
        fs::write("cog.toml", settings)?;

        // Act
        let repo = Repository::open(".")?;
        let settings = Settings::get(&repo)?;

        // Assert
        assert_that!(settings.disallow_trailing_whitespace).is_true();
        assert_that!(settings.description_case)
            .is_equal_to(Some(cocogitto_settings::DescriptionCase::Uppercase));
        Ok(())
    }
}

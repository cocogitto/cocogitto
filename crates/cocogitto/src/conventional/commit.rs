use std::cmp::Ordering;
use std::fmt::{self, Formatter};

pub use crate::conventional::error::ConventionalCommitError;
use crate::{COMMITS_METADATA, SETTINGS};
use chrono::{DateTime, NaiveDateTime, Utc};
use colored::*;
use conventional_commit_parser::commit::ConventionalCommit;
use git2::Commit as Git2Commit;
use log::info;
use serde::{Deserialize, Serialize};

#[derive(Debug, Eq, PartialEq)]
pub struct Commit {
    pub oid: String,
    pub conventional: ConventionalCommit,
    pub author: String,
    pub date: NaiveDateTime,
}
/// # CommitConfig
/// Configurations to create new conventional commit types or override behaviors of the existing ones.
#[cfg_attr(feature = "docgen", derive(cog_schemars::JsonSchema))]
#[derive(Debug, Deserialize, Serialize, Clone, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CommitConfig {
    /// Define the title used in generated changelog for this commit type.
    pub changelog_title: Option<String>,
    /// Do not display this commit type in changelogs.
    #[serde(default)]
    pub omit_from_changelog: Option<bool>,
    /// Allow for this commit type to bump the minor version.
    #[serde(default)]
    pub bump_minor: Option<bool>,
    /// Allow for this commit type to bump the patch version.
    #[serde(default)]
    pub bump_patch: Option<bool>,
    /// Specify a sort order attribute for this commit type.
    #[serde(default)]
    pub order: Option<u32>,
}

impl CommitConfig {
    pub(crate) fn new(changelog_title: &str) -> Self {
        CommitConfig {
            changelog_title: Some(changelog_title.to_string()),
            omit_from_changelog: Some(false),
            bump_minor: Some(false),
            bump_patch: Some(false),
            order: Some(0),
        }
    }

    pub(crate) fn merge(self, other: CommitConfig) -> CommitConfig {
        if other.none() {
            return other;
        }

        CommitConfig {
            changelog_title: other.changelog_title.or(self.changelog_title),
            omit_from_changelog: other.omit_from_changelog.or(self.omit_from_changelog),
            bump_minor: other.bump_minor.or(self.bump_minor),
            bump_patch: other.bump_patch.or(self.bump_patch),
            order: other.order.or(self.order),
        }
    }

    pub(crate) fn with_minor_bump(mut self) -> Self {
        self.bump_minor = Some(true);
        self
    }

    pub(crate) fn with_patch_bump(mut self) -> Self {
        self.bump_patch = Some(true);
        self
    }

    pub(crate) fn with_order(mut self, order: u32) -> Self {
        self.order = Some(order);
        self
    }

    pub(crate) fn omit_from_changelog(&self) -> bool {
        self.omit_from_changelog.unwrap_or_default()
    }

    pub(crate) fn bump_minor(&self) -> bool {
        self.bump_minor.unwrap_or_default()
    }

    pub(crate) fn bump_patch(&self) -> bool {
        self.bump_patch.unwrap_or_default()
    }

    pub(crate) fn none(&self) -> bool {
        self.bump_patch.is_none()
            && self.omit_from_changelog.is_none()
            && self.bump_minor.is_none()
            && self.changelog_title.is_none()
    }
}

impl Commit {
    pub(crate) fn from_git_commit(
        commit: &Git2Commit,
    ) -> Result<Self, Box<ConventionalCommitError>> {
        let oid = commit.id().to_string();

        let commit = commit.to_owned();
        let date = DateTime::from_timestamp(commit.time().seconds(), 0)
            .expect("valid commit date")
            .naive_utc();
        let message = commit.message();
        let git2_message = message.unwrap().to_owned();
        let author = commit.author().name().unwrap_or("").to_string();

        let message = git2_message.trim_end().trim_start();
        let conventional_commit = conventional_commit_parser::parse(message);

        match conventional_commit {
            Ok(message) => {
                let commit = Commit {
                    oid,
                    conventional: message,
                    author,
                    date,
                };

                if let (Some(scopes), Some(scope)) =
                    (&SETTINGS.commit_scopes(), &commit.conventional.scope)
                {
                    if !scopes.contains(scope) {
                        return Err(Box::new(ConventionalCommitError::CommitScopeNotDefined {
                            oid: commit.oid.to_string(),
                            summary: format_summary(&commit.conventional),
                            scope: scope.to_string(),
                            author: commit.author,
                        }));
                    }
                }

                match &COMMITS_METADATA.get(&commit.conventional.commit_type) {
                    Some(_) => {
                        check_summary_rules(
                            summary_line(&git2_message),
                            &commit.conventional,
                            &commit.oid,
                            &commit.author,
                        )?;
                        Ok(commit)
                    }
                    None => Err(Box::new(ConventionalCommitError::CommitTypeNotAllowed {
                        oid: commit.oid.to_string(),
                        summary: format_summary(&commit.conventional),
                        commit_type: commit.conventional.commit_type.to_string(),
                        author: commit.author,
                    })),
                }
            }
            Err(cause) => {
                let message = git2_message.trim_end();
                let summary = Commit::short_summary_from_str(message);
                Err(Box::new(ConventionalCommitError::CommitFormat {
                    oid,
                    summary,
                    author,
                    cause,
                }))
            }
        }
    }

    pub(crate) fn shorthand(&self) -> &str {
        if self.oid != "not committed" {
            &self.oid[0..6]
        } else {
            &self.oid
        }
    }

    pub(crate) fn should_omit(&self) -> bool {
        COMMITS_METADATA
            .get(&self.conventional.commit_type)
            .is_some_and(|config| config.omit_from_changelog() && !self.is_major_bump())
    }

    pub(crate) fn is_major_bump(&self) -> bool {
        self.conventional.is_breaking_change
    }

    pub(crate) fn is_minor_bump(&self) -> bool {
        let Some(commit_config) = COMMITS_METADATA.get(&self.conventional.commit_type) else {
            return false;
        };

        commit_config.bump_minor()
    }

    pub(crate) fn is_patch_bump(&self) -> bool {
        let Some(commit_config) = COMMITS_METADATA.get(&self.conventional.commit_type) else {
            return false;
        };

        commit_config.bump_patch()
    }

    pub fn get_log(&self) -> String {
        let summary = &self.conventional.summary;
        let message_display = Commit::short_summary_from_str(summary).yellow();
        let author_format = "Author:".green().bold();
        let type_format = "Type:".green().bold();
        let scope_format = "Scope:".green().bold();
        let breaking_change = self.format_breaking_change();
        let now = Utc::now().naive_utc();
        let elapsed = now - self.date;
        let elapsed = if elapsed.num_weeks() > 0 {
            let week = if elapsed.num_weeks() == 1 {
                "week"
            } else {
                "weeks"
            };
            format!("{} {} ago", elapsed.num_weeks(), week)
        } else if elapsed.num_days() > 0 {
            let day = if elapsed.num_days() == 1 {
                "day"
            } else {
                "days"
            };
            format!("{} {} ago", elapsed.num_days(), day)
        } else if elapsed.num_hours() > 0 {
            let hour = if elapsed.num_hours() == 1 {
                "hour"
            } else {
                "hours"
            };
            format!("{} {} ago", elapsed.num_hours(), hour)
        } else if elapsed.num_minutes() > 0 {
            let minute = if elapsed.num_minutes() == 1 {
                "minute"
            } else {
                "minutes"
            };
            format!("{} {} ago", elapsed.num_minutes(), minute)
        } else if elapsed.num_seconds() > 0 {
            let second = if elapsed.num_seconds() == 1 {
                "second"
            } else {
                "seconds"
            };
            format!("{} {} ago", elapsed.num_seconds(), second)
        } else {
            "now".to_string()
        };

        format!(
            "{}{} ({}) - {}\n\t{} {}\n\t{} {}\n\t{} {}\n",
            breaking_change,
            message_display,
            self.shorthand().bold(),
            elapsed,
            author_format,
            self.author,
            type_format,
            self.conventional.commit_type,
            scope_format,
            self.conventional.scope.as_deref().unwrap_or("none"),
        )
    }

    fn format_breaking_change(&self) -> String {
        if self.conventional.is_breaking_change {
            format!("{} - ", "BREAKING CHANGE".red().bold())
        } else {
            "".to_string()
        }
    }

    fn short_summary_from_str(summary: &str) -> String {
        if summary.len() > 80 {
            // display a maximum of 80 char (77 char + ...)
            let message = summary.chars().take(77).collect::<String>();
            format!("{}{}", message, "...")
        } else {
            summary.to_string()
        }
    }
}

impl fmt::Display for Commit {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.get_log())
    }
}

impl PartialOrd for Commit {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Commit {
    fn cmp(&self, other: &Self) -> Ordering {
        self.conventional.scope.cmp(&other.conventional.scope)
    }
}

pub fn verify(
    author: Option<String>,
    message: &str,
    ignore_merge_commit: bool,
    ignore_fixup_commit: bool,
) -> Result<(), Box<ConventionalCommitError>> {
    // Strip away comments from git message before parsing
    let msg: String = message
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .collect::<Vec<&str>>()
        .join("\n");

    let first_line = summary_line(&msg);
    let msg = msg.trim();

    if (msg.starts_with("Merge ") || msg.starts_with("Pull request")) && ignore_merge_commit {
        info!("{}", "Merge commit was ignored".yellow());
        return Ok(());
    }

    if msg.starts_with("fixup!") && ignore_fixup_commit {
        info!("{}", "fixup! commit was ignored".yellow());
        return Ok(());
    }

    if msg.starts_with("amend!") && ignore_fixup_commit {
        info!("{}", "amend! commit was ignored".yellow());
        return Ok(());
    }

    if msg.starts_with("squash!") && ignore_fixup_commit {
        info!("{}", "squash! commit was ignored".yellow());
        return Ok(());
    }

    let commit = conventional_commit_parser::parse(msg);

    match commit {
        Ok(commit) => {
            // An empty `scopes` vector means no scopes are allowed, causing an `Err` to always be returned.
            // If `scopes` is not provided, the scope check is skipped.
            if let (Some(scopes), Some(scope)) = (&SETTINGS.commit_scopes(), &commit.scope) {
                if !scopes.contains(scope) {
                    return Err(Box::new(ConventionalCommitError::CommitScopeNotDefined {
                        oid: NOT_COMMITTED.to_string(),
                        summary: format_summary(&commit),
                        scope: commit.scope.unwrap_or_else(|| "Unknown".to_string()),
                        author: author.unwrap_or_else(|| "Unknown".to_string()),
                    }));
                }
            }
            match &COMMITS_METADATA.get(&commit.commit_type) {
                Some(_) => {
                    let author = author.unwrap_or_else(|| "Unknown".to_string());
                    check_summary_rules(first_line, &commit, NOT_COMMITTED, &author)?;
                    info!(
                        "{}",
                        Commit {
                            oid: NOT_COMMITTED.to_string(),
                            conventional: commit,
                            date: Utc::now().naive_utc(),
                            author,
                        }
                    );
                    Ok(())
                }
                None => Err(Box::new(ConventionalCommitError::CommitTypeNotAllowed {
                    oid: NOT_COMMITTED.to_string(),
                    summary: format_summary(&commit),
                    commit_type: commit.commit_type.to_string(),
                    author: author.unwrap_or_else(|| "Unknown".to_string()),
                })),
            }
        }
        Err(err) => Err(Box::new(ConventionalCommitError::ParseError(err))),
    }
}

pub(crate) const NOT_COMMITTED: &str = "not committed";

/// The first line of a commit message, leading blank lines excluded.
pub(crate) fn summary_line(message: &str) -> &str {
    message.trim_start().lines().next().unwrap_or_default()
}

/// Check the summary rules enabled in the settings: no trailing whitespace on the summary line
/// and the case of the description's first letter.
pub(crate) fn check_summary_rules(
    summary_line: &str,
    commit: &ConventionalCommit,
    oid: &str,
    author: &str,
) -> Result<(), Box<ConventionalCommitError>> {
    if SETTINGS.disallow_trailing_whitespace && summary_line.ends_with(char::is_whitespace) {
        return Err(Box::new(ConventionalCommitError::TrailingWhitespace {
            oid: oid.to_string(),
            summary: summary_line.to_string(),
            author: author.to_string(),
        }));
    }

    if let Some(case) = SETTINGS.description_case {
        if !case.matches(&commit.summary) {
            let suggestion = ConventionalCommit {
                summary: case.apply(&commit.summary),
                ..commit.clone()
            };
            return Err(Box::new(ConventionalCommitError::DescriptionCase {
                oid: oid.to_string(),
                summary: format_summary(commit),
                author: author.to_string(),
                case,
                suggestion: format_summary(&suggestion),
            }));
        }
    }

    Ok(())
}

pub(crate) fn format_summary(commit: &ConventionalCommit) -> String {
    match &commit.scope {
        None => format!("{}: {}", commit.commit_type, commit.summary,),
        Some(scope) => {
            format!("{}({}): {}", commit.commit_type, scope, commit.summary,)
        }
    }
}

#[cfg(test)]
mod test {
    use crate::conventional::commit::{
        check_summary_rules, format_summary, summary_line, verify, Commit, CommitConfig,
    };

    use crate::test_helpers::{commit, git_init_no_gpg};
    use crate::Repository;
    use anyhow::Result;
    use chrono::DateTime;
    use conventional_commit_parser::commit::{CommitType, ConventionalCommit, Footer, Separator};
    use git2::Oid;
    use indoc::indoc;
    use sealed_test::prelude::*;
    use speculoos::prelude::*;

    #[test]
    fn should_map_conventional_commit_message_to_struct() {
        // Arrange
        let message = "feat(database): add postgresql driver";

        // Act
        let commit = conventional_commit_parser::parse(message);

        // Assert
        let commit = commit.unwrap();
        assert_that!(commit.commit_type).is_equal_to(CommitType::Feature);
        assert_that!(commit.scope).is_equal_to(Some("database".to_owned()));
        assert_that!(commit.summary).is_equal_to("add postgresql driver".to_owned());
        assert_that!(commit.is_breaking_change).is_false();
        assert_that!(commit.body).is_none();
        assert_that!(commit.footers).is_empty();
    }

    #[test]
    fn should_map_conventional_commit_message_with_multiple_scope_to_struct() {
        // Arrange
        let message = indoc!(
            "feat(database): add postgresql driver

            The body

            footer: 123
            footer2 #456"
        );

        // Act
        let commit = conventional_commit_parser::parse(message);

        // Assert
        let commit = commit.unwrap();
        assert_that!(commit.commit_type).is_equal_to(CommitType::Feature);
        assert_that!(commit.scope).is_equal_to(Some("database".to_owned()));
        assert_that!(commit.summary).is_equal_to("add postgresql driver".to_owned());
        assert_that!(commit.is_breaking_change).is_false();
        assert_that!(commit.body)
            .is_some()
            .is_equal_to("The body".to_string());
        assert_that!(commit.footers).is_equal_to(vec![
            Footer {
                token: "footer".to_string(),
                content: "123".to_string(),
                ..Default::default()
            },
            Footer {
                token: "footer2".to_string(),
                content: "456".to_string(),
                token_separator: Separator::Hash,
            },
        ]);

        assert_that!(commit.to_string()).is_equal_to(message.to_string())
    }

    #[test]
    fn should_verify_message_ok() {
        // Arrange
        let message = "feat(database): add postgresql driver";

        // Act
        let result = verify(Some("toml".into()), message, false, false);

        // Assert
        assert_that!(result).is_ok();
    }

    #[test]
    fn should_verify_message_with_comments_ok() {
        // Arrange
        let message = indoc!(
            "# testing a commit with a comment
            feat(database): add postgresql driver

            # Enter message body here
            The body"
        );

        // Act
        let result = verify(Some("toml".into()), message, false, false);

        // Assert
        assert_that!(result).is_ok();
    }

    #[test]
    fn should_verify_message_err() {
        // Arrange
        let message = "feat add postgresql driver";

        // Act
        let result = verify(Some("toml".into()), message, false, false);

        // Assert
        assert_that!(result).is_err();
    }

    #[test]
    fn verify_with_unknown_commit_type_fails() {
        // Arrange
        let message = "post: add postgresql driver";

        // Act
        let result = verify(Some("toml".into()), message, false, false);

        // Assert
        assert_that!(result).is_err();
    }

    #[test]
    fn verify_with_comment_and_trailing_whitespace_succeeds() -> Result<()> {
        let message = indoc!(
            "fix: test

            # Please enter the commit message for your changes. Lines starting
            # with '#' will be ignored, and an empty message aborts the commit.
            #
            # On branch master
            # Changes to be committed:
            #       modified:   file
            #
            "
        );

        let outcome = verify(None, message, false, false);

        assert_that!(outcome).is_ok();
        Ok(())
    }

    #[test]
    fn should_format_summary() {
        // Arrange
        let commit = Commit {
            oid: "1234567".to_string(),
            conventional: ConventionalCommit {
                commit_type: CommitType::BugFix,
                scope: Some("scope".to_string()),
                summary: "this is the message".to_string(),
                body: None,
                footers: vec![],
                is_breaking_change: false,
            },

            author: "".to_string(),
            date: DateTime::from_timestamp(0, 0).unwrap().naive_utc(),
        };

        // Act
        let summary = format_summary(&commit.conventional);

        // Assert
        assert_that!(summary).is_equal_to("fix(scope): this is the message".to_string());
    }

    #[test]
    fn format_summary_without_scope() {
        // Arrange
        let commit = Commit {
            oid: "1234567".to_string(),
            conventional: ConventionalCommit {
                commit_type: CommitType::BugFix,
                scope: None,
                summary: "this is the message".to_string(),
                body: None,
                footers: vec![],
                is_breaking_change: false,
            },

            author: "".to_string(),
            date: DateTime::from_timestamp(0, 0).unwrap().naive_utc(),
        };

        // Act
        let summary = format_summary(&commit.conventional);

        // Assert
        assert_that!(summary).is_equal_to("fix: this is the message".to_string());
    }

    #[test]
    fn should_toggle_changelog_omission() {
        // Arrange
        let mut config = CommitConfig::new("Omittable Changes");

        // Assert
        assert!(
            !&config.omit_from_changelog(),
            "expected CommitConfig::omit_from_changelog to be falsy unless explicitly set"
        );

        // Act
        config.omit_from_changelog = Some(true);

        // Assert
        assert!(
            &config.omit_from_changelog(),
            "CommitConfig::omit_from_changelog should be truthy after calling CommitConfig::omit"
        );

        // Act
        config.omit_from_changelog = Some(false);

        // Assert
        assert!(
            !&config.omit_from_changelog(),
            "CommitConfig::omit_from_changelog should be falsy after calling CommitConfig::include"
        );
    }

    #[sealed_test]
    fn should_map_conventional_commit() -> Result<()> {
        // Arrange
        let repo = git_init_no_gpg()?;
        let oid = commit("feat: a commit")?;
        let oid = Oid::from_str(&oid).unwrap();
        let commit = repo.0.find_commit(oid).expect("Unable to find commit");

        // Act
        let commit = Commit::from_git_commit(&commit);

        // Assert
        assert_that!(commit).is_ok();
        Ok(())
    }

    #[sealed_test]
    fn map_conventional_commit_should_fail_with_invalid_type() -> Result<()> {
        // Arrange
        let repo = git_init_no_gpg()?;
        let oid_str = commit("toto: a commit")?;
        let oid = Oid::from_str(&oid_str).unwrap();
        let commit = repo.0.find_commit(oid).expect("Unable to find commit");

        // Act
        let commit = Commit::from_git_commit(&commit);

        // Assert
        assert_that!(commit).is_err();
        Ok(())
    }

    #[sealed_test]
    fn map_conventional_commit_should_fail() -> Result<()> {
        // Arrange
        let repo = git_init_no_gpg()?;
        let oid_str = commit("a commit")?;
        let oid = Oid::from_str(&oid_str).unwrap();
        let _ = Repository::open(".").unwrap();
        let commit = repo.0.find_commit(oid).expect("Unable to find commit");

        // Act
        let commit = Commit::from_git_commit(&commit);

        // Assert
        assert_that!(commit).is_err();
        Ok(())
    }

    #[test]
    fn summary_line_skips_leading_blank_lines_and_keeps_trailing_whitespace() {
        // Arrange
        let message = "\n\nfeat: add login \n\nbody";

        // Act
        let line = summary_line(message);

        // Assert
        assert_that!(line).is_equal_to("feat: add login ");
    }

    #[test]
    fn summary_line_ignores_crlf_line_ending() {
        // Arrange
        let message = "feat: add login\r\n\r\nbody";

        // Act
        let line = summary_line(message);

        // Assert
        assert_that!(line).is_equal_to("feat: add login");
    }

    #[test]
    fn summary_rules_pass_with_default_settings() {
        // Arrange
        let commit = conventional_commit_parser::parse("feat: Add login ").expect("valid commit");

        // Act
        let result = check_summary_rules("feat: Add login ", &commit, "not committed", "");

        // Assert
        assert_that!(result).is_ok();
    }
}

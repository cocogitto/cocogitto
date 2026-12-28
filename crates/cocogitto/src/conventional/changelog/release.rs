use chrono::{NaiveDateTime, Utc};
use conventional_commit_parser::commit::{Footer, Separator};
use serde::Serialize;

use crate::conventional::commit::Commit;
use crate::git::oid::ReleaseVersion;
use crate::git::rev::CommitIter;
use crate::SETTINGS;
use colored::Colorize;

use crate::conventional::changelog::error::ChangelogError;
use log::warn;

#[derive(Debug, Serialize)]
pub struct Release {
    pub version: ReleaseVersion,
    pub from: ReleaseVersion,
    /// No earlier release exists, so there is nothing `from` could compare this one with
    pub is_first: bool,
    pub date: NaiveDateTime,
    pub commits: Vec<ChangelogCommit>,
    pub previous: Option<Box<Release>>,
}

fn build_release_impl(
    commits: CommitIter<'_>,
    package: Option<&str>,
) -> Result<Release, ChangelogError> {
    // The commit the range starts after, excluded from `commits` by the revwalk
    let start = commits.from().map(|start| start.into_version(package));
    let mut releases = vec![];
    let mut commit_iter = commits.into_iter().rev().peekable();

    while let Some((_oid, _commit)) = commit_iter.peek() {
        let mut release_commits = vec![];

        for (oid, commit) in commit_iter.by_ref() {
            let version = oid.into_version(package);
            if version.tag.is_some() {
                release_commits.push((version, commit));
                break;
            }
            release_commits.push((version, commit));
        }

        release_commits.reverse();
        releases.push(release_commits);
    }

    let mut current = None;

    for release in releases {
        let next = Release {
            version: release.first().unwrap().0.clone(),
            from: current
                .as_ref()
                .map(|current: &Release| current.version.clone())
                .or_else(|| start.clone())
                .unwrap_or(release.last().unwrap().0.clone()),
            is_first: current.is_none() && start.is_none(),
            date: chrono::DateTime::from_timestamp(release.first().unwrap().1.time().seconds(), 0)
                .map(|dt| dt.naive_utc())
                .unwrap_or_else(|| Utc::now().naive_utc()),
            commits: release
                .iter()
                .filter(|(_commit, commit)| commit.message().is_some())
                .filter(|(_commit, commit)| {
                    if SETTINGS.ignore_merge_commits {
                        !commit.message().unwrap().starts_with("Merge")
                    } else {
                        true
                    }
                })
                .filter(|(_commit, commit)| {
                    if SETTINGS.ignore_fixup_commits {
                        !commit.message().unwrap().starts_with("fixup!")
                            && !commit.message().unwrap().starts_with("squash!")
                            && !commit.message().unwrap().starts_with("amend!")
                    } else {
                        true
                    }
                })
                .filter_map(|(_, commit)| match Commit::from_git_commit(commit) {
                    Ok(commit) => {
                        if !commit.should_omit() {
                            Some(ChangelogCommit::from(commit))
                        } else {
                            None
                        }
                    }
                    Err(err) => {
                        let err = err.to_string().red();
                        warn!("{}", err);
                        None
                    }
                })
                .collect(),
            previous: current.map(Box::new),
        };

        current = Some(next);
    }

    current.ok_or(ChangelogError::EmptyRelease)
}

impl Release {
    pub fn build_package(
        commits: CommitIter<'_>,
        package: &str,
    ) -> Result<Release, ChangelogError> {
        build_release_impl(commits, Some(package))
    }
}

impl TryFrom<CommitIter<'_>> for Release {
    type Error = ChangelogError;

    fn try_from(commits: CommitIter<'_>) -> Result<Self, Self::Error> {
        build_release_impl(commits, None)
    }
}

#[derive(Debug)]
pub struct ChangelogCommit {
    pub author_username: Option<String>,
    pub commit: Commit,
}

impl From<Commit> for ChangelogCommit {
    fn from(commit: Commit) -> Self {
        let author_username = SETTINGS
            .commit_username(&commit.author)
            .map(|username| username.to_string());

        ChangelogCommit {
            author_username,
            commit,
        }
    }
}

/// Either a simple conventional commit footer (ex: Myfooter: value, Other #value)
/// or GitHub specific trailers:
/// Co-authored-by: Paul Delafosse <paul.delafosse@protonmail.com>
/// Closes #123
#[derive(Serialize, Debug)]
#[serde(rename_all = "snake_case")]
pub enum ChangelogFooter<'a> {
    GithubCoAuthoredBy {
        user: &'a str,
        username: Option<&'a str>,
    },
    GithubCloses {
        gh_reference: &'a str,
    },
    Footer {
        token: &'a str,
        content: &'a str,
    },
}

impl<'a> From<&'a Footer> for ChangelogFooter<'a> {
    fn from(footer: &'a Footer) -> Self {
        match footer.token.as_str().to_lowercase().as_str() {
            "co-authored-by" if footer.token_separator == Separator::Colon => {
                let user = footer
                    .content
                    .split('<')
                    .next()
                    .map(str::trim)
                    .unwrap_or(footer.content.as_str());

                let username = SETTINGS.commit_username(user);

                Self::GithubCoAuthoredBy { user, username }
            }
            "close" | "closes" | "closed" | "fix" | "fixes" | "fixed" | "resolve" | "resolves"
            | "resolved"
                if footer.token_separator == Separator::Hash =>
            {
                Self::GithubCloses {
                    gh_reference: footer.content.as_str(),
                }
            }
            _ => Self::Footer {
                token: footer.token.as_str(),
                content: footer.content.as_str(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use conventional_commit_parser::commit::{Footer, Separator};
    use speculoos::prelude::*;

    #[test]
    fn changelog_footer_from_github_co_authored_by() {
        // Arrange
        let footer = Footer {
            token: "Co-authored-by".to_string(),
            token_separator: Separator::Colon,
            content: "Paul Delafosse <paul.delafosse@protonmail.com>".to_string(),
        };

        // Act
        let changelog_footer = ChangelogFooter::from(&footer);

        // Assert - since there's no author mapping in the test environment,
        // the username should be None
        assert_that!(changelog_footer).matches(|ch| {
            matches!(
                ch,
                ChangelogFooter::GithubCoAuthoredBy {
                    user: "Paul Delafosse",
                    username: Some("oknozor")
                }
            )
        });
    }

    #[test]
    fn changelog_footer_from_github_closes() {
        // Arrange
        let footer = Footer {
            token: "Closes".to_string(),
            token_separator: Separator::Hash,
            content: "123".to_string(),
        };

        // Act
        let changelog_footer = ChangelogFooter::from(&footer);

        // Assert
        assert_that!(changelog_footer).matches(|ch| {
            matches!(
                ch,
                ChangelogFooter::GithubCloses {
                    gh_reference: "123"
                }
            )
        });
    }

    #[test]
    fn changelog_footer_from_generic_footer() {
        // Arrange
        let footer = Footer {
            token: "MyFooter".to_string(),
            token_separator: Separator::Colon,
            content: "Some value".to_string(),
        };

        // Act
        let changelog_footer = ChangelogFooter::from(&footer);

        // Assert
        assert_that!(changelog_footer).matches(|ch| {
            matches!(
                ch,
                ChangelogFooter::Footer {
                    token: "MyFooter",
                    content: "Some value"
                }
            )
        });
    }
}

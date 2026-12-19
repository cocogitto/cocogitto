use serde::{Deserialize, Serialize};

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
    /// Create a new commit type configuration with the given changelog title.
    pub fn new(changelog_title: &str) -> Self {
        CommitConfig {
            changelog_title: Some(changelog_title.to_string()),
            omit_from_changelog: Some(false),
            bump_minor: Some(false),
            bump_patch: Some(false),
            order: Some(0),
        }
    }

    /// Merge this default configuration with a custom one, keeping custom values where set.
    pub fn merge(self, other: CommitConfig) -> CommitConfig {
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

    /// Allow this commit type to bump the minor version.
    pub fn with_minor_bump(mut self) -> Self {
        self.bump_minor = Some(true);
        self
    }

    /// Allow this commit type to bump the patch version.
    pub fn with_patch_bump(mut self) -> Self {
        self.bump_patch = Some(true);
        self
    }

    /// Set the changelog order for this commit type.
    pub fn with_order(mut self, order: u32) -> Self {
        self.order = Some(order);
        self
    }

    /// Whether this commit type is omitted from changelogs.
    pub fn omit_from_changelog(&self) -> bool {
        self.omit_from_changelog.unwrap_or_default()
    }

    /// Whether this commit type bumps the minor version.
    pub fn bump_minor(&self) -> bool {
        self.bump_minor.unwrap_or_default()
    }

    /// Whether this commit type bumps the patch version.
    pub fn bump_patch(&self) -> bool {
        self.bump_patch.unwrap_or_default()
    }

    /// Whether this commit type has no explicit configuration.
    pub fn none(&self) -> bool {
        self.bump_patch.is_none()
            && self.omit_from_changelog.is_none()
            && self.bump_minor.is_none()
            && self.changelog_title.is_none()
    }
}
